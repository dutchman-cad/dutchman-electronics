//! Every committed board is an openly licensed board by others: the README.txt says so and
//! names the source, the license text sits beside it, and the file's SHA-256 is recorded.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::path::PathBuf;

fn boards() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

#[test]
fn each_board_names_its_license_source_and_creator() {
    let dirs = boards();
    assert!(dirs.len() >= 3);
    for dir in dirs {
        let readme = std::fs::read_to_string(dir.join("README.txt")).unwrap();
        let first = readme.lines().next().unwrap();
        assert!(
            first.starts_with("Openly licensed board by others, not CC0. License: CC-BY-4.0, "),
            "{dir:?}: {first}"
        );
        let needs = [
            "Attribution",
            "Source: https://github.com/",
            "commit ",
            "SHA-256",
        ];
        for needed in needs {
            assert!(readme.contains(needed), "{dir:?} lacks {needed}");
        }
        let license = std::fs::read_to_string(dir.join("LICENSE-CC-BY-4.0.txt")).unwrap();
        assert!(license.contains("Attribution 4.0 International"), "{dir:?}");
    }
}

#[test]
fn each_board_has_no_personal_traces() {
    for dir in boards() {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
        let lower = text.to_ascii_lowercase();
        for bad in ["c:\\\\users", "/home/", "/users/", ".local"] {
            assert!(!lower.contains(bad), "{name} has {bad}");
        }
        // An e-mail address: something@something.something with no spaces or quotes around it.
        // "#@$" is the file's own separator between a part's shapes.
        let text = text.replace("#@$", " ");
        let has_email = text
            .split(|c: char| c.is_whitespace() || c == '"' || c == '~')
            .any(|w| {
                w.split_once('@')
                    .is_some_and(|(a, b)| !a.is_empty() && b.contains('.'))
            });
        assert!(!has_email, "{name} has an e-mail address");
    }
}
