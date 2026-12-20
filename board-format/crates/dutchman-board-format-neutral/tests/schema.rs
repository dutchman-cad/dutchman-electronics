//! Milestone 1 exit criterion: schema and semantic validation agree on their separate
//! responsibilities. The schema decides shape (closed fields, types, required members); the
//! validator decides meaning (references, geometry, numbers). A document the schema accepts can
//! still have findings, and a document the decoder refuses on shape is also refused by the schema.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod common;

use std::path::PathBuf;

use common::*;
use dutchman_board_core::Budget;
use dutchman_board_format_neutral::{decode, pretty_bytes, schema};
use dutchman_board_model::{check, SCHEMA_ID};
use serde_json::Value;

fn type_matches(name: &str, value: &Value) -> bool {
    match name {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "number" => value.is_number(),
        "integer" => {
            value.as_i64().is_some()
                || value.as_u64().is_some()
                || value.as_f64().is_some_and(|f| f.fract() == 0.0)
        }
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => false,
    }
}

fn any_of(root: &Value, options: &[Value], value: &Value, path: &str) -> Result<(), String> {
    if options
        .iter()
        .any(|option| validate(root, option, value, path).is_ok())
    {
        Ok(())
    } else {
        Err(format!(
            "{path}: none of {} alternatives accepts the value",
            options.len()
        ))
    }
}

/// A small checker for the keywords the generated schema uses: `$ref`, `type`, `properties`,
/// `required`, `additionalProperties`, `items`, `minItems`, `maxItems`, `enum`, `const`,
/// `anyOf`, `oneOf`, and `allOf`.
fn validate(root: &Value, schema: &Value, value: &Value, path: &str) -> Result<(), String> {
    match schema {
        Value::Bool(true) => return Ok(()),
        Value::Bool(false) => return Err(format!("{path}: no value is allowed here")),
        Value::Object(_) => {}
        _ => return Err(format!("{path}: the schema is not an object")),
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let name = reference
            .strip_prefix("#/$defs/")
            .ok_or_else(|| format!("unsupported reference {reference}"))?;
        let target = root
            .get("$defs")
            .and_then(|defs| defs.get(name))
            .ok_or_else(|| format!("missing definition {name}"))?;
        validate(root, target, value, path)?;
    }
    if let Some(all) = schema.get("allOf").and_then(Value::as_array) {
        for part in all {
            validate(root, part, value, path)?;
        }
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(options) = schema.get(key).and_then(Value::as_array) {
            any_of(root, options, value, path)?;
        }
    }
    if let Some(expected) = schema.get("const") {
        if expected != value {
            return Err(format!("{path}: expected the constant {expected}"));
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        if !options.contains(value) {
            return Err(format!("{path}: {value} is not one of the allowed values"));
        }
    }
    match schema.get("type") {
        Some(Value::String(name)) => {
            if !type_matches(name, value) {
                return Err(format!("{path}: expected {name}"));
            }
        }
        Some(Value::Array(names)) => {
            if !names
                .iter()
                .filter_map(Value::as_str)
                .any(|name| type_matches(name, value))
            {
                return Err(format!("{path}: expected one of {names:?}"));
            }
        }
        _ => {}
    }
    match value {
        Value::Object(map) => {
            let properties = schema.get("properties").and_then(Value::as_object);
            for (key, member) in map {
                let child = format!("{path}/{key}");
                match properties.and_then(|p| p.get(key)) {
                    Some(sub) => validate(root, sub, member, &child)?,
                    None => match schema.get("additionalProperties") {
                        Some(Value::Bool(false)) => return Err(format!("{child}: unknown field")),
                        Some(other) => validate(root, other, member, &child)?,
                        None => {}
                    },
                }
            }
            if let Some(required) = schema.get("required").and_then(Value::as_array) {
                for name in required.iter().filter_map(Value::as_str) {
                    if !map.contains_key(name) {
                        return Err(format!("{path}: missing required field {name}"));
                    }
                }
            }
        }
        Value::Array(items) => {
            if let Some(sub) = schema.get("items") {
                for (i, item) in items.iter().enumerate() {
                    validate(root, sub, item, &format!("{path}/{i}"))?;
                }
            }
            if let Some(min) = schema.get("minItems").and_then(Value::as_u64) {
                if (items.len() as u64) < min {
                    return Err(format!("{path}: fewer than {min} items"));
                }
            }
            if let Some(max) = schema.get("maxItems").and_then(Value::as_u64) {
                if items.len() as u64 > max {
                    return Err(format!("{path}: more than {max} items"));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn accepts(document: &Value) -> Result<(), String> {
    let schema = schema();
    validate(&schema, &schema, document, "")
}

fn artifact_path() -> PathBuf {
    examples_dir().join("../schema/name.pcb-1.0.schema.json")
}

#[test]
fn the_schema_is_draft_2020_12_with_a_stable_identifier_and_closed_core_fields() {
    let schema = schema();
    assert!(schema["$schema"].as_str().unwrap().contains("2020-12"));
    assert_eq!(schema["$id"].as_str().unwrap(), SCHEMA_ID);
    assert_eq!(
        schema["additionalProperties"],
        Value::Bool(false),
        "core fields are closed"
    );
    let required: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for name in ["format", "format_version", "project"] {
        assert!(required.contains(&name), "{name} is required");
    }
    let defs = schema["$defs"].as_object().unwrap();
    for name in [
        "Board",
        "Curve",
        "Region",
        "Padstack",
        "Note",
        "Resource",
        "Zone",
        "Route",
        "Component",
    ] {
        assert!(defs.contains_key(name), "no definition for {name}");
    }
}

#[test]
fn the_schema_is_generated_the_same_way_every_time() {
    let budget = Budget::default();
    let first = pretty_bytes(&schema(), budget.max_output_bytes).unwrap();
    let second = pretty_bytes(&schema(), budget.max_output_bytes).unwrap();
    assert_eq!(first, second);
}

#[test]
fn the_checked_in_schema_is_the_generated_schema() {
    let generated = pretty_bytes(&schema(), Budget::default().max_output_bytes).unwrap();
    let path = artifact_path();
    if std::env::var_os("UPDATE_NEUTRAL_SCHEMA").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &generated).unwrap();
    }
    let checked_in = std::fs::read(&path).unwrap_or_default();
    if checked_in != generated {
        // Lets a machine without a Rust toolchain take the schema from the CI log.
        eprintln!("---- generated schema begin ----");
        eprintln!("{}", String::from_utf8_lossy(&generated));
        eprintln!("---- generated schema end ----");
    }
    assert!(
        !checked_in.is_empty(),
        "{} is missing; write it with `UPDATE_NEUTRAL_SCHEMA=1 cargo test -p dutchman-board-format-neutral the_checked_in`, or copy it from this test's output",
        path.display()
    );
    assert!(
        checked_in == generated,
        "the checked-in schema is stale; regenerate it with UPDATE_NEUTRAL_SCHEMA=1 and review the change"
    );
}

#[test]
fn every_valid_example_satisfies_the_schema() {
    for name in valid_names() {
        accepts(&valid_value(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn every_invalid_case_is_valid_in_shape_so_the_validator_is_what_rejects_it() {
    let budget = Budget::default();
    for case in invalid_cases() {
        let name = case["name"].as_str().unwrap().to_string();
        let value = invalid_value(&case);
        accepts(&value)
            .unwrap_or_else(|e| panic!("{name}: the schema should accept the shape: {e}"));
        let doc = decode(&serde_json::to_vec(&value).unwrap(), &budget)
            .unwrap()
            .document;
        assert!(!check(&doc, &budget).unwrap().findings.is_empty(), "{name}");
    }
}

#[test]
fn a_document_with_the_wrong_shape_is_refused_by_both() {
    let budget = Budget::default();
    let mut cases: Vec<(&str, Value)> = Vec::new();

    let mut v = valid_value("two-layer-board");
    v["bogus"] = Value::Bool(true);
    cases.push(("unknown top-level field", v));

    let mut v = valid_value("two-layer-board");
    v["project"]["bogus"] = Value::Bool(true);
    cases.push(("unknown project field", v));

    let mut v = valid_value("two-layer-board");
    v["project"]["id"] = serde_json::json!(7);
    cases.push(("project id is a number", v));

    let mut v = valid_value("two-layer-board");
    v.as_object_mut().unwrap().remove("project");
    cases.push(("missing project", v));

    let mut v = valid_value("two-layer-board");
    v["boards"]["b1"]["layers"]["top_cu"]["kind"] = serde_json::json!("not_a_kind");
    cases.push(("unknown layer kind", v));

    let mut v = valid_value("two-layer-board");
    v["boards"]["b1"]["boundary"] = serde_json::json!("not a list");
    cases.push(("boundary is a string", v));

    let mut v = valid_value("two-layer-board");
    v["boards"]["b1"]["components"]["c_r1"]["placement"]["transform"]["matrix"] =
        serde_json::json!([1, 2, 3]);
    cases.push(("matrix has three entries", v));

    let mut v = valid_value("two-layer-board");
    v["boards"]["b1"]["routes"]["r1"]["path"][0]["curve"]["type"] = serde_json::json!("squiggle");
    cases.push(("unknown curve type", v));

    for (what, value) in cases {
        assert!(accepts(&value).is_err(), "{what}: the schema accepted it");
        let refusal = decode(&serde_json::to_vec(&value).unwrap(), &budget).unwrap_err();
        assert_eq!(refusal.code, "decode.shape", "{what}");
    }
}

#[test]
fn a_document_the_schema_accepts_can_still_have_findings() {
    // A negative radius and a dangling reference are shape-valid; only the validator sees them.
    let mut value = valid_value("two-layer-board");
    value["boards"]["b1"]["routes"]["r1"]["path"][1]["curve"]["radius"] = serde_json::json!(-1);
    value["boards"]["b1"]["routes"]["r1"]["layer"] = serde_json::json!("nowhere");
    accepts(&value).unwrap();
    let doc = decode(&serde_json::to_vec(&value).unwrap(), &Budget::default())
        .unwrap()
        .document;
    let codes: Vec<String> = check(&doc, &Budget::default())
        .unwrap()
        .findings
        .into_iter()
        .map(|f| f.code)
        .collect();
    assert!(
        codes.iter().any(|c| c == "dimension.not_positive"),
        "{codes:?}"
    );
    assert!(codes.iter().any(|c| c == "ref.missing"), "{codes:?}");
}
