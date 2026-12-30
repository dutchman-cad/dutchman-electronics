#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
//! Pours keep `mdCopperDimension` from the edge of each outline line, not from its middle
//! ("Distance to the board's edge" in docs/eagle/format-notes.md). The boards are small
//! hand-made ones with numbers of our own.
use board_model::{
    Contour, CopperItem, InputFormat, ReadOutcome, RuleConstraint, Segment, Severity,
};
use eagle_brd::Eagle;

/// Four lines around a square from (`low`, `low`) to (`high`, `high`), with the widths of the
/// bottom, right, top, and left line.
fn walls(low: f64, high: f64, widths: [&str; 4]) -> String {
    let corners = [(low, low), (high, low), (high, high), (low, high)];
    (0..4)
        .map(|i| {
            let ((x1, y1), (x2, y2)) = (corners[i], corners[(i + 1) % 4]);
            let width = widths[i];
            format!(r#"<wire x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" width="{width}" layer="20"/>"#)
        })
        .collect()
}

/// A board with these shapes in `<plain>` and these packages, one part of package `P` at the
/// origin, and a pour of GND over the square from (0, 0) to (20, 20).
fn read(plain: &str, package: &str) -> ReadOutcome {
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><plain>{plain}</plain><libraries><library name="L"><packages><package name="P">{package}</package></packages></library></libraries><designrules><param name="mdCopperDimension" value="0.25mm"/></designrules><elements><element name="U1" library="L" package="P" x="0" y="0"/></elements><signals><signal name="GND"><polygon width="0.2" layer="1" orphans="yes" thermals="no"><vertex x="0" y="0"/><vertex x="20" y="0"/><vertex x="20" y="20"/><vertex x="0" y="20"/></polygon></signal></signals></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

/// The least and greatest x and y of the ends of a contour's lines: left, bottom, right, top.
fn bounds(contour: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for segment in &contour.segments {
        let Segment::Line { from, .. } = segment else {
            panic!("{segment:?}");
        };
        b = [
            b[0].min(from.x),
            b[1].min(from.y),
            b[2].max(from.x),
            b[3].max(from.y),
        ];
    }
    b
}

/// The one filled region: its outer bounds and the bounds of each of its holes.
fn fill(out: &ReadOutcome) -> ([f64; 4], Vec<[f64; 4]>) {
    let regions: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Region { contour, holes, .. } => Some((contour, holes)),
            _ => None,
        })
        .collect();
    let [(contour, holes)] = regions.as_slice() else {
        panic!("{regions:?} {:?}", out.notes);
    };
    (bounds(contour), holes.iter().map(bounds).collect())
}

fn near(got: [f64; 4], want: [f64; 4]) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 0.001, "{got:?} {want:?}");
    }
}

fn edge_rule(out: &ReadOutcome) -> f64 {
    out.board
        .design_rules
        .iter()
        .find_map(|rule| match rule.constraint {
            Some(RuleConstraint::EdgeClearance { min }) => Some(min),
            _ => None,
        })
        .unwrap()
}

fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn a_pour_keeps_its_distance_from_the_edge_of_the_outline_line() {
    let out = read(&walls(0.0, 20.0, ["0.4"; 4]), "");
    near(fill(&out).0, [0.45, 0.45, 19.55, 19.55]);
    // The outline stays in the middle of its lines, and a zone's rule measures from there.
    near(bounds(&out.board.outline.outer), [0.0, 0.0, 20.0, 20.0]);
    assert!((edge_rule(&out) - 0.45).abs() <= 1e-9);
    assert!(!said(&out, "different widths"), "{:?}", out.notes);
}

#[test]
fn a_line_without_width_keeps_only_the_saved_distance() {
    let out = read(&walls(0.0, 20.0, ["0"; 4]), "");
    near(fill(&out).0, [0.25, 0.25, 19.75, 19.75]);
    assert!((edge_rule(&out) - 0.25).abs() <= 1e-9);
}

#[test]
fn each_line_counts_its_own_width() {
    let out = read(&walls(0.0, 20.0, ["0.4", "0", "0.6", "1"]), "");
    near(fill(&out).0, [0.75, 0.45, 19.75, 19.45]);
    // A zone has one distance: that of the widest line.
    assert!((edge_rule(&out) - 0.75).abs() <= 1e-9);
    assert!(said(&out, "different widths"), "{:?}", out.notes);
}

#[test]
fn cut_outs_follow_the_same_rule() {
    let plain = walls(0.0, 20.0, ["0.4"; 4])
        + &walls(4.0, 8.0, ["0.4"; 4])
        + r#"<circle x="14" y="14" radius="2" width="0.4" layer="20"/>"#;
    let out = read(&plain, "");
    let (outer, mut holes) = fill(&out);
    near(outer, [0.45, 0.45, 19.55, 19.55]);
    holes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let [square, circle] = holes.as_slice() else {
        panic!("{holes:?}");
    };
    near(*square, [3.55, 3.55, 8.45, 8.45]);
    // The circle and the round ends of its strips are sampled. Each can keep the pour up to 0.001
    // farther away, never nearer.
    let [left, bottom, right, top] = *circle;
    for more in [11.55 - left, 11.55 - bottom, right - 16.45, top - 16.45] {
        assert!((-1e-6..=0.002).contains(&more), "{circle:?}");
    }
}

#[test]
fn an_edge_line_of_a_package_counts_its_width() {
    // The bottom of the board is drawn in the part.
    let plain: String = walls(0.0, 20.0, ["0"; 4])
        .split_inclusive("/>")
        .skip(1)
        .collect();
    let package = r#"<wire x1="0" y1="0" x2="20" y2="0" width="0.4" layer="20"/>"#;
    let out = read(&plain, package);
    near(fill(&out).0, [0.25, 0.45, 19.75, 19.75]);
}

#[test]
fn a_width_that_we_do_not_take_counts_as_none_with_a_note() {
    for width in ["-1", "NaN", "11", "wide"] {
        let out = read(&walls(0.0, 20.0, [width; 4]), "");
        near(fill(&out).0, [0.25, 0.25, 19.75, 19.75]);
        let note = out
            .notes
            .iter()
            .find(|n| n.message.contains("4 outline line(s) state a width"));
        assert_eq!(note.unwrap().severity, Severity::Warning, "{width}");
    }
}
