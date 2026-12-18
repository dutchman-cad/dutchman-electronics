//! We audit every original CC0 board, including nested project fixtures.
use std::fmt::Write;
use std::path::{Path, PathBuf};

use altium_pcbdoc::Altium;
use board_model::{connectivity::check, InputFormat};

fn boards(dir: &Path, paths: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            boards(&entry.path(), paths)?;
        } else if entry
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("PcbDoc"))
        {
            paths.push(entry.path());
        }
    }
    Ok(())
}

#[test]
fn cc0_altium_connectivity_counts() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut paths = Vec::new();
    boards(&root, &mut paths)?;
    paths.sort();
    assert!(!paths.is_empty());
    let mut actual = String::new();
    let mut failures = Vec::new();
    for path in paths {
        // Every fixture is covered by the root README's CC0 declaration;
        // nested project fixtures additionally carry their own README.txt.
        let board = Altium.read(&std::fs::read(&path)?)?.board;
        let (result, notes) = check(&board);
        let relative = path
            .strip_prefix(&root)?
            .to_string_lossy()
            .replace('\\', "/");
        writeln!(
            actual,
            "{relative}: complete={} shorts={:?} isolated={:?}",
            result.complete, result.shorts, result.isolated
        )?;
        if !result.complete || !result.shorts.is_empty() {
            failures.push(format!("{relative}: {notes:?}"));
        }
    }
    // Report every board before failing, so a short or refusal on one fixture
    // does not hide findings on the remaining fixtures. These are computed
    // counts, not dimensions or electrical claims from the fixture README.
    println!("{actual}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
