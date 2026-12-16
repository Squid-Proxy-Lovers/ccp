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
            serde_json::from_value(json!({"tag_name":tag,"prerelease":false,"draft":false}))
                .unwrap(),
        )
    };
    for tag in ["nightly", "1.2.3", "v01.2.3", "v1.0.0-rc.1", "v1.0.0+build"] {
        assert!(parse(tag).is_err());
    }
    assert!(
        Release::parse(
            serde_json::from_slice(br#"{"tag_name":"v1.0.0","prerelease":true,"draft":false}"#)
                .unwrap()
        )
        .is_err()
    );
    assert!(
        Release::parse(
            serde_json::from_slice(br#"{"tag_name":"v1.0.0","prerelease":false,"draft":true}"#)
                .unwrap()
        )
        .is_err()
    );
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

#[test]
fn discovery_orders_stable_tags_and_prefers_a_patch_for_the_running_series() {
    let current = Version::parse("0.4.0").unwrap();
    let releases = [
        "v0.3.2",
        "v0.5.0",
        "v0.4.2",
        "v0.4.1",
        "nightly",
        "v0.6.0-rc.1",
    ]
    .map(|tag| Listing {
        tag_name: tag.into(),
        draft: false,
        prerelease: false,
    });
    assert_eq!(select(&current, releases).unwrap().version(), "0.4.2");
    let maintenance = ["v0.3.2", "v0.4.2", "v0.4.1"].map(|tag| Listing {
        tag_name: tag.into(),
        draft: false,
        prerelease: false,
    });
    assert_eq!(select(&current, maintenance).unwrap().version(), "0.4.2");
    assert!(select(&current, []).is_err());
    let next = Release {
        version: Version::parse("0.5.0").unwrap(),
    };
    assert!(!next.allowed(Component::Client, &current));
    assert!(next.allowed(Component::Server, &current));
}
