//! Board outline and thickness, against numbers from the test boards' own files (see each
//! board's README.txt for where they come from). Tolerance 0.001 mm.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Contour, InputFormat, Point, ReadError, Segment, Severity};
use easyeda::EasyEda;

const TOLERANCE: f64 = 0.001;

fn board_bytes(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/boards/{name}/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

/// The box around the contour: line ends and every arc sampled each tenth of a degree.
fn extent(contour: &Contour) -> (f64, f64, f64, f64) {
    let mut points: Vec<Point> = Vec::new();
    for segment in &contour.segments {
        match segment {
            Segment::Line { from, to } => points.extend([*from, *to]),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = segment.sweep_deg().unwrap();
                for i in 0..=3600 {
                    let a = (start_deg + sweep * f64::from(i) / 3600.0).to_radians();
                    points.push(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    let min = |f: fn(&Point) -> f64| points.iter().map(f).fold(f64::MAX, f64::min);
    let max = |f: fn(&Point) -> f64| points.iter().map(f).fold(f64::MIN, f64::max);
    (min(|p| p.x), max(|p| p.x), min(|p| p.y), max(|p| p.y))
}

/// Every segment starts where the one before ends, and the last ends where the first starts.
fn assert_closed(contour: &Contour) {
    let ends: Vec<(Point, Point)> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, to } => (*from, *to),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let at = |d: f64| Point {
                    x: center.x + radius * d.to_radians().cos(),
                    y: center.y + radius * d.to_radians().sin(),
                };
                (at(*start_deg), at(*end_deg))
            }
        })
        .collect();
    for (i, (_, end)) in ends.iter().enumerate() {
        let next = ends[(i + 1) % ends.len()].0;
        assert!(
            (end.x - next.x).hypot(end.y - next.y) <= 1e-6,
            "gap after segment {i}: {end:?} to {next:?}"
        );
    }
}

fn arcs(contour: &Contour) -> Vec<(Point, f64, bool)> {
    contour
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc {
                center,
                radius,
                clockwise,
                ..
            } => Some((*center, *radius, *clockwise)),
            Segment::Line { .. } => None,
        })
        .collect()
}

fn has_note(notes: &[board_model::Note], severity: Severity, text: &str) -> bool {
    notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

#[test]
fn bourns_outline_is_the_rectangle_the_gerber_export_has() {
    let out = EasyEda.read(&board_bytes("bourns-rc-filter")).unwrap();
    let outline = &out.board.outline;
    assert!(outline.cutouts.is_empty());
    assert_eq!(outline.outer.segments.len(), 4);
    assert_closed(&outline.outer);
    // The project's Gerber_BoardOutlineLayer.GKO (first board of its panel): X -1.02336 to
    // 8.62863, Y -24.37155 to 1.53644 mm. The file: one line on layer 10 through (593.75, 333),
    // (593.75, 435), (555.75, 435), (555.75, 333), with the origin at (559.779, 339.049).
    let (x0, x1, y0, y1) = extent(&outline.outer);
    assert!(near(x0, -1.02336) && near(x1, 8.62863), "{x0} {x1}");
    assert!(near(y0, -24.37155) && near(y1, 1.53644), "{y0} {y1}");
}

#[test]
fn scsi_outline_matches_the_gerber_export_and_its_corner_arcs() {
    let out = EasyEda.read(&board_bytes("scsi-terminator")).unwrap();
    let outline = &out.board.outline;
    assert!(outline.cutouts.is_empty());
    assert!(
        outline.outer.segments.len() >= 8,
        "4 lines, 4 arcs, and bridges"
    );
    assert_closed(&outline.outer);
    // Gerber_BoardOutline.GKO: X 0 to 76.61148 and Y 0 to 13.76934 mm.
    let (x0, x1, y0, y1) = extent(&outline.outer);
    assert!(near(x0, 0.0) && near(x1, 76.61148), "{x0} {x1}");
    assert!(near(y0, 0.0) && near(y1, 13.76934), "{y0} {y1}");
    // The file's four arcs have radius 4 units = 1.016 mm. The centers are the file's own
    // points (4024, 3595.5), (4317.62, 3595.5), (4317.62, 3549.29), (4024, 3549.7898) with the
    // origin at (4020, 3599.5). The outline runs counter-clockwise, so convex corners are too.
    let mut found = arcs(&outline.outer);
    found.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
    let expected = [
        (1.016, 1.016),
        (1.016, 12.62639),
        (75.59548, 1.016),
        (75.59548, 12.75334),
    ];
    assert_eq!(found.len(), 4);
    for ((center, radius, clockwise), (x, y)) in found.iter().zip(expected) {
        assert!(near(center.x, x) && near(center.y, y), "{center:?}");
        assert!(near(*radius, 1.016), "{radius}");
        assert!(!clockwise);
    }
    // The pieces miss each other by up to 0.03 mm in the file; the reader says it bridged them.
    assert!(has_note(
        &out.notes,
        Severity::Info,
        "closed with straight lines"
    ));
}

#[test]
fn hitbox_outline_has_four_rounded_corners_of_seven_and_a_half_millimeters() {
    let out = EasyEda.read(&board_bytes("hitbox-controller")).unwrap();
    let outline = &out.board.outline;
    assert!(outline.cutouts.is_empty());
    assert_eq!(outline.outer.segments.len(), 8);
    assert_closed(&outline.outer);
    // The file's lines run from x 3613.4725 to 4426.4725 and y 3178.5275 to 3668.5275, with the
    // origin at (4020, 3448): X -103.257985 to 103.244015, Y -56.013985 to 68.446015 mm.
    let (x0, x1, y0, y1) = extent(&outline.outer);
    assert!(near(x0, -103.257985) && near(x1, 103.244015), "{x0} {x1}");
    assert!(near(y0, -56.013985) && near(y1, 68.446015), "{y0} {y1}");
    // Each arc has radius 29.5275 units = 7.499985 mm; the centers are the file's points
    // (4396.945, 3208.055), (4396.945, 3639), (3643, 3639) and (3643, 3208.055).
    let mut found = arcs(&outline.outer);
    found.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
    let expected = [
        (-95.758, -48.514),
        (-95.758, 60.94603),
        (95.74403, -48.514),
        (95.74403, 60.94603),
    ];
    assert_eq!(found.len(), 4);
    for ((center, radius, clockwise), (x, y)) in found.iter().zip(expected) {
        assert!(near(center.x, x) && near(center.y, y), "{center:?}");
        assert!(near(*radius, 7.5), "{radius}");
        assert!(!clockwise);
    }
}

#[test]
fn no_board_states_a_thickness_and_the_reader_says_so() {
    for name in ["bourns-rc-filter", "scsi-terminator", "hitbox-controller"] {
        let out = EasyEda.read(&board_bytes(name)).unwrap();
        assert_eq!(out.board.thickness, None, "{name}");
        assert!(
            has_note(&out.notes, Severity::Info, "no board thickness"),
            "{name}"
        );
    }
}

#[test]
fn everything_but_the_outline_is_counted_in_a_note() {
    // bourns-rc-filter.json holds 34 TRACK (one is the outline), 36 VIA and 25 LIB shapes.
    let out = EasyEda.read(&board_bytes("bourns-rc-filter")).unwrap();
    for text in ["33 TRACK", "36 VIA", "25 LIB"] {
        assert!(has_note(&out.notes, Severity::Dropped, text), "{text}");
    }
}

#[test]
fn only_a_board_document_is_detected() {
    let bytes = board_bytes("hitbox-controller");
    assert_eq!(
        EasyEda.detect(&bytes[..4096], Some("json")),
        board_model::Detection::Yes
    );
    assert_eq!(
        EasyEda.detect(b"{\"head\":{\"docType\":\"1\"}}", Some("json")),
        board_model::Detection::No
    );
    assert_eq!(
        EasyEda.detect(b"[{\"type\":\"pcb_board\"}]", Some("json")),
        board_model::Detection::No
    );
}

fn document(doc_type: &str, shapes: &[&str]) -> Vec<u8> {
    let list: Vec<String> = shapes.iter().map(|s| format!("\"{s}\"")).collect();
    format!(
        "{{\"head\":{{\"docType\":\"{doc_type}\",\"x\":\"100\",\"y\":\"200\"}},\
         \"layers\":[\"10~BoardOutline~#FF00FF~true~false~true~\"],\"shape\":[{}]}}",
        list.join(",")
    )
    .into_bytes()
}

#[test]
fn a_schematic_is_refused() {
    let err = EasyEda.read(&document("1", &[])).unwrap_err();
    assert!(matches!(err, ReadError::Invalid(_)), "{err}");
}

#[test]
fn a_board_without_an_outline_is_refused() {
    let err = EasyEda
        .read(&document("3", &["TRACK~1~1~~0 0 10 0~a~0"]))
        .unwrap_err();
    assert!(matches!(err, ReadError::Invalid(_)), "{err}");
}

#[test]
fn a_circle_inside_the_outline_is_a_cutout_and_an_open_chain_is_noted() {
    // Layouts as in the test boards: TRACK~width~layer~net~points, CIRCLE~cx~cy~r~width~layer.
    let out = EasyEda
        .read(&document(
            "3",
            &[
                "TRACK~1~10~~100 200 140 200 140 160 100 160 100 200~a~0",
                "CIRCLE~110~190~5~1~10~b~0",
                "TRACK~1~10~~500 500 600 500~c~0",
            ],
        ))
        .unwrap();
    let outline = &out.board.outline;
    assert_eq!(outline.cutouts.len(), 1);
    // 40 x 40 units of 0.254 mm: 10.16 mm; the circle has radius 1.27 mm, centered 2.54 mm in.
    let (x0, x1, y0, y1) = extent(&outline.outer);
    assert!(near(x0, 0.0) && near(x1, 10.16) && near(y0, 0.0) && near(y1, 10.16));
    let (cx0, cx1, cy0, cy1) = extent(&outline.cutouts[0]);
    assert!(near(cx0, 1.27) && near(cx1, 3.81) && near(cy0, 1.27) && near(cy1, 3.81));
    assert!(has_note(&out.notes, Severity::Dropped, "do not close"));
}

#[test]
fn damaged_or_hostile_input_is_an_error_not_a_crash() {
    for bytes in [
        &b""[..],
        b"{",
        b"[]",
        b"{\"head\":{\"docType\":\"3\"}}",
        b"{\"head\":{\"docType\":\"3\",\"x\":\"a\",\"y\":1},\"shape\":[]}",
        b"{\"head\":{\"docType\":\"3\",\"x\":0,\"y\":0},\"shape\":[1,null,\"ARC~1~10~~M 1 A\"]}",
    ] {
        assert!(EasyEda.read(bytes).is_err());
    }
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    assert!(EasyEda.read(deep.as_bytes()).is_err());
}
