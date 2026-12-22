//! The fill and the stroke of Circuit JSON silkscreen elements, with exact numbers.
//!
//! The hand-written elements use the field names of `third_party/circuit-json`; `pcb_silkscreen_pill`
//! and `pcb_silkscreen_oval` are not there and use the fields our reader already reads. The boards
//! are those of `tests/boards`, described in its README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Graphic, InputFormat, Point, ReadOutcome, Segment, Severity, Side};
use tscircuit_json::CircuitJson;

/// Reads a 40 x 40 board with these elements.
fn read(elements: &str) -> ReadOutcome {
    let json = format!(
        r#"[{{"type":"pcb_board","width":40,"height":40,"center":{{"x":0,"y":0}},"num_layers":2}},{elements}]"#
    );
    CircuitJson.read(json.as_bytes()).unwrap()
}

fn board(name: &str) -> ReadOutcome {
    let path = format!(
        "{}/tests/boards/{name}.circuit.json",
        env!("CARGO_MANIFEST_DIR")
    );
    CircuitJson.read(&std::fs::read(path).unwrap()).unwrap()
}

fn near(p: Point, x: f64, y: f64) -> bool {
    (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001
}

fn noted(o: &ReadOutcome, severity: Severity, part: &str) -> bool {
    o.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(part))
}

/// The starts of the straight strokes of one width.
fn lines(o: &ReadOutcome, wide: f64) -> Vec<(Point, Point)> {
    o.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                from, to, width, ..
            } if (width - wide).abs() < 0.001 => Some((*from, *to)),
            _ => None,
        })
        .collect()
}

/// The radius and width of each curved stroke.
fn arcs(o: &ReadOutcome) -> Vec<(f64, f64)> {
    o.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Arc { radius, width, .. } => Some((*radius, *width)),
            _ => None,
        })
        .collect()
}

/// The points where the straight edges of each filled area start.
fn areas(o: &ReadOutcome) -> Vec<Vec<Point>> {
    o.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { contour, .. } => Some(
                contour
                    .segments
                    .iter()
                    .map(|s| match s {
                        Segment::Line { from, .. } => *from,
                        Segment::Arc { center, .. } => *center,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

const EDGE: &str = "we center it on the edge of the fill";
const UNSTATED: &str = "do not say has_stroke";
const NOT_A_WIDTH: &str = "whose stroke_width is below zero or not a length";
const UNUSABLE: &str = "element(s) with a missing or unusable field";

#[test]
fn a_filled_rectangle_with_a_stroke_is_its_area_and_its_edge() {
    let o = read(
        r#"{"type":"pcb_silkscreen_rect","layer":{"name":"bottom"},"center":{"x":10,"y":5},
           "width":6,"height":4,"ccw_rotation":90,"stroke_width":0.2,"is_filled":true,
           "has_stroke":true}"#,
    );
    let filled = areas(&o);
    assert_eq!(filled.len(), 1);
    let edge = lines(&o, 0.2);
    assert_eq!(edge.len(), 4);
    // Turned a quarter: 4 wide and 6 high.
    for (x, y) in [(12.0, 2.0), (12.0, 8.0), (8.0, 8.0), (8.0, 2.0)] {
        assert!(filled[0].iter().any(|p| near(*p, x, y)), "{filled:?}");
        assert!(edge.iter().any(|(from, _)| near(*from, x, y)), "{edge:?}");
    }
    for graphic in &o.board.graphics {
        let (Graphic::Area { layer, .. } | Graphic::Line { layer, .. }) = graphic else {
            panic!("{graphic:?}");
        };
        assert_eq!(o.board.layers[*layer].side, Some(Side::Bottom));
    }
    assert!(noted(&o, Severity::Warning, EDGE), "{:?}", o.notes);
}

#[test]
fn a_filled_rectangle_that_does_not_say_has_stroke_is_its_area_and_a_note() {
    let o = read(
        r#"{"type":"pcb_silkscreen_rect","layer":"top","center":{"x":0,"y":0},
           "width":6,"height":4,"stroke_width":0.1,"is_filled":true}"#,
    );
    assert_eq!((areas(&o).len(), o.board.graphics.len()), (1, 1));
    assert!(noted(&o, Severity::Dropped, UNSTATED), "{:?}", o.notes);

    // Our compiled board asks for this rectangle with `stroke="none"`.
    let o = board("feature-sweep/feature-sweep");
    let filled = areas(&o);
    assert_eq!(filled.len(), 1);
    for (x, y) in [(12.0, 26.0), (18.0, 26.0), (18.0, 30.0), (12.0, 30.0)] {
        assert!(filled[0].iter().any(|p| near(*p, x, y)), "{filled:?}");
    }
    assert!(noted(&o, Severity::Dropped, UNSTATED), "{:?}", o.notes);
}

#[test]
fn the_definitions_give_a_rectangle_its_fill_and_width() {
    let filled = read(
        r#"{"type":"pcb_silkscreen_rect","layer":"top","center":{"x":0,"y":0},
           "width":6,"height":4,"has_stroke":true}"#,
    );
    assert_eq!(areas(&filled).len(), 1);
    assert_eq!(lines(&filled, 1.0).len(), 4);

    let neither = read(
        r#"{"type":"pcb_silkscreen_rect","layer":"top","center":{"x":0,"y":0},
           "width":6,"height":4,"is_filled":false,"has_stroke":false}"#,
    );
    assert!(neither.board.graphics.is_empty());
    assert!(noted(&neither, Severity::Warning, "nothing is drawn"));
}

#[test]
fn a_filled_circle_with_a_stroke_is_its_area_and_its_edge() {
    let o = read(
        r#"{"type":"pcb_silkscreen_circle","layer":"top","center":{"x":3,"y":-4},
           "radius":2,"stroke_width":0.3,"is_filled":true}"#,
    );
    let filled = areas(&o);
    assert_eq!(filled.len(), 1);
    assert!(near(filled[0][0], 3.0, -4.0));
    assert_eq!(arcs(&o), vec![(2.0, 0.3)]);
    assert!(noted(&o, Severity::Warning, EDGE), "{:?}", o.notes);

    // A circle without `is_filled` is a ring, and its width defaults to 1 mm.
    let ring =
        read(r#"{"type":"pcb_silkscreen_circle","layer":"top","center":{"x":0,"y":0},"radius":2}"#);
    assert!(areas(&ring).is_empty());
    assert_eq!(arcs(&ring), vec![(2.0, 1.0)]);
}

#[test]
fn a_filled_pill_or_oval_keeps_its_edge_and_notes_the_fill() {
    for element in [
        r#"{"type":"pcb_silkscreen_pill","layer":"top","center":{"x":1,"y":2},
           "width":6,"height":2,"stroke_width":0.2,"is_filled":true}"#,
        r#"{"type":"pcb_silkscreen_oval","layer":"top","center":{"x":1,"y":2},
           "radius_x":3,"radius_y":1,"stroke_width":0.2,"is_filled":true}"#,
    ] {
        let o = read(element);
        assert!(areas(&o).is_empty());
        assert_eq!(arcs(&o), vec![(1.0, 0.2); 4]);
        assert!(
            lines(&o, 0.2)
                .iter()
                .any(|(from, to)| near(*from, -1.0, 1.0) && near(*to, 3.0, 1.0)),
            "{:?}",
            o.board.graphics
        );
        assert!(noted(&o, Severity::Dropped, "where we read no fill"));
    }
}

#[test]
fn a_line_and_a_path_keep_their_points_and_widths() {
    let o = read(
        r#"{"type":"pcb_silkscreen_line","layer":"top","x1":-2,"y1":1,"x2":3,"y2":1},
           {"type":"pcb_silkscreen_path","layer":"top","stroke_width":0.4,"is_filled":true,
            "route":[{"x":0,"y":0},{"x":4,"y":4},{"x":8,"y":0}]}"#,
    );
    let line = lines(&o, 0.1);
    assert_eq!(line.len(), 1);
    assert!(near(line[0].0, -2.0, 1.0) && near(line[0].1, 3.0, 1.0));
    let path = lines(&o, 0.4);
    assert_eq!(path.len(), 2);
    assert!(near(path[1].0, 4.0, 4.0) && near(path[1].1, 8.0, 0.0));
    assert!(noted(&o, Severity::Dropped, "where we read no fill"));
}

#[test]
fn a_dashed_stroke_is_drawn_solid_with_a_note() {
    let o = read(
        r#"{"type":"pcb_silkscreen_rect","layer":"top","center":{"x":0,"y":0},"width":6,
           "height":4,"stroke_width":0.2,"is_filled":false,"is_stroke_dashed":true}"#,
    );
    assert_eq!(lines(&o, 0.2).len(), 4);
    assert!(noted(&o, Severity::Warning, "drawn solid"), "{:?}", o.notes);
}

#[test]
fn a_triangle_is_counted_as_left_out() {
    let o = read(r#"{"type":"pcb_silkscreen_triangle","layer":"top"}"#);
    assert!(o.board.graphics.is_empty());
    assert!(noted(&o, Severity::Dropped, "pcb_silkscreen_triangle"));
}

#[test]
fn hostile_stroke_widths_are_noted() {
    for width in ["-1", "1e300", r#""wide""#, "[]"] {
        let filled = read(&format!(
            r#"{{"type":"pcb_silkscreen_circle","layer":"top","center":{{"x":0,"y":0}},
                "radius":2,"is_filled":true,"stroke_width":{width}}}"#
        ));
        assert_eq!((areas(&filled).len(), filled.board.graphics.len()), (1, 1));
        assert!(noted(&filled, Severity::Dropped, NOT_A_WIDTH), "{width}");

        let open = read(&format!(
            r#"{{"type":"pcb_silkscreen_line","layer":"top","x1":0,"y1":0,"x2":1,"y2":0,
                "stroke_width":{width}}}"#
        ));
        assert!(open.board.graphics.is_empty(), "{width}");
        assert!(noted(&open, Severity::Dropped, UNUSABLE), "{width}");
    }
    // Missing and `null` take the default of the definitions; a path has none.
    let o = read(
        r#"{"type":"pcb_silkscreen_path","layer":"top","stroke_width":null,
           "route":[{"x":0,"y":0},{"x":1,"y":0}]}"#,
    );
    assert_eq!(lines(&o, 0.1).len(), 1);
    assert!(noted(&o, Severity::Warning, "without a stroke_width"));
}

#[test]
fn other_unusable_fields_are_noted() {
    let o = read(
        r#"{"type":"pcb_silkscreen_rect","layer":"inner1","center":{"x":0,"y":0},"width":6,
           "height":4,"corner_radius":-1,"ccw_rotation":"left","is_filled":"yes",
           "has_stroke":false,"pcb_component_id":"pcb_component_9"}"#,
    );
    assert_eq!(areas(&o).len(), 1);
    for part in [
        "neither the top nor the bottom layer",
        "drawn with square corners",
        "drawn upright",
        "not true or false",
        "drawn without an owner",
    ] {
        assert!(noted(&o, Severity::Warning, part), "{part}: {:?}", o.notes);
    }
    let flat = read(
        r#"{"type":"pcb_silkscreen_rect","layer":"top","center":{"x":0,"y":0},"width":0,
           "height":4,"is_filled":false}"#,
    );
    assert!(flat.board.graphics.is_empty());
    assert!(noted(&flat, Severity::Dropped, UNUSABLE));
}

#[test]
fn silkscreen_of_a_part_has_its_owner() {
    let o = board("traces-vias");
    for (x, y, part) in [(-12.237258, 0.5225, "R1"), (11.762742, -0.5225, "R2")] {
        let owner = o.board.graphics.iter().find_map(|g| match g {
            Graphic::Line { from, owner, .. } if near(*from, x, y) => Some(owner.as_deref()),
            _ => None,
        });
        assert_eq!(owner, Some(Some(part)));
    }
}
