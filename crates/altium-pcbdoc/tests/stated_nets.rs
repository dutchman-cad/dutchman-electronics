//! Whether an Altium board says of every piece of copper which net it is on
//! (`Board::nets_stated`), on our own boards: README.txt beside them gives the nets. The changed
//! boards are built here, one record at a time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{Board, CopperItem, InputFormat, LayerMap};
use std::io::{Cursor, Read, Write};

fn file(name: &str) -> Vec<u8> {
    let boards = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read(boards.join(format!("{name}.PcbDoc"))).unwrap()
}

/// The board after `change` to one stream.
fn changed(name: &str, stream: &str, change: impl FnOnce(&mut Vec<u8>)) -> Board {
    let mut file = cfb::CompoundFile::open(Cursor::new(file(name))).unwrap();
    let mut data = Vec::new();
    file.open_stream(stream)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    change(&mut data);
    file.create_stream(stream)
        .unwrap()
        .write_all(&data)
        .unwrap();
    file.flush().unwrap();
    Altium.read(&file.into_inner().into_inner()).unwrap().board
}

/// Where the geometry block of the first pad starts: after the record type and four blocks, each
/// a length and its bytes.
fn first_pad(data: &[u8]) -> usize {
    let mut at = 1;
    for _ in 0..4 {
        let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        at += 4 + usize::try_from(length).unwrap();
    }
    at + 4
}

#[test]
fn copper_on_no_net_is_stated() {
    for name in [
        "one-track",
        "one-arc",
        "one-via",
        "one-fill",
        "one-region",
        "one-pour",
        "one-resistor",
        "one-plated-pad",
    ] {
        let board = Altium.read(&file(name)).unwrap().board;
        assert!(!board.copper.is_empty(), "{name}");
        assert!(board.copper.iter().all(|c| c.net().is_none()), "{name}");
        assert!(board.nets_stated, "{name}");
    }
    // One track on GND, and two planes of which one part has no net.
    for name in ["one-net", "four-layer-planes", "plane-polygon-connect"] {
        assert!(
            Altium.read(&file(name)).unwrap().board.nets_stated,
            "{name}"
        );
    }
}

/// The hatched and outline-only pours are on GND, but their tracks do not name a net.
#[test]
fn a_pour_track_without_its_net_is_not_on_no_net() {
    let board = Altium.read(&file("pour-modes")).unwrap().board;
    let bare = board.copper.iter().filter(|c| c.net().is_none());
    assert_eq!(bare.count(), 62);
    assert!(!board.nets_stated);
}

#[test]
fn one_unresolved_reference_leaves_the_whole_board_unstated() {
    for (name, stream) in [
        ("one-track", "/Tracks6/Data"),
        ("one-arc", "/Arcs6/Data"),
        ("one-via", "/Vias6/Data"),
        ("one-fill", "/Fills6/Data"),
        ("one-region", "/Regions6/Data"),
    ] {
        // The body follows a type byte and a four-byte length: the net index is at 3, the
        // polygon index at 5.
        for offset in [3, 5] {
            let board = changed(name, stream, |data| {
                data[5 + offset..7 + offset].copy_from_slice(&42u16.to_le_bytes());
            });
            assert_eq!(board.copper.len(), 1, "{name}");
            assert_eq!(board.copper[0].net(), None, "{name}");
            assert!(!board.nets_stated, "{name}: {offset}");
        }
    }
    for offset in [3, 5] {
        let board = changed("one-resistor", "/Pads6/Data", |data| {
            let at = first_pad(data) + offset;
            data[at..at + 2].copy_from_slice(&42u16.to_le_bytes());
        });
        assert_eq!(board.copper.len(), 2);
        assert!(!board.nets_stated, "pad: {offset}");
    }
    // The polygon of the whole first plane names a net the file does not have.
    let board = changed("four-layer-planes", "/Polygons6/Data", |data| {
        let from = b"|NET=1\0";
        let at = data.windows(from.len()).position(|w| w == from).unwrap();
        data[at + 5] = b'9';
    });
    assert!(!board.nets_stated);
}

#[test]
fn a_net_without_a_name_is_not_stated() {
    let board = changed("one-net", "/Nets6/Data", |data| {
        let from = b"|NAME=GND";
        let at = data.windows(from.len()).position(|w| w == from).unwrap();
        data[at + 6..at + 9].copy_from_slice(b"   ");
    });
    assert!(matches!(
        board.copper.as_slice(),
        [CopperItem::Track { .. }]
    ));
    assert!(!board.nets_stated);
}

/// Artwork mapped to copper has no net of its own, so a mapped board states none.
#[test]
fn a_mapped_board_is_not_stated() {
    let mapping = LayerMap::parse("Top Overlay = silkscreen-top").unwrap();
    let read = Altium.read_mapped(&file("one-resistor"), &mapping).unwrap();
    assert!(!read.board.nets_stated);
}
