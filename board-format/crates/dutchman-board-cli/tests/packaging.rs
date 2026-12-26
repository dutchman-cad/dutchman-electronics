//! The format crates depend on no Dutchman Electronics crate, carry their own license file and
//! README, and build and test on their own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const FORMAT_CRATES: [&str; 6] = [
    "dutchman-board-format-kicad",
    "dutchman-board-core",
    "dutchman-board-model",
    "dutchman-board-format-neutral",
    "dutchman-board-cli",
    "dutchman-board-format-tscircuit",
];

/// The other crates of this repository, which the format crates must never depend on.
const REPOSITORY_CRATES: [&str; 11] = [
    "board-model",
    "board-step",
    "altium-pcbdoc",
    "kicad-pcb",
    "tscircuit-json",
    "gerber",
    "eagle-brd",
    "ipc2581",
    "odbpp",
    "gencad",
    "dutchman-electronics",
];

#[test]
fn no_format_crate_depends_on_a_repository_crate() {
    for name in FORMAT_CRATES {
        let manifest =
            std::fs::read_to_string(root().join("crates").join(name).join("Cargo.toml")).unwrap();
        // Only dependency tables name dependencies; `[[bin]]` and `[lib]` also have a `path` key.
        let mut in_dependencies = false;
        for line in manifest.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_dependencies = trimmed.contains("dependencies");
                continue;
            }
            if !in_dependencies {
                continue;
            }
            let key = line.split('=').next().unwrap_or("").trim();
            assert!(!REPOSITORY_CRATES.contains(&key), "{name} depends on {key}");
            if let Some((_, path)) = line.split_once("path = \"") {
                assert!(
                    path.starts_with("../dutchman-board-"),
                    "{name}: path dependency outside the format: {line}"
                );
            }
        }
    }
}

#[test]
fn the_format_carries_its_own_license_and_readme() {
    let license = std::fs::read_to_string(root().join("LICENSE")).unwrap();
    assert!(license.contains("Apache License"));
    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    assert!(readme.contains("dutchman-board"));
    for name in FORMAT_CRATES {
        // A Windows checkout may have CRLF line ends.
        let manifest = std::fs::read_to_string(root().join("crates").join(name).join("Cargo.toml"))
            .unwrap()
            .replace("\r\n", "\n");
        assert!(manifest.contains("license.workspace = true"), "{name}");
        assert!(manifest.contains("[lints]\nworkspace = true"), "{name}");
        assert!(
            manifest.contains("publish = false"),
            "{name}: no public name yet, so nothing is published"
        );
    }
}

#[test]
fn no_source_file_of_the_format_uses_unsafe_or_a_banned_shortcut() {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs")
                && path.components().any(|c| c.as_os_str() == "src")
            {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for name in FORMAT_CRATES {
        walk(&root().join("crates").join(name).join("src"), &mut files);
    }
    assert!(files.len() >= 20, "found only {} source files", files.len());
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for banned in [
            "unsafe ",
            ".unwrap()",
            ".expect(",
            "panic!(",
            "todo!(",
            "unimplemented!(",
            "unreachable!(",
        ] {
            assert!(
                !text.contains(banned),
                "{} contains {banned}",
                file.display()
            );
        }
    }
}
