//! `k10-zero-strokes`: drawings and tracks without a width, without a length, and without both.
//! KiCad gives a drawing without a width 0.1 when it saves, and keeps the 0 of a track.
use super::*;
use board_model::{Graphic, Severity, Side};

const BOARD: &[u8] = include_bytes!("../boards/k10-zero-strokes.kicad_pcb");

#[derive(Clone, Copy, Debug)]
enum Stroke {
    Line(Point, Point, f64),
    /// Center, radius, start, end, and width.
    Arc(Point, f64, f64, f64, f64),
}

fn same_stroke(a: Stroke, b: Stroke) -> bool {
    let turn = |x: f64, y: f64| {
        let off = (x - y).rem_euclid(360.0);
        off.min(360.0 - off) <= TOLERANCE
    };
    match (a, b) {
        (Stroke::Line(a, b, w), Stroke::Line(c, d, v)) => {
            near(w, v) && (same(a, c) && same(b, d) || same(a, d) && same(b, c))
        }
        (Stroke::Arc(c, r, a, b, w), Stroke::Arc(d, s, e, f, v)) => {
            same(c, d) && near(r, s) && turn(a, e) && turn(b, f) && near(w, v)
        }
        _ => false,
    }
}

fn check(name: &str, mut got: Vec<Stroke>, want: &[Stroke]) {
    assert_eq!(got.len(), want.len(), "{name}: {got:?}");
    for w in want {
        let at = got
            .iter()
            .position(|g| same_stroke(*g, *w))
            .unwrap_or_else(|| panic!("{name}: {w:?} is not in {got:?}"));
        got.swap_remove(at);
    }
}

/// The line, the dots, the quarter circle, and the arc of one point of a row.
fn row(y: f64, width: f64) -> Vec<Stroke> {
    vec![
        Stroke::Line(p(4.0, y), p(8.0, y), width),
        Stroke::Line(p(12.0, y), p(12.0, y), 0.4),
        Stroke::Line(p(16.0, y), p(16.0, y), width),
        Stroke::Arc(p(22.0, y + 1.0), 2.0, 0.0, 90.0, width),
        Stroke::Line(p(28.0, y), p(28.0, y), 0.4),
    ]
}

/// A row of drawings: also the circle and the four sides of the rectangle.
fn drawings(y: f64) -> Vec<Stroke> {
    let mut want = row(y, 0.1);
    want.push(Stroke::Arc(p(34.0, y), 1.5, 0.0, 0.0, 0.1));
    let ring = [
        p(40.0, y - 1.0),
        p(44.0, y - 1.0),
        p(44.0, y + 1.0),
        p(40.0, y + 1.0),
    ];
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        want.push(Stroke::Line(*a, *b, 0.1));
    }
    want
}

fn copper(out: &ReadOutcome, name: &str, of: Option<&str>) -> Vec<Stroke> {
    out.board
        .copper
        .iter()
        .filter(|c| c.net() == of)
        .filter_map(|c| match c {
            CopperItem::Track {
                layer: l,
                from,
                to,
                width,
                ..
            } if layer(out, *l) == name => Some(Stroke::Line(*from, *to, *width)),
            CopperItem::TrackArc {
                layer: l,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } if layer(out, *l) == name => {
                Some(Stroke::Arc(*center, *radius, *start_deg, *end_deg, *width))
            }
            _ => None,
        })
        .collect()
}

fn graphics(out: &ReadOutcome, name: &str) -> Vec<Stroke> {
    out.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                layer: l,
                from,
                to,
                width,
                ..
            } if layer(out, *l) == name => Some(Stroke::Line(*from, *to, *width)),
            Graphic::Arc {
                layer: l,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } if layer(out, *l) == name => {
                Some(Stroke::Arc(*center, *radius, *start_deg, *end_deg, *width))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn drawings_are_read_as_kicad_saved_them() {
    let out = design(BOARD);
    check("F.Cu", copper(&out, "F.Cu", None), &drawings(4.0));
    for (name, y) in [("F.SilkS", 8.0), ("F.Paste", 16.0), ("Cmts.User", 20.0)] {
        check(name, graphics(&out, name), &drawings(y));
    }
    assert_eq!(out.board.graphics.len(), 30);
}

#[test]
fn tracks_keep_a_width_and_a_length_of_zero() {
    let out = design(BOARD);
    check("F.Cu", copper(&out, "F.Cu", Some("A")), &row(32.0, 0.0));
    check("B.Cu", copper(&out, "B.Cu", Some("A")), &row(38.0, 0.0));
    assert_eq!(out.board.copper.len(), 20);
}

#[test]
fn mask_drawings_open_what_their_strokes_cover() {
    use std::f64::consts::PI;
    let out = design(BOARD);
    let mut got: Vec<f64> = out
        .board
        .mask_openings
        .iter()
        .map(|o| {
            assert_eq!(o.side, Side::Top);
            area(&o.contour) - o.holes.iter().map(area).sum::<f64>()
        })
        .collect();
    let (dot, big_dot) = (PI * 0.05 * 0.05, PI * 0.2 * 0.2);
    let band = |length: f64| length * 0.1 + dot;
    let mut want = vec![
        band(4.0),
        big_dot,
        dot,
        band(PI),
        big_dot,
        // The circle's band has no ends.
        2.0 * PI * 1.5 * 0.1,
        band(4.0),
        band(2.0),
        band(4.0),
        band(2.0),
    ];
    assert_eq!(got.len(), want.len());
    got.sort_by(f64::total_cmp);
    want.sort_by(f64::total_cmp);
    for (got, want) in got.iter().zip(&want) {
        assert!(near(*got, *want), "{got} {want}");
    }
}

#[test]
fn only_closed_shapes_cut_the_board() {
    let out = design(BOARD);
    let outline = &out.board.outline;
    check_corners(
        &outline.outer,
        &[p(0.0, 0.0), p(50.0, 0.0), p(50.0, 44.0), p(0.0, 44.0)],
    );
    let [a, b] = outline.cutouts.as_slice() else {
        panic!("{:?}", outline.cutouts);
    };
    let (circle, rectangle) = if a.segments.len() == 1 {
        (a, b)
    } else {
        (b, a)
    };
    assert!(matches!(
        circle.segments.as_slice(),
        [Segment::Arc { center, radius, .. }] if same(*center, p(34.0, 24.0)) && near(*radius, 1.5)
    ));
    check_corners(
        rectangle,
        &[p(40.0, 23.0), p(44.0, 23.0), p(44.0, 25.0), p(40.0, 25.0)],
    );
    assert!(near(out.board.outline_width.unwrap(), 0.1));
    let severity = |message: &str| {
        let note = out.notes.iter().find(|n| n.message == message);
        note.unwrap_or_else(|| panic!("no note: {message}"))
            .severity
    };
    assert_eq!(
        severity("2 chain(s) of Edge.Cuts lines that do not close were omitted from the outline"),
        Severity::Dropped
    );
    assert_eq!(
        severity("2 Edge.Cuts line(s) of no length were omitted: they cut nothing"),
        Severity::Info
    );
}
