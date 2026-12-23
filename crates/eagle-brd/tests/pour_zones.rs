//! Which filled polygons become designed pours, and what each pour says. The measured board is
//! our CC0 `f06-polygon`; the other boards are small hand-made ones, not evidence of how Eagle
//! or Fusion fills them.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Contour, CopperItem, InputFormat, LayerMap, PourFill, PourIslands, PourThermal, ReadOutcome,
    Segment,
};
use eagle_brd::Eagle;

const F06: &[u8] = include_bytes!("boards/fusion/f06-polygon/f06-polygon.brd");

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// The bounds and the area of a contour of straight edges.
fn measure(contour: &Contour) -> ([f64; 4], f64) {
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut twice = 0.0;
    for segment in &contour.segments {
        let Segment::Line { from, to } = *segment else {
            panic!("{segment:?}");
        };
        bounds = [
            bounds[0].min(from.x),
            bounds[1].min(from.y),
            bounds[2].max(from.x),
            bounds[3].max(from.y),
        ];
        twice += from.x * to.y - to.x * from.y;
    }
    (bounds, (twice / 2.0_f64).abs())
}

/// A board with these signals.
fn board(signals: &str) -> ReadOutcome {
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><signals>{signals}</signals></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

/// A square polygon from (`x`, 0), 10 mm wide and high.
fn square(x: f64, attributes: &str) -> String {
    let right = x + 10.0;
    format!(
        r#"<polygon layer="1" {attributes}><vertex x="{x}" y="0"/><vertex x="{right}" y="0"/><vertex x="{right}" y="10"/><vertex x="{x}" y="10"/></polygon>"#
    )
}

fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn the_measured_pour_is_listed_with_its_outer_edge() {
    let out = Eagle.read(F06).unwrap();
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?} {:?}", out.board.pours, out.notes);
    };
    // README.txt: the outer copper edge is (28, 16) to (40, 26); the pen is 0.2 wide and the
    // isolation 0.5. The corners are sharp: a refill rounds them with the minimum width.
    let (bounds, area) = measure(&pour.outline);
    for (got, want) in bounds.iter().zip([28.0, 16.0, 40.0, 26.0]) {
        assert!(near(*got, want), "{bounds:?}");
    }
    assert!(near(area, 120.0), "{area}");
    assert_eq!(pour.net.as_deref(), Some("GND"));
    assert_eq!(pour.fill, PourFill::Solid);
    assert!(near(pour.min_width.unwrap(), 0.2));
    assert!(near(pour.clearance.unwrap(), 0.5));
    assert_eq!(pour.thermal, Some(PourThermal::Solid));
    assert_eq!(pour.islands, Some(PourIslands::Keep));
    assert_eq!(pour.priority, Some(0));
    let [item] = pour.copper.as_slice() else {
        panic!("{:?}", pour.copper);
    };
    let CopperItem::Region { layer, net, .. } = &out.board.copper[*item] else {
        panic!("{:?}", out.board.copper[*item]);
    };
    assert_eq!(net.as_deref(), Some("GND"));
    assert_eq!(pour.layers.iter().collect::<Vec<_>>(), [layer]);
    assert!(!said(&out, "fixed copper"), "{:?}", out.notes);
    assert!(out
        .board
        .pour_notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs")));
}

#[test]
fn a_mapping_keeps_the_pour_only_while_the_copper_stays() {
    let names = LayerMap::parse("tNames=none").unwrap();
    let out = Eagle.read_mapped(F06, &names).unwrap();
    assert_eq!(out.board.pours.len(), 1);
    let away = LayerMap::parse("Bottom=silkscreen-bottom").unwrap();
    let out = Eagle.read_mapped(F06, &away).unwrap();
    assert!(out.board.pours.is_empty());
    assert!(said(&out, "a layer mapping changes the copper"));
}

#[test]
fn a_neck_that_a_refill_would_lose_keeps_the_copper_fixed() {
    // Two vias of the pour's net, and two tracks of another net that leave a neck between them.
    // The neck is `gap` mm wide: each track keeps 0.5 + 0.3 mm from its round end.
    let with_neck = |gap: f64| {
        let (low, high) = (5.0 - 0.8 - gap / 2.0, 5.0 + 0.8 + gap / 2.0);
        let pour = square(0.0, r#"width="0.4" isolate="0.3" thermals="no""#);
        board(&format!(
            r#"<signal name="GND">{pour}<via x="2" y="5" drill="0.3" diameter="1" extent="1-16"/><via x="8" y="5" drill="0.3" diameter="1" extent="1-16"/></signal><signal name="SIG"><wire x1="5" y1="-2" x2="5" y2="{low}" width="1" layer="1"/><wire x1="5" y1="12" x2="5" y2="{high}" width="1" layer="1"/></signal>"#
        ))
    };
    let narrow = with_neck(0.3);
    assert!(narrow.board.pours.is_empty(), "{:?}", narrow.board.pours);
    assert!(
        said(&narrow, "could lose a connection"),
        "{:?}",
        narrow.notes
    );
    // The saved fill is written all the same.
    assert!(narrow
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Region { .. })));
    let wide = with_neck(1.0);
    assert_eq!(wide.board.pours.len(), 1, "{:?}", wide.notes);
    assert!(!said(&wide, "fixed copper"));
}

#[test]
fn ranks_give_the_priorities_and_equal_ranks_of_two_nets_give_no_zone() {
    let pair = |first: u8, second: u8| {
        let a = square(0.0, &format!(r#"width="0.2" isolate="0.3" rank="{first}""#));
        let b = square(
            5.0,
            &format!(r#"width="0.2" isolate="0.3" rank="{second}""#),
        );
        board(&format!(
            r#"<signal name="A">{a}</signal><signal name="B">{b}</signal>"#
        ))
    };
    let tied = pair(1, 1);
    assert!(tied.board.pours.is_empty());
    assert!(said(&tied, "with the same rank"), "{:?}", tied.notes);
    let ranked = pair(2, 1);
    let priority = |net: &str| {
        ranked
            .board
            .pours
            .iter()
            .find(|p| p.net.as_deref() == Some(net))
            .and_then(|p| p.priority)
    };
    assert_eq!((priority("A"), priority("B")), (Some(0), Some(1)));
}

#[test]
fn hatch_no_clearance_and_no_pen_stay_fixed_copper() {
    for (attributes, words) in [
        (
            r#"width="0.2" isolate="0.3" pour="hatch""#,
            "hatch grid is not established",
        ),
        (r#"width="0.2""#, "no clearance is saved"),
        (r#"width="0" isolate="0.3""#, "edge width is too small"),
    ] {
        let out = board(&format!(
            r#"<signal name="GND">{}</signal>"#,
            square(0.0, attributes)
        ));
        assert!(out.board.pours.is_empty(), "{attributes}");
        assert!(said(&out, words), "{attributes}: {:?}", out.notes);
        assert_eq!(out.board.copper.len(), 1, "{attributes}");
    }
    let out = board(&format!(
        r#"<signal name="GND">{}</signal>"#,
        square(0.0, r#"width="0.2" isolate="0.3" orphans="no""#)
    ));
    // Nothing of the net touches it, so no copper is left and there is nothing to list.
    assert!(out.board.pours.is_empty());
    assert!(out.board.copper.is_empty());
}

/// Two squares of one rank: the second starts at `x`, so the gap between their pens is
/// `x` - 10 - 0.2.
fn neighbors(x: f64, rank: &str) -> ReadOutcome {
    let first = square(0.0, r#"width="0.2" isolate="0.5" rank="1""#);
    let second = square(x, &format!(r#"width="0.2" isolate="0.3" rank="{rank}""#));
    board(&format!(
        r#"<signal name="A">{first}</signal><signal name="B">{second}</signal>"#
    ))
}

#[test]
fn fills_of_two_nets_with_one_rank_that_come_too_close_are_noted() {
    let count = |out: &ReadOutcome, words: &str| {
        out.notes
            .iter()
            .filter(|n| n.message.contains(words))
            .count()
    };
    let close = "closer than the 0.5 mm clearance that the source file states";
    // 0.4 mm apart: within the larger of the two isolations. The outlines do not overlap.
    let out = neighbors(10.6, "1");
    assert_eq!(count(&out, close), 1, "{:?}", out.notes);
    assert_eq!(count(&out, "do not overlap in the source file"), 1);
    assert_eq!(count(&out, "Polygon nets A and B on layer 1"), 1);
    assert_eq!(count(&out, "shorts"), 0);
    // Outlines that overlap give copper of two nets in one place.
    let out = neighbors(9.0, "1");
    assert_eq!(count(&out, "their copper overlaps, which shorts them"), 1);
    assert_eq!(
        count(&out, "and their outlines overlap in the source file"),
        1
    );
    // Far enough, or with ranks that say which gives way, there is nothing to say.
    for out in [neighbors(10.8, "1"), neighbors(10.6, "2")] {
        assert_eq!(
            count(&out, "one rank, so neither gives way"),
            0,
            "{:?}",
            out.notes
        );
    }
}
