// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use serde_json::json;

#[test]
fn release_identity_contracts_and_binary_must_match() {
    let name = "ccp-server-linux-x86_64";
    let data = json!({
        "format":1,"repository":REPO,"source_sha":"a".repeat(40),"package_version":"0.2.9",
        "platforms":["linux-x86_64"],
        "contracts":{"native_wire":protocol::PROTOCOL_VERSION,"workspace_api":protocol::workspace::API_VERSION,
        "client_profile_read_min":CLIENT_PROFILE.0,"client_profile_write":CLIENT_PROFILE.1,"server_schema_write":SERVER_SCHEMA},
        "artifacts":{(name):{"size":3,"sha256":format!("{:x}",Sha256::digest(b"new"))}}
    });
    let raw = data.to_string();
    assert!(compatible(raw.as_bytes(), "0.2.9", name).unwrap());
    let mut migration = data.clone();
    migration["contracts"]["server_schema_write"] = json!(SERVER_SCHEMA + 1);
    assert!(!compatible(migration.to_string().as_bytes(), "0.2.9", name).unwrap());
    let (_, artifact) = parse(raw.as_bytes(), "0.2.9", name).unwrap();
    artifact.verify(b"new").unwrap();
    assert!(artifact.verify(b"old").is_err());
    assert!(artifact.verify(b"new!").is_err());
    assert!(parse(raw.as_bytes(), "0.2.8", name).is_err());
    assert!(parse(raw.as_bytes(), "0.2.9", "ccp-client-linux-x86_64").is_err());
    for (pointer, value) in [
        ("/repository", json!("foreign")),
        ("/source_sha", json!("x".repeat(40))),
        ("/contracts/native_wire", json!(0)),
        (
            "/contracts/client_profile_write",
            json!(CLIENT_PROFILE.1 + 1),
        ),
        ("/contracts/server_schema_write", json!(SERVER_SCHEMA + 1)),
        ("/format", json!(2)),
        ("/artifacts/ccp-server-linux-x86_64/size", json!(268435457)),
        ("/artifacts/ccp-server-linux-x86_64/sha256", json!("bad")),
    ] {
        let mut changed = data.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        assert!(parse(changed.to_string().as_bytes(), "0.2.9", name).is_err());
    }
}

#[test]
fn rejects_ambiguous_or_malformed_release_metadata() {
    let name = "ccp-server-linux-x86_64";
    let data = json!({
        "format":1,"repository":REPO,"source_sha":"a".repeat(40),"package_version":"0.2.9",
        "platforms":["linux-x86_64"],
        "contracts":{"native_wire":protocol::PROTOCOL_VERSION,"workspace_api":protocol::workspace::API_VERSION,
        "client_profile_read_min":CLIENT_PROFILE.0,"client_profile_write":CLIENT_PROFILE.1,"server_schema_write":SERVER_SCHEMA},
        "artifacts":{(name):{"size":3,"sha256":"a".repeat(64)}, "future.bin":{"nested":[{"x":1},true,null,1.5,-1,"data"]}}
    });
    let raw = data.to_string();
    assert!(parse(raw.as_bytes(), "0.2.9", name).is_ok());
    for (old, replacement) in [
        (r#""size":3"#, r#""size":2,"size":3"#),
        (r#""x":1"#, r#""x":0,"x":1"#),
        (
            r#""artifacts":{"#,
            r#""artifacts":{"ccp-server-linux-x86_64":{},"#,
        ),
        (
            r#""artifacts":{"#,
            r#""artifacts":{"ccp-client-linux-x86_64":{},"#,
        ),
        (r#""linux-x86_64""#, r#""linux-x86_64","linux-x86_64""#),
        (r#""linux-x86_64""#, r#""linux-x86_64","Bad-Platform""#),
        ("future.bin", "../future.bin"),
    ] {
        let changed = raw.replace(old, replacement);
        assert_ne!(changed, raw);
        assert!(
            parse(changed.as_bytes(), "0.2.9", name).is_err(),
            "{replacement}"
        );
    }
}

#[tokio::test]
async fn verifier_diagnostics_distinguish_causes_and_hide_raw_output() {
    for (error, expected) in [
        ("unknown flag", "upgrade gh"),
        ("no valid Sigstore verifiers", "cache access"),
        ("wrong digest", "signing identity"),
        ("connection failed", "network"),
        ("unclassified", "manually"),
    ] {
        let input = format!("{error} {}", "private".repeat(700));
        let hint = diagnostics(input.as_bytes()).await.unwrap();
        assert!(hint.contains(expected));
        assert!(!hint.contains("private"));
    }
}
