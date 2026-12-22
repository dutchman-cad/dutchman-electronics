//! Copper on no net: when the file says of every piece of copper which net it is on, the neutral
//! document says "no net" too, and neither writer has anything to note. The boards are our Altium
//! test boards; the numbers are those of their README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, InputFormat};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::{Document, NetRef};
use std::io::{Cursor, Read, Write};

/// Boards whose copper is on no net, with the number of pieces.
const BARE: [(&str, usize); 8] = [
    ("one-track", 1),
    ("one-arc", 1),
    ("one-via", 1),
    ("one-fill", 1),
    ("one-region", 1),
    ("one-pour", 1),
    ("one-plated-pad", 1),
    ("one-resistor", 2),
];

fn file(name: &str) -> Vec<u8> {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    std::fs::read(root.join(format!("{name}.PcbDoc"))).unwrap()
}

fn read(bytes: &[u8]) -> Board {
    altium_pcbdoc::Altium.read(bytes).unwrap().board
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

/// The net of every piece of copper in the document.
fn nets(doc: &Document) -> Vec<&NetRef> {
    let board = &doc.boards["board"];
    let pads = board.components.values().flat_map(|c| c.pad_nets.values());
    board
        .routes
        .values()
        .map(|r| &r.net)
        .chain(board.vias.values().map(|v| &v.net))
        .chain(board.copper_regions.values().map(|r| &r.net))
        .chain(board.zones.values().map(|z| &z.net))
        .chain(pads)
        .collect()
}

/// How many pieces of copper the notes give a lost net.
fn lost_nets(notes: &[Note]) -> usize {
    notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped")
        .flat_map(|n| &n.field_paths)
        .filter(|p| p.ends_with("/net") || p.contains("/pad_nets/"))
        .count()
}

/// The lost nets in KiCad and in Circuit JSON.
fn lost_by_writers(doc: &Document) -> [usize; 2] {
    let budget = Budget::default();
    let kicad = dutchman_board_format_kicad::encode(doc, &budget, false).unwrap();
    let circuit = dutchman_board_format_tscircuit::encode(doc, &budget, false).unwrap();
    [lost_nets(&kicad.notes), lost_nets(&circuit.notes)]
}

#[test]
fn copper_on_no_net_is_unconnected_and_no_writer_notes_it() {
    for (name, pieces) in BARE {
        let board = read(&file(name));
        assert!(board.nets_stated, "{name}");
        let doc = convert(&board);
        assert_eq!(nets(&doc), vec![&NetRef::Unconnected; pieces], "{name}");
        assert_eq!(lost_by_writers(&doc), [0, 0], "{name}");
    }
}

#[test]
fn the_pads_of_the_resistor_keep_their_place_and_size() {
    let doc = convert(&read(&file("one-resistor")));
    let board = &doc.boards["board"];
    let part = board.components.values().next().unwrap();
    let center = part.placement.position;
    assert!((center.x - 25.0).abs() < 0.001 && (center.y - 15.0).abs() < 0.001);
    let mut places: Vec<f64> = board.footprints[&part.footprint]
        .pads
        .values()
        .map(|p| p.position.x)
        .collect();
    places.sort_by(f64::total_cmp);
    assert_eq!(places.len(), 2);
    assert!((places[0] + 0.8).abs() < 0.001 && (places[1] - 0.8).abs() < 0.001);
    let bare: Vec<_> = part.pad_nets.values().collect();
    assert_eq!(bare, [&NetRef::Unconnected; 2]);
}

/// `four-layer-planes`: the via at (35, 20) and the right part of Layer 2 are on no net.
#[test]
fn a_board_with_nets_says_which_copper_is_on_none() {
    let doc = convert(&read(&file("four-layer-planes")));
    let board = &doc.boards["board"];
    assert_eq!(board.vias.len(), 3);
    for via in board.vias.values() {
        let bare = (via.position.x - 35.0).abs() < 0.001 && (via.position.y - 20.0).abs() < 0.001;
        assert_eq!(via.net == NetRef::Unconnected, bare, "{:?}", via.position);
    }
    let on_none = |nets: Vec<&NetRef>| {
        nets.into_iter()
            .filter(|n| **n == NetRef::Unconnected)
            .count()
    };
    let regions = board.copper_regions.values().map(|r| &r.net).collect();
    assert_eq!(on_none(regions), 1);
    let all = nets(&doc);
    assert!(all.iter().all(|n| **n != NetRef::Unknown));
    assert_eq!(on_none(all), 2);
    assert_eq!(lost_by_writers(&doc), [0, 0]);
}

/// When the file does not say, the net stays unknown on every kind of copper, with a note.
#[test]
fn copper_whose_net_is_not_stated_stays_unknown() {
    for (name, pieces) in BARE {
        let mut board = read(&file(name));
        board.nets_stated = false;
        let doc = convert(&board);
        assert_eq!(nets(&doc), vec![&NetRef::Unknown; pieces], "{name}");
        // Circuit JSON names a through via as a whole, not its net.
        let circuit = if name == "one-via" { 0 } else { pieces };
        assert_eq!(lost_by_writers(&doc), [pieces, circuit], "{name}");
    }
}

/// One pad of `one-resistor` names net 42, which the file does not have: neither pad's net is
/// known then.
#[test]
fn one_unresolved_net_leaves_every_missing_net_unknown() {
    let mut patched = cfb::CompoundFile::open(Cursor::new(file("one-resistor"))).unwrap();
    let mut data = Vec::new();
    patched
        .open_stream("/Pads6/Data")
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    // The geometry block follows the record type and four blocks, each a length and its bytes.
    let mut at = 1;
    for _ in 0..4 {
        let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        at += 4 + usize::try_from(length).unwrap();
    }
    let net = at + 4 + 3;
    assert_eq!(data[net..net + 2], [0xff, 0xff]);
    data[net..net + 2].copy_from_slice(&42u16.to_le_bytes());
    patched
        .create_stream("/Pads6/Data")
        .unwrap()
        .write_all(&data)
        .unwrap();
    patched.flush().unwrap();
    let board = read(&patched.into_inner().into_inner());
    assert!(!board.nets_stated);
    let doc = convert(&board);
    assert_eq!(nets(&doc), [&NetRef::Unknown; 2]);
    assert_eq!(lost_by_writers(&doc), [2, 2]);
}
