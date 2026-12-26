#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{connectivity, CopperItem, InputFormat, ReadOutcome, Segment, Severity};
use eagle_brd::Eagle;
use geo::{BooleanOps, Coord, Intersects, LineString, MultiPolygon, Polygon};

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
fn pen_removes_a_neck_and_reports_the_separated_pads() {
    let out = read(BOARD);
    assert!(!covers(&out, 6.0, 4.0));
    assert!(covers(&out, 3.0, 4.0));
    assert!(covers(&out, 9.0, 4.0));
    assert!(out.notes.iter().any(|n| {
        n.severity == Severity::Warning
            && n.message
                .contains("fitting the fill pen cuts off 1 part(s)")
    }));
    assert!(said(&out, "0.600000 mm fill pen does not fit"));
    let connectivity = connectivity::analyze(&out.board).unwrap();
    assert_eq!(connectivity.nets["GND"], 2);
    assert_eq!(out.board.pours.len(), 1);
    assert_eq!(out.board.pours[0].min_width, Some(0.6));
}

#[test]
fn a_real_track_can_keep_the_connection_after_the_neck_is_gone() {
    let xml = BOARD.replace(
        "<contactref element=\"J1\"",
        "<wire x1=\"3\" y1=\"4\" x2=\"9\" y2=\"4\" width=\"0.1\" layer=\"1\"/><contactref element=\"J1\"",
    );
    let out = read(&xml);
    assert!(!covers(&out, 6.0, 4.0));
    assert!(!said(&out, "fitting the fill pen cuts off"));
    assert_eq!(connectivity::analyze(&out.board).unwrap().nets["GND"], 1);
}

#[test]
fn a_small_pen_and_a_wide_neck_keep_the_connection() {
    for xml in [
        BOARD.replace("width=\"0.6\"", "width=\"0.1\""),
        BOARD.replace("3.8", "3.5").replace("4.2", "4.5"),
    ] {
        let out = read(&xml);
        assert!(covers(&out, 6.0, 4.0));
        assert!(!said(&out, "fitting the fill pen cuts off"));
    }
}

#[test]
fn unmeasured_versions_keep_the_previous_copper_and_name_the_gap() {
    for version in ["6.4", "6.6.0", "7.2.0", "8.0", "9.5.2", "9.7.0", "9"] {
        let out = read(&BOARD.replace("7.7.0", version));
        assert!(covers(&out, 6.0, 4.0), "{version}");
        assert!(said(
            &out,
            &format!("unmeasured for saved Eagle version {version}")
        ));
        assert!(!said(&out, "fitting the fill pen cuts off"));
    }
    for version in ["6.1", "7.6.0", "7.7.0", "9.6.2"] {
        let out = read(&BOARD.replace("7.7.0", version));
        assert!(!covers(&out, 6.0, 4.0), "{version}");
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
fn pen_fitting_never_adds_copper_to_clearances() {
    use geo::Area;
    let out = read(BOARD);
    let previous = read(&BOARD.replace("7.7.0", "9.7.0"));
    assert!(fill(&out).difference(&fill(&previous)).unsigned_area() < 0.000001);
    let out = read(&BOARD.replace("orphans=\"yes\"", "orphans=\"no\""));
    assert!(covers(&out, 3.0, 4.0) && covers(&out, 9.0, 4.0));
    assert!(said(&out, "fitting the fill pen cuts off"));
}

#[test]
fn thermals_keep_the_disclosed_solid_fallback() {
    let out = read(&BOARD.replace("thermals=\"no\"", "thermals=\"yes\""));
    assert!(said(&out, "thermal reliefs were not drawn"));
    assert!(said(&out, "fitting the fill pen cuts off"));
}

#[test]
fn a_pad_whose_only_contact_was_the_neck_is_reported() {
    let xml = BOARD.replace("x=\"9\" y=\"4\"", "x=\"6\" y=\"4\"");
    let out = read(&xml);
    assert!(!covers(&out, 6.0, 4.0));
    assert!(said(&out, "fitting the fill pen cuts off 1 part(s)"));
    assert_eq!(connectivity::analyze(&out.board).unwrap().nets["GND"], 2);
}
