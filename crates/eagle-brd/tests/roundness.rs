#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! The corners of surface pads, by "Rounded corners of surface pads" in
//! docs/eagle/format-notes.md. The boards are small hand-made ones with numbers of our own.
use board_model::{CopperItem, InputFormat, PadShape, ReadOutcome};
use eagle_brd::Eagle;

fn rules(share: &str, min: &str, max: &str) -> String {
    format!(
        r#"<param name="srRoundness" value="{share}"/><param name="srMinRoundness" value="{min}"/><param name="srMaxRoundness" value="{max}"/>"#
    )
}

/// A board with one surface pad of this size and these further attributes.
fn read(rules: &str, dx: f64, dy: f64, more: &str) -> ReadOutcome {
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P"><smd name="1" x="0" y="0" dx="{dx}" dy="{dy}" layer="1" {more}/></package></packages></library></libraries><designrules>{rules}</designrules><elements><element name="U1" library="L" package="P" x="5" y="5"/></elements><signals/></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

fn radius(out: &ReadOutcome) -> f64 {
    out.board
        .copper
        .iter()
        .find_map(|item| match item {
            CopperItem::Pad {
                shape: PadShape::RoundedRectangle { radius_ratio },
                size_x,
                size_y,
                ..
            } => Some(radius_ratio * size_x.min(*size_y)),
            _ => None,
        })
        .unwrap()
}

fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn a_pad_takes_the_boards_share_of_half_its_smaller_side_up_to_the_maximum() {
    let rules = rules("0.4", "0mil", "0.3mm");
    for (dx, dy, want) in [(2.0, 0.8, 0.16), (1.0, 1.0, 0.2), (4.0, 2.5, 0.3)] {
        let out = read(&rules, dx, dy, "");
        assert!((radius(&out) - want).abs() < 1e-9, "{dx} {dy}");
        assert!(!said(&out, "roundness"), "{:?}", out.notes);
    }
}

#[test]
fn a_pads_own_roundness_is_not_limited_by_the_maximum() {
    let rules = rules("0.4", "0mil", "0.3mm");
    let out = read(&rules, 4.0, 2.0, r#"roundness="50""#);
    assert!((radius(&out) - 0.5).abs() < 1e-9);
    assert!(!said(&out, "roundness"), "{:?}", out.notes);
}

#[test]
fn what_we_have_not_measured_is_said() {
    let out = read(&rules("0.4", "0mil", "1mm"), 4.0, 2.0, r#"roundness="20""#);
    assert!((radius(&out) - 0.2).abs() < 1e-9);
    assert!(said(&out, "below the board's"), "{:?}", out.notes);

    let out = read(&rules("0.1", "0.2mm", "1mm"), 2.0, 1.0, "");
    assert!((radius(&out) - 0.2).abs() < 1e-9);
    assert!(said(&out, "from srMinRoundness"), "{:?}", out.notes);

    // A minimum above half the side stops at semicircular ends.
    let out = read(&rules("0.1", "3mm", "1mm"), 2.0, 1.0, "");
    assert!((radius(&out) - 0.5).abs() < 1e-9);
}

#[test]
fn without_a_share_corners_are_sharp() {
    for rules in [String::new(), rules("0", "1mm", "1mm")] {
        let out = read(&rules, 2.0, 1.0, "");
        assert!(radius(&out).abs() < 1e-9, "{rules}");
        assert!(!said(&out, "roundness"), "{:?}", out.notes);
    }
    for rules in [
        rules("2", "0mil", "1mm"),
        rules("0.4", "0mil", "wide"),
        r#"<param name="srRoundness" value="0.4"/>"#.into(),
    ] {
        let out = read(&rules, 2.0, 1.0, "");
        assert!(radius(&out).abs() < 1e-9, "{rules}");
        assert!(said(&out, "invalid roundness rule"), "{rules}");
    }
}
