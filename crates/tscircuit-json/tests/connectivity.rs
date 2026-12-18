//! Connectivity counts for every original CC0 Circuit JSON export.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;

use board_model::connectivity::check;
use tscircuit_json::CircuitJson;

const CASES: &[(&str, Option<&str>, usize, usize)] = &[
    ("components.circuit.json", None, 0, 0),
    ("four-layer.circuit.json", None, 0, 0),
    ("holes-cutout.circuit.json", None, 0, 0),
    ("outline-only.circuit.json", None, 0, 0),
    ("shaped-outline.circuit.json", None, 0, 0),
    ("silkscreen.circuit.json", None, 0, 0),
    ("traces-vias.circuit.json", None, 0, 0),
    ("feature-sweep/feature-sweep.circuit.json", None, 0, 2),
    ("feature-sweep/panel.circuit.json", Some("1"), 0, 0),
    ("feature-sweep/panel.circuit.json", Some("2"), 0, 0),
];

#[test]
fn cc0_exports_have_pinned_connectivity_counts() {
    // Counts describe the saved exports, not a design-rule guarantee: only pours
    // currently carry net names. Pads, traces, and vias have unspecified nets.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for (file, selection, shorts, isolated) in CASES.iter().copied() {
        let bytes = std::fs::read(root.join(file)).unwrap();
        let board = CircuitJson.read_board(&bytes, selection).unwrap().board;
        let (result, notes) = check(&board);
        assert!(result.complete, "{file} board {selection:?}: {notes:?}");
        assert_eq!(result.shorts.len(), shorts, "{file}: {result:?}");
        assert_eq!(
            result.isolated.values().sum::<usize>(),
            isolated,
            "{file}: {result:?}"
        );
        // The feature-sweep README identifies both separate pours as GND;
        // the other exports contain no named region copper.
        let expected = if isolated == 0 {
            BTreeMap::new()
        } else {
            BTreeMap::from([("GND".to_owned(), isolated)])
        };
        assert_eq!(result.isolated, expected, "{file}: {notes:?}");
    }
}

#[test]
fn every_circuit_json_export_is_in_the_audit() {
    fn collect(root: &Path, directory: &Path, files: &mut Vec<String>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(root, &path, files);
            } else if path.to_string_lossy().ends_with(".circuit.json") {
                files.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut files = Vec::new();
    collect(&root, &root, &mut files);
    files.sort();
    let mut audited: Vec<_> = CASES.iter().map(|case| case.0).collect();
    audited.sort();
    audited.dedup();
    assert_eq!(files, audited);
}
