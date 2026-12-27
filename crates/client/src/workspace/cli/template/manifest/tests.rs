// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use serde_json::{Value, json};

#[test]
fn shipped_manifests_render_complete_layouts_and_one_draft() {
    let builtins = builtins().unwrap();
    assert_eq!(builtins.len(), 3);
    for mut plan in builtins {
        let (books, vars) = match plan.name.as_str() {
            "hill-climbing" => (
                vec![
                    "objective",
                    "baseline",
                    "attempts",
                    "leaderboard",
                    "dead-ends",
                    "ideas",
                    "handoff",
                ],
                Variables::from([("objective".into(), "latency".into())]),
            ),
            "code-review" => (
                vec![
                    "security",
                    "correctness",
                    "architecture",
                    "tests",
                    "perf",
                    "report",
                ],
                Variables::new(),
            ),
            "research-handoff" => (
                vec![
                    "questions",
                    "sources",
                    "findings",
                    "assumptions",
                    "open-threads",
                    "handoff",
                ],
                Variables::new(),
            ),
            other => panic!("unexpected built-in {other}"),
        };
        assert_eq!(plan.render(vars, None).unwrap(), Some(NOTE));
        let rendered = &plan.shelves[0].books;
        assert_eq!(
            rendered.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
            books
        );
        assert_eq!(rendered[0].seed_entries[1].name, DRAFT);
        assert!(rendered.iter().all(|b| !b.seed_entries[0].text.is_empty()));
        assert_eq!(
            rendered.iter().map(|b| b.seed_entries.len()).sum::<usize>(),
            books.len() + 1
        );
        assert!(!serde_json::to_string(&plan).unwrap().contains("{{"));
        assert!(!plan.labels.is_empty());
    }
}

fn sample() -> Value {
    json!({
        "version":1,"name":"notes","description":"{{x}}",
        "variables":[{"name":"x","default":"foo"}],"labels":["topic:{{x}}"],
        "shelves":[{"name":" {{x}} ", "description":"{{x}}", "books":[
            {"name":"{{x}}", "description":"{{x}}", "seed_entries":[
                {"name":"{{x}}", "text":"{{x}} + {{x}}", "description":"{{x}}", "labels":["{{x}}"]}
            ]}
        ]}],"guidance":"{{x}}"
    })
}

fn valid(value: &Value) -> bool {
    parse(&value.to_string())
        .and_then(|mut plan| plan.render(Variables::new(), None))
        .is_ok()
}

#[test]
fn expansion_is_single_pass_across_all_fields_and_shelf_override_is_literal() {
    let mut plan = parse(&sample().to_string()).unwrap();
    let value = "é={{x}}";
    let input = super::super::variables(vec![format!("x={value}")]).unwrap();
    plan.render(input, Some(" {{literal}} ".into())).unwrap();
    let shelf = &plan.shelves[0];
    let book = &shelf.books[0];
    let seed = &book.seed_entries[0];
    assert_eq!(plan.description, value);
    assert_eq!(plan.labels, [format!("topic:{value}")]);
    assert_eq!(shelf.name, "{{literal}}");
    assert_eq!(shelf.description, value);
    assert_eq!(book.name, value);
    assert_eq!(book.description, value);
    assert_eq!(seed.name, value);
    assert_eq!(seed.description, value);
    assert_eq!(seed.text, format!("{value} + {value}"));
    assert_eq!(seed.labels, [value]);
    assert_eq!(book.seed_entries[1].text, value);
    assert!(super::super::variables(vec!["x=a".into(), "x=b".into()]).is_err());
    assert!(super::super::variables(vec!["bad".into()]).is_err());
}

#[test]
fn rejects_ambiguous_or_malformed_layouts_before_any_profile_access() {
    assert!(valid(&sample()));
    assert!(
        builtin("hill-climbing")
            .unwrap()
            .render(Variables::new(), None)
            .is_err()
    );
    assert!(
        builtin("code-review")
            .unwrap()
            .render(Variables::from([("typo".into(), "value".into())]), None)
            .is_err()
    );
    assert!(builtin("../private").is_err());
    for (field, value) in [
        ("version", json!(2)),
        ("extra", json!(false)),
        (
            "variables",
            json!([{"name":"x","default":"a"},{"name":"x","default":"b"}]),
        ),
        ("variables", json!([{"name":"x","default":" "}])),
        ("description", json!("{{unknown}}")),
        ("description", json!("{{x")),
        ("description", json!("x}}")),
        ("labels", json!(["foo", "{{x}}"])),
        ("labels", json!(["bad\nlabel"])),
        ("labels", json!(["é".repeat(65)])),
        ("shelves", json!([])),
        ("shelves", json!([{"name":"x","books":[]}])),
        ("guidance", json!("é".repeat(4097))),
        ("guidance", json!(" ")),
    ] {
        let mut plan = sample();
        plan[field] = value;
        assert!(!valid(&plan), "{field}");
    }
    let mut multiple = sample();
    multiple["shelves"]
        .as_array_mut()
        .unwrap()
        .push(sample()["shelves"][0].clone());
    assert!(!valid(&multiple));
    multiple["shelves"][1]["name"] = json!("other");
    assert!(valid(&multiple));
    assert!(
        parse(&multiple.to_string())
            .unwrap()
            .render(Variables::new(), Some("one".into()))
            .is_err()
    );
    let mut draft = sample();
    draft["shelves"][0]["books"][0]["seed_entries"][0]["name"] = json!(DRAFT);
    assert!(!valid(&draft));
}

#[test]
fn checks_expanded_byte_and_step_limits_including_the_draft() {
    let mut plan = sample();
    plan["guidance"] = json!("é".repeat(4096));
    assert!(valid(&plan));
    let seeds = &mut plan["shelves"][0]["books"][0]["seed_entries"];
    *seeds =
        json!([{"name":"a","text":"a".repeat(256*1024)},{"name":"b","text":"b".repeat(256*1024)}]);
    assert!(!valid(&plan));
    let many: Vec<_> = (0..254)
        .map(|n| json!({"name":n.to_string(),"text":"x"}))
        .collect();
    plan["shelves"][0]["books"][0]["seed_entries"] = json!(many);
    assert!(!valid(&plan));
    plan["guidance"] = Value::Null;
    assert!(valid(&plan));
    plan["shelves"][0]["books"][0]["seed_entries"][0]["text"] = json!("{{x}}".repeat(90_000));
    assert!(!valid(&plan));
}
