//! Through pads: a ring by the inner annulus rule on inner layers, whatever the outer pad is, and
//! the outer annulus rule for a missing or too small saved diameter on the outer layers.
//! The rules were measured on published Gerbers (docs/eagle/format-notes.md, "Pad rings").
//! These boards are made up.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Contour, CopperItem, InputFormat, ReadOutcome, Segment};
use eagle_brd::Eagle;

const RULES: &str = r#"<param name="rvPadInner" value="0.25"/><param name="rlMinPadInner" value="3mil"/><param name="rlMaxPadInner" value="20mil"/>"#;
const FOUR: &str = "(1+2*15+16)";

/// A board with one part `U` at (10, 20), turned by `rot`, whose package holds `pad`.
fn board(setup: &str, rules: &str, pad: &str, rot: &str, signals: &str) -> ReadOutcome {
    let xml = format!(
        r#"<eagle version="9"><drawing><layers/><board><designrules><param name="layerSetup" value="{setup}"/>{rules}</designrules><libraries><library name="L"><packages><package name="P">{pad}</package></packages></library></libraries><elements><element name="U" library="L" package="P" x="10" y="20" rot="{rot}"/></elements><signals>{signals}</signals></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

/// The inner copper of the board's one pad.
fn inner(out: &ReadOutcome) -> &[(usize, Vec<Contour>)] {
    out.board
        .copper
        .iter()
        .find_map(|item| match item {
            CopperItem::Pad { inner, .. } | CopperItem::PolygonPad { inner, .. } => {
                Some(inner.as_slice())
            }
            _ => None,
        })
        .unwrap()
}

/// Both inner layers hold one circle with this center and diameter.
fn rings(out: &ReadOutcome, x: f64, y: f64, diameter: f64) {
    let found = inner(out);
    assert_eq!(found.iter().map(|(l, _)| *l).collect::<Vec<_>>(), [1, 2]);
    for (_, contours) in found {
        let [contour] = contours.as_slice() else {
            panic!("{contours:?}");
        };
        assert_eq!(contour.segments.len(), 2);
        for segment in &contour.segments {
            let Segment::Arc { center, radius, .. } = segment else {
                panic!("{segment:?}");
            };
            assert!(near(center.x, x) && near(center.y, y), "{center:?}");
            assert!(near(2.0 * radius, diameter), "{radius}");
        }
    }
}

#[test]
fn a_round_pad_takes_the_inner_rule_below_its_saved_size() {
    // 0.508 + 2 x 0.127 and 1.016 + 2 x 0.254.
    for (drill, saved, ring) in [(0.508, 1.0, 0.762), (1.016, 1.8796, 1.524)] {
        let pad = format!(r#"<pad name="1" x="0" y="0" drill="{drill}" diameter="{saved}"/>"#);
        rings(&board(FOUR, RULES, &pad, "R0", ""), 10.0, 20.0, ring);
    }
}

#[test]
fn a_saved_size_below_the_rule_takes_the_rule_too() {
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="0.6"/>"#;
    rings(&board(FOUR, RULES, pad, "R0", ""), 10.0, 20.0, 0.762);
}

#[test]
fn a_square_pad_is_round_inside() {
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1" shape="square"/>"#;
    rings(&board(FOUR, RULES, pad, "R0", ""), 10.0, 20.0, 0.762);
}

#[test]
fn an_octagon_pad_is_round_inside() {
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1" shape="octagon"/>"#;
    rings(&board(FOUR, RULES, pad, "R0", ""), 10.0, 20.0, 0.762);
}

#[test]
fn a_pad_in_a_turned_and_mirrored_part_keeps_its_ring_on_its_drill() {
    // MR90: (2, 1) turns to (-1, 2) and mirrors to (1, 2).
    let pad = r#"<pad name="1" x="2" y="1" drill="0.508" diameter="1" shape="long"/>"#;
    rings(&board(FOUR, RULES, pad, "MR90", ""), 11.0, 22.0, 0.762);
}

#[test]
fn a_long_pad_clears_inner_tracks_that_its_outer_shape_would_touch() {
    // The outer oval reaches 1 mm along x; the ring 0.381 mm. The tracks cover 0.65 to 0.85.
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1" shape="long"/>"#;
    let signals = concat!(
        r#"<signal name="P"><contactref element="U" pad="1"/></signal>"#,
        r#"<signal name="A"><wire x1="9.25" y1="18" x2="9.25" y2="22" width="0.2" layer="2"/></signal>"#,
        r#"<signal name="B"><wire x1="10.75" y1="18" x2="10.75" y2="22" width="0.2" layer="15"/></signal>"#,
    );
    let out = board(FOUR, RULES, pad, "R0", signals);
    rings(&out, 10.0, 20.0, 0.762);
    let (found, notes) = board_model::connectivity::check(&out.board);
    assert!(found.complete, "{notes:?}");
    assert!(found.shorts.is_empty(), "{:?}", found.shorts);
}

#[test]
fn missing_or_unreadable_rules_keep_the_outer_shape_and_say_so() {
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1"/>"#;
    let unreadable = RULES.replace("0.25", "much");
    for rules in ["", unreadable.as_str()] {
        let out = board(FOUR, rules, pad, "R0", "");
        assert!(inner(&out).is_empty());
        assert!(out
            .notes
            .iter()
            .any(|n| n.message.starts_with("1 through pad inner rings omitted")));
    }
}

#[test]
fn a_two_layer_board_has_no_inner_copper_and_no_new_note() {
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1"/>"#;
    for rules in ["", RULES] {
        let out = board("(1*16)", rules, pad, "R0", "");
        assert!(inner(&out).is_empty());
        assert!(!out.notes.iter().any(|n| n.message.contains("inner rings")));
    }
}

/// A 10 mm wide pour of net G on the first inner layer, from x = 0.
fn pour(attributes: &str, left: f64) -> String {
    let right = left + 10.0;
    format!(
        r#"<polygon layer="2" width="0.2" {attributes}><vertex x="{left}" y="15"/><vertex x="{right}" y="15"/><vertex x="{right}" y="25"/><vertex x="{left}" y="25"/></polygon>"#
    )
}

#[test]
fn an_inner_fill_keeps_its_clearance_from_the_ring() {
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1.8"/>"#;
    let signals = format!(
        r#"<signal name="P"><contactref element="U" pad="1"/></signal><signal name="G">{}</signal>"#,
        pour(r#"isolate="0.2""#, 5.0)
    );
    let out = board(FOUR, RULES, pad, "R0", &signals);
    let holes: Vec<&Contour> = out
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Region {
                layer: 1, holes, ..
            } => Some(holes),
            _ => None,
        })
        .flatten()
        .collect();
    let [hole] = holes.as_slice() else {
        panic!("{holes:?} {:?}", out.notes);
    };
    // The ring's radius 0.381 and the isolation 0.2; the outer pad's radius 0.9 is not used.
    for segment in &hole.segments {
        let Segment::Line { from, .. } = segment else {
            panic!("{segment:?}");
        };
        let distance = (from.x - 10.0).hypot(from.y - 20.0);
        assert!((0.58..0.6).contains(&distance), "{distance}");
    }
}

#[test]
fn an_inner_fill_joins_a_pad_only_where_its_ring_is() {
    // The fill starts at its vertices less half its width. A pad 0.6 mm left of the first vertex
    // reaches it with its outer radius of 0.9 and not with its ring; one 0.3 mm left does both.
    let pad = r#"<pad name="1" x="0" y="0" drill="0.508" diameter="1.8"/>"#;
    for (left, filled) in [(10.6, false), (10.3, true)] {
        let signals = format!(
            r#"<signal name="G"><contactref element="U" pad="1"/>{}</signal>"#,
            pour(r#"orphans="no""#, left)
        );
        let out = board(FOUR, RULES, pad, "R0", &signals);
        let found = out
            .board
            .copper
            .iter()
            .any(|item| matches!(item, CopperItem::Region { layer: 1, .. }));
        assert_eq!(found, filled, "{left}: {:?}", out.notes);
    }
}

const OUTER: &str = r#"<param name="rvPadTop" value="0.25"/><param name="rlMinPadTop" value="0.2mm"/><param name="rlMaxPadTop" value="0.5mm"/><param name="rvPadBottom" value="0.25"/><param name="rlMinPadBottom" value="0.2mm"/><param name="rlMaxPadBottom" value="0.5mm"/>"#;

/// The outer size of the board's one plain pad.
fn outer(out: &ReadOutcome) -> (f64, f64) {
    let [CopperItem::Pad { size_x, size_y, .. }] = out.board.copper.as_slice() else {
        panic!("{:?}", out.board.copper);
    };
    (*size_x, *size_y)
}

fn says(out: &ReadOutcome, start: &str) -> bool {
    out.notes.iter().any(|n| n.message.starts_with(start))
}

/// The same board as a program from 9.7 on saves it.
fn newer(pad: &str) -> ReadOutcome {
    let xml = format!(
        r#"<eagle version="9.7.0"><drawing><layers/><board><designrules><param name="layerSetup" value="(1*16)"/>{OUTER}</designrules><libraries><library name="L"><packages><package name="P">{pad}</package></packages></library></libraries><elements><element name="U" library="L" package="P" x="10" y="20"/></elements><signals/></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

#[test]
fn a_pad_without_a_diameter_takes_the_outer_rule() {
    // Below the least ring, between the limits, and above the largest ring.
    for (drill, size) in [(0.4, 0.8), (1.0, 1.5), (3.0, 4.0)] {
        for shape in ["round", "square"] {
            let pad = format!(r#"<pad name="1" x="0" y="0" drill="{drill}" shape="{shape}"/>"#);
            for out in [board("(1*16)", OUTER, &pad, "R0", ""), newer(&pad)] {
                let (x, y) = outer(&out);
                assert!(near(x, size) && near(y, size), "{drill}: {x} {y}");
                assert!(says(&out, "1 pad diameters taken from the outer annulus"));
                assert!(!says(&out, "1 pads without diameter approximated"));
            }
        }
    }
}

#[test]
fn a_long_pad_without_a_diameter_is_twice_as_long_as_its_ring() {
    let pad = r#"<pad name="1" x="0" y="0" drill="1" shape="long"/>"#;
    let (x, y) = outer(&board("(1*16)", OUTER, pad, "R0", ""));
    assert!(near(x, 3.0) && near(y, 1.5), "{x} {y}");
}

#[test]
fn a_saved_diameter_is_a_lower_bound_before_9_7_and_kept_from_then_on() {
    let pad = |saved: f64| {
        format!(r#"<pad name="1" x="0" y="0" drill="1" diameter="{saved}" shape="square"/>"#)
    };
    let old = |saved| board("(1*16)", OUTER, &pad(saved), "R0", "");
    assert!(near(outer(&old(1.2)).0, 1.5));
    assert!(says(&old(1.2), "1 pad diameters taken"));
    assert!(near(outer(&old(1.8)).0, 1.8));
    assert!(!says(&old(1.8), "1 pad diameters taken"));
    assert!(near(outer(&newer(&pad(1.2))).0, 1.2));
    assert!(!says(&newer(&pad(1.2)), "1 pad diameters taken"));
}

#[test]
fn a_different_bottom_rule_is_named() {
    let pad = r#"<pad name="1" x="0" y="0" drill="1"/>"#;
    let rules = OUTER.replace(
        r#"rlMinPadBottom" value="0.2mm"#,
        r#"rlMinPadBottom" value="0.4mm"#,
    );
    let out = board("(1*16)", &rules, pad, "R0", "");
    assert!(near(outer(&out).0, 1.5));
    assert!(says(&out, "1 pad(s) have the ring of the top annulus rule"));
    let same = board("(1*16)", OUTER, pad, "R0", "");
    assert!(!says(&same, "1 pad(s) have the ring of the top"));
}

#[test]
fn without_outer_rules_a_missing_diameter_stays_an_approximation() {
    let pad = r#"<pad name="1" x="0" y="0" drill="1.2"/>"#;
    let broken = OUTER.replace("0.5mm", "0.1mm");
    for rules in ["", broken.as_str()] {
        let out = board("(1*16)", rules, pad, "R0", "");
        assert!(near(outer(&out).0, 1.8));
        assert!(says(&out, "1 pads without diameter approximated"));
    }
}
