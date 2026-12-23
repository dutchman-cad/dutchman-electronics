//! Designed pours: their outlines, layers, nets, and saved fills, checked against the numbers of
//! tests/boards/README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat, Pour, PourThermal, ReadOutcome, Segment, Side};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

const TOLERANCE: f64 = 0.001;

fn bytes(name: &str) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read(root.join(name)).unwrap()
}

fn read(name: &str) -> ReadOutcome {
    Altium.read(&bytes(name)).unwrap()
}

/// The corners of a pour's outline, which has only straight edges.
fn corners(pour: &Pour) -> Vec<(f64, f64)> {
    pour.outline
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            Segment::Arc { .. } => panic!("{s:?}"),
        })
        .collect()
}

fn assert_corners(pour: &Pour, expected: &[(f64, f64)]) {
    let found = corners(pour);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(
            (a.0 - b.0).abs() <= TOLERANCE && (a.1 - b.1).abs() <= TOLERANCE,
            "{found:?}"
        );
    }
}

/// Every piece of a pour's fill is a region on its layer and net.
fn assert_fill(out: &ReadOutcome, pour: &Pour) {
    assert!(!pour.copper.is_empty());
    for &item in &pour.copper {
        let CopperItem::Region { layer, net, .. } = &out.board.copper[item] else {
            panic!("{:?}", out.board.copper[item]);
        };
        assert!(pour.layers.contains(layer));
        assert_eq!(net, &pour.net);
    }
}

fn side(out: &ReadOutcome, pour: &Pour) -> Option<Side> {
    let layer = pour.layers.iter().next().unwrap();
    out.board.layers[*layer].side
}

fn says(out: &ReadOutcome, words: &str) -> bool {
    out.board
        .pour_notes
        .iter()
        .any(|n| n.message.contains(words))
}

/// The board's own relief rule: a gap and spokes of 10 mil, and 4 entries.
fn assert_relief(pour: &Pour) {
    let Some(PourThermal::Relief {
        gap,
        spoke_width,
        spoke_count,
    }) = pour.thermal
    else {
        panic!("{:?}", pour.thermal);
    };
    assert!((gap - 0.254).abs() <= TOLERANCE && (spoke_width - 0.254).abs() <= TOLERANCE);
    assert_eq!(spoke_count, 4);
}

#[test]
fn a_pour_without_a_net_keeps_its_recorded_outline() {
    // README.txt, one-pour: corners (5, 5), (45, 5), (45, 25), and (5, 25), Top Layer, no net.
    let out = read("one-pour.PcbDoc");
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_corners(pour, &[(5.0, 5.0), (45.0, 5.0), (45.0, 25.0), (5.0, 25.0)]);
    assert_eq!(pour.net, None);
    assert_eq!(side(&out, pour), Some(Side::Top));
    assert_fill(&out, pour);
}

#[test]
fn only_the_solid_pour_of_pour_modes_is_listed() {
    // README.txt, pour-modes: Solid is x 2 to 12, y 10 to 20, on GND; the others are tracks.
    let out = read("pour-modes.PcbDoc");
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_corners(
        pour,
        &[(2.0, 10.0), (12.0, 10.0), (12.0, 20.0), (2.0, 20.0)],
    );
    assert_eq!(pour.net.as_deref(), Some("GND"));
    assert_eq!(pour.copper.len(), 1);
    assert_fill(&out, pour);
    assert_relief(pour);
    assert!(pour
        .clearance
        .is_some_and(|c| (c - 0.254).abs() <= TOLERANCE));
    assert!(says(&out, "3 hatched or outline-only pour(s)"));
    assert!(says(&out, "island removal"));
    // These are kept apart from the notes of the read, which package manifests hold.
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("island removal")));
}

#[test]
fn two_pours_on_one_net_keep_their_own_layers_and_fills() {
    // README.txt, small-board: a GND pour on the top and on the bottom, both with the outline
    // (2, 2), (48, 2), (48, 28), (2, 28).
    let out = read("small-board.PcbDoc");
    let [top, bottom] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    for (pour, face) in [(top, Side::Top), (bottom, Side::Bottom)] {
        assert_corners(pour, &[(2.0, 2.0), (48.0, 2.0), (48.0, 28.0), (2.0, 28.0)]);
        assert_eq!(pour.net.as_deref(), Some("GND"));
        assert_eq!(side(&out, pour), Some(face));
        assert_fill(&out, pour);
    }
    assert!(top.copper.iter().all(|i| !bottom.copper.contains(i)));
}

#[test]
fn a_scoped_connect_rule_leaves_the_thermal_unsaid() {
    // README.txt, plane-polygon-connect: a pour (2, 22), (24, 22), (24, 28), (2, 28) on GND, and
    // PolygonConnect rules for the pads N and D beside the board's own.
    let out = read("plane-polygon-connect.PcbDoc");
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_corners(
        pour,
        &[(2.0, 22.0), (24.0, 22.0), (24.0, 28.0), (2.0, 28.0)],
    );
    assert_eq!(pour.thermal, None);
    assert!(says(&out, "the thermal relief is omitted"));
}

#[test]
fn a_rule_for_every_object_that_comes_first_holds_for_the_pour() {
    // README.txt, plane-polygon-connect: the board's own PolygonConnect rule (Relief, 10 mil,
    // 4 entries) has priority 3, after the rules for the pads N (1) and D (2), and the lowest
    // number wins. Given 0, it comes before both, so no pad has another connection.
    let name = "plane-polygon-connect.PcbDoc";
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes(name))).unwrap();
    let mut stream = file.open_stream("/Rules6/Data").unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let old = b"NAME=PolygonConnect|ENABLED=TRUE|PRIORITY=3";
    let at = data.windows(old.len()).position(|w| w == old).unwrap();
    data[at + old.len() - 1] = b'0';
    stream.seek(SeekFrom::Start(0)).unwrap();
    stream.write_all(&data).unwrap();
    drop(stream);
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_relief(pour);
    assert!(!says(&out, "the thermal relief is omitted"));
}

/// pour-modes with `old` written over `new`, of the same length, where `old` last stands in
/// /Polygons6/Data: in the record of the solid pour.
fn changed(old: &str, new: &str) -> ReadOutcome {
    assert_eq!(old.len(), new.len());
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes("pour-modes.PcbDoc"))).unwrap();
    let mut stream = file.open_stream("/Polygons6/Data").unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let at = data
        .windows(old.len())
        .rposition(|w| w == old.as_bytes())
        .unwrap();
    data[at..at + new.len()].copy_from_slice(new.as_bytes());
    stream.seek(SeekFrom::Start(0)).unwrap();
    stream.write_all(&data).unwrap();
    drop(stream);
    file.flush().unwrap();
    Altium.read(&file.into_inner().into_inner()).unwrap()
}

#[test]
fn a_broken_or_unknown_record_leaves_the_copper_without_a_pour() {
    let copper = read("pour-modes.PcbDoc").board.copper.len();
    for (old, new, words) in [
        // The board has one net.
        ("|NET=0", "|NET=7", "partly readable"),
        // The saved copper is on the top.
        ("LAYER=TOP", "LAYER=MID", "partly readable"),
        // An arc without a radius.
        ("KIND1=0", "KIND1=1", "curved-edged"),
    ] {
        let out = changed(old, new);
        assert!(out.board.pours.is_empty(), "{new}");
        assert_eq!(out.board.copper.len(), copper, "{new}");
        assert!(says(&out, words), "{new}: {:?}", out.board.pour_notes);
    }
}

#[test]
fn a_pour_with_an_arc_keeps_it() {
    // README.txt, pour-modes: Solid is x 2 to 12, y 10 to 20. Its record is the last one; make its
    // lower edge an arc of radius 5 mm that bulges out, so the saved copper stays inside.
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes("pour-modes.PcbDoc"))).unwrap();
    let mut stream = file.open_stream("/Polygons6/Data").unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let mut at = 0;
    let mut last = 0;
    while at < data.len() {
        last = at;
        at += 4 + u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    }
    let text = String::from_utf8_lossy(&data[last + 4..]).into_owned();
    let changed: Vec<String> = text
        .split('|')
        .map(|field| match field.split_once('=') {
            Some(("KIND0", _)) => "KIND0=1".into(),
            Some(("CX0", _)) => "CX0=275.59055mil".into(),
            Some(("CY0", _)) => "CY0=393.7008mil".into(),
            Some(("R0", _)) => "R0=196.85035mil".into(),
            Some(("SA0", _)) => "SA0=180".into(),
            Some(("EA0", _)) => "EA0=360".into(),
            _ => field.into(),
        })
        .collect();
    let changed = changed.join("|").into_bytes();
    data.truncate(last);
    data.extend(u32::try_from(changed.len()).unwrap().to_le_bytes());
    data.extend(changed);
    drop(stream);
    let mut stream = file.create_stream("/Polygons6/Data").unwrap();
    stream.write_all(&data).unwrap();
    drop(stream);
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();

    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pour_notes);
    };
    assert_eq!(pour.outline.segments.len(), 4);
    let arcs: Vec<_> = pour
        .outline
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc { center, radius, .. } => Some((*center, *radius, s.sweep_deg())),
            Segment::Line { .. } => None,
        })
        .collect();
    let [(center, radius, sweep)] = arcs.as_slice() else {
        panic!("{:?}", pour.outline);
    };
    assert!((center.x - 7.0).abs() <= TOLERANCE && (center.y - 10.0).abs() <= TOLERANCE);
    assert!((radius - 5.0).abs() <= TOLERANCE);
    assert_eq!(*sweep, Some(180.0));
    assert_fill(&out, pour);
    assert!(!says(&out, "curved-edged"));
}

#[test]
fn a_pour_without_saved_copper_is_not_listed() {
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes("one-pour.PcbDoc"))).unwrap();
    for stream in ["/Regions6/Data", "/ShapeBasedRegions6/Data"] {
        file.create_stream(stream).unwrap();
    }
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();
    assert!(out.board.pours.is_empty());
    assert!(says(&out, "1 unfilled pour(s)"));
}
