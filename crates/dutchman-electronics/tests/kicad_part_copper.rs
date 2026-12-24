//! KiCad to KiCad keeps the copper and solder mask shapes that a footprint draws in that
//! footprint, on our CC0 board `k10-part-copper`: a turned part on the front and one on the
//! back. The numbers are those of its README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![cfg(feature = "kicad")]

use dutchman_board_core::Budget;
use kicad_pcb::sexpr::{parse, Node};

const BOARD: &str = include_str!("../../kicad-pcb/tests/boards/k10-part-copper.kicad_pcb");

fn written(text: &str) -> String {
    let read = kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let out = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    String::from_utf8(out.bytes).unwrap()
}

fn said<'a>(node: &'a Node, name: &str) -> &'a str {
    node.child(name).and_then(|c| c.str_at(0)).unwrap_or("")
}

/// A shape in its footprint: its form, layer, net, and points in whole micrometers, in order.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    form: String,
    layer: String,
    net: String,
    points: Vec<(i64, i64)>,
}

fn micrometers(node: &Node) -> (i64, i64) {
    let (x, y) = node.pair().unwrap();
    ((x * 1000.0).round() as i64, (y * 1000.0).round() as i64)
}

/// The shapes on copper and solder mask of the footprint of each designator.
fn shapes(text: &str, part: &str) -> Vec<Shape> {
    let root = parse(text).unwrap();
    let footprint = root
        .children("footprint")
        .find(|f| {
            f.children("property")
                .any(|p| p.str_at(0) == Some("Reference") && p.str_at(1) == Some(part))
        })
        .unwrap();
    let mut found = Vec::new();
    for form in ["fp_poly", "fp_line"] {
        for node in footprint.children(form) {
            let layer = said(node, "layer");
            if !layer.ends_with(".Cu") && !layer.ends_with(".Mask") {
                continue;
            }
            let mut points: Vec<(i64, i64)> = match node.child("pts") {
                Some(pts) => pts.children("xy").map(micrometers).collect(),
                None => ["start", "end"]
                    .iter()
                    .map(|end| micrometers(node.child(end).unwrap()))
                    .collect(),
            };
            // A writer may start a contour at another corner and walk it the other way.
            points.sort_unstable();
            found.push(Shape {
                form: form.to_string(),
                layer: layer.to_string(),
                net: said(node, "net").to_string(),
                points,
            });
        }
    }
    found.sort();
    found
}

#[test]
fn a_parts_copper_and_mask_shapes_stay_in_its_footprint() {
    let once = written(BOARD);
    let twice = written(&once);
    for (part, side) in [("U1", "F"), ("U2", "B")] {
        let original = shapes(BOARD, part);
        assert_eq!(original.len(), 3);
        assert_eq!(original[0].form, "fp_line");
        assert_eq!(original[0].layer, format!("{side}.Cu"));
        assert_eq!(original[0].net, "A");
        assert_eq!(original[0].points, [(-2000, -2000), (3000, -2000)]);
        assert_eq!(shapes(&once, part), original);
        assert_eq!(shapes(&twice, part), original);
    }
    // Nothing of them is left on the board itself; the outline is one `gr_rect` or four lines.
    let root = parse(&once).unwrap();
    assert_eq!(root.children("segment").count(), 0);
    assert_eq!(root.children("gr_poly").count(), 0);
    assert!(root
        .children("gr_line")
        .all(|line| said(line, "layer") == "Edge.Cuts"));
}

#[test]
fn the_document_states_the_owner_and_no_longer_calls_the_tie_lost() {
    let read = kicad_pcb::read_for_design(BOARD.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let board = &document.boards["board"];
    assert_eq!(board.routes.len(), 2);
    assert!(board.routes.values().all(|r| r.owner.is_some()));
    assert_eq!(board.copper_regions.len(), 2);
    assert!(board.copper_regions.values().all(|r| r.owner.is_some()));
    assert_eq!(
        board
            .graphics
            .values()
            .filter(|g| g.owner.is_some() && g.filled == Some(true))
            .count(),
        2
    );
    assert!(!document
        .notes
        .iter()
        .any(|n| n.message.contains("their tie to the part is omitted")));
}
