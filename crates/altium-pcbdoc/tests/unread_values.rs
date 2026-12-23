//! Test boards with a few bytes changed: what the reader cannot keep must be said.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat, Note, ReadOutcome, Severity};
use std::io::{Cursor, Read, Write};

/// Test board `name` with each stream of `paths` changed by `change`.
fn changed(name: &str, paths: &[&str], mut change: impl FnMut(&str, &mut Vec<u8>)) -> ReadOutcome {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let mut container = cfb::CompoundFile::open(Cursor::new(std::fs::read(path).unwrap())).unwrap();
    for &stream in paths {
        let mut data = Vec::new();
        container
            .open_stream(stream)
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        change(stream, &mut data);
        container
            .create_stream(stream)
            .unwrap()
            .write_all(&data)
            .unwrap();
    }
    container.flush().unwrap();
    Altium.read(&container.into_inner().into_inner()).unwrap()
}

/// The one note that holds `words`.
fn note<'a>(out: &'a ReadOutcome, words: &str) -> &'a Note {
    let found: Vec<&Note> = out
        .notes
        .iter()
        .filter(|n| n.message.contains(words))
        .collect();
    assert_eq!(found.len(), 1, "{words}: {:?}", out.notes);
    found[0]
}

#[test]
fn a_plane_without_a_split_plane_record_is_named_as_omitted() {
    let out = changed(
        "four-layer-planes.PcbDoc",
        &["/Polygons6/Data"],
        |_, data| {
            data.clear();
        },
    );
    assert!(!out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Region { .. })));
    let bare = note(&out, "internal plane(s) is omitted");
    assert_eq!(bare.severity, Severity::Dropped);
    assert!(
        bare.message.contains("Layer 1 and Layer 2"),
        "{}",
        bare.message
    );
    assert!(!out.notes.iter().any(|n| n.message.contains("already show")));
}
