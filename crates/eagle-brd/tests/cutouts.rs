#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Polygon cutouts, by the rule in "Polygon cutouts" of docs/eagle/format-notes.md. The boards are
//! small hand-made ones with numbers of our own.
use board_model::{Contour, CopperItem, InputFormat, ReadOutcome, Segment, Severity};
use eagle_brd::Eagle;

const PI: f64 = std::f64::consts::PI;

/// A square polygon from (`x`, `y`) with sides of `side`.
fn square(layer: u8, attributes: &str, (x, y): (f64, f64), side: f64) -> String {
    let (p, q) = (x + side, y + side);
    format!(
        r#"<polygon layer="{layer}" {attributes}><vertex x="{x}" y="{y}"/><vertex x="{p}" y="{y}"/><vertex x="{p}" y="{q}"/><vertex x="{x}" y="{q}"/></polygon>"#
    )
}

fn pour(layer: u8, at: (f64, f64), side: f64) -> String {
    square(
        layer,
        r#"width="0.2" orphans="yes" thermals="no""#,
        at,
        side,
    )
}

fn cutout(width: &str, at: (f64, f64), side: f64) -> String {
    square(1, &format!(r#"width="{width}" pour="cutout""#), at, side)
}

fn signal(name: &str, inner: &str) -> String {
    format!(r#"<signal name="{name}">{inner}</signal>"#)
}

fn xml(signals: &str) -> String {
    format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P"><smd name="1" x="0" y="0" dx="1" dy="1" layer="1"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="10"/></elements><signals>{signals}</signals></board></drawing></eagle>"#
    )
}

fn read(signals: &str) -> ReadOutcome {
    Eagle.read(xml(signals).as_bytes()).unwrap()
}

/// The pour of GND from (0, 0) to (20, 20) on layer 1, and these cutouts in another signal. The part
/// is outside the pour, because the pour would go around its pad.
fn cut_by(cutouts: &str) -> ReadOutcome {
    let signals = signal("GND", &pour(1, (0.0, 0.0), 20.0)) + &signal("CUT", cutouts);
    let board = xml(&signals).replace(
        r#"x="10" y="10"/></elements>"#,
        r#"x="-10" y="-10"/></elements>"#,
    );
    Eagle.read(board.as_bytes()).unwrap()
}

/// The area inside a contour of straight lines. An arc gives NaN, which fails every check.
fn inside(c: &Contour) -> f64 {
    c.segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            _ => f64::NAN,
        })
        .sum::<f64>()
        .abs()
}

/// The width and height of a contour of straight lines.
fn size(c: &Contour) -> (f64, f64) {
    let ends = c.segments.iter().filter_map(|s| match s {
        Segment::Line { from, .. } => Some(*from),
        _ => None,
    });
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for p in ends {
        low = (low.0.min(p.x), low.1.min(p.y));
        high = (high.0.max(p.x), high.1.max(p.y));
    }
    (high.0 - low.0, high.1 - low.1)
}

/// The filled area of one net on one layer, and the holes of that fill.
fn fill(out: &ReadOutcome, name: &str, on: usize) -> (f64, Vec<Contour>) {
    let mut total = 0.0;
    let mut found = Vec::new();
    for item in &out.board.copper {
        if let CopperItem::Region {
            layer,
            contour,
            holes,
            net,
        } = item
        {
            if *layer == on && net.as_deref() == Some(name) {
                total += inside(contour) - holes.iter().map(inside).sum::<f64>();
                found.extend(holes.iter().cloned());
            }
        }
    }
    (total, found)
}

fn said(out: &ReadOutcome, severity: Severity, words: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(words))
}

/// A square of `side` with its outline moved out by `by`.
fn grown(side: f64, by: f64) -> f64 {
    side * side + 4.0 * side * by + PI * by * by
}

#[test]
fn a_cutout_cuts_every_pour_on_its_layer_and_no_other_copper() {
    let gnd = pour(1, (0.0, 0.0), 20.0)
        + &pour(16, (0.0, 0.0), 20.0)
        + r#"<via x="9" y="9" drill="0.3" diameter="0.6" extent="1-16"/>"#
        + r#"<wire x1="9" y1="11" x2="11" y2="11" width="0.2" layer="1"/>"#
        + r#"<contactref element="U1" pad="1"/>"#;
    let cutouts = cutout("0.2", (8.0, 8.0), 4.0) + &cutout("0.2", (33.0, 3.0), 4.0);
    let out = read(
        &(signal("GND", &gnd)
            + &signal("VCC", &pour(1, (30.0, 0.0), 10.0))
            + &signal("CUT", &cutouts)),
    );
    let free = grown(4.0, 0.1);
    let (area, holes) = fill(&out, "GND", 0);
    assert!((area - (grown(20.0, 0.1) - free)).abs() < 0.001, "{area}");
    // The pad, the via, and the track are all inside the one free area.
    assert_eq!(holes.len(), 1);
    let (width, height) = size(&holes[0]);
    assert!((width - 4.2).abs() < 0.001 && (height - 4.2).abs() < 0.001);
    let (area, _) = fill(&out, "VCC", 0);
    assert!((area - (grown(10.0, 0.1) - free)).abs() < 0.001, "{area}");
    let (area, holes) = fill(&out, "GND", 1);
    assert!((area - grown(20.0, 0.1)).abs() < 0.001, "{area}");
    assert!(holes.is_empty());
    let count =
        |wanted: fn(&CopperItem) -> bool| out.board.copper.iter().filter(|c| wanted(c)).count();
    assert_eq!(count(|c| matches!(c, CopperItem::Pad { .. })), 1);
    assert_eq!(count(|c| matches!(c, CopperItem::Via { .. })), 1);
    assert_eq!(count(|c| matches!(c, CopperItem::Track { .. })), 1);
    assert!(!said(&out, Severity::Dropped, "cutout"), "{:?}", out.notes);
    assert!(said(
        &out,
        Severity::Info,
        "2 polygon cutout(s) have a line width"
    ));
}

#[test]
fn only_a_read_for_a_design_keeps_the_free_areas() {
    // Two cutouts that overlap make one area.
    let cutouts = cutout("0.2032", (4.0, 4.0), 4.0) + &cutout("0.2032", (6.0, 6.0), 4.0);
    let signals = signal("GND", &pour(1, (0.0, 0.0), 20.0)) + &signal("CUT", &cutouts);
    assert!(read(&signals).board.keepouts.is_empty());
    let out = eagle_brd::read_for_design(xml(&signals).as_bytes(), &Default::default()).unwrap();
    // The measured width needs no note.
    assert!(!said(&out, Severity::Info, "cutout(s) have a line width"));
    let [keepout] = out.board.keepouts.as_slice() else {
        panic!("{:?}", out.board.keepouts);
    };
    assert_eq!(keepout.layers, [0]);
    assert_eq!(keepout.pours, Some(true));
    for other in [keepout.tracks, keepout.vias, keepout.pads, keepout.parts] {
        assert_eq!(other, Some(false));
    }
    let (width, height) = size(&keepout.contour);
    assert!((width - 6.2032).abs() < 0.001 && (height - 6.2032).abs() < 0.001);
}

#[test]
fn a_cutout_of_another_width_is_an_assumption() {
    for (width, by) in [("0.4", 0.2), ("0", 0.0)] {
        let out = cut_by(&cutout(width, (8.0, 8.0), 4.0));
        let (area, _) = fill(&out, "GND", 0);
        let wanted = grown(20.0, 0.1) - grown(4.0, by);
        assert!((area - wanted).abs() < 0.001, "{width}: {area}");
        assert!(said(&out, Severity::Info, "cutout(s) have a line width"));
    }
}

#[test]
fn an_outline_that_crosses_itself_frees_both_of_its_parts() {
    let bowtie = r#"<polygon width="0" layer="1" pour="cutout"><vertex x="8" y="8"/><vertex x="12" y="12"/><vertex x="12" y="8"/><vertex x="8" y="12"/></polygon>"#;
    let (area, _) = fill(&cut_by(bowtie), "GND", 0);
    // The pen does not reach into the corners of copper where the two parts meet.
    assert!((area - (grown(20.0, 0.1) - 8.0)).abs() < 0.01, "{area}");
}

#[test]
fn a_cutout_that_cannot_be_read_is_named() {
    let short = r#"<polygon width="0.2032" layer="1" pour="cutout"><vertex x="8" y="8"/><vertex x="12" y="8"/></polygon>"#;
    for bad in [
        short.to_string(),
        cutout("NaN", (8.0, 8.0), 4.0),
        cutout("-1", (8.0, 8.0), 4.0),
        cutout("1000", (8.0, 8.0), 4.0),
        square(1, r#"pour="cutout""#, (8.0, 8.0), 4.0),
        square(2, r#"width="0.2" pour="cutout""#, (8.0, 8.0), 4.0),
    ] {
        let out = cut_by(&bad);
        let (area, _) = fill(&out, "GND", 0);
        assert!((area - grown(20.0, 0.1)).abs() < 0.001, "{bad}: {area}");
        assert!(
            said(&out, Severity::Dropped, "Polygon cutout on layer"),
            "{bad}"
        );
    }
}

#[test]
fn many_cutouts_are_all_taken_out() {
    let cutouts: String = (0..1000)
        .map(|n| {
            let at = (
                1.0 + 0.45 * f64::from(n % 40),
                1.0 + 0.7 * f64::from(n / 40),
            );
            cutout("0", at, 0.2)
        })
        .collect();
    let out = cut_by(&cutouts);
    let (area, holes) = fill(&out, "GND", 0);
    assert_eq!(holes.len(), 1000);
    assert!((area - (grown(20.0, 0.1) - 40.0)).abs() < 0.01, "{area}");
}
