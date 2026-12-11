// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Jason Ish

use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Result;
use clap::builder::styling::{AnsiColor, Styles};
use clap::{Parser, Subcommand};

mod auth;
mod highlight;
mod query;

const CLI_STYLES: Styles = Styles::styled()
    .header(AnsiColor::Cyan.on_default().bold())
    .usage(AnsiColor::Cyan.on_default().bold())
    .literal(AnsiColor::Green.on_default().bold())
    .placeholder(AnsiColor::Yellow.on_default())
    .context_value(AnsiColor::Cyan.on_default())
    .invalid(AnsiColor::Red.on_default())
    .valid(AnsiColor::Green.on_default().bold());

#[derive(Parser)]
#[command(
    version,
    about,
    styles = CLI_STYLES,
    after_help = "Run 'ebxr login' or set EVEBOX_RULES_API_KEY to authenticate."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Save an API key from https://rules.evebox.org/app/profile#api-keys
    Login,
    /// Query rules matching all terms and print each distinct rule in full
    #[command(name = "q")]
    Query(query::Query),
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Login => auth::login(),
        Command::Query(query) => run_query(query).await,
    };
    if let Err(err) = result {
        if err.downcast_ref::<io::Error>().map(io::Error::kind) == Some(io::ErrorKind::BrokenPipe) {
            return ExitCode::SUCCESS;
        }
        eprintln!("ebxr: {err:#}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run_query(query: query::Query) -> Result<()> {
    let key = auth::load()?;
    let page = query.fetch(&key).await?;
    let color = console::Term::stdout().features().colors_supported();
    let mut out = io::stdout().lock();
    query.write(&page, color, &mut out, &mut io::stderr().lock())?;
    out.flush()?;
    Ok(())
}
