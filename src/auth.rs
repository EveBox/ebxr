// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Jason Ish

use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};
use console::Term;
use tempfile::NamedTempFile;

const KEY_ENV: &str = "EVEBOX_RULES_API_KEY";

fn key_path() -> Result<PathBuf> {
    let config = dirs::config_dir().context("Could not locate your configuration directory")?;
    Ok(config.join("ebxr").join("api-key"))
}

// The web app issues an ebr_ prefix followed by 32 bytes encoded as base64url.
fn validate(key: &str) -> Result<()> {
    ensure!(
        key.strip_prefix("ebr_").is_some_and(|token| {
            token.len() == 43
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        }),
        "Expected an API key starting with ebr_ followed by 43 characters"
    );
    Ok(())
}

pub fn load() -> Result<String> {
    let key = match env::var(KEY_ENV) {
        Ok(key) => {
            validate(key.trim()).with_context(|| format!("Invalid {KEY_ENV}"))?;
            key
        }
        Err(env::VarError::NotUnicode(_)) => bail!("{KEY_ENV} must be valid UTF-8"),
        Err(env::VarError::NotPresent) => {
            let path = key_path()?;
            let key = fs::read_to_string(&path).with_context(|| {
                format!(
                    "Could not read {}. Run 'ebxr login' or set {KEY_ENV}",
                    path.display()
                )
            })?;
            validate(key.trim()).context("Invalid saved API key. Run 'ebxr login'")?;
            key
        }
    };
    Ok(key.trim().to_owned())
}

pub fn login() -> Result<()> {
    let mut key = String::new();
    if io::stdin().is_terminal() {
        let term = Term::stderr();
        ensure!(
            term.is_term(),
            "Login requires a terminal. You can also set {KEY_ENV}"
        );
        term.write_line("Create a key at https://rules.evebox.org/app/profile#api-keys")?;
        // rpassword restores terminal settings before raising SIGINT on Ctrl+C.
        let prompt = rpassword::ConfigBuilder::new().output_writer(io::stderr());
        #[cfg(unix)]
        let prompt = prompt.input_file_path("/dev/stdin");
        key = rpassword::prompt_password_with_config("API key (hidden): ", prompt.build())?;
    } else {
        io::stdin().read_line(&mut key)?;
    }
    let key = key.trim();
    validate(key)?;
    let path = key_path()?;
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    // Create with mode 0600 on Unix and atomically replace any previous key.
    let mut file = NamedTempFile::new_in(dir)?;
    writeln!(file, "{key}")?;
    file.persist(&path)
        .with_context(|| format!("Could not save {}", path.display()))?;
    eprintln!("Saved API key to {}", path.display());
    if env::var_os(KEY_ENV).is_some() {
        eprintln!("{KEY_ENV} is set and takes precedence over the saved key.");
    }
    Ok(())
}
