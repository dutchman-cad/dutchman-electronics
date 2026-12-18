//! The support table names every element type in our saved CC0 Circuit JSON boards.
#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

const DOC: &str = include_str!("../../../docs/support/tscircuit.md");

fn rows(doc: &str) -> BTreeSet<String> {
    let (_, after) = doc
        .split_once("\n## Element types on our test boards\n")
        .unwrap();
    after
        .lines()
        .skip_while(|line| !line.starts_with("| `"))
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| line.split('|').nth(1))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .map(str::to_string)
        .collect()
}

fn board_types(directory: &Path, kinds: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            board_types(&path, kinds);
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".circuit.json"))
        {
            let value: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            for element in value.as_array().unwrap() {
                let kind = element.get("type").and_then(Value::as_str).unwrap();
                kinds.insert(kind.to_string());
            }
        }
    }
}

#[test]
fn the_audit_names_exactly_the_types_on_our_boards() {
    // Only saved Circuit JSON boards, not source files, project metadata, or hostile JSON.
    // The root README.txt and feature-sweep/README.txt carry their CC0 declarations.
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut actual = BTreeSet::new();
    board_types(&boards, &mut actual);
    assert!(!actual.is_empty(), "no saved board element types found");
    let documented = rows(DOC);
    let missing: Vec<_> = actual.difference(&documented).collect();
    let stale: Vec<_> = documented.difference(&actual).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "types missing from the support table: {missing:?}; rows absent from boards: {stale:?}"
    );
}

#[test]
fn table_rows_include_grouped_types_but_not_code_paths_or_prose() {
    let doc = "\n## Element types on our test boards\n\n\
        | Element type | Status | Reader code path |\n\
        |---|---|---|\n\
        | `pcb_board`, `pcb_port` | Read | `Reader::read` |\n\n\
        No `pcb_keepout` is present.\n";
    assert_eq!(
        rows(doc),
        BTreeSet::from(["pcb_board".to_string(), "pcb_port".to_string()])
    );
}
