//! The outline of each test board, against the numbers in its README.txt (0.001 mm), and the
//! reader's refusals and notes on small hand-made files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Contour, Detection, InputFormat, Point, ReadError, ReadOutcome, Segment};
use easyeda::EasyEda;

fn board(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards")
            .join(name)
            .join(format!("{name}.json")),
    )
    .unwrap()
}

fn read(name: &str) -> ReadOutcome {
    EasyEda.read(&board(name)).unwrap()
}

/// Points along every segment, fine enough to find the box to well under 0.001 mm.
fn samples(c: &Contour) -> Vec<Point> {
    let mut out = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                out.push(from);
                out.push(to);
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap();
                for k in 0..=20_000 {
                    let a = (start_deg + sweep * f64::from(k) / 20_000.0).to_radians();
                    out.push(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    out
}

fn bbox(c: &Contour) -> [f64; 4] {
    let p = samples(c);
    let min = |f: fn(&Point) -> f64| p.iter().map(f).fold(f64::MAX, f64::min);
    let max = |f: fn(&Point) -> f64| p.iter().map(f).fold(f64::MIN, f64::max);
    [min(|p| p.x), min(|p| p.y), max(|p| p.x), max(|p| p.y)]
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.001, "{a} vs {b}");
}

/// Every segment starts where the one before it ended.
fn assert_closed(c: &Contour) {
    let end = |s: &Segment| match *s {
        Segment::Line { to, .. } => to,
        Segment::Arc {
            center,
            radius,
            end_deg,
            ..
        } => Point {
            x: center.x + radius * end_deg.to_radians().cos(),
            y: center.y + radius * end_deg.to_radians().sin(),
        },
    };
    let start = |s: &Segment| match *s {
        Segment::Line { from, .. } => from,
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => Point {
            x: center.x + radius * start_deg.to_radians().cos(),
            y: center.y + radius * start_deg.to_radians().sin(),
        },
    };
    let n = c.segments.len();
    for i in 0..n {
        let (e, s) = (end(&c.segments[i]), start(&c.segments[(i + 1) % n]));
        assert!((e.x - s.x).hypot(e.y - s.y) < 1e-6, "joint {i}");
    }
}

#[test]
fn bourns_outline_is_the_readme_rectangle() {
    let out = read("bourns-rc-filter");
    assert!(out.board.outline.cutouts.is_empty());
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert_closed(&out.board.outline.outer);
    let b = bbox(&out.board.outline.outer);
    // The README's Gerber numbers.
    close(b[0], -1.02336);
    close(b[2], 8.62863);
    close(b[1], -24.37155);
    close(b[3], 1.53644);
    close(b[2] - b[0], 9.652);
    close(b[3] - b[1], 25.908);
}

#[test]
fn hitbox_outline_is_four_lines_and_four_round_corners() {
    let out = read("hitbox-controller");
    let outer = &out.board.outline.outer;
    assert!(out.board.outline.cutouts.is_empty());
    assert_eq!(outer.segments.len(), 8);
    assert_closed(outer);
    let arcs: Vec<&Segment> = outer
        .segments
        .iter()
        .filter(|s| matches!(s, Segment::Arc { .. }))
        .collect();
    assert_eq!(arcs.len(), 4);
    for a in arcs {
        let Segment::Arc { radius, .. } = a else {
            unreachable!()
        };
        close(*radius, 7.5);
        close(a.sweep_deg().unwrap().abs(), 90.0);
    }
    let b = bbox(outer);
    close(b[2] - b[0], 206.502);
    close(b[3] - b[1], 124.46);
    // The file's lines run from x 3613.4725 and y 3178.5275 (units of 0.254 mm) around the
    // head's origin 4020, 3448; the file's Y runs downward.
    close(b[0], (3613.4725 - 4020.0) * 0.254);
    close(b[2], (4426.4725 - 4020.0) * 0.254);
    close(b[1], (3448.0 - 3668.5275) * 0.254);
    close(b[3], (3448.0 - 3178.5275) * 0.254);
}

#[test]
fn scsi_outline_matches_the_gerber_numbers_and_joins_the_gaps() {
    let out = read("scsi-terminator");
    let outer = &out.board.outline.outer;
    assert_eq!(outer.segments.len(), 8);
    assert_closed(outer);
    let b = bbox(outer);
    close(b[0], 0.0);
    close(b[1], 0.0);
    close(b[2], 76.61148);
    close(b[3], 13.76934);
    for s in &outer.segments {
        if let Segment::Arc { radius, .. } = s {
            close(*radius, 1.016);
        }
    }
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("miss each other")));
}

#[test]
fn the_outline_runs_counter_clockwise() {
    for name in ["bourns-rc-filter", "hitbox-controller", "scsi-terminator"] {
        let out = read(name);
        let p = samples(&out.board.outline.outer);
        let twice: f64 = p
            .iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum();
        assert!(twice > 0.0, "{name}");
    }
}

#[test]
fn what_is_not_read_is_counted() {
    for name in ["bourns-rc-filter", "hitbox-controller", "scsi-terminator"] {
        let out = read(name);
        let dropped = out
            .notes
            .iter()
            .find(|n| n.message.contains("records other than outline"))
            .unwrap();
        assert!(
            dropped.message.contains("LIB"),
            "{name}: {}",
            dropped.message
        );
    }
}

#[test]
fn the_boards_are_detected_by_content() {
    for name in ["bourns-rc-filter", "hitbox-controller", "scsi-terminator"] {
        let bytes = board(name);
        let head = &bytes[..4096.min(bytes.len())];
        assert_eq!(EasyEda.detect(head, None), Detection::Yes, "{name}");
    }
    // Other JSON files (expected values, package manifests) are not claimed by name.
    assert_eq!(EasyEda.detect(b"[1,2]", Some("json")), Detection::No);
    assert_eq!(EasyEda.detect(b"{\"a\": 1}", Some("json")), Detection::No);
    assert_eq!(EasyEda.detect(b"[1,2]", Some("txt")), Detection::No);
}

fn doc(shapes: &[&str]) -> Vec<u8> {
    let list: Vec<String> = shapes.iter().map(|s| format!("{s:?}")).collect();
    format!(
        r#"{{"head":{{"docType":"3","editorVersion":"6.4.25","x":100,"y":200}},"shape":[{}]}}"#,
        list.join(",")
    )
    .into_bytes()
}

const SQUARE: [&str; 4] = [
    "TRACK~1~10~~100 200 140 200",
    "TRACK~1~10~~140 200 140 160",
    "TRACK~1~10~~140 160 100 160",
    "TRACK~1~10~~100 160 100 200",
];

#[test]
fn a_hand_made_square_is_ten_point_one_six_millimeters() {
    let out = EasyEda.read(&doc(&SQUARE)).unwrap();
    let b = bbox(&out.board.outline.outer);
    close(b[0], 0.0);
    close(b[1], 0.0);
    close(b[2], 10.16);
    close(b[3], 10.16);
}

#[test]
fn pieces_in_any_order_and_direction_still_join() {
    let out = EasyEda
        .read(&doc(&[
            SQUARE[2],
            SQUARE[0],
            "TRACK~1~10~~100 200 100 160",
            SQUARE[1],
        ]))
        .unwrap();
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert_closed(&out.board.outline.outer);
}

#[test]
fn a_second_closed_loop_inside_is_a_cutout_with_a_warning() {
    let mut shapes = SQUARE.to_vec();
    shapes.push("TRACK~1~10~~110 190 120 190 120 180 110 180 110 190");
    let out = EasyEda.read(&doc(&shapes)).unwrap();
    assert_eq!(out.board.outline.cutouts.len(), 1);
    let b = bbox(&out.board.outline.cutouts[0]);
    close(b[2] - b[0], 2.54);
    assert!(out.notes.iter().any(|n| n.message.contains("cutouts")));
}

#[test]
fn an_open_outline_is_refused() {
    let err = EasyEda.read(&doc(&SQUARE[..3])).unwrap_err();
    assert!(matches!(err, ReadError::Invalid(m) if m.contains("not closed")));
}

#[test]
fn a_file_without_an_outline_is_refused() {
    let err = EasyEda
        .read(&doc(&["TRACK~1~1~~100 200 140 200"]))
        .unwrap_err();
    assert!(matches!(err, ReadError::Invalid(m) if m.contains("no outline")));
}

#[test]
fn hostile_input_comes_back_as_an_error() {
    for bytes in [
        &b""[..],
        b"{",
        b"[]",
        b"{\"head\":1}",
        b"{\"head\":{\"docType\":\"1\"}}",
        b"{\"head\":{\"docType\":\"3\",\"x\":\"a\",\"y\":1},\"shape\":[]}",
        b"{\"head\":{\"docType\":\"3\",\"x\":1e300,\"y\":1},\"shape\":[]}",
    ] {
        assert!(EasyEda.read(bytes).is_err());
    }
    for bad in [
        "TRACK~1~10~~1 2 3",
        "TRACK~1~10~~1 2 nan 4",
        "ARC~1~10~~M 1 2 L 3 4",
        "ARC~1~10~~M 1 2 A 3 4 0 0 0 5 6",
        "ARC~1~10~~M 1 2 A 3 3 0 2 0 5 6",
        "ARC~1~10~~M 1 2 A 3 3 0 0 0 1 2",
        "TRACK",
    ] {
        assert!(EasyEda.read(&doc(&[bad])).is_err(), "{bad}");
    }
}

#[test]
fn circles_on_the_outline_layer_are_counted_not_read() {
    let mut shapes = SQUARE.to_vec();
    shapes.push("CIRCLE~120~180~5~1~10~gge1~0");
    let out = EasyEda.read(&doc(&shapes)).unwrap();
    assert!(out.notes.iter().any(|n| n.message.contains("1 circles")));
}
