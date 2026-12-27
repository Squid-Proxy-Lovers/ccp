// SPDX-License-Identifier: AGPL-3.0-or-later
use client::CcpClient;
use std::{fs, path::PathBuf, process::Command};
use uuid::Uuid;

#[test]
fn client_home_override_and_home_resolution() {
    let root = std::env::temp_dir().join(format!("ccp-home-{}", Uuid::new_v4()));
    let home = root.join("home");
    let enrollment = home.join(".ccp-client/enrollments/broken");
    fs::create_dir_all(&enrollment).unwrap();
    fs::write(enrollment.join("metadata.json"), "invalid JSON").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_client"));
    command.arg("sessions").env_remove("CCP_CLIENT_HOME");
    #[cfg(windows)]
    command.env_remove("HOME").env("USERPROFILE", &home);
    #[cfg(not(windows))]
    command.env("HOME", &home);
    let output = command.output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("metadata.json"));
    let output = command
        .env("CCP_CLIENT_HOME", root.join("override"))
        .output()
        .unwrap();
    assert!(output.status.success());
    #[cfg(windows)]
    {
        let output = command
            .env_remove("CCP_CLIENT_HOME")
            .env("HOME", root.join("other-home"))
            .output()
            .unwrap();
        assert!(output.status.success());
    }
    fs::remove_dir_all(root).unwrap();
}

const TEAM: &str = "https://team.invalid:1338";
const OTHER: &str = "https://other.invalid:1338";
const UNKNOWN: &str = "https://unknown.invalid:1338";

fn shared_session_home() -> std::io::Result<PathBuf> {
    let home = std::env::temp_dir().join(format!("ccp-select-{}", Uuid::new_v4()));
    // Distinct past expiries identify the chosen endpoint before transport can connect.
    for (cn, endpoint, access, time) in
        [("team", TEAM, "read", 1), ("other", OTHER, "read_write", 2)]
    {
        let dir = home.join("enrollments").join(cn);
        fs::create_dir_all(&dir)?;
        let metadata = serde_json::json!({
            "session_name": "shared", "session_id": 42, "client_cn": cn,
            "mtls_endpoint": endpoint, "access": access, "enrolled_at": time,
            "client_cert_expires_at": time
        });
        fs::write(dir.join("metadata.json"), metadata.to_string())?;
    }
    Ok(home)
}

#[test]
fn cli_requires_one_endpoint_before_access_checks_or_deletion() {
    let home = shared_session_home().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_client"))
            .env("CCP_CLIENT_HOME", &home)
            .args(args)
            .output()
            .unwrap()
    };
    for selector in ["shared", "42"] {
        for args in [
            &["list", selector][..],
            &["get", selector, "entry"],
            &["history", selector, "entry"],
            &["get-entry-at", selector, "entry", "--at", "1"],
            &["brief-me", selector],
            &["search-entries", selector, "text"],
            &["search-books", selector, "text"],
            &["search-shelves", selector, "text"],
            &["search-context", selector, "text"],
            &["search-deleted", selector],
            &["export", selector],
            &["import", selector, "unused.json"],
            &["add-shelf", selector, "s", "desc"],
            &["add-book", selector, "--shelf=s", "b", "desc"],
            &[
                "add-entry",
                selector,
                "--shelf=s",
                "--book=b",
                "entry",
                "desc",
                "text",
            ],
            &["append", selector, "entry", "text"],
            &["delete", selector, "entry"],
            &["delete-shelf", selector, "s"],
            &["restore", selector, "key"],
            &["revoke-cert", selector, "client"],
            &["delete-session", selector],
        ] {
            let output = run(args);
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(!output.status.success(), "{args:?}");
            assert!(
                error.contains("ambiguous") && error.contains("--endpoint"),
                "{args:?}: {error}"
            );

            let mut targeted = args.to_vec();
            targeted.extend(["--endpoint", UNKNOWN]);
            let output = run(&targeted);
            let error = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{targeted:?}");
            assert!(
                error.contains("requested endpoint"),
                "{targeted:?}: {error}"
            );
        }
    }
    let read = run(&["list", "shared", "--endpoint", TEAM]);
    assert_eq!(read.status.code(), Some(1), "{read:?}");
    assert!(String::from_utf8_lossy(&read.stderr).contains("certificate expired at unix=1"));
    let write = run(&["append", "42", "entry", "text", "--endpoint", OTHER]);
    assert_eq!(write.status.code(), Some(1), "{write:?}");
    assert!(String::from_utf8_lossy(&write.stderr).contains("certificate expired at unix=2"));
    let unknown = run(&["delete-session", "shared", "--endpoint", UNKNOWN]);
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("no saved enrollment"));
    assert!(home.join("enrollments/team/metadata.json").exists());
    assert!(home.join("enrollments/other/metadata.json").exists());
    let deleted = run(&["delete-session", "42", "--endpoint", OTHER]);
    assert!(deleted.status.success(), "{deleted:?}");
    assert!(home.join("enrollments/team/metadata.json").exists());
    assert!(!home.join("enrollments/other").exists());
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn sdk_requires_one_endpoint_before_access_checks_or_deletion() {
    // Run the SDK in a child so parallel tests never share a client home.
    let Some(home) = std::env::var_os("CCP_TEST_SDK_HOME") else {
        let home = shared_session_home().unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "sdk_requires_one_endpoint_before_access_checks_or_deletion",
            ])
            .env("CCP_TEST_SDK_HOME", &home)
            .env("CCP_CLIENT_HOME", &home)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(!home.join("enrollments/team").exists());
        assert!(home.join("enrollments/other/metadata.json").exists());
        fs::remove_dir_all(home).unwrap();
        return;
    };
    assert_eq!(std::env::var_os("CCP_CLIENT_HOME"), Some(home));
    let client = CcpClient::new();
    for selector in ["shared", "42"] {
        for error in [
            client.session(selector).unwrap_err(),
            client.writable_session(selector).unwrap_err(),
            client.delete_session(selector).unwrap_err(),
        ] {
            assert!(error.to_string().contains("ambiguous"), "{error}");
        }
        let team = client.session_at(selector, TEAM).unwrap();
        assert_eq!(team.enrollment().metadata.mtls_endpoint, TEAM);
        assert!(client.writable_session_at(selector, TEAM).is_err());
        let other = client.writable_session_at(selector, OTHER).unwrap();
        assert_eq!(other.enrollment().metadata.mtls_endpoint, OTHER);
        assert!(client.session_at(selector, UNKNOWN).is_err());
        assert!(client.writable_session_at(selector, UNKNOWN).is_err());
        assert!(client.delete_session_at(selector, UNKNOWN).is_err());
    }
    assert_eq!(client.delete_session_at("shared", TEAM).unwrap(), 1);
    let remaining = client.session("42").unwrap();
    assert_eq!(remaining.enrollment().metadata.mtls_endpoint, OTHER);
    assert!(client.session_at("shared", TEAM).is_err());
}
