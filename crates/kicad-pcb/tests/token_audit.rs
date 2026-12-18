//! The token audit in `docs/support/kicad.md` names every top-level and footprint-level token
//! of our CC0 test boards.
#![allow(clippy::unwrap_used, clippy::panic)]

use kicad_pcb::sexpr::{parse, Node};
use std::collections::BTreeSet;
use std::path::Path;

const DOC: &str = include_str!("../../../docs/support/kicad.md");

/// The tokens named in the first column of the table under `heading`.
fn rows(heading: &str) -> BTreeSet<String> {
    let (_, after) = DOC.split_once(heading).unwrap();
    after
        .lines()
        .skip_while(|line| !line.starts_with("| `"))
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| line.split('|').nth(1))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .map(str::to_string)
        .collect()
}

fn heads(node: &Node) -> impl Iterator<Item = String> + '_ {
    node.args()
        .iter()
        .filter_map(Node::head)
        .map(str::to_string)
}

#[test]
fn the_audit_names_exactly_the_tokens_on_our_boards() {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let (mut top, mut footprint) = (BTreeSet::new(), BTreeSet::new());
    for entry in std::fs::read_dir(boards).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "kicad_pcb") {
            continue;
        }
        let root = parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        top.extend(heads(&root));
        footprint.extend(root.children("footprint").flat_map(heads));
    }
    assert_eq!(top, rows("\n### Top level\n"));
    assert_eq!(footprint, rows("\n### Inside a footprint\n"));
}
