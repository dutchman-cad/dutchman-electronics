//! Pads that are only openings, a surface pad with its copper set off, a copper layer's own name,
//! and the outline's line width. The numbers are those of our CC0 `k10-bare-openings` and its
//! README.txt, plotted with KiCad 10.0.9; Y is up here and down in the file.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Contour, CopperItem, Graphic, InputFormat, ReadOutcome, Segment, Side};
use kicad_pcb::{KiCad, Variables};

const BOARD: &[u8] = include_bytes!("boards/k10-bare-openings.kicad_pcb");

/// The box of a contour of lines, or of the arcs of one circle.
fn bounds(c: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in &c.segments {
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

fn near(found: [f64; 4], wanted: [f64; 4]) {
    for (f, w) in found.iter().zip(wanted) {
        assert!((f - w).abs() < 0.001, "{found:?}, expected {wanted:?}");
    }
}

/// The box of an area, and the part that owns it.
type Placed<'a> = ([f64; 4], Option<&'a str>);

/// The areas on a layer.
fn areas<'a>(o: &'a ReadOutcome, layer: &str) -> Vec<Placed<'a>> {
    o.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area {
                layer: at,
                contour,
                owner,
                ..
            } if o.board.layers[*at].name == layer => Some((bounds(contour), owner.as_deref())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_pad_without_copper_is_an_opening_of_its_own_size() {
    let o = KiCad.read(BOARD).unwrap();
    let top = areas(&o, "F.Paste");
    let wanted = [
        [9.0, -10.5, 11.0, -9.5],
        [13.5, -10.5, 14.5, -9.5],
        [16.883975, -10.933013, 19.116025, -9.066987],
        [21.0, -10.5, 23.0, -9.5],
    ];
    assert_eq!(top.len(), wanted.len());
    for ((found, owner), wanted) in top.into_iter().zip(wanted) {
        near(found, wanted);
        assert_eq!(owner, Some("P1"));
    }
    let bottom = areas(&o, "B.Paste");
    assert_eq!(bottom.len(), 1);
    near(bottom[0].0, [25.0, -10.5, 27.0, -9.5]);
    let mask: Vec<_> = o
        .board
        .mask_openings
        .iter()
        .map(|m| (m.side, bounds(&m.contour)))
        .collect();
    assert_eq!(mask.len(), 2);
    assert_eq!((mask[0].0, mask[1].0), (Side::Top, Side::Bottom));
    near(mask[0].1, [21.0, -10.5, 23.0, -9.5]);
    near(mask[1].1, [25.0, -10.5, 27.0, -9.5]);
    assert!(!o
        .notes
        .iter()
        .any(|n| n.message.contains("no copper layer and no hole")));
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("read as openings")));
}

#[test]
fn a_read_for_a_package_draws_no_paste_and_says_so() {
    let o = kicad_pcb::read_for_step(BOARD, &Variables::default()).unwrap();
    assert!(areas(&o, "F.Paste").is_empty());
    assert!(areas(&o, "B.Paste").is_empty());
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("no copper layer and no hole")));
}

#[test]
fn a_pad_with_its_copper_set_off_keeps_its_position() {
    let o = KiCad.read(BOARD).unwrap();
    let (at, shapes) = o
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::PolygonPad { at, shapes, .. } => Some((*at, shapes)),
            _ => None,
        })
        .unwrap();
    assert!((at.x - 20.0).abs() < 0.001 && (at.y + 30.0).abs() < 0.001);
    assert_eq!(shapes.len(), 1);
    near(bounds(&shapes[0]), [19.175, -30.3, 20.425, -29.7]);
}

#[test]
fn the_copper_name_and_the_outline_width_are_kept() {
    let o = KiCad.read(BOARD).unwrap();
    let names: Vec<_> = o.board.shown_names.iter().collect();
    assert_eq!(names, [(&"F.Cu".to_string(), &"Top side".to_string())]);
    assert_eq!(o.board.outline_width, Some(0.4));
}

#[test]
fn outline_drawings_of_several_widths_keep_their_own() {
    let text = br#"(kicad_pcb (version 20241229)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_line (start 0 0) (end 10 0) (stroke (width 0.2) (type default)) (layer "Edge.Cuts"))
        (gr_line (start 10 0) (end 10 10) (stroke (width 0.05) (type default)) (layer "Edge.Cuts"))
        (gr_line (start 10 10) (end 0 10) (stroke (width 0.05) (type default)) (layer "Edge.Cuts"))
        (gr_line (start 0 10) (end 0 0) (stroke (width 0.05) (type default)) (layer "Edge.Cuts")))"#;
    let o = KiCad.read(text).unwrap();
    assert_eq!(o.board.outline_width, Some(0.05));
    // Each segment keeps its drawing's width.
    assert_eq!(o.board.outline_segment_widths, [[0.2, 0.05, 0.05, 0.05]]);
}
