// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use serde_json::json;

#[test]
fn stable_releases_are_ordered_numerically_and_never_downgrade() {
    let current = Version::parse(CURRENT).unwrap();
    let parse = |tag: &str| {
        Release::parse(
            json!({"tag_name":tag,"prerelease":false,"draft":false})
                .to_string()
                .as_bytes(),
        )
    };
    for tag in ["nightly", "1.2.3", "v01.2.3", "v1.0.0-rc.1", "v1.0.0+build"] {
        assert!(parse(tag).is_err());
    }
    assert!(Release::parse(br#"{"tag_name":"v1.0.0","prerelease":true,"draft":false}"#).is_err());
    assert!(Release::parse(br#"{"tag_name":"v1.0.0","prerelease":false,"draft":true}"#).is_err());
    assert!(!parse("v0.0.0").unwrap().available().unwrap());
    assert!(
        !Release {
            version: current.clone()
        }
        .available()
        .unwrap()
    );
    let newer = parse(&format!(
        "v{}.{}.{}",
        current.major,
        current.minor,
        current.patch + 10
    ))
    .unwrap();
    assert!(newer.available().unwrap());
    assert_eq!(newer.is_patch().unwrap(), current.pre.is_empty());
    assert!(!parse("v99.0.0").unwrap().is_patch().unwrap());
}
