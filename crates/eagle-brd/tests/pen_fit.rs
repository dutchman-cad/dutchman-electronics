#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{connectivity, CopperItem, InputFormat, ReadOutcome, Segment, Severity};
use eagle_brd::Eagle;
use geo::{Coord, Intersects, LineString, MultiPolygon, Polygon};

const BOARD: &str = include_str!("written-boards/pen-fit/narrow.brd");

fn read(xml: &str) -> ReadOutcome {
    Eagle.read(xml.as_bytes()).unwrap()
}

fn fill(out: &ReadOutcome) -> MultiPolygon<f64> {
    fn ring(contour: &board_model::Contour) -> LineString<f64> {
        let mut points = Vec::new();
        for segment in &contour.segments {
            if let Segment::Line { from, to } = segment {
                points.push((from.x, from.y));
                points.push((to.x, to.y));
            }
        }
        LineString::from(points)
    }
    MultiPolygon(
        out.board
            .copper
            .iter()
            .filter_map(|item| match item {
                CopperItem::Region {
                    contour,
                    holes,
                    net,
                    ..
                } if net.as_deref() == Some("GND") => Some(Polygon::new(
                    ring(contour),
                    holes.iter().map(ring).collect(),
                )),
                _ => None,
            })
            .collect(),
    )
}

fn covers(out: &ReadOutcome, x: f64, y: f64) -> bool {
    fill(out).intersects(&Coord { x, y })
}

fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn pen_keeps_only_the_neck_needed_to_join_the_pads() {
    let out = read(BOARD);
    assert!(covers(&out, 6.0, 4.0));
    assert!(covers(&out, 3.0, 4.0));
    assert!(covers(&out, 9.0, 4.0));
    assert!(out.notes.iter().any(|n| {
        n.severity == Severity::Warning
            && n.message.contains("preserve a connection through a neck")
    }));
    assert!(said(&out, "0.600000 mm fill pen does not fit"));
    let connectivity = connectivity::check(&out.board).0;
    assert!(connectivity.complete);
    assert_eq!(connectivity.nets["GND"], 1);
    assert!(out.board.pours.is_empty());
    assert!(said(&out, "a retained neck is narrower"));
}

#[test]
fn a_real_track_can_keep_the_connection_after_the_neck_is_gone() {
    let xml = BOARD.replace(
        "<contactref element=\"J1\"",
        "<wire x1=\"3\" y1=\"4\" x2=\"9\" y2=\"4\" width=\"0.1\" layer=\"1\"/><contactref element=\"J1\"",
    );
    let out = read(&xml);
    assert!(!covers(&out, 6.0, 4.0));
    assert!(!said(&out, "preserve a connection through a neck"));
    assert_eq!(connectivity::check(&out.board).0.nets["GND"], 1);
}

#[test]
fn a_small_pen_and_a_wide_neck_keep_the_connection() {
    for xml in [
        BOARD.replace("width=\"0.6\"", "width=\"0.1\""),
        BOARD.replace("3.8", "3.5").replace("4.2", "4.5"),
    ] {
        let out = read(&xml);
        assert!(covers(&out, 6.0, 4.0));
        assert!(!said(&out, "preserve a connection through a neck"));
    }
}

#[test]
fn every_readable_version_uses_the_pen_and_only_unmeasured_ones_get_info() {
    for version in ["6.4", "7.2.0", "8.0", "9.5.2", "9.7.0", "9"] {
        let out = read(&BOARD.replace("7.7.0", version));
        assert!(covers(&out, 6.0, 4.0), "{version}");
        assert!(said(&out, "preserve a connection through a neck"));
        assert!(out.notes.iter().any(|n| n.severity == Severity::Info
            && n.message
                .contains(&format!("unmeasured for saved Eagle version {version}"))));
    }
    for version in ["6.1", "6.6.0", "7.6.0", "7.7.0", "9.6.2"] {
        let out = read(&BOARD.replace("7.7.0", version));
        assert!(covers(&out, 6.0, 4.0), "{version}");
        assert!(!said(&out, "unmeasured for saved Eagle version"));
        assert!(said(&out, "preserve a connection through a neck"));
    }
}

#[test]
fn an_unobstructed_pour_keeps_its_outer_edge_and_exact_geometry() {
    let xml = BOARD
        .lines()
        .filter(|line| !line.starts_with("<rectangle"))
        .collect::<Vec<_>>()
        .join("\n");
    let measured = read(&xml);
    let previous = read(&xml.replace("7.7.0", "9.7.0"));
    assert_eq!(measured.board.copper, previous.board.copper);
    assert!(!said(&measured, "fill pen does not fit"));
    assert!(covers(&measured, 0.701, 4.0));
    assert!(!covers(&measured, 0.699, 4.0));
}

#[test]
fn retaining_a_neck_keeps_clearances_and_does_not_restore_a_remote_corner() {
    let xml = BOARD.replace(
        "</plain>",
        "<rectangle x1=\"0\" y1=\"6\" x2=\"4\" y2=\"8\" layer=\"1\"/></plain>",
    );
    let out = read(&xml);
    assert!(covers(&out, 6.0, 4.0));
    assert!(!covers(&out, 6.0, 3.89));
    assert!(!covers(&out, 6.0, 4.11));
    assert!(!covers(&out, 0.71, 5.89));
    assert!(covers(&out, 1.1, 5.5));
    assert!(said(&out, "preserve a connection through a neck"));
    let out = read(&xml.replace("orphans=\"yes\"", "orphans=\"no\""));
    assert!(covers(&out, 6.0, 4.0));
    assert_eq!(connectivity::check(&out.board).0.nets["GND"], 1);
}

#[test]
fn thermals_keep_the_disclosed_solid_fallback() {
    let out = read(&BOARD.replace("thermals=\"no\"", "thermals=\"yes\""));
    assert!(said(&out, "thermal reliefs were not drawn"));
    assert!(said(&out, "preserve a connection through a neck"));
}

#[test]
fn a_pad_whose_only_contact_is_the_neck_keeps_its_contact() {
    let xml = BOARD.replace("x=\"9\" y=\"4\"", "x=\"6\" y=\"4\"");
    let out = read(&xml);
    assert!(covers(&out, 6.0, 4.0));
    assert!(said(&out, "preserve a connection through a neck"));
    assert_eq!(connectivity::check(&out.board).0.nets["GND"], 1);
}

#[test]
fn a_conservative_clearance_must_not_cost_the_connection() {
    let xml = include_str!("written-boards/pen-fit/conservative.brd");
    let conservative = read(xml);
    let reference = read(&xml.replace("0.3mm", "0.1mm"));
    for out in [&conservative, &reference] {
        assert!(covers(out, 6.0, 4.0));
        let (found, _) = connectivity::check(&out.board);
        assert!(found.complete);
        assert_eq!(found.nets["GND"], 1);
    }
    assert!(said(&conservative, "preserve a connection through a neck"));
    assert!(!said(&reference, "preserve a connection through a neck"));
    assert!(!covers(&conservative, 6.0, 3.79));
    assert!(!covers(&conservative, 6.0, 4.21));
    assert!(conservative.board.pours.is_empty());
}

#[test]
fn another_pour_can_keep_the_connection_without_retaining_the_cut_neck() {
    let xml = BOARD.replace(
        "</signal>",
        "<polygon width=\"0.1\" layer=\"1\" isolate=\"0.1\" thermals=\"no\" orphans=\"yes\"><vertex x=\"2.5\" y=\"3.97\"/><vertex x=\"9.5\" y=\"3.97\"/><vertex x=\"9.5\" y=\"4.03\"/><vertex x=\"2.5\" y=\"4.03\"/></polygon></signal>",
    );
    let out = read(&xml);
    let (found, _) = connectivity::check(&out.board);
    assert!(found.complete);
    assert_eq!(found.nets["GND"], 1);
    assert!(covers(&out, 6.0, 4.0));
    assert!(!said(&out, "preserve a connection through a neck"));
}

#[test]
fn a_later_rank_cannot_occupy_a_neck_that_may_need_retaining() {
    let xml = BOARD.replace(
        "</signals>",
        "<signal name=\"OTHER\"><polygon width=\"0.1\" layer=\"1\" isolate=\"0.1\" rank=\"2\" thermals=\"no\" orphans=\"yes\"><vertex x=\"5.3\" y=\"3.95\"/><vertex x=\"6.7\" y=\"3.95\"/><vertex x=\"6.7\" y=\"4.05\"/><vertex x=\"5.3\" y=\"4.05\"/></polygon></signal></signals>",
    );
    let out = read(&xml);
    let (found, _) = connectivity::check(&out.board);
    assert!(found.complete);
    assert!(found.shorts.is_empty());
    assert_eq!(found.nets["GND"], 1);
    assert!(covers(&out, 6.0, 4.0));
}
