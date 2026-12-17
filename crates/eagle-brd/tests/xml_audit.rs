//! Keep the saved XML inventory synchronized with our CC0 boards.
#![allow(clippy::unwrap_used)]

use quick_xml::{events::Event, Reader};
use std::collections::BTreeSet;
use std::path::Path;

const DOC: &str = include_str!("../../../docs/support/eagle.md");

fn collect_elements(directory: &Path, names: &mut BTreeSet<String>) -> usize {
    let mut boards = 0;
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            boards += collect_elements(&path, names);
        } else if path.extension().is_some_and(|extension| extension == "brd") {
            let readme = std::fs::read_to_string(path.with_file_name("README.txt")).unwrap();
            assert!(
                readme.starts_with(
                    "Original test board made for Dutchman Electronics. Released under CC0 1.0"
                ),
                "missing CC0 declaration: {}",
                path.display()
            );
            let xml = std::fs::read_to_string(&path).unwrap();
            let mut reader = Reader::from_str(&xml);
            loop {
                match reader.read_event().unwrap() {
                    Event::Start(element) | Event::Empty(element) => {
                        names.insert(String::from_utf8(element.name().as_ref().to_vec()).unwrap());
                    }
                    Event::Eof => break,
                    _ => {}
                }
            }
            boards += 1;
        }
    }
    boards
}

#[test]
fn the_inventory_names_exactly_the_elements_on_our_boards() {
    let (_, inventory) = DOC.split_once("\n## Saved XML inventory\n").unwrap();
    let rows: BTreeSet<_> = inventory
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with("| `"))
        .filter_map(|line| line.split('|').nth(1))
        .filter(|cell| cell.contains("Fusion"))
        .map(|cell| cell.split('`').nth(1).unwrap().to_string())
        .collect();
    assert!(!rows.is_empty(), "missing Fusion inventory rows");
    let mut observed = BTreeSet::new();
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    assert!(collect_elements(&boards, &mut observed) > 0);
    assert_eq!(observed, rows, "missing or stale Fusion inventory rows");
}
