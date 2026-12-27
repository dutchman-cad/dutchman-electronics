//! We check all fixture bytes, including supporting files and mixed-format export folders.
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use board_model::Detection;
use dutchman_electronics::{detect, extension_of, formats, DETECT_HEAD_BYTES};

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_files(&entry.path(), files)?;
        } else if kind.is_file() {
            files.push(entry.path());
        }
    }
    Ok(())
}

// Expected formats come from fixture names, independently of the detectors. Export folders
// also contain source boards, models, scripts, licenses, and expected-value JSON files.
fn expected_format(path: &Path) -> Option<&'static str> {
    // ".json" alone names no format: EasyEDA Standard boards are the JSON files of the
    // EasyEDA test-board folders and one of the board data tests. Every other JSON file is
    // expected to select nothing.
    let in_easyeda_boards = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .windows(3)
        .any(|w| w == ["easyeda", "tests", "boards"])
        // The same small outline for the board data tests.
        || path.ends_with("board-data/formats/outline.json");
    if in_easyeda_boards && extension_of(path).as_deref() == Some("json") {
        return Some("easyeda_std");
    }
    match extension_of(path).as_deref() {
        Some("pcbdoc") => Some("altium_pcbdoc"),
        Some("kicad_pcb") => Some("kicad_pcb"),
        Some("circuit.json" | "tsx") => Some("tscircuit_circuit_json"),
        Some("brd") => Some("eagle_brd"),
        Some("xml") => Some("ipc2581"),
        Some("cad") => Some("gencad"),
        // The parts of a sketch (.fzp, .svg) are not boards.
        Some("fz" | "fzz") => Some("fritzing"),
        Some(
            "gbrjob" | "gbr" | "gto" | "gtp" | "gts" | "gtl" | "gm1" | "gbo" | "gbp" | "gbs"
            | "gbl" | "g1" | "g2" | "gta" | "gba",
        ) => Some("gerber_x2"),
        // Archives enter through the command's Gerber dispatch before their set is inspected.
        Some("tgz" | "zip" | "gz" | "tar") => Some("gerber_x2"),
        // A drill file alone is not a board: Gerber detection deliberately says No to it,
        // and the drill is read as part of its set.
        // ODB++ members are not standalone boards: their detector deliberately returns No. Nor are
        // the files of a LibrePCB project.
        _ => None,
    }
}

#[test]
fn every_fixture_selects_only_its_own_format() -> io::Result<()> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let readers = formats();
    let mut files = Vec::new();
    for entry in fs::read_dir(&crates)? {
        let tests = entry?.path().join("tests");
        for folder in ["boards", "open-hardware"] {
            let directory = tests.join(folder);
            if directory.is_dir() {
                collect_files(&directory, &mut files)?;
            }
        }
    }
    files.sort();
    assert!(!files.is_empty(), "the fixture inventory must not be empty");
    let mut failures = Vec::new();
    for path in files {
        let mut head = Vec::new();
        File::open(&path)?
            .take(DETECT_HEAD_BYTES as u64)
            .read_to_end(&mut head)?;
        let extension = extension_of(&path);
        let expected = expected_format(&path);
        let label = path.strip_prefix(&crates).unwrap_or(&path).display();
        for reader in &readers {
            // Also test without the name so a misleading suffix cannot hide a content match.
            for suffix in [extension.as_deref(), None] {
                if Some(reader.id()) != expected && reader.detect(&head, suffix) == Detection::Yes {
                    failures.push(format!(
                        "{label}: {} falsely says Yes with extension {suffix:?}",
                        reader.id()
                    ));
                }
            }
        }
        let enabled = expected.filter(|id| readers.iter().any(|reader| reader.id() == *id));
        let selected = detect(&head, extension.as_deref());
        let actual = selected.as_ref().map(|reader| reader.id());
        if actual != enabled {
            failures.push(format!(
                "{label}: expected {enabled:?}, selected {actual:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[test]
fn display_and_motion_sources_are_boards_and_their_schematics_are_supporting_files() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/displays");
    for (name, expected) in [
        ("displays.kicad_pcb", Some("kicad_pcb")),
        ("displays-eagle.brd", Some("eagle_brd")),
        ("displays.kicad_sch", None),
        ("displays-eagle.sch", None),
    ] {
        let path = root.join(name);
        assert!(path.is_file());
        assert_eq!(expected_format(&path), expected);
    }
}
