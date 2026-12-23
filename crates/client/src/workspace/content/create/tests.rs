// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use serde_json::{Value, json};

#[test]
fn creation_input_matches_core_bounds_and_refuses_claims_before_network_use() {
    let base = json!({"workspace_id":Uuid::new_v4().to_string(),"name":"  notes  ","description":"exact\nmetadata\0é"});
    let valid: CreateShelf = serde_json::from_value(base.clone()).unwrap();
    input(&valid.workspace_id, &valid.name, &valid.description, &valid).unwrap();
    for (field, value) in [
        ("workspace_id", json!("invalid")),
        ("name", json!(" \n ")),
        ("name", json!("bad\nname")),
        ("name", json!("é".repeat(129))),
        ("description", json!("é".repeat(2049))),
        ("name", json!(format!("{}n", " ".repeat(MAX_REQUEST)))),
    ] {
        let mut changed = base.clone();
        changed[field] = value;
        let request: CreateShelf = serde_json::from_value(changed).unwrap();
        let error = input(
            &request.workspace_id,
            &request.name,
            &request.description,
            &request,
        )
        .unwrap_err()
        .to_string();
        assert!(!error.contains("metadata"));
    }
    for claim in ["credential_id", "client_id", "operation_id", "admin_key"] {
        let mut changed = base.clone();
        changed[claim] = json!("PRIVATE_VALUE");
        assert!(serde_json::from_value::<CreateShelf>(changed).is_err());
    }
    let mut book = base;
    book["shelf_id"] = json!(Uuid::new_v4().to_string());
    assert!(serde_json::from_value::<CreateBook>(book.clone()).is_ok());
    book["description"] = Value::Null;
    assert!(serde_json::from_value::<CreateBook>(book).is_err());
}

#[test]
fn creation_result_checks_exact_normalized_name_description_scope_and_parent() {
    result("notes", "exact\0é", "  notes  ", "exact\0é").unwrap();
    for (name, description) in [
        (" notes ", "exact\0é"),
        ("notes", "changed"),
        ("other", "exact\0é"),
    ] {
        assert!(result(name, description, "notes", "exact\0é").is_err());
    }
    let workspace = Uuid::new_v4().to_string();
    let parent = Uuid::new_v4().to_string();
    let base = json!({"id":Uuid::new_v4().to_string(),"workspace_id":workspace,"shelf_id":parent,"name":"notes","description":"exact","created_at":1});
    let valid: Book = serde_json::from_value(base.clone()).unwrap();
    validate::book(&valid, &workspace, Some(&parent)).unwrap();
    for (field, value) in [
        ("id", json!("invalid")),
        ("workspace_id", json!(Uuid::new_v4().to_string())),
        ("shelf_id", json!(Uuid::new_v4().to_string())),
        ("name", json!(" untrimmed ")),
        ("description", json!("x".repeat(4097))),
        ("created_at", json!(-1)),
    ] {
        let mut changed = base.clone();
        changed[field] = value;
        let value = serde_json::from_value(changed).unwrap();
        assert!(validate::book(&value, &workspace, Some(&parent)).is_err());
    }
}

#[test]
fn extended_create_requests_accept_only_an_optional_agent_label() {
    let legacy = json!({
        "workspace_id": Uuid::new_v4().to_string(), "name": "notes", "description": ""
    });
    let parsed: CreateShelfRequest = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), legacy);
    let mut shelf = legacy;
    shelf["agent"] = json!("é".repeat(128));
    let parsed: CreateShelfRequest = serde_json::from_value(shelf.clone()).unwrap();
    validate::agent(parsed.agent.as_deref()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), shelf);
    let mut book = shelf.clone();
    book["shelf_id"] = json!(Uuid::new_v4().to_string());
    let parsed: CreateBookRequest = serde_json::from_value(book.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), book);
    for field in [
        "client_id",
        "created_by",
        "admin_principal_id",
        "credential_id",
    ] {
        let mut forged = shelf.clone();
        forged[field] = json!("PRIVATE_VALUE");
        assert!(serde_json::from_value::<CreateShelfRequest>(forged).is_err());
        let mut forged = book.clone();
        forged[field] = json!("PRIVATE_VALUE");
        assert!(serde_json::from_value::<CreateBookRequest>(forged).is_err());
    }
    for label in ["", "bad\nlabel", &"é".repeat(129)] {
        assert!(validate::agent(Some(label)).is_err());
    }
}

#[test]
fn known_creators_are_validated_and_creation_is_bound_to_the_enrolled_client() {
    let client = Uuid::new_v4().to_string();
    let original = json!({"kind":"client", "id":client, "name":"registered", "agent":"research"});
    let creator: Creator = serde_json::from_value(original.clone()).unwrap();
    validate::created_by(Some(&creator), &client, Some("research")).unwrap();
    assert!(validate::created_by(Some(&creator), &client, None).is_err());
    assert!(validate::created_by(Some(&creator), &client, Some("other")).is_err());
    let other = Uuid::new_v4().to_string();
    assert!(validate::created_by(Some(&creator), &other, Some("research")).is_err());
    let admin: Creator = serde_json::from_value(json!({
        "kind":"admin", "id":client, "name":"operator"
    }))
    .unwrap();
    validate::creator(Some(&admin)).unwrap();
    assert!(validate::created_by(Some(&admin), &client, None).is_err());
    for (field, value) in [
        ("id", json!("invalid")),
        ("name", json!("")),
        ("name", json!("bad\nname")),
        ("agent", json!("bad\nlabel")),
    ] {
        let mut changed = original.clone();
        changed[field] = value;
        let parsed = serde_json::from_value(changed).unwrap();
        assert!(validate::creator(Some(&parsed)).is_err());
    }
    let mut unknown = original;
    unknown["kind"] = json!("credential");
    assert!(serde_json::from_value::<Creator>(unknown).is_err());
}

#[test]
fn missing_or_null_creators_do_not_invent_identity_or_echo_a_requested_agent() {
    let legacy = json!({
        "workspace_id": Uuid::new_v4().to_string(), "id": Uuid::new_v4().to_string(),
        "name": "notes", "description": "", "created_at": 1
    });
    let mut unknown = legacy.clone();
    unknown["created_by"] = Value::Null;
    for value in [legacy.clone(), unknown] {
        let parsed: Attributed<Shelf> = serde_json::from_value(value).unwrap();
        validate::created_by(
            parsed.created_by.as_ref(),
            &Uuid::new_v4().to_string(),
            Some("research"),
        )
        .unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), legacy);
    }
}

#[test]
fn duplicate_fields_are_rejected_and_nested_creator_data_stays_separate() {
    let duplicate_agent =
        r#"{"workspace_id":"w","name":"n","description":"","agent":null,"agent":"a"}"#;
    assert!(serde_json::from_str::<CreateShelfRequest>(duplicate_agent).is_err());
    let duplicate_creator = r#"{"workspace_id":"w","id":"s","name":"n","description":"","created_at":1,"created_by":null,"created_by":null}"#;
    assert!(serde_json::from_str::<Attributed<Shelf>>(duplicate_creator).is_err());
    let response = json!({
        "workspace_id":"w", "id":"s", "name":"notes", "description":"", "created_at":1,
        "agent":"PRIVATE_VALUE", "created_by":{
            "kind":"admin", "id":Uuid::new_v4().to_string(), "name":"owner",
            "agent":"research", "credential_id":"PRIVATE_VALUE"
        }
    });
    let parsed: Attributed<Shelf> = serde_json::from_value(response).unwrap();
    let output = serde_json::to_value(parsed).unwrap();
    assert_eq!(output["name"], "notes");
    assert_eq!(output["created_by"]["name"], "owner");
    assert_eq!(output["created_by"]["agent"], "research");
    assert!(!output.to_string().contains("PRIVATE_VALUE"));
}
