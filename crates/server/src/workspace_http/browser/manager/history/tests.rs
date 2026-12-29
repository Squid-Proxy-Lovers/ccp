// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use serde_json::Value;

fn valid(value: &Value) -> bool {
    Request::parse(&serde_json::to_vec(value).unwrap())
        .and_then(Request::operation)
        .is_ok()
}

fn create() -> Value {
    json!({
        "workspace_id": null, "operation": "append", "id": Uuid::new_v4().to_string(),
        "title": "A chat", "expected_revision": 0, "messages": [{"role":"user","content":"Hello"}]
    })
}

#[test]
fn only_declared_operation_fields_and_object_messages_are_accepted() {
    let mut request = create();
    assert!(valid(&request));
    for message in [
        json!(["user", "Hello"]),
        json!({"role": 0, "content": "Hello"}),
        json!({"role": {"user":null}, "content":"Hello"}),
        json!({"role":"user", "content":"Hello","proof":"extra"}),
        json!({"role":"system", "content":"Hello"}),
        json!({"role":"result", "content":"Bearer private"}),
    ] {
        request["messages"][0] = message;
        assert!(!valid(&request), "{request}");
    }
    for invalid in [
        r#"["list",null]"#,
        r#"{"operation":"list"}"#,
        r#"{"operation":{"list":null},"workspace_id":null}"#,
        r#"{"operation":"list","operation":"get","workspace_id":null}"#,
        r#"{"operation":"list","workspace_id":null,"query":null}"#,
        r#"{"operation":"list","workspace_id":null,"query":" "}"#,
        r#"{"operation":"list","workspace_id":null,"id":null}"#,
        r#"{"operation":"list","workspace_id":null,"title":"extra"}"#,
    ] {
        assert!(
            Request::parse(invalid.as_bytes())
                .and_then(Request::operation)
                .is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn utf8_limits_are_in_bytes_and_ids_are_canonical() {
    let mut request = create();
    request["messages"][0]["content"] = json!("猫".repeat(2730) + "ok");
    request["title"] = json!("ø".repeat(80));
    assert!(valid(&request));
    request["messages"][0]["content"] = json!("猫".repeat(2731));
    assert!(!valid(&request));
    request["messages"][0]["content"] = json!("ok");
    request["title"] = json!("ø".repeat(81));
    assert!(!valid(&request));

    let id = Uuid::new_v4();
    request = json!({"workspace_id":null, "operation":"get", "id":id.to_string()});
    assert!(valid(&request));
    for invalid in [
        id.simple().to_string(),
        id.urn().to_string(),
        Uuid::nil().to_string(),
    ] {
        request["id"] = json!(invalid);
        assert!(!valid(&request));
    }
}
