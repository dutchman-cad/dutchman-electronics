//! The `schematic` command on a KiCad schematic of our own, and its mistakes.

#![cfg(feature = "kicad")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .args(args)
        .output()
        .unwrap()
}

fn amplifier() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-sch/tests/schematics/saved-by-kicad/saved-by-kicad.kicad_sch")
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn json_lists_parts_and_nets() {
    let out = run(&["schematic", &amplifier(), "--json"]);
    assert!(out.status.success());
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["schema"], "dutchman.schematic/1");
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["sheets"].as_array().unwrap().len(), 2);
    let parts = reply["parts"].as_array().unwrap();
    let references: Vec<&str> = parts
        .iter()
        .filter_map(|p| p["reference"].as_str())
        .collect();
    assert_eq!(references, ["R1", "R2", "R3", "U1"]);
    assert_eq!(parts[3]["value"], "Dual amplifier");
    assert_eq!(parts[3]["units"].as_array().unwrap().len(), 3);
    let input = reply["nets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == "INPUT")
        .unwrap();
    assert_eq!(input["pins"][0]["reference"], "R1");
    assert_eq!(input["pins"][0]["pin"], "1");
    assert_eq!(input["pins"][0]["type"], "passive");
}

#[test]
fn text_lists_the_same() {
    let out = run(&["schematic", &amplifier()]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("2 sheets, 4 parts, 6 nets\n"), "{text}");
    assert!(text.contains("  /OUT: R3.1 U1.6 U1.7\n"), "{text}");
}

#[test]
fn mistakes_have_messages() {
    let missing = run(&["schematic", "no-such-file.kicad_sch", "--json"]);
    assert_eq!(missing.status.code(), Some(1));
    let reply: Value = serde_json::from_slice(&missing.stdout).unwrap();
    assert_eq!(reply["ok"], false);
    assert!(reply["error"].as_str().unwrap().contains("cannot be read"));
    assert_eq!(run(&["schematic"]).status.code(), Some(2));
    assert_eq!(run(&["schematic", "--fast"]).status.code(), Some(2));
}
