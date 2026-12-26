#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
// The boards here are our own, written by hand, and released under CC0 1.0 (public domain):
// https://creativecommons.org/publicdomain/zero/1.0/
//
// Each is a board of 20 x 10 mm. A slot 4 mm wide cuts into the middle of its top edge: two
// straight sides 3 mm long and a half circle of 2 mm radius, so its lowest point is at (10, 5).
use board_model::{InputFormat, ReadOutcome, Segment, Severity};
use eagle_brd::Eagle;

fn wire(x1: f64, y1: f64, x2: f64, y2: f64, curve: f64) -> String {
    format!(
        r#"<wire x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" width="0" layer="20" curve="{curve}"/>"#
    )
}

/// The edge in `<plain>`, open between x = 8 and x = 12 at the top.
fn open_edge() -> String {
    [
        wire(0.0, 0.0, 20.0, 0.0, 0.0),
        wire(20.0, 0.0, 20.0, 10.0, 0.0),
        wire(20.0, 10.0, 12.0, 10.0, 0.0),
        wire(8.0, 10.0, 0.0, 10.0, 0.0),
        wire(0.0, 10.0, 0.0, 0.0, 0.0),
    ]
    .concat()
}

/// The slot, for a part at (10, 10) turned by 90 degrees: (x, y) of the package is (-y, x) on
/// the board, from there.
fn slot_turned() -> String {
    [
        wire(0.0, 2.0, -3.0, 2.0, 0.0),
        wire(-3.0, 2.0, -3.0, -2.0, 180.0),
        wire(-3.0, -2.0, 0.0, -2.0, 0.0),
    ]
    .concat()
}

/// The same for a mirrored part turned by 90 degrees: (x, y) of the package is (y, x), and a
/// curve turns the other way.
fn slot_mirrored() -> String {
    [
        wire(0.0, -2.0, -3.0, -2.0, 0.0),
        wire(-3.0, -2.0, -3.0, 2.0, -180.0),
        wire(-3.0, 2.0, 0.0, 2.0, 0.0),
    ]
    .concat()
}

fn read(plain: &str, packages: &[(&str, &str)], elements: &[(&str, &str, &str)]) -> ReadOutcome {
    let packages: String = packages
        .iter()
        .map(|(name, shapes)| format!(r#"<package name="{name}">{shapes}</package>"#))
        .collect();
    let elements: String = elements
        .iter()
        .map(|(name, package, at)| {
            format!(r#"<element name="{name}" library="L" package="{package}" {at}/>"#)
        })
        .collect();
    let xml = format!(
        r#"<eagle version="9"><drawing><layers/><board><designrules><param name="layerSetup" value="(1*16)"/><param name="ownRule" value="1"/></designrules><plain>{plain}</plain><libraries><library name="L"><packages>{packages}</packages></library></libraries><elements>{elements}</elements></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

fn said(r: &ReadOutcome, words: &str) -> Vec<String> {
    r.notes
        .iter()
        .filter(|n| n.message.contains(words))
        .map(|n| n.message.clone())
        .collect()
}

/// The outline has the four corners, the slot's two sides, and its half circle down to (10, 5).
fn has_slot(r: &ReadOutcome) {
    let segments = &r.board.outline.outer.segments;
    assert_eq!(segments.len(), 8, "{segments:?}");
    let arcs: Vec<_> = segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let middle = ((start_deg + end_deg) / 2.0).to_radians();
                Some((
                    center.x + radius * middle.cos(),
                    center.y + radius * middle.sin(),
                ))
            }
            Segment::Line { .. } => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1);
    assert!((arcs[0].0 - 10.0).abs() < 0.001 && (arcs[0].1 - 5.0).abs() < 0.001);
    assert!(r.board.outline.cutouts.is_empty());
    assert!(said(r, "open or unreadable").is_empty());
}

const AT: &str = r#"x="10" y="10" rot="R90""#;

#[test]
fn a_turned_package_closes_the_edge() {
    let r = read(
        &open_edge(),
        &[("SLOT", &slot_turned())],
        &[("J1", "SLOT", AT)],
    );
    has_slot(&r);
    let notes = said(&r, "Part of the board edge");
    assert_eq!(
        notes,
        ["Part of the board edge is drawn in the package of J1; we took 3 Dimension line(s) from there"]
    );
    // The lines that are now the edge are not also reported as not drawn.
    assert!(said(&r, "may cut the board").is_empty(), "{:?}", r.notes);
}

#[test]
fn a_mirrored_package_closes_the_edge() {
    let at = r#"x="10" y="10" rot="MR90""#;
    let r = read(
        &open_edge(),
        &[("SLOT", &slot_mirrored())],
        &[("J2", "SLOT", at)],
    );
    has_slot(&r);
}

#[test]
fn a_marking_on_the_edge_does_not_spoil_it() {
    // A line that lies on the left edge and ends on it, joined to nothing.
    let mark = wire(0.0, 2.0, 0.0, 6.0, 0.0);
    let r = read(
        &open_edge(),
        &[("SLOT", &slot_turned()), ("USB", &mark)],
        &[("J1", "SLOT", AT), ("X1", "USB", r#"x="0" y="0""#)],
    );
    has_slot(&r);
    assert!(said(&r, "Part of the board edge")[0].contains("package of J1;"));
    assert_eq!(said(&r, "may cut the board").len(), 1, "{:?}", r.notes);
}

#[test]
fn a_gap_that_no_package_closes_stays() {
    // The part sits 1 mm too high, so its lines do not meet the ends of the edge.
    let r = read(
        &open_edge(),
        &[("SLOT", &slot_turned())],
        &[("J1", "SLOT", r#"x="10" y="11" rot="R90""#)],
    );
    assert!(r.board.outline.outer.segments.is_empty());
    assert!(said(&r, "Part of the board edge").is_empty());
    // The error for a board without an outline quotes the first note that says something was
    // left out: it names the outline, not the design rules.
    let first = r.notes.iter().find(|n| n.severity == Severity::Dropped);
    assert!(first
        .unwrap()
        .message
        .contains("open or unreadable outline pieces"));
    assert_eq!(said(&r, "ownRule").len(), 1);
}

#[test]
fn a_closed_edge_stays_as_it_is_beside_package_lines() {
    let closed = open_edge() + &wire(12.0, 10.0, 8.0, 10.0, 0.0);
    // A stray line inside the board, with a package whose lines would close it into a loop.
    let stray = closed.clone() + &wire(8.0, 4.0, 12.0, 4.0, 0.0);
    let hook = [
        wire(8.0, 4.0, 8.0, 2.0, 0.0),
        wire(8.0, 2.0, 12.0, 2.0, 0.0),
        wire(12.0, 2.0, 12.0, 4.0, 0.0),
    ]
    .concat();
    for plain in [closed, stray] {
        let bare = read(&plain, &[], &[]);
        let beside = read(
            &plain,
            &[("SLOT", &slot_turned()), ("HOOK", &hook)],
            &[("J1", "SLOT", AT), ("J3", "HOOK", r#"x="0" y="0""#)],
        );
        assert_eq!(beside.board.outline.outer.segments.len(), 6);
        assert_eq!(
            format!("{:?}", beside.board.outline),
            format!("{:?}", bare.board.outline)
        );
        assert!(said(&beside, "Part of the board edge").is_empty());
    }
}
