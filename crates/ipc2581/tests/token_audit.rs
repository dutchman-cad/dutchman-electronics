//! Keep the element support table in agreement with our CC0 exports.
#![allow(clippy::unwrap_used, clippy::panic)]

use quick_xml::{events::Event, Reader};
use std::collections::BTreeSet;
use std::path::Path;

const DOC: &str = include_str!("../../../docs/support/ipc2581.md");

fn elements_in_boards(dir: &Path, names: &mut BTreeSet<String>) -> usize {
    let mut files = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            files += elements_in_boards(&path, names);
        } else if path.extension().is_some_and(|ext| ext == "xml") {
            let bytes = std::fs::read(&path).unwrap();
            let mut reader = Reader::from_reader(bytes.as_slice());
            loop {
                match reader.read_event().unwrap() {
                    Event::Start(e) | Event::Empty(e) => {
                        names.insert(std::str::from_utf8(e.name().as_ref()).unwrap().into());
                    }
                    Event::Eof => break,
                    _ => (),
                }
            }
            files += 1;
        }
    }
    files
}

#[test]
fn the_audit_names_exactly_the_elements_on_our_boards() {
    let (_, table) = DOC.split_once("\n## Element audit\n").unwrap();
    let mut documented = BTreeSet::new();
    for row in table.lines().filter(|line| line.starts_with("| `")) {
        let mut cells = row.split('|').skip(1).map(str::trim);
        let elements = cells.next().unwrap();
        let status = cells.next().unwrap();
        assert!(matches!(
            status,
            "Read" | "Read in part" | "Noted as dropped"
        ));
        assert!(
            !cells.next().unwrap().is_empty(),
            "missing code path: {row}"
        );
        for name in elements.split('`').skip(1).step_by(2) {
            assert!(documented.insert(name.to_owned()), "duplicate row: {name}");
        }
    }
    assert!(!documented.is_empty());
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut observed = BTreeSet::new();
    for boards in ["boards", "cases"] {
        let files = elements_in_boards(&tests.join(boards), &mut observed);
        assert!(files > 0, "no file in tests/{boards}");
    }
    let missing: Vec<_> = observed.difference(&documented).collect();
    let stale: Vec<_> = documented.difference(&observed).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "elements missing from table: {missing:?}; table elements absent from boards: {stale:?}"
    );
}
