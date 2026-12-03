#![allow(clippy::unwrap_used)]
use altium_pcbdoc::Altium;
use board_model::{InputFormat, Severity};
use std::io::{Cursor, Write};

#[test]
fn empty_board_counts_partial_records_and_unknown_streams() {
    let fixture = include_bytes!("boards/empty-outline.PcbDoc");
    let original = Altium.read(fixture).unwrap();
    assert!(original.notes.iter().any(|n| n.severity == Severity::Info
        && n.message
            .starts_with("1 partially represented record(s) in /Board6/Data:")));
    let mut container = cfb::CompoundFile::open(Cursor::new(fixture.to_vec())).unwrap();
    container.create_storage("/UnrepresentedTest").unwrap();
    container
        .create_stream("/UnrepresentedTest/Data")
        .unwrap()
        .write_all(&[1, 2, 3])
        .unwrap();
    let changed = Altium.read(&container.into_inner().into_inner()).unwrap();
    assert_eq!(changed.board, original.board);
    assert!(changed.notes.iter().any(|n| n.severity == Severity::Dropped && n.message == "1 source stream /UnrepresentedTest/Data (3 bytes) is not represented in the board model"));
}
