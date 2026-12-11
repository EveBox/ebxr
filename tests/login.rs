// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Jason Ish

#![cfg(target_os = "linux")]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use tempfile::tempdir;

#[test]
fn login_saves_privately_and_keeps_the_old_key_on_invalid_input() {
    let config = tempdir().unwrap();
    let path = config.path().join("ebxr/api-key");
    let login = |key: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ebxr"))
            .arg("login")
            .env("XDG_CONFIG_HOME", config.path())
            .env_remove("EVEBOX_RULES_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{key}").unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains(key));
        output.status.success()
    };
    let key = format!("ebr_{}-_", "A".repeat(41));
    assert!(login(&key));
    assert!(!login("ebr_incomplete"));
    assert_eq!(fs::read_to_string(&path).unwrap().trim(), key);
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn missing_key_and_environment_override_fail_before_network_access() {
    let config = tempdir().unwrap();
    let mut query = Command::new(env!("CARGO_BIN_EXE_ebxr"));
    query
        .args(["q", "example"])
        .env("XDG_CONFIG_HOME", config.path())
        .env_remove("EVEBOX_RULES_API_KEY");
    let output = query.output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("ebxr login"));

    fs::create_dir(config.path().join("ebxr")).unwrap();
    fs::write(config.path().join("ebxr/api-key"), "invalid-file-key").unwrap();
    let output = query
        .env("EVEBOX_RULES_API_KEY", "invalid-env-key")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("Invalid EVEBOX_RULES_API_KEY"));
    assert!(!err.contains("invalid-env-key"));
}
