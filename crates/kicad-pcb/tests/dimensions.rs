//! Positions from our CC0 k10-dims-tables README and saved dimension records.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{Graphic, InputFormat, Point, Severity};

/// A stroke's two end points, (x, y) in mm.
type Stroke = ((f64, f64), (f64, f64));
use kicad_pcb::{sexpr::Node, KiCad};

const BOARD: &[u8] = include_bytes!("boards/k10-dims-tables.kicad_pcb");

fn serialize(node: &Node) -> String {
    match node {
        Node::Atom(s) => s.to_string(),
        Node::Str(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        Node::List(nodes) => format!(
            "({})",
            nodes.iter().map(serialize).collect::<Vec<_>>().join(" ")
        ),
    }
}

fn source(kind: &str) -> String {
    let root = kicad_pcb::sexpr::parse(std::str::from_utf8(BOARD).unwrap()).unwrap();
    let dimension = root
        .children("dimension")
        .find(|d| {
            d.child("type").unwrap().str_at(0) == Some(kind)
                && d.child("layer").unwrap().str_at(0) == Some("F.SilkS")
        })
        .unwrap();
    format!(
        "(kicad_pcb (version 20260206) (layers (37 \"F.SilkS\" user)) {})",
        serialize(dimension)
    )
}

fn close(p: Point, expected: (f64, f64)) {
    // Expectations are page coordinates; the neutral model uses Y up.
    assert!((p.x - expected.0).abs() <= 0.001, "{p:?}, {expected:?}");
    assert!((p.y + expected.1).abs() <= 0.001, "{p:?}, {expected:?}");
}

fn check(kind: &str, strokes: &[Stroke], arrows: &[(f64, f64)], text: Option<(&str, (f64, f64))>) {
    let read = KiCad.read(source(kind).as_bytes()).unwrap();
    // The strokes of the dimension come first, then two wings for each arrow.
    assert_eq!(read.board.graphics.len(), strokes.len() + 2 * arrows.len());
    let line = |graphic: &Graphic| match graphic {
        Graphic::Line {
            from, to, width, ..
        } => (*from, *to, *width),
        _ => panic!("{graphic:?}"),
    };
    for (graphic, (a, b)) in read.board.graphics.iter().zip(strokes) {
        let (from, to, width) = line(graphic);
        close(from, *a);
        close(to, *b);
        // README: every dimension has a 0.2 mm stroke.
        assert!((width - 0.2).abs() <= 0.001);
    }
    let wings: Vec<_> = read.board.graphics[strokes.len()..]
        .iter()
        .map(line)
        .collect();
    for (pair, tip) in wings.chunks(2).zip(arrows) {
        for (from, to, _) in pair {
            close(*from, *tip);
            // README: arrow length 1 mm.
            assert!(((to.x - from.x).hypot(to.y - from.y) - 1.0).abs() <= 0.001);
        }
    }
    if let Some((content, at)) = text {
        assert_eq!(read.board.texts.len(), 1);
        assert_eq!(read.board.texts[0].content, content);
        close(read.board.texts[0].at, at);
    } else {
        assert!(read.board.texts.is_empty());
    }
    assert_eq!(read.board.dimensions.len(), 1);
}

#[test]
fn aligned_extensions_arrow_tips_and_saved_text() {
    // README: endpoints (105,108), (115,111), height 4. The perpendicular
    // is (-3,10)/sqrt(109). Saved style: extension_height 0.58642, offset 0.
    // gr_text at (109.181058,112.229805), content "0.4110 in" in the board.
    check(
        "aligned",
        &[
            ((105.0, 108.0), (103.682102, 112.392994)),
            ((115.0, 111.0), (113.682102, 115.392994)),
            ((103.850608, 111.831305), (113.850608, 114.831305)),
        ],
        &[(103.850608, 111.831305), (113.850608, 114.831305)],
        Some(("0.4110 in", (109.181058, 112.229805))),
    );
}

#[test]
fn orthogonal_extensions_arrow_tips_and_saved_text() {
    // README: row 1 endpoints, height 4. Board: orientation 0, extension_height
    // 0.58642, extension_offset 0, and gr_text at (110,120.85).
    check(
        "orthogonal",
        &[
            ((105.0, 118.0), (105.0, 122.58642)),
            ((115.0, 121.0), (115.0, 122.58642)),
            ((105.0, 122.0), (115.0, 122.0)),
        ],
        &[(105.0, 122.0), (115.0, 122.0)],
        Some(("0.3937 in", (110.0, 120.85))),
    );
}

#[test]
fn radial_radius_extension_arrow_tip_and_saved_text() {
    // README: row 2 endpoints. Board: leader_length 3.81, so the radial
    // extension ends at (115,131) + 3.81*(10,3)/sqrt(109).
    // Saved gr_text is "R 0.4110" at (0,0), despite the distant radius.
    check(
        "radial",
        &[
            // A cross of the arrow length at the center, then the leader.
            ((104.0, 128.0), (106.0, 128.0)),
            ((105.0, 127.0), (105.0, 129.0)),
            ((115.0, 131.0), (118.649318, 132.094795)),
        ],
        &[(115.0, 131.0)],
        Some(("R 0.4110", (0.0, 0.0))),
    );
}

#[test]
fn leader_reference_line_arrow_tip_and_saved_text() {
    // README: row 3 endpoints. Board: extension_offset 0 and saved text
    // "Leader" at (0,0); saved text takes precedence over README's "LEAD".
    check(
        "leader",
        &[((105.0, 138.0), (115.0, 141.0))],
        &[(105.0, 138.0)],
        Some(("Leader", (0.0, 0.0))),
    );
}

#[test]
fn center_cross_has_no_arrows_or_text() {
    // README: row 4 center (105,148), end (115,151). A symmetric cross
    // extends by +/- (10,3) and its perpendicular (-3,10). No gr_text is saved.
    check(
        "center",
        &[
            ((95.0, 145.0), (115.0, 151.0)),
            ((108.0, 138.0), (102.0, 158.0)),
        ],
        &[],
        None,
    );
}

#[test]
fn dimensions_reach_all_six_layers_but_step_keeps_its_measured_omission() {
    let ordinary = KiCad.read(BOARD).unwrap();
    let step = kicad_pcb::read_for_step(BOARD, &Default::default()).unwrap();
    // Per README there are two columns of each layer kind. Per column:
    // aligned 7, orthogonal 7, radial 5, leader 3, center 2 strokes = 24.
    assert_eq!(
        ordinary.board.graphics.len(),
        step.board.graphics.len() + 48
    );
    assert_eq!(ordinary.board.copper.len(), step.board.copper.len() + 48);
    assert_eq!(
        ordinary.board.mask_openings.len(),
        step.board.mask_openings.len() + 48
    );
    assert_eq!(ordinary.board.texts.len(), step.board.texts.len() + 24);
    assert!(ordinary
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("line to their text")));
    assert!(step.notes.iter().any(|n| n.severity == Severity::Info
        && n.message.contains("\"dimension\"")
        && n.message.starts_with("30 ")));
}

#[test]
fn invalid_dimensions_do_not_emit_partial_geometry() {
    for (from, to) in [
        ("(xy 105 108)", "(xy NaN 108)"),
        ("(height 4)", "(height 1e300)"),
        ("(arrow_length 1)", "(arrow_length -1)"),
        ("(extension_height 0.58642)", "(extension_height 1e300)"),
        ("(xy 115 111)", "(xy 105 108)"),
        ("(type aligned)", "(type unknown)"),
    ] {
        let read = KiCad
            .read(source("aligned").replace(from, to).as_bytes())
            .unwrap();
        assert!(read.board.graphics.is_empty(), "{from} -> {to}");
        assert!(read.board.texts.is_empty());
        assert!(read
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("dimension")));
    }
}
