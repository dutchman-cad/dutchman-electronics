//! What is drawn on the paste, drill, and mechanical layers of an Altium board, in the neutral
//! document and in the KiCad and Circuit JSON files. A record is the same on every layer but for
//! its layer byte, so we take our own CC0 boards and move their objects to another layer in
//! memory. The numbers are those of the boards' README.txt, within 0.001 mm.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, Contour, Graphic, ReadOutcome, Segment, Side};
use dutchman_board_core::Budget;
use dutchman_board_model::{self as n, Document, GraphicGeometry, LayerKind};
use std::io::{Cursor, Read, Write};
use std::path::Path;

const TOP_PASTE: u8 = 35;
const BOTTOM_PASTE: u8 = 36;
const DRILL_DRAWING: u8 = 73;
/// Mechanical k is layer byte 56 + k.
const MECHANICAL: u8 = 56;

type Corner = (f64, f64);

/// The bytes of one of our boards.
fn board(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    std::fs::read(root.join(name)).unwrap()
}

/// Our board with the objects of each stream on the layer that `layer` gives for the stream and
/// the layer they are on.
fn moved(name: &str, layer: impl Fn(&str, u8) -> u8) -> ReadOutcome {
    let mut container = cfb::CompoundFile::open(Cursor::new(board(name))).unwrap();
    // The blocks of a record, and the one that starts with the layer byte.
    for (stream, blocks, holds) in [
        ("/Tracks6/Data", 1, 0),
        ("/Arcs6/Data", 1, 0),
        ("/Fills6/Data", 1, 0),
        ("/Texts6/Data", 2, 0),
        ("/Regions6/Data", 1, 0),
        ("/ShapeBasedRegions6/Data", 1, 0),
        ("/Pads6/Data", 6, 4),
    ] {
        if !container.exists(stream) {
            continue;
        }
        let mut data = Vec::new();
        container
            .open_stream(stream)
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        let mut at = 0;
        while at < data.len() {
            at += 1;
            for block in 0..blocks {
                let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
                if block == holds {
                    data[at + 4] = layer(stream, data[at + 4]);
                }
                at += 4 + usize::try_from(length).unwrap();
            }
        }
        container
            .create_stream(stream)
            .unwrap()
            .write_all(&data)
            .unwrap();
    }
    container.flush().unwrap();
    altium_pcbdoc::Altium
        .read_with_mechanical(&container.into_inner().into_inner())
        .unwrap()
}

/// `mechanical-layers` with its objects on the two paste layers, and its text on Drill Drawing.
fn on_paste() -> ReadOutcome {
    moved("mechanical-layers.PcbDoc", |stream, layer| {
        match (stream, layer.saturating_sub(MECHANICAL)) {
            ("/Texts6/Data", 2) => DRILL_DRAWING,
            (_, 1) => TOP_PASTE,
            (_, 2 | 13) => BOTTOM_PASTE,
            _ => layer,
        }
    })
}

fn kicad(doc: &Document) -> (String, Board) {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    let back = kicad_pcb::read_for_design(&written.bytes, &Default::default()).unwrap();
    (String::from_utf8(written.bytes).unwrap(), back.board)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn close(a: Corner, b: Corner) -> bool {
    near(a.0, b.0) && near(a.1, b.1)
}

/// Whether the two are the same corners, whichever comes first.
fn same(found: &[Corner], wanted: &[Corner]) -> bool {
    found.len() == wanted.len() && wanted.iter().all(|w| found.iter().any(|f| close(*f, *w)))
}

fn corners(contour: &Contour) -> Vec<Corner> {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

/// The areas on the paste layer of this side.
fn areas(board: &Board, side: Side) -> Vec<Vec<Corner>> {
    board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. } if on_paste_of(board, *layer, side) => {
                Some(corners(contour))
            }
            _ => None,
        })
        .collect()
}

fn on_paste_of(board: &Board, layer: usize, side: Side) -> bool {
    let layer = &board.layers[layer];
    layer.kind == board_model::LayerKind::Paste && layer.side == Some(side)
}

/// Whether the board has this line on the paste layer of this side, for this part.
fn has_line(board: &Board, side: Side, ends: [Corner; 2], pen: f64, part: Option<&str>) -> bool {
    board.graphics.iter().any(|g| match g {
        Graphic::Line {
            layer,
            from,
            to,
            width,
            owner,
        } => {
            on_paste_of(board, *layer, side)
                && same(&[(from.x, from.y), (to.x, to.y)], &ends)
                && near(*width, pen)
                && owner.as_deref() == part
        }
        _ => false,
    })
}

const FILL: [Corner; 4] = [(30.0, 10.0), (34.0, 10.0), (34.0, 14.0), (30.0, 14.0)];
const TRIANGLE: [Corner; 3] = [(38.0, 18.0), (46.0, 18.0), (42.0, 26.0)];
const TRACK: [Corner; 2] = [(5.0, 5.0), (45.0, 5.0)];

/// The openings of `mechanical-layers`, each on its side. The quarter circle is about (18, 20)
/// with radius 3.
fn check_openings(board: &Board) {
    assert!(
        has_line(board, Side::Top, TRACK, 0.2, None),
        "{:?}",
        board.graphics
    );
    assert!(board.graphics.iter().any(|g| matches!(
        g,
        Graphic::Arc { layer, center, radius, start_deg, end_deg, width, .. }
            if on_paste_of(board, *layer, Side::Top)
                && close((center.x, center.y), (18.0, 20.0))
                && near(*radius, 3.0)
                && near(*width, 0.15)
                && near((end_deg - start_deg).rem_euclid(360.0), 90.0)
                && near((start_deg + 180.0).rem_euclid(360.0), 180.0)
    )));
    assert!(areas(board, Side::Top).is_empty());
    let bottom = areas(board, Side::Bottom);
    assert_eq!(bottom.len(), 2, "{bottom:?}");
    assert!(bottom.iter().any(|a| same(a, &FILL)), "{bottom:?}");
    assert!(bottom.iter().any(|a| same(a, &TRIANGLE)), "{bottom:?}");
}

#[test]
fn drawings_on_the_paste_layers_are_openings_of_the_stencil() {
    let read = on_paste();
    let lost: Vec<_> = read
        .notes
        .iter()
        .filter(|n| n.message.contains("not read yet") || n.message.contains("stencil"))
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
    assert!(read.board.copper.is_empty() && read.board.mask_openings.is_empty());
    check_openings(&read.board);

    let doc = board_neutral::convert_read(&read).unwrap();
    let out = &doc.boards["board"];
    let on = |id: &str| (out.layers[id].kind, out.layers[id].side);
    let mut found = Vec::new();
    for graphic in out.graphics.values() {
        let (kind, side) = on(&graphic.layer);
        assert_eq!(kind, LayerKind::Paste);
        if let GraphicGeometry::Area { region } = &graphic.geometry {
            assert_eq!(side, n::Side::Bottom);
            let points: Vec<Corner> = region
                .outer
                .iter()
                .map(|c| c.endpoints().unwrap().0)
                .map(|p| (p.x, p.y))
                .collect();
            found.push(points);
        } else {
            assert_eq!(side, n::Side::Top);
        }
    }
    // The track, the circle, the quarter circle, the fill, and the region.
    assert_eq!(out.graphics.len(), 5);
    assert!(found.iter().any(|a| same(a, &FILL)), "{found:?}");
    assert!(found.iter().any(|a| same(a, &TRIANGLE)), "{found:?}");

    let (_, back) = kicad(&doc);
    check_openings(&back);
}

#[test]
fn circuit_json_has_each_opening_that_a_shape_of_it_holds() {
    let doc = board_neutral::convert_read(&on_paste()).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
    let mut paste: Vec<(&str, &str)> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_solder_paste")
        .map(|e| (e["layer"].as_str().unwrap(), e["shape"].as_str().unwrap()))
        .collect();
    paste.sort_unstable();
    // No shape of a paste element holds an arc, so the two arcs have a note.
    assert_eq!(
        paste,
        [
            ("bottom", "polygon"),
            ("bottom", "rect"),
            ("top", "rotated_pill")
        ]
    );
    assert!(written
        .notes
        .iter()
        .any(|n| n.code == "target.feature_dropped" && n.message.contains("\"Top Paste\"")));
}

#[test]
fn a_text_on_drill_drawing_is_a_text_of_that_layer() {
    let read = on_paste();
    let doc = board_neutral::convert_read(&read).unwrap();
    let out = &doc.boards["board"];
    let texts: Vec<_> = out.texts.values().collect();
    let [text] = texts.as_slice() else {
        panic!("{texts:?}")
    };
    assert_eq!(text.text, "MECH");
    assert!(close((text.position.x, text.position.y), (20.0, 10.0)));
    let layer = &out.layers[&text.layer];
    assert_eq!(layer.name.as_deref(), Some("Drill Drawing"));
    assert_eq!(
        (layer.kind, layer.side),
        (LayerKind::Mechanical, n::Side::None)
    );

    let (file, back) = kicad(&doc);
    assert!(file.contains("user \"Drill Drawing\")"), "{file}");
    assert!(back.texts.iter().any(|t| t.content == "MECH"));
}

/// R1 is on the bottom, and Altium keeps its five tracks where they are on the board. One of them
/// is the pin-1 mark from (25.4, 15.5) to (25.9, 15).
#[test]
fn the_openings_of_a_part_on_the_bottom_stay_on_the_bottom() {
    let read = moved("mechanical-pair-bottom-resistor.PcbDoc", |stream, layer| {
        if stream == "/Tracks6/Data" && layer == MECHANICAL + 15 {
            BOTTOM_PASTE
        } else {
            layer
        }
    });
    let doc = board_neutral::convert_read(&read).unwrap();
    let (file, back) = kicad(&doc);
    assert_eq!(file.matches("(fp_line").count(), 5, "{file}");
    for board in [&read.board, &back] {
        let mark = [(25.4, 15.5), (25.9, 15.0)];
        assert!(
            has_line(board, Side::Bottom, mark, 0.1, Some("R1")),
            "{:?}",
            board.graphics
        );
        let top = |g: &&Graphic| matches!(g, Graphic::Line { layer, .. } if on_paste_of(board, *layer, Side::Top));
        assert_eq!(board.graphics.iter().filter(top).count(), 0);
    }
}

/// `paste` has a region on Top Paste in the file itself, beside pads with paste of their own.
#[test]
fn a_region_on_top_paste_is_an_opening_beside_those_of_the_pads() {
    let read = altium_pcbdoc::Altium
        .read_with_mechanical(&board("paste.PcbDoc"))
        .unwrap();
    assert!(!read.notes.iter().any(|n| n.message.contains("stencil")));
    let wanted = [(20.0, 5.0), (30.0, 5.0), (30.0, 9.0), (20.0, 9.0)];
    let doc = board_neutral::convert_read(&read).unwrap();
    // The pads and the drawing share the one paste layer of the side.
    let paste = |side: n::Side| {
        let layers = doc.boards["board"].layers.values();
        layers
            .filter(|l| l.kind == LayerKind::Paste && l.side == side)
            .count()
    };
    assert_eq!((paste(n::Side::Top), paste(n::Side::Bottom)), (1, 1));
    let (_, back) = kicad(&doc);
    for board in [&read.board, &back] {
        let found = areas(board, Side::Top);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(same(&found[0], &wanted), "{found:?}");
        assert!(areas(board, Side::Bottom).is_empty());
    }
}

/// The box of a contour: low x, low y, high x, high y.
fn bounds(contour: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in &contour.segments {
        match *s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc { center, radius, .. } => {
                add(center.x - radius, center.y - radius);
                add(center.x + radius, center.y + radius);
            }
        }
    }
    b
}

/// `pad-shapes`: pads 1 to 5 on Top Layer go to a mechanical layer. Pad 6 is on Multi-Layer and
/// stays there.
#[test]
fn a_pad_without_a_hole_on_a_mechanical_layer_is_a_drawing_of_its_shape() {
    let read = moved("pad-shapes.PcbDoc", |_, layer| match layer {
        1 => MECHANICAL + 1,
        _ => layer,
    });
    assert_eq!(read.board.copper.len(), 1, "{:?}", read.board.copper);
    let drawn: Vec<[f64; 4]> = read
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. }
                if read.board.layers[*layer].name == "Mechanical 1" =>
            {
                Some(bounds(contour))
            }
            _ => None,
        })
        .collect();
    assert_eq!(drawn.len(), 5, "{drawn:?}");
    // Pad 3 is 2 x 1 with a corner radius of 0.125, turned 30 degrees: 0.875 cos 30 + 0.375 sin 30
    // + 0.125 across, and 0.875 sin 30 + 0.375 cos 30 + 0.125 up.
    for (x, y, half_x, half_y) in [
        (10.0, 15.0, 1.0, 0.5),
        (20.0, 15.0, 1.0, 0.5),
        (30.0, 15.0, 1.07027, 0.88726),
        (40.0, 15.0, 1.0, 0.5),
        (40.0, 24.0, 0.75, 0.75),
    ] {
        let wanted = [x - half_x, y - half_y, x + half_x, y + half_y];
        assert!(
            drawn
                .iter()
                .any(|b| b.iter().zip(wanted).all(|(b, w)| near(*b, w))),
            "{wanted:?} is not in {drawn:?}"
        );
    }
    let note = "5 pad(s) on Mechanical 1, which is not a copper layer, are read as drawings";
    assert!(
        read.notes.iter().any(|n| n.message.starts_with(note)),
        "{:?}",
        read.notes
    );
    assert!(!read
        .notes
        .iter()
        .any(|n| n.message.contains("not read yet")));
}

/// What no board of ours shows stays unread, with its note: a pad with a hole that is on no
/// copper layer, and the size of the opening of a pad that lies on a paste layer.
#[test]
fn a_pad_with_a_hole_or_on_a_paste_layer_stays_unread() {
    for (from, to, count) in [(74, MECHANICAL + 1, 1), (1, TOP_PASTE, 5)] {
        let read = moved(
            "pad-shapes.PcbDoc",
            |_, layer| {
                if layer == from {
                    to
                } else {
                    layer
                }
            },
        );
        assert!(read.board.graphics.is_empty(), "{:?}", read.board.graphics);
        let start = format!("{count} pad(s) on ");
        let unread = read
            .notes
            .iter()
            .filter(|n| n.message.starts_with(&start) && n.message.ends_with("not read yet"));
        assert_eq!(unread.count(), 1, "{:?}", read.notes);
    }
}
