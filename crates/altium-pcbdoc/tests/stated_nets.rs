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
use board_model::{Board, CopperItem, InputFormat, LayerMap, Note, ReadOutcome, Severity};
use std::io::{Cursor, Read, Write};

fn file(name: &str) -> Vec<u8> {
    let boards = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read(boards.join(format!("{name}.PcbDoc"))).unwrap()
}

/// What is read after `change` to one stream.
fn reread(name: &str, stream: &str, change: impl FnOnce(&mut Vec<u8>)) -> ReadOutcome {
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
    Altium.read(&file.into_inner().into_inner()).unwrap()
}

/// The board after `change` to one stream.
fn changed(name: &str, stream: &str, change: impl FnOnce(&mut Vec<u8>)) -> Board {
    reread(name, stream, change).board
}

/// `pour-modes`, by README.txt: the left edge of each pour that is not solid, its number of
/// tracks, and its record in `/Polygons6/Data`. All are on GND, and each square is 10.000 wide.
const TRACK_POURS: [(f64, usize, usize); 3] = [(38.0, 4, 0), (26.0, 34, 1), (14.0, 24, 2)];

/// The net of every track that lies in the 10.000 square from x = `left` and y = 10.
fn track_nets(board: &Board, left: f64) -> Vec<Option<&str>> {
    let inside = |v: f64, from: f64| v >= from - 0.001 && v <= from + 10.0 + 0.001;
    let tracks = board.copper.iter().filter(|c| {
        matches!(c, CopperItem::Track { from, to, width, .. }
            if [from, to].iter().all(|p| inside(p.x, left) && inside(p.y, 10.0))
                && (width - 0.3).abs() < 0.001)
    });
    tracks.map(CopperItem::net).collect()
}

/// The messages of the notes about a polygon that was not found or not looked up.
fn polygon_notes(notes: &[Note]) -> Vec<&str> {
    let about = notes.iter().filter(|n| {
        n.severity == Severity::Dropped
            && (n.message.contains("polygon reference") || n.message.contains("to a polygon"))
    });
    about.map(|n| n.message.as_str()).collect()
}

/// Changes the text of record `index` of `/Polygons6/Data`: each is a length and its text.
fn change_polygon(data: &mut Vec<u8>, index: usize, from: &str, to: &str) {
    let mut at = 0;
    for _ in 0..index {
        let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        at += 4 + usize::try_from(length).unwrap();
    }
    let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let end = at + 4 + usize::try_from(length).unwrap();
    let mut text = data[at + 4..end].to_vec();
    let place = text.windows(from.len()).position(|w| w == from.as_bytes());
    let place = place.unwrap();
    text.splice(place..place + from.len(), to.bytes());
    let mut record = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
    record.extend(text);
    data.splice(at..end, record);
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
        let read = Altium.read(&file(name)).unwrap();
        assert!(read.board.nets_stated, "{name}");
        // The tracks on a plane layer name no polygon record, and are not copper.
        assert!(polygon_notes(&read.notes).is_empty(), "{name}");
    }
}

/// The tracks of the hatched and outline-only pours have no net index; their polygon is on GND.
#[test]
fn every_pour_track_is_on_the_net_of_its_polygon() {
    let read = Altium.read(&file("pour-modes")).unwrap();
    let board = &read.board;
    for (left, count, _) in TRACK_POURS {
        assert_eq!(track_nets(board, left), vec![Some("GND"); count], "{left}");
    }
    // Those 62 tracks and the region of the solid pour are all the copper there is.
    assert_eq!(board.copper.len(), 63);
    assert!(board.copper.iter().all(|c| c.net() == Some("GND")));
    assert!(board.nets_stated);
    assert!(polygon_notes(&read.notes).is_empty());
}

/// Each track follows its own polygon: without `NET` in that record, its tracks are on no net.
#[test]
fn the_tracks_of_a_polygon_without_a_net_are_on_no_net() {
    for (bare, _, record) in TRACK_POURS {
        let read = reread("pour-modes", "/Polygons6/Data", |data| {
            change_polygon(data, record, "|NET=0", "");
        });
        for (left, count, _) in TRACK_POURS {
            let net = (left != bare).then_some("GND");
            assert_eq!(track_nets(&read.board, left), vec![net; count], "{left}");
        }
        assert!(read.board.nets_stated);
        assert!(polygon_notes(&read.notes).is_empty());
    }
}

#[test]
fn a_track_with_a_broken_polygon_reference_is_noted_and_not_on_no_net() {
    // The first track names a polygon the file does not have.
    let read = reread("pour-modes", "/Tracks6/Data", |data| {
        data[10..12].copy_from_slice(&42u16.to_le_bytes());
    });
    let bare = read.board.copper.iter().filter(|c| c.net().is_none());
    assert_eq!(bare.count(), 1);
    assert!(!read.board.nets_stated);
    assert_eq!(
        polygon_notes(&read.notes),
        ["1 track(s) have a polygon reference that could not be resolved; read without a net"]
    );
    // The polygon of the 45 degree pour names a net the file does not have.
    let read = reread("pour-modes", "/Polygons6/Data", |data| {
        change_polygon(data, 1, "|NET=0", "|NET=9");
    });
    assert_eq!(track_nets(&read.board, 26.0), [None::<&str>; 34]);
    assert_eq!(track_nets(&read.board, 14.0), [Some("GND"); 24]);
    assert!(!read.board.nets_stated);
    assert_eq!(
        polygon_notes(&read.notes),
        ["34 track(s) have a polygon reference that could not be resolved; read without a net"]
    );
}

/// No board of ours has an arc that Altium poured: one that names a polygon is noted, and its
/// net stays unknown.
#[test]
fn an_arc_of_a_polygon_is_noted_and_not_on_no_net() {
    let read = reread("one-arc", "/Arcs6/Data", |data| {
        data[10..12].copy_from_slice(&0u16.to_le_bytes());
    });
    assert!(matches!(
        read.board.copper.as_slice(),
        [CopperItem::TrackArc { net: None, .. }]
    ));
    assert!(!read.board.nets_stated);
    assert_eq!(
        polygon_notes(&read.notes),
        ["1 arc(s) belong to a polygon, whose net is not read for them yet; read without a net"]
    );
}

/// `four-layer-planes`: `/Board6/Data` names VCC for the whole of Layer 2, but README.txt leaves
/// the part right of x = 25 without a net. The net of a plane's copper is its polygon's alone.
#[test]
fn the_plane_net_of_the_board_record_is_not_the_net_of_a_split_part() {
    let mut container = cfb::CompoundFile::open(Cursor::new(file("four-layer-planes"))).unwrap();
    let mut record = Vec::new();
    container
        .open_stream("/Board6/Data")
        .unwrap()
        .read_to_end(&mut record)
        .unwrap();
    let key = b"|PLANE2NETNAME=VCC|";
    assert!(record.windows(key.len()).any(|w| w == key));
    let board = Altium.read(&file("four-layer-planes")).unwrap().board;
    let mut parts = Vec::new();
    for item in &board.copper {
        if let CopperItem::Region {
            layer,
            contour,
            net,
            ..
        } = item
        {
            if board.layers[*layer].name == "Layer 2" {
                let left = contour.segments.iter().filter_map(|s| match s {
                    board_model::Segment::Line { from, .. } => Some(from.x),
                    board_model::Segment::Arc { .. } => None,
                });
                parts.push((left.fold(f64::INFINITY, f64::min), net.as_deref()));
            }
        }
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [(left, Some("VCC")), (right, None)] = parts.as_slice() else {
        panic!("{parts:?}");
    };
    // planes.rs: the pull-back from the board edge, and the split line's right side.
    assert!((left - 0.51046).abs() < 0.001 && (right - 25.25216).abs() < 0.001);
    assert!(board.nets_stated);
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
