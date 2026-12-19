//! Helpers shared by the example-driven tests: loading the hand-sized examples and applying
//! the small edits that turn a valid example into an invalid one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable,
    dead_code
)]

use std::path::PathBuf;

use dutchman_board_core::Budget;
use dutchman_board_format_neutral::decode;
use dutchman_board_model::Document;
use serde_json::Value;

pub fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

pub fn read(relative: &str) -> Vec<u8> {
    let path = examples_dir().join(relative);
    std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The names (without `.json`) of the valid examples, sorted.
pub fn valid_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(examples_dir().join("valid"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter_map(|file| file.strip_suffix(".json").map(str::to_string))
        .collect();
    names.sort();
    names
}

pub fn valid_value(name: &str) -> Value {
    serde_json::from_slice(&read(&format!("valid/{name}.json"))).unwrap()
}

pub fn decode_valid(name: &str) -> Document {
    decode(&read(&format!("valid/{name}.json")), &Budget::default())
        .unwrap()
        .document
}

/// Applies `add`, `replace`, and `remove` edits, each addressed by a JSON pointer. An `add`
/// to an array inserts at the index, or appends at `-`.
pub fn apply_ops(doc: &mut Value, ops: &[Value]) {
    for op in ops {
        let kind = op["op"].as_str().unwrap();
        let path = op["path"].as_str().unwrap();
        let (parent_path, key) = path.rsplit_once('/').unwrap();
        match kind {
            "replace" => {
                *doc.pointer_mut(path)
                    .unwrap_or_else(|| panic!("no value at {path}")) = op["value"].clone();
            }
            "remove" => match doc.pointer_mut(parent_path).unwrap() {
                Value::Object(map) => {
                    map.remove(key)
                        .unwrap_or_else(|| panic!("no value at {path}"));
                }
                Value::Array(items) => {
                    items.remove(key.parse::<usize>().unwrap());
                }
                _ => panic!("cannot remove {path}"),
            },
            "add" => match doc
                .pointer_mut(parent_path)
                .unwrap_or_else(|| panic!("no parent of {path}"))
            {
                Value::Object(map) => {
                    map.insert(key.to_string(), op["value"].clone());
                }
                Value::Array(items) => {
                    if key == "-" {
                        items.push(op["value"].clone());
                    } else {
                        items.insert(key.parse::<usize>().unwrap(), op["value"].clone());
                    }
                }
                _ => panic!("cannot add at {path}"),
            },
            other => panic!("unknown edit {other}"),
        }
    }
}

/// The cases of `invalid-cases.json`.
pub fn invalid_cases() -> Vec<Value> {
    serde_json::from_slice::<Value>(&read("invalid-cases.json"))
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

/// The JSON of one invalid case: its base example with the edits applied.
pub fn invalid_value(case: &Value) -> Value {
    let mut value = valid_value(case["base"].as_str().unwrap());
    apply_ops(&mut value, case["ops"].as_array().unwrap());
    value
}
