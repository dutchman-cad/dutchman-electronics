//! Custom pads with stroked primitives: our copper against KiCad 10's own gerber export of
//! `k10-pad-strokes`, and the same copper after writing it as a KiCad board and as Circuit JSON.
//! The numbers are those of the board's README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
#![cfg(all(feature = "kicad", feature = "tscircuit"))]

use board_model::{Board, Contour, CopperItem, InputFormat, Note, PadShape, Segment};
use dutchman_board_core::Budget;
use geo::{Area, BoundingRect, Coord, LineString, Polygon};
use std::collections::BTreeMap;
use std::path::Path;

/// A pad's part and number.
type Key = (String, String);
/// The area of a pad's copper and its extents: left, right, bottom, top.
type Measure = (f64, [f64; 4]);

fn file(name: &str) -> Vec<u8> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    std::fs::read(boards.join(name)).unwrap()
}

/// The `pad` lines of the README: what KiCad's export shows.
fn kicad() -> BTreeMap<Key, Measure> {
    let text = String::from_utf8(file("k10-pad-strokes.README.txt")).unwrap();
    let pads: BTreeMap<Key, Measure> = text
        .lines()
        .filter_map(|line| {
            let w: Vec<&str> = line.split_whitespace().collect();
            let ["pad", part, number, "area", area, "x", x0, x1, "y", y0, y1] = w.as_slice() else {
                return None;
            };
            let n = |s: &str| s.parse::<f64>().unwrap();
            Some((
                (part.to_string(), number.to_string()),
                (n(area), [n(x0), n(x1), n(y0), n(y1)]),
            ))
        })
        .collect();
    // 18 pads of U1 and 8 each of U2 and U3.
    assert_eq!(pads.len(), 34);
    pads
}

/// A contour as a counter-clockwise ring, with arcs cut finely.
fn ring(c: &Contour) -> Polygon<f64> {
    let mut points = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, .. } => points.push(Coord {
                x: from.x,
                y: from.y,
            }),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(360.0);
                for k in 0..720 {
                    let a = (start_deg + sweep * f64::from(k) / 720.0).to_radians();
                    points.push(Coord {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    let twice: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if twice < 0.0 {
        points.reverse();
    }
    Polygon::new(LineString::new(points), Vec::new())
}

/// The union of the copper of every pad, however many items and contours it came back as.
fn measure(board: &Board) -> BTreeMap<Key, Measure> {
    let mut pads: BTreeMap<Key, Vec<Polygon<f64>>> = BTreeMap::new();
    for item in &board.copper {
        match item {
            CopperItem::PolygonPad {
                owner,
                number,
                shapes,
                ..
            } => pads
                .entry((
                    owner.clone().unwrap_or_default(),
                    number.clone().unwrap_or_default(),
                ))
                .or_default()
                .extend(shapes.iter().map(ring)),
            // A piece of copper that is only the anchor may come back as a plain round pad.
            CopperItem::Pad {
                owner,
                number,
                at,
                shape: PadShape::Round,
                size_x,
                ..
            } => pads
                .entry((
                    owner.clone().unwrap_or_default(),
                    number.clone().unwrap_or_default(),
                ))
                .or_default()
                .push(ring(&Contour {
                    segments: vec![Segment::Arc {
                        center: *at,
                        radius: size_x / 2.0,
                        start_deg: 0.0,
                        end_deg: 0.0,
                        clockwise: false,
                    }],
                })),
            _ => {}
        }
    }
    pads.into_iter()
        .map(|(key, rings)| {
            let union = geo::unary_union(&rings);
            let r = union.bounding_rect().unwrap();
            let bounds = [r.min().x, r.max().x, r.min().y, r.max().y];
            (key, (union.unsigned_area(), bounds))
        })
        .collect()
}

fn read() -> (Board, Vec<Note>) {
    let outcome = kicad_pcb::KiCad
        .read(&file("k10-pad-strokes.kicad_pcb"))
        .unwrap();
    (outcome.board, outcome.notes)
}

fn assert_same(found: &BTreeMap<Key, Measure>, wanted: &BTreeMap<Key, Measure>, area: f64) {
    assert_eq!(found.len(), wanted.len());
    for (key, (a, bounds)) in wanted {
        let (b, other) = &found[key];
        assert!((a - b).abs() < area, "{key:?}: area {b}, not {a}");
        for (x, y) in bounds.iter().zip(other) {
            assert!((x - y).abs() < 0.001, "{key:?}: {other:?}, not {bounds:?}");
        }
    }
}

#[test]
fn our_copper_is_what_kicad_draws() {
    let (board, notes) = read();
    for note in &notes {
        assert!(
            !(note.message.contains("custom pad") && note.message.contains("omitted")),
            "{}",
            note.message
        );
        assert!(!note.message.contains("half-width"), "{}", note.message);
    }
    let found = measure(&board);
    let wanted = kicad();
    assert_eq!(found.len(), wanted.len());
    for (key, (area, bounds)) in &wanted {
        let (ours, other) = &found[key];
        // KiCad's chords lie inside its arcs, so our exact arcs hold a little more.
        assert!(
            *ours > area - 0.002 && *ours < area + 0.055,
            "{key:?}: area {ours}, KiCad {area}"
        );
        for (x, y) in bounds.iter().zip(other) {
            assert!(
                (x - y).abs() < 0.0055,
                "{key:?}: {other:?}, KiCad {bounds:?}"
            );
        }
    }
}

#[test]
fn a_written_kicad_board_holds_the_same_copper() {
    let outcome = kicad_pcb::KiCad
        .read(&file("k10-pad-strokes.kicad_pcb"))
        .unwrap();
    let doc = board_neutral::convert_read(&outcome).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let back = kicad_pcb::KiCad.read(&written.bytes).unwrap();
    // No width is added a second time.
    assert_same(&measure(&back.board), &measure(&outcome.board), 0.005);
}

#[test]
fn a_written_circuit_json_file_holds_the_same_copper() {
    let outcome = kicad_pcb::KiCad
        .read(&file("k10-pad-strokes.kicad_pcb"))
        .unwrap();
    let doc = board_neutral::convert_read(&outcome).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    for note in &written.notes {
        assert!(
            !format!("{note:?}").contains("could not be written"),
            "{note:?}"
        );
    }
    let back = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    assert_same(&measure(&back.board), &measure(&outcome.board), 0.01);
}
