// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Jason Ish

use std::collections::HashSet;
use std::io::Write;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use clap::Args;
use reqwest::{Client, Request, StatusCode, redirect};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::highlight;

const API_PAGE_SIZE: u16 = 100;
const QUERY_URL: &str = "https://rules.evebox.org/api/v1/rules/search";

#[derive(Args)]
pub struct Query {
    /// Case-insensitive terms to match anywhere in the rule text
    #[arg(required = true, value_name = "TERM")]
    terms: Vec<String>,

    /// Maximum matches to fetch before removing duplicates (1–1000)
    #[arg(short, long, default_value_t = API_PAGE_SIZE, value_parser = clap::value_parser!(u16).range(1..=1000))]
    limit: u16,

    /// Skip this many matches
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u16).range(0..=10000))]
    offset: u16,

    /// Omit a ruleset such as et/open (repeatable)
    #[arg(long, value_name = "SOURCE")]
    exclude_source: Vec<String>,

    /// Print the complete API response, including duplicate rules and their sources
    #[arg(long)]
    json: bool,
}

#[derive(Deserialize, Serialize)]
pub struct Page {
    rules: Vec<Rule>,
    has_more: bool,
    next_offset: Option<u16>,
    #[serde(flatten)]
    metadata: Map<String, Value>,
    // Preserve the original JSON verbatim unless we combine several pages.
    #[serde(skip)]
    original: Option<Vec<u8>>,
}

#[derive(Deserialize, Serialize)]
struct Rule {
    enabled: bool,
    rule: String,
    #[serde(flatten)]
    metadata: Map<String, Value>,
}

#[derive(Deserialize)]
struct Failure {
    error: ApiError,
}

#[derive(Deserialize)]
struct ApiError {
    message: String,
}

// Text in a ruleset can contain terminal control sequences.
fn single_line(text: &str) -> String {
    text.replace(char::is_control, " ")
}

impl Page {
    fn parse(status: StatusCode, body: Vec<u8>) -> Result<Self> {
        if status == StatusCode::UNAUTHORIZED {
            bail!("API key rejected. Check EVEBOX_RULES_API_KEY or run 'ebxr login'");
        }
        if !status.is_success() {
            if let Ok(failure) = serde_json::from_slice::<Failure>(&body) {
                bail!("{status}: {}", single_line(&failure.error.message));
            }
            bail!("EveBox Rules returned {status}");
        }

        let mut page: Self = serde_json::from_slice(&body).context("Invalid query response")?;
        page.original = Some(body);
        Ok(page)
    }
}

fn http_client() -> Result<Client> {
    // Bundle trust anchors so static binaries also work without a system CA store.
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let tls = rustls::ClientConfig::builder_with_provider(provider.into())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Client::builder()
        .tls_backend_preconfigured(tls)
        .user_agent(concat!("ebxr/", env!("CARGO_PKG_VERSION")))
        .redirect(redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()?)
}

impl Query {
    fn request(&self, client: &Client, key: &str, offset: u16, limit: u16) -> Result<Request> {
        let terms = self.terms.join(" ");
        ensure!(!terms.trim().is_empty(), "Enter at least one query term");
        let mut request = client
            .get(QUERY_URL)
            .bearer_auth(key)
            .query(&[("q", terms.trim())])
            .query(&[("limit", limit), ("offset", offset)]);
        if !self.exclude_source.is_empty() {
            request = request.query(&[("excluded", self.exclude_source.join(","))]);
        }
        Ok(request.build()?)
    }

    pub async fn fetch(&self, key: &str) -> Result<Page> {
        let client = http_client()?;
        self.collect_pages(async |offset, limit| {
            let request = self.request(&client, key, offset, limit)?;
            let response = client
                .execute(request)
                .await
                .context("Could not reach EveBox Rules")?;
            Page::parse(response.status(), response.bytes().await?.to_vec())
        })
        .await
    }

    async fn collect_pages(
        &self,
        mut fetch: impl AsyncFnMut(u16, u16) -> Result<Page>,
    ) -> Result<Page> {
        let mut offset = self.offset;
        let first_limit = self.limit.min(API_PAGE_SIZE);
        let mut page = fetch(offset, first_limit).await?;
        let mut remaining = self.limit - first_limit;
        while remaining > 0 && page.has_more {
            let Some(next) = page.next_offset else { break };
            ensure!(
                next > offset && next <= 10000,
                "Invalid query response offset"
            );
            offset = next;
            let limit = remaining.min(API_PAGE_SIZE);
            let more = fetch(offset, limit).await?;
            page.rules.extend(more.rules);
            page.has_more = more.has_more;
            page.next_offset = more.next_offset;
            page.original = None;
            remaining -= limit;
        }
        if page.original.is_none() {
            page.metadata.insert("limit".into(), self.limit.into());
            page.metadata
                .insert("count".into(), page.rules.len().into());
        }
        Ok(page)
    }

    pub fn write(
        &self,
        page: &Page,
        color: bool,
        mut out: impl Write,
        mut err: impl Write,
    ) -> Result<()> {
        if self.json {
            let combined;
            let body = match &page.original {
                Some(body) => body,
                None => {
                    combined = serde_json::to_vec(page)?;
                    &combined
                }
            };
            if color {
                out.write_all(highlight::json(std::str::from_utf8(body)?).as_bytes())?;
            } else {
                out.write_all(body)?;
            }
            if !body.ends_with(b"\n") {
                writeln!(out)?;
            }
            return Ok(());
        }

        if page.rules.is_empty() {
            writeln!(err, "No matching rules.")?;
        }
        let mut seen = HashSet::new();
        for rule in &page.rules {
            if seen.insert(rule.rule.as_str()) {
                // The API strips the comment marker from disabled rules.
                let prefix = if rule.enabled { "" } else { "# " };
                let mut text = single_line(&rule.rule);
                if color {
                    text = highlight::rule(&text);
                }
                writeln!(out, "{prefix}{text}")?;
            }
        }
        if let Some(next) = page.next_offset {
            writeln!(
                err,
                "More matches available. Use --offset {next} for the next page."
            )?;
        } else if page.has_more {
            writeln!(
                err,
                "Reached the paging limit. Narrow the query for more matches."
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, Command};
    use clap::Parser;

    fn page(body: &[u8]) -> Page {
        Page::parse(StatusCode::OK, body.to_vec()).unwrap()
    }

    fn parse_query(args: &[&str]) -> Query {
        let cli = Cli::parse_from(["ebxr", "q"].iter().chain(args));
        let Command::Query(query) = cli.command else {
            unreachable!()
        };
        query
    }

    #[test]
    fn sends_one_encoded_query_with_a_sensitive_bearer_header() {
        let query = parse_query(&[
            "http",
            "A+B&#%",
            "--limit",
            "5",
            "--offset",
            "10",
            "--exclude-source",
            "et/open",
            "--exclude-source",
            "other",
        ]);
        let request = query
            .request(
                &http_client().unwrap(),
                "test-key",
                query.offset,
                query.limit,
            )
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::GET);
        assert_eq!(
            request.url().as_str(),
            "https://rules.evebox.org/api/v1/rules/search?q=http+A%2BB%26%23%25&limit=5&offset=10&excluded=et%2Fopen%2Cother"
        );
        let auth = &request.headers()["authorization"];
        assert_eq!(auth, "Bearer test-key");
        assert!(auth.is_sensitive());
    }

    #[test]
    fn defaults_to_one_hundred_matches() {
        assert_eq!(parse_query(&["dns"]).limit, 100);
    }

    #[test]
    fn requires_terms_and_rejects_invalid_paging() {
        for args in [
            vec![],
            vec!["x", "--offset", "10001"],
            vec!["x", "--limit", "0"],
            vec!["x", "--limit", "1001"],
            vec!["x", "--exclude", "et/open"],
            vec!["x", "--full"],
        ] {
            assert!(Cli::try_parse_from(["ebxr", "q"].into_iter().chain(args)).is_err());
        }
    }

    #[tokio::test]
    async fn fetches_up_to_a_thousand_matches_in_order() {
        let query = parse_query(&["dns", "--limit", "1000", "--offset", "20"]);
        let mut calls = Vec::new();
        let result = query
            .collect_pages(async |offset, limit| {
                calls.push((offset, limit));
                let rules = vec![
                    serde_json::json!({
                        "rule": "same text", "enabled": true, "source": format!("source-{offset}")
                    });
                    usize::from(limit)
                ];
                let body = serde_json::json!({
                    "offset": offset, "limit": limit, "count": limit,
                    "has_more": true, "next_offset": offset + limit, "rules": rules
                });
                Ok(page(&serde_json::to_vec(&body)?))
            })
            .await
            .unwrap();
        assert_eq!(
            calls,
            (0..10).map(|i| (20 + 100 * i, 100)).collect::<Vec<_>>()
        );

        let (mut out, mut err) = (Vec::new(), Vec::new());
        query.write(&result, false, &mut out, &mut err).unwrap();
        assert_eq!(out, b"same text\n");
        assert!(String::from_utf8(err).unwrap().contains("--offset 1020"));

        out.clear();
        parse_query(&["dns", "--json"])
            .write(&result, false, &mut out, Vec::new())
            .unwrap();
        let json: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(json["rules"].as_array().unwrap().len(), 1000);
        assert_eq!(json["rules"][999]["source"], "source-920");
        assert_eq!(json["count"], 1000);
        assert_eq!(json["limit"], 1000);
        assert_eq!(json["offset"], 20);
        assert_eq!(json["next_offset"], 1020);
    }

    #[tokio::test]
    async fn requests_only_the_remainder_and_stops_at_the_api_boundary() {
        let mut calls = Vec::new();
        parse_query(&["dns", "--limit", "105"])
            .collect_pages(async |offset, limit| {
                calls.push((offset, limit));
                Ok(page(br#"{"rules":[],"has_more":true,"next_offset":100}"#))
            })
            .await
            .unwrap();
        assert_eq!(calls, [(0, 100), (100, 5)]);

        for body in [
            br#"{"rules":[],"has_more":true,"next_offset":null}"#.as_slice(),
            br#"{"rules":[],"has_more":false,"next_offset":null}"#.as_slice(),
        ] {
            calls.clear();
            parse_query(&["dns", "--limit", "1000", "--offset", "10000"])
                .collect_pages(async |offset, limit| {
                    calls.push((offset, limit));
                    Ok(page(body))
                })
                .await
                .unwrap();
            assert_eq!(calls, [(10000, 100)]);
        }
    }

    const PAGE: &[u8] = br#"{"count":4,"has_more":true,"next_offset":4,"rules":[
        {"source":"et/open","sid":42,"enabled":true,"rule":"alert dns any any -> any any (sid:42; rev:3;)"},
        {"source":"other","sid":42,"enabled":true,"rule":"alert dns any any -> any any (sid:42; rev:2;)"},
        {"source":"et/pro","sid":42,"enabled":true,"rule":"alert dns any any -> any any (sid:42; rev:3;)"},
        {"source":"another","sid":42,"enabled":false,"rule":"alert dns any any -> any any (sid:42; rev:3;)"}
    ]}"#;

    #[test]
    fn prints_distinct_rule_text_in_api_order_and_keeps_the_api_offset() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        parse_query(&["dns"])
            .write(&page(PAGE), false, &mut out, &mut err)
            .unwrap();
        assert_eq!(
            out,
            b"alert dns any any -> any any (sid:42; rev:3;)\nalert dns any any -> any any (sid:42; rev:2;)\n"
        );
        assert!(String::from_utf8(err).unwrap().contains("--offset 4"));
    }

    #[test]
    fn keeps_disabled_rules_commented_and_filters_terminal_controls() {
        let mut out = Vec::new();
        parse_query(&["example"])
            .write(
                &page(br#"{"rules":[{"enabled":false,"rule":"a\n\u001bb"}],"has_more":false}"#),
                false,
                &mut out,
                Vec::new(),
            )
            .unwrap();
        assert_eq!(out, b"# a  b\n");
    }

    #[test]
    fn json_preserves_the_complete_page_without_hints() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        parse_query(&["example", "--json"])
            .write(&page(PAGE), false, &mut out, &mut err)
            .unwrap();
        assert_eq!(out.strip_suffix(b"\n"), Some(PAGE));
        assert!(err.is_empty());
    }

    #[test]
    fn highlighting_changes_only_the_colors_in_both_modes() {
        for args in [&["dns"][..], &["dns", "--json"][..]] {
            let query = parse_query(args);
            let render = |color| {
                let mut out = Vec::new();
                query
                    .write(&page(PAGE), color, &mut out, Vec::new())
                    .unwrap();
                String::from_utf8(out).unwrap()
            };
            let plain = render(false);
            let colored = render(true);
            assert!(!plain.contains('\x1b'));
            assert!(colored.contains('\x1b'));
            assert_eq!(console::strip_ansi_codes(&colored), plain);
        }
    }

    #[test]
    fn empty_results_are_successful_with_empty_stdout() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        parse_query(&["nothing"])
            .write(
                &page(br#"{"rules":[],"has_more":false}"#),
                false,
                &mut out,
                &mut err,
            )
            .unwrap();
        assert!(out.is_empty());
        assert_eq!(err, b"No matching rules.\n");
    }

    #[test]
    fn reports_errors_without_printing_unexpected_bodies() {
        for (status, body, expected) in [
            (StatusCode::UNAUTHORIZED, "unexpected", "ebxr login"),
            (
                StatusCode::BAD_REQUEST,
                r#"{"error":{"code":"invalid_parameter","message":"Check q."}}"#,
                "Check q.",
            ),
            (StatusCode::BAD_GATEWAY, "<html>unexpected</html>", "502"),
            (StatusCode::OK, "unexpected", "Invalid query response"),
        ] {
            let error = Page::parse(status, body.as_bytes().to_vec())
                .err()
                .unwrap()
                .to_string();
            assert!(error.contains(expected), "{error}");
            assert!(!error.contains("unexpected"));
        }
    }
}
