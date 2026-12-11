// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Jason Ish

use std::fmt::Write;

use clap::builder::styling::{AnsiColor, Style};

const KEY: Style = AnsiColor::Cyan.on_default();
const STRING: Style = AnsiColor::Green.on_default();
const NUMBER: Style = AnsiColor::Yellow.on_default();
const SPECIAL: Style = AnsiColor::Magenta.on_default();
const PLAIN: Style = Style::new();

pub fn json(text: &str) -> String {
    paint(text, |token, rest| match token {
        "true" | "false" | "null" => SPECIAL,
        _ if token.starts_with('"') && rest.trim_start().starts_with(':') => KEY.bold(),
        _ if token.starts_with('"') => STRING,
        _ if matches!(token.as_bytes()[0], b'-' | b'0'..=b'9') => NUMBER,
        _ => PLAIN,
    })
}

pub fn rule(text: &str) -> String {
    let mut header_words = 0;
    let mut in_options = false;
    let mut option_name = false;
    paint(text, |token, _| match token {
        "(" | ";" => {
            in_options = true;
            option_name = true;
            PLAIN
        }
        _ if token.starts_with(char::is_whitespace) => PLAIN,
        _ if !in_options && header_words < 2 => {
            header_words += 1;
            if header_words == 1 {
                STRING.bold()
            } else {
                KEY.bold()
            }
        }
        ")" => PLAIN,
        _ if option_name => {
            option_name = false;
            KEY
        }
        "->" | "<>" | "<-" => SPECIAL.bold(),
        _ if token.starts_with('$') => SPECIAL,
        _ if token.starts_with('"') => STRING,
        _ if token.as_bytes()[0].is_ascii_digit() => NUMBER,
        _ => PLAIN,
    })
}

// Style slices of the input directly so escapes, spacing and JSON key order survive.
fn paint(mut text: &str, mut style_for: impl FnMut(&str, &str) -> Style) -> String {
    let mut output = String::with_capacity(text.len());
    while !text.is_empty() {
        let (token, rest) = text.split_at(token_len(text));
        let style = style_for(token, rest);
        write!(output, "{style}{token}{style:#}").unwrap();
        text = rest;
    }
    output
}

fn token_len(text: &str) -> usize {
    // All delimiters are ASCII, so each split is on a UTF-8 boundary.
    let bytes = text.as_bytes();
    if bytes[0] == b'"' {
        let mut escaped = false;
        for (i, &byte) in bytes.iter().enumerate().skip(1) {
            if !escaped && byte == b'"' {
                return i + 1;
            }
            escaped = !escaped && byte == b'\\';
        }
        return text.len();
    }
    bytes
        .iter()
        .position(|b| b.is_ascii_whitespace() || b"\"{}[]():;,!".contains(b))
        .unwrap_or(text.len())
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_rule_values_keep_escaped_quotes_and_delimiters() {
        let text = r#"alert dns $HOME_NET any -> any any (msg:"café; \"test\""; sid:42;)"#;
        let colored = rule(text);
        assert_eq!(console::strip_ansi_codes(&colored), text);
        assert!(colored.contains(&format!(r#"{STRING}"café; \"test\""{STRING:#}"#)));
        assert!(colored.contains(&format!("{KEY}sid{KEY:#}:{NUMBER}42{NUMBER:#}")));
    }

    #[test]
    fn json_styles_keys_and_values_without_reserializing() {
        let text = r#"{ "msg" : "café: \"test\"\\", "data": [false, null, -1.2e+2] }"#;
        let colored = json(text);
        assert_eq!(console::strip_ansi_codes(&colored), text);
        let key = KEY.bold();
        assert!(colored.contains(&format!(r#"{key}"msg"{key:#}"#)));
        assert!(colored.contains(&format!("{SPECIAL}false{SPECIAL:#}")));
        assert!(colored.contains(&format!("{NUMBER}-1.2e+2{NUMBER:#}")));
    }
}
