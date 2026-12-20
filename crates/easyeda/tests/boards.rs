//! The three test boards carry their license and source, and no paths or e-mail addresses.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::path::PathBuf;

const BOARDS: [(&str, &str); 3] = [
    ("bourns-rc-filter", "https://github.com/alxlab-zone66x/"),
    ("hitbox-controller", "https://github.com/nitsuboy/"),
    ("scsi-terminator", "https://github.com/Stephen-Arsenault/"),
];

fn dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name)
}

/// True when the text holds a Windows path, a home folder path, or an e-mail address. The
/// board format's own record separator `#@$` is not an e-mail address.
fn leaks(text: &str) -> Option<String> {
    for needle in ["C:\\", "/home/", "/Users/", "file:///"] {
        if text.contains(needle) {
            return Some(format!("contains {needle}"));
        }
    }
    let bytes = text.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'@' && i > 0 && bytes[i - 1] != b'#' {
            let after = bytes.get(i + 1).copied().unwrap_or(b' ');
            if bytes[i - 1].is_ascii_alphanumeric() && after.is_ascii_alphanumeric() {
                return Some("contains an e-mail address".into());
            }
        }
    }
    None
}

#[test]
fn each_board_names_its_license_and_source() {
    for (name, source) in BOARDS {
        let readme = std::fs::read_to_string(dir(name).join("README.txt")).unwrap();
        assert!(
            readme.contains("License: CC-BY-4.0"),
            "{name}: license line"
        );
        assert!(readme.contains("NOT CC0"), "{name}: not CC0");
        assert!(readme.contains("Source: "), "{name}: source line");
        assert!(readme.contains(source), "{name}: source address");
        assert!(readme.contains("SHA-256"), "{name}: checksum");
        let license = std::fs::read_to_string(dir(name).join("LICENSE-CC-BY-4.0.txt")).unwrap();
        assert!(license.contains("Attribution 4.0 International"), "{name}");
    }
}

#[test]
fn no_board_file_or_note_holds_a_path_or_an_address() {
    for (name, _) in BOARDS {
        for file in [
            "README.txt".to_owned(),
            "LICENSE-CC-BY-4.0.txt".to_owned(),
            format!("{name}.json"),
        ] {
            let text = std::fs::read_to_string(dir(name).join(&file)).unwrap();
            assert_eq!(leaks(&text), None, "{name}/{file}");
        }
    }
}

#[test]
fn the_leak_check_finds_what_it_is_for() {
    assert!(leaks("write to a.b@example.com").is_some());
    assert!(leaks("C:\\Users\\x").is_some());
    assert!(leaks("TEXT~1~#@$TRACK~2").is_none());
}
