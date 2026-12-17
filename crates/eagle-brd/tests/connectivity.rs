#![allow(clippy::unwrap_used)]

use board_model::{connectivity, InputFormat};
use eagle_brd::Eagle;
use std::path::Path;

/// Public boards whose check stops at a work bound today, with the note it gives. The check
/// says so rather than guess; making it cheap enough for them is its own change, and this
/// list fails the test once either board is checked in full or its note changes.
const OVER_BOUND: [(&str, &str); 2] = [
    (
        "RedBot",
        "Copper connectivity was not checked: more than 20,000,000 contact work units",
    ),
    (
        "Edge",
        "Copper connectivity was not checked: more than 1,000,000 curve points",
    ),
];

fn audit(path: &Path, failures: &mut Vec<String>) {
    let bytes = std::fs::read(path).unwrap();
    let outcome = Eagle.read(&bytes).unwrap();
    let (result, notes) = connectivity::check(&outcome.board);
    eprintln!("{}: {result:?}; {notes:?}", path.display());
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if let Some((_, note)) = OVER_BOUND.iter().find(|(name, _)| *name == stem) {
        let stopped = !result.complete && notes.iter().any(|n| n.message == *note);
        if !stopped || !result.shorts.is_empty() {
            failures.push(format!(
                "{}: expected to stop with {note:?}; {result:?}; {notes:?}",
                path.display()
            ));
        }
        return;
    }
    if !result.complete || !result.shorts.is_empty() {
        failures.push(format!("{}: {result:?}; {notes:?}", path.display()));
    }
}

#[test]
fn eagle_connectivity_audit() {
    let mut failures = Vec::new();
    let fusion = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/fusion");
    let mut designs: Vec<_> = std::fs::read_dir(&fusion)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir() && path.file_name().is_some_and(|name| name != "lib"))
        .collect();
    designs.sort();
    for design in designs {
        let name = design.file_name().unwrap().to_str().unwrap();
        audit(&design.join(format!("{name}.brd")), &mut failures);
    }
    if let Some(dir) = std::env::var_os("DUTCHMAN_EAGLE_BOARDS") {
        for line in include_str!("../../../fixtures/eagle/boards.tsv")
            .lines()
            .skip(1)
        {
            let name = line.split('\t').next().unwrap();
            // An explicitly configured fixture set must be complete.
            audit(&Path::new(&dir).join(format!("{name}.brd")), &mut failures);
        }
    } else {
        eprintln!("Skipping public Eagle boards: DUTCHMAN_EAGLE_BOARDS unset");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
