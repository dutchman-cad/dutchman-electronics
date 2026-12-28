//! `k10-zero-strokes-everywhere`: a drawing without a width for each kind, fill, and layer, on the
//! board and in a footprint. The file named `-written` is what we wrote by hand; the other is what
//! KiCad 10.0.9 made of it. We read the same drawings from both.
use super::*;
use board_model::{Graphic, LineStyle, Severity};
use std::f64::consts::PI;

const WRITTEN: &[u8] = include_bytes!("../boards/k10-zero-strokes-everywhere-written.kicad_pcb");
const SAVED: &[u8] = include_bytes!("../boards/k10-zero-strokes-everywhere.kicad_pcb");

/// The rows of the README.txt's first table, from the top.
const LAYERS: [&str; 22] = [
    "F.Cu",
    "In1.Cu",
    "B.Cu",
    "F.SilkS",
    "B.SilkS",
    "F.Mask",
    "B.Mask",
    "F.Paste",
    "B.Paste",
    "F.Adhes",
    "B.Adhes",
    "F.Fab",
    "B.Fab",
    "F.CrtYd",
    "B.CrtYd",
    "Dwgs.User",
    "Cmts.User",
    "Eco1.User",
    "Eco2.User",
    "User.1",
    "Margin",
    "Edge.Cuts",
];

/// The columns of that table: the kind, and whether KiCad fills it. A polygon that says nothing of
/// a fill (the fourth one) is not filled on Edge.Cuts.
const COLUMNS: [(&str, bool); 17] = [
    ("line", false),
    ("arc", false),
    ("curve", false),
    ("circle", false),
    ("circle", true),
    ("circle", false),
    ("circle", true),
    ("rect", false),
    ("rect", true),
    ("rect", false),
    ("rect", true),
    ("poly", false),
    ("poly", true),
    ("poly", false),
    ("poly", true),
    ("line", false),
    ("line", false),
];

/// The further forms on F.SilkS, from the left.
const FORMS: [(&str, bool); 18] = [
    ("arc", false),
    ("curve", false),
    ("arc", false),
    ("curve", false),
    ("line", false),
    ("line", false),
    ("circle", true),
    ("rect", true),
    ("poly", true),
    ("circle", false),
    ("rect", false),
    ("poly", false),
    ("circle", false),
    ("rect", false),
    ("poly", false),
    ("circle", true),
    ("rect", true),
    ("poly", true),
];

/// Where the board's own drawings and the footprint's start.
const PLACES: [f64; 2] = [0.0, 55.0];

#[derive(Clone, Copy, Debug)]
enum Ink {
    Line(Point, Point, f64),
    /// Center, radius, start, end, and width.
    Arc(Point, f64, f64, f64, f64),
    /// The two ends and the width.
    Curve(Point, Point, f64),
    /// One of its points, or its center when it is round, and its area.
    Area(Point, f64),
}

impl Ink {
    fn place(self) -> Point {
        match self {
            Ink::Line(a, b, _) => Point {
                x: (a.x + b.x) / 2.0,
                y: (a.y + b.y) / 2.0,
            },
            Ink::Arc(at, ..) | Ink::Curve(at, ..) | Ink::Area(at, _) => at,
        }
    }
}

fn alike(a: Ink, b: Ink) -> bool {
    let turn = |x: f64, y: f64| {
        let off = (x - y).rem_euclid(360.0);
        off.min(360.0 - off) <= TOLERANCE
    };
    match (a, b) {
        (Ink::Line(a, b, w), Ink::Line(c, d, v)) | (Ink::Curve(a, b, w), Ink::Curve(c, d, v)) => {
            near(w, v) && (same(a, c) && same(b, d) || same(a, d) && same(b, c))
        }
        (Ink::Arc(c, r, a, b, w), Ink::Arc(d, s, e, f, v)) => {
            same(c, d) && near(r, s) && turn(a, e) && turn(b, f) && near(w, v)
        }
        (Ink::Area(_, a), Ink::Area(_, b)) => near(a, b),
        _ => false,
    }
}

fn start(s: &Segment) -> Point {
    match *s {
        Segment::Line { from, .. } => from,
        Segment::Arc { center, .. } => center,
    }
}

fn filled(c: &Contour) -> Ink {
    Ink::Area(start(&c.segments[0]), area(c))
}

/// Every drawing and all copper but the pads and vias, with the name of its layer.
fn ink(out: &ReadOutcome) -> Vec<(String, Ink)> {
    let graphics = out.board.graphics.iter().map(|g| match g {
        Graphic::Line {
            layer,
            from,
            to,
            width,
            ..
        } => (*layer, Ink::Line(*from, *to, *width)),
        Graphic::Arc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => (
            *layer,
            Ink::Arc(*center, *radius, *start_deg, *end_deg, *width),
        ),
        Graphic::Path {
            layer,
            contour,
            width,
            ..
        } => {
            let Some(Segment::Line { to, .. }) = contour.segments.last() else {
                panic!("a curve without an end: {contour:?}");
            };
            let ends = Ink::Curve(start(&contour.segments[0]), *to, *width);
            (*layer, ends)
        }
        Graphic::Area { layer, contour, .. } => (*layer, filled(contour)),
    });
    let copper = out.board.copper.iter().filter_map(|c| match c {
        CopperItem::Track {
            layer,
            from,
            to,
            width,
            ..
        } => Some((*layer, Ink::Line(*from, *to, *width))),
        CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => Some((
            *layer,
            Ink::Arc(*center, *radius, *start_deg, *end_deg, *width),
        )),
        CopperItem::Region { layer, contour, .. } => Some((*layer, filled(contour))),
        _ => None,
    });
    graphics
        .chain(copper)
        .map(|(l, i)| (layer(out, l).to_string(), i))
        .collect()
}

fn ring(points: &[Point]) -> Vec<Ink> {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| Ink::Line(*a, *b, 0.1))
        .collect()
}

/// What KiCad draws in the field whose middle is (x, y).
fn drawn(kind: &str, fill: bool, x: f64, y: f64) -> Vec<Ink> {
    match (kind, fill) {
        ("line", _) => vec![Ink::Line(p(x - 1.0, y), p(x + 1.0, y), 0.1)],
        ("arc", _) => vec![Ink::Arc(p(x, y + 0.5), 1.0, 0.0, 180.0, 0.1)],
        ("curve", _) => vec![Ink::Curve(p(x - 1.0, y + 0.5), p(x + 1.0, y - 0.5), 0.1)],
        ("circle", false) => vec![Ink::Arc(p(x, y), 1.0, 0.0, 0.0, 0.1)],
        ("circle", true) => vec![Ink::Area(p(x, y), PI)],
        ("rect", false) => ring(&[
            p(x - 1.0, y - 0.75),
            p(x + 1.0, y - 0.75),
            p(x + 1.0, y + 0.75),
            p(x - 1.0, y + 0.75),
        ]),
        ("rect", true) => vec![Ink::Area(p(x, y), 3.0)],
        ("poly", false) => ring(&[p(x - 1.0, y + 1.0), p(x + 1.0, y + 1.0), p(x, y - 1.0)]),
        ("poly", true) => vec![Ink::Area(p(x, y), 2.0)],
        other => panic!("{other:?}"),
    }
}

/// The area of the openings that a drawing makes, each piece counted by itself. `None` for a curve.
fn opened(kind: &str, fill: bool) -> Option<f64> {
    let dot = PI * 0.05 * 0.05;
    Some(match (kind, fill) {
        ("line", _) => 2.0 * 0.1 + dot,
        ("arc", _) => PI * 0.1 + dot,
        ("circle", false) => 2.0 * PI * 0.1,
        ("circle", true) => PI,
        ("rect", false) => 7.0 * 0.1 + 4.0 * dot,
        ("rect", true) => 3.0,
        ("poly", false) => (2.0 + 2.0 * 5.0_f64.sqrt()) * 0.1 + 3.0 * dot,
        ("poly", true) => 2.0,
        _ => return None,
    })
}

fn within(at: Point, x: f64, y: f64) -> bool {
    let middle = p(x, y);
    (at.x - middle.x).abs() < 1.2 && (at.y - middle.y).abs() < 1.2
}

/// Checks the one drawing of a field, on a layer that is neither a mask nor the outline.
fn check_field(all: &[(String, Ink)], name: &str, (kind, fill): (&str, bool), x: f64, y: f64) {
    let mut got: Vec<Ink> = all
        .iter()
        .filter(|(layer, ink)| layer == name && within(ink.place(), x, y))
        .map(|(_, ink)| *ink)
        .collect();
    let want = drawn(kind, fill, x, y);
    assert_eq!(got.len(), want.len(), "{name} {kind} {fill} {x}: {got:?}");
    for w in want {
        let at = got
            .iter()
            .position(|g| alike(*g, w))
            .unwrap_or_else(|| panic!("{name} {kind} {fill} {x}: {w:?} is not in {got:?}"));
        got.swap_remove(at);
    }
}

/// The column and row of a field, as the place of its middle.
fn field(column: usize, row: usize) -> (f64, f64) {
    (4.0 + 3.0 * column as f64, 4.0 + 3.0 * row as f64)
}

#[test]
fn every_kind_and_fill_is_read_as_kicad_loads_it_on_every_layer() {
    for board in [WRITTEN, SAVED] {
        let all = ink(&design(board));
        for (row, name) in LAYERS.iter().enumerate() {
            if name.ends_with(".Mask") || *name == "Edge.Cuts" {
                continue;
            }
            for (column, what) in COLUMNS.iter().enumerate() {
                let (x, y) = field(column, row);
                for place in PLACES {
                    check_field(&all, name, *what, x + place, y);
                }
            }
        }
    }
}

/// The other inner copper layers and the other layers of the designer hold one drawing each.
#[test]
fn every_inner_and_user_layer_is_read_as_kicad_loads_it() {
    let inner = (2..=30).map(|i| format!("In{i}.Cu"));
    let names: Vec<String> = inner.chain((2..=45).map(|i| format!("User.{i}"))).collect();
    assert_eq!(names.len(), 73);
    for board in [WRITTEN, SAVED] {
        let all = ink(&design(board));
        for (i, name) in names.iter().enumerate() {
            let (x, y) = field(i % 17, 23 + i / 17);
            for place in PLACES {
                check_field(&all, name, COLUMNS[i % 17], x + place, y);
            }
            // And nothing else.
            let (kind, fill) = COLUMNS[i % 17];
            let count = all.iter().filter(|(layer, _)| layer == name).count();
            assert_eq!(count, 2 * drawn(kind, fill, x, y).len(), "{name}");
        }
    }
}

/// A width in no `stroke`, no width at all, a dashed line, and `(fill solid)`.
#[test]
fn every_way_to_state_no_width_is_read_as_kicad_loads_it() {
    for board in [WRITTEN, SAVED] {
        let out = design(board);
        let all = ink(&out);
        for (column, what) in FORMS.iter().enumerate() {
            let (x, y) = field(column, 22);
            for place in PLACES {
                check_field(&all, "F.SilkS", *what, x + place, y);
            }
        }
        // Two dashed lines, on the board and in the footprint.
        let styles: Vec<_> = out.board.appearance.line_styles.values().collect();
        assert_eq!(styles, [&LineStyle::Dashed; 4]);
    }
}

#[test]
fn every_mask_drawing_opens_what_kicad_plots() {
    for board in [WRITTEN, SAVED] {
        let out = design(board);
        for (row, side) in [(5, board_model::Side::Top), (6, board_model::Side::Bottom)] {
            for (column, (kind, fill)) in COLUMNS.iter().enumerate() {
                let (x, y) = field(column, row);
                for place in PLACES {
                    let got: Vec<f64> = out
                        .board
                        .mask_openings
                        .iter()
                        .filter(|o| o.side == side)
                        .filter(|o| within(start(&o.contour.segments[0]), x + place, y))
                        .map(|o| area(&o.contour) - o.holes.iter().map(area).sum::<f64>())
                        .collect();
                    let sum: f64 = got.iter().sum();
                    match opened(kind, *fill) {
                        Some(want) => {
                            assert!(near(sum, want), "{side:?} {kind} {fill} {x}: {sum} {want}")
                        }
                        None => assert!(!got.is_empty(), "{side:?} {kind} {x}"),
                    }
                }
            }
        }
        assert!(!said(&out, "of zero width on the"));
    }
}

/// All that KiCad draws on Edge.Cuts is 0.1 wide or has no width, so the outline has one width. The
/// 24 closed shapes cut the board.
#[test]
fn the_outline_has_one_width_and_every_closed_shape_cuts_it() {
    for board in [WRITTEN, SAVED] {
        let out = design(board);
        assert_eq!(out.board.outline_width, Some(0.1));
        assert!(out.board.outline_segment_widths.is_empty());
        let outline = &out.board.outline;
        check_corners(
            &outline.outer,
            &[p(0.0, 0.0), p(112.0, 0.0), p(112.0, 108.0), p(0.0, 108.0)],
        );
        assert_eq!(outline.cutouts.len(), 24);
        let cut: f64 = outline.cutouts.iter().map(area).sum();
        assert!((cut - 8.0 * (PI + 3.0 + 2.0)).abs() < 0.01, "{cut}");
    }
}

/// KiCad keeps the width 0 of a text box's border and of a table's lines, and draws neither.
#[test]
fn borders_without_a_width_are_not_drawn() {
    for board in [WRITTEN, SAVED] {
        let out = design(board);
        // The text boxes lie from Y = 89 to 93, and the tables from 98 to 104.
        let low = |at: Point| at.y < -188.0;
        assert!(!ink(&out).iter().any(|(_, ink)| low(ink.place())));
        for message in [
            "10 text box border(s) of zero width omitted: KiCad plots nothing for them",
            "60 table border segment(s) of zero width omitted: KiCad plots nothing you can see for them",
        ] {
            let note = out.notes.iter().find(|n| n.message == message);
            let note = note.unwrap_or_else(|| panic!("no note: {message}: {:?}", out.notes));
            assert_eq!(note.severity, Severity::Info);
        }
        // Their letters stay.
        let letters = out.board.texts.iter().filter(|t| t.content == "H");
        assert_eq!(letters.count(), 10 + 5 * 4);
    }
}
