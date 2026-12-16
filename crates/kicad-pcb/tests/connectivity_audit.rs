//! We check every original CC0 fixture, including newly added boards.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use board_model::{connectivity::check, InputFormat};
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn cc0_boards_pin_connectivity_counts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut actual = BTreeMap::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("kicad_pcb") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let readme = std::fs::read_to_string(path.with_extension("README.txt")).unwrap();
        assert!(
            readme.starts_with(
                "Original test board made for Dutchman Electronics. Released under CC0 1.0"
            ),
            "{name}: missing CC0 declaration"
        );
        let board = kicad_pcb::KiCad
            .read(&std::fs::read(&path).unwrap())
            .unwrap()
            .board;
        let (result, notes) = check(&board);
        // Incomplete checks must never look like a successful zero-count audit.
        let incomplete_notes: Vec<_> = if result.complete {
            Vec::new()
        } else {
            notes.iter().map(|note| note.message.clone()).collect()
        };
        actual.insert(
            name,
            serde_json::json!({
                "complete": result.complete,
                "shorts": result.shorts,
                "isolated": result.isolated,
                "notes": incomplete_notes,
            }),
        );
    }
    assert!(!actual.is_empty());
    let actual = serde_json::to_value(actual).unwrap();
    println!(
        "CONNECTIVITY_AUDIT_BEGIN\n{}\nCONNECTIVITY_AUDIT_END",
        serde_json::to_string_pretty(&actual).unwrap()
    );
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("connectivity-counts.json")).unwrap();
    assert_eq!(actual, expected);
}
