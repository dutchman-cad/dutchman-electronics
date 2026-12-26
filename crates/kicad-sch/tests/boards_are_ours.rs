//! Every test schematic is original and carries the CC0 line (CONTRIBUTING.md), and holds no
//! path of a computer, e-mail address, or computer name.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

const DECLARATION: &str = "Original test board made for Dutchman Electronics. \
Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/";

fn files(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn every_schematic_has_a_readme_with_the_declaration() {
    let schematics = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schematics");
    for entry in std::fs::read_dir(&schematics).unwrap() {
        let readme = entry.unwrap().path().join("README.txt");
        let text = std::fs::read_to_string(&readme)
            .unwrap_or_else(|_| panic!("{} is missing", readme.display()));
        assert!(
            text.starts_with(DECLARATION),
            "{} must start with the CC0 line",
            readme.display()
        );
    }
}

#[test]
fn no_file_names_a_computer_or_a_person() {
    let mut all = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schematics"),
        &mut all,
    );
    assert!(all.len() > 13);
    for path in all {
        let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
        for word in ["/home/", "/users/", "/tmp/", "/var/", ":\\\\", "@"] {
            assert!(!text.contains(word), "{} has {word}", path.display());
        }
    }
}
