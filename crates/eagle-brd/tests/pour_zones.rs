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
    // The file's slThermalIsolate is 10 mil, and the spokes are twice the pen.
    let Some(PourThermal::Relief {
        gap,
        spoke_width,
        spoke_count: 4,
        spoke_angle: Some(angle),
    }) = pour.thermal
    else {
        panic!("{:?}", pour.thermal);
    };
    assert!(near(gap, 0.254) && near(spoke_width, 0.4) && near(angle, 90.0));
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
    assert!(!out
        .board
        .pour_notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs")));
    // The note is of this pour, with its net, layer, and width. The words about KiCad are those
    // that `REFILL_NOTE` of scripts/kicad_acceptance.py looks for.
    let notes: Vec<_> = out.board.zone_settings.notes.iter().collect();
    let [(0, notes)] = notes.as_slice() else {
        panic!("{notes:?}");
    };
    let [note] = notes.as_slice() else {
        panic!("{notes:?}");
    };
    for words in [
        "net GND on Top",
        "0.200 mm",
        "KiCad leaves out copper narrower than that when it fills them again",
    ] {
        assert!(note.message.contains(words), "{words}: {}", note.message);
    }
}

#[test]
fn a_mapping_keeps_the_pour_only_while_the_copper_stays() {
    let names = LayerMap::parse("tNames=none").unwrap();
    let out = Eagle.read_mapped(F06, &names).unwrap();
    assert_eq!(out.board.pours.len(), 1);
    let away = LayerMap::parse("Bottom=silkscreen-bottom").unwrap();
    let out = Eagle.read_mapped(F06, &away).unwrap();
    assert!(out.board.pours.is_empty());
    assert!(out.board.zone_settings.notes.is_empty());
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
        said(&narrow, "a retained neck is narrower than the fill pen"),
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

#[test]
fn a_polygon_closer_to_another_than_its_clearance_stays_fixed_copper() {
    // 0.4 mm apart: less than the 0.5 mm of A, which a refill would cut, and more than the
    // 0.3 mm of B.
    let out = neighbors(10.6, "1");
    let zones: Vec<_> = out.board.pours.iter().map(|p| p.net.as_deref()).collect();
    assert_eq!(zones, [Some("B")], "{:?}", out.notes);
    assert!(
        said(&out, "a refill would cut them back"),
        "{:?}",
        out.notes
    );
    assert_eq!(copper_of(&out, "A").len(), 1);
    // 0.6 mm apart: both keep their clearance.
    let apart = neighbors(10.8, "1");
    assert_eq!(apart.board.pours.len(), 2, "{:?}", apart.notes);
    assert!(!said(&apart, "fixed copper"));
}

/// One polygon with a pen of 0.4 mm between tracks of another net, which leave a neck 0.3 mm wide
/// in its middle, with nothing of its net on either side of it, on a board whose design rules state `least` as the smallest
/// width.
fn necked(least: &str) -> ReadOutcome {
    neck_under(&format!(r#"<param name="msWidth" value="{least}"/>"#))
}

/// The board of `necked` with these design rules.
fn neck_under(rules: &str) -> ReadOutcome {
    // Each track keeps 0.5 + 0.3 mm from its round end, so the neck is 0.3 mm.
    let pour = square(0.0, r#"width="0.4" isolate="0.3" thermals="no""#);
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><designrules>{rules}</designrules><signals><signal name="GND">{pour}</signal><signal name="SIG"><wire x1="5" y1="-2" x2="5" y2="4.05" width="1" layer="1"/><wire x1="5" y1="12" x2="5" y2="5.95" width="1" layer="1"/></signal></signals></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}

#[test]
fn a_zone_keeps_the_pens_width_whatever_the_smallest_width_of_the_rules_is() {
    for least in ["0.1mm", "0.4mm", "0.5mm"] {
        let out = necked(least);
        let [pour] = out.board.pours.as_slice() else {
            panic!("{least}: {:?} {:?}", out.board.pours, out.notes);
        };
        assert!(near(pour.min_width.unwrap(), 0.4), "{least}");
        // The pen does not fit into the neck, and no connection needs it: two pieces of copper.
        assert_eq!(pour.copper.len(), 2, "{least}");
        assert!(said(&out, "0.400000 mm fill pen does not fit"), "{least}");
        let notes: Vec<_> = out.board.zone_settings.notes.values().flatten().collect();
        assert!(
            notes[0].message.contains("fill pen width, 0.400 mm"),
            "{notes:?}"
        );
    }
}

#[test]
fn a_smallest_width_that_we_cannot_read_is_not_used() {
    // No unit that we know, and no value: the board still reads, and its narrowest track, 1 mm,
    // is wider than the pen, so a zone keeps the pen's 0.4 mm.
    for rules in [
        r#"<param name="msWidth" value="6"/>"#,
        r#"<param name="msWidth"/>"#,
    ] {
        let out = neck_under(rules);
        assert!(!out.board.copper.is_empty(), "{rules}");
        for pour in &out.board.pours {
            assert!(near(pour.min_width.unwrap(), 0.4), "{rules}");
        }
    }
}

/// A rectangle polygon of rank 1 with a pen of 0.2 mm.
fn rectangle(low: (f64, f64), high: (f64, f64), isolate: f64) -> String {
    let ((x0, y0), (x1, y1)) = (low, high);
    format!(
        r#"<polygon layer="1" width="0.2" isolate="{isolate}" rank="1"><vertex x="{x0}" y="{y0}"/><vertex x="{x1}" y="{y0}"/><vertex x="{x1}" y="{y1}"/><vertex x="{x0}" y="{y1}"/></polygon>"#
    )
}

fn via(x: f64, y: f64) -> String {
    format!(r#"<via x="{x}" y="{y}" extent="1-16" drill="0.3" diameter="0.6"/>"#)
}

/// The outlines of the filled copper of a net.
fn copper_of<'a>(out: &'a ReadOutcome, net: &str) -> Vec<&'a Contour> {
    out.board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Region {
                contour, net: of, ..
            } if of.as_deref() == Some(net) => Some(contour),
            _ => None,
        })
        .collect()
}

/// The ends of the straight edges of a contour.
fn edges(contour: &Contour) -> Vec<((f64, f64), (f64, f64))> {
    contour
        .segments
        .iter()
        .map(|segment| match *segment {
            Segment::Line { from, to } => ((from.x, from.y), (to.x, to.y)),
            _ => panic!("{segment:?}"),
        })
        .collect()
}

fn off(p: (f64, f64), (a, b): ((f64, f64), (f64, f64))) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - a.0 - along * dx).hypot(p.1 - a.1 - along * dy)
}

/// Whether a point lies inside a contour.
fn holds(contour: &Contour, p: (f64, f64)) -> bool {
    edges(contour)
        .iter()
        .filter(|((ax, ay), (bx, by))| {
            (*ay > p.1) != (*by > p.1) && p.0 < ax + (p.1 - ay) * (bx - ax) / (by - ay)
        })
        .count()
        % 2
        == 1
}

/// The least distance between the copper of two nets, zero where one lies in the other. The
/// copper of these boards has no holes.
fn gap(out: &ReadOutcome, a: &str, b: &str) -> f64 {
    let mut least = f64::INFINITY;
    for one in copper_of(out, a) {
        for other in copper_of(out, b) {
            for first in edges(one) {
                if holds(other, first.0) {
                    return 0.0;
                }
                for second in edges(other) {
                    if holds(one, second.0) {
                        return 0.0;
                    }
                    // Edges that cross would put a corner of one inside the other here.
                    least = least.min(off(first.0, second)).min(off(second.0, first));
                }
            }
        }
    }
    least
}

fn warned(out: &ReadOutcome, words: &str) -> usize {
    out.notes
        .iter()
        .filter(|n| n.message.contains(words))
        .count()
}

const GAP_LEFT: &str = "these two areas overlap in the source file. We left a gap of at least";

#[test]
fn fills_of_one_rank_that_overlap_keep_the_clearance_apart() {
    let a = rectangle((0.0, 0.0), (10.0, 10.0), 0.5);
    let b = rectangle((9.0, 0.0), (19.0, 10.0), 0.3);
    let (via_a, via_b) = (via(2.0, 5.0), via(17.0, 5.0));
    let out = board(&format!(
        r#"<signal name="A">{a}{via_a}</signal><signal name="B">{b}{via_b}</signal>"#
    ));
    assert!(!copper_of(&out, "A").is_empty() && !copper_of(&out, "B").is_empty());
    let apart = gap(&out, "A", "B");
    // Each pen reaches 0.1 mm past its outline, so the fills shared 8.9 to 10.1. Each loses what
    // is within 0.5 mm of the other: A ends at 8.4 and B starts at 10.6.
    assert!((apart - 2.2).abs() < 0.02, "{apart}");
    assert_eq!(warned(&out, GAP_LEFT), 1, "{:?}", out.notes);
    assert_eq!(
        warned(&out, "a gap of at least 0.5 mm between them near (9.500, "),
        1,
        "{:?}",
        out.notes
    );
    assert_eq!(warned(&out, "cuts off"), 0, "{:?}", out.notes);
}

#[test]
fn a_gap_that_cuts_a_net_apart_names_the_net_and_the_place() {
    // B crosses the middle of A, between two vias of A.
    let a = rectangle((0.0, 0.0), (20.0, 4.0), 0.5);
    let b = rectangle((9.0, -3.0), (11.0, 7.0), 0.5);
    let (left, right) = (via(2.0, 2.0), via(18.0, 2.0));
    let out = board(&format!(
        r#"<signal name="A">{a}{left}{right}</signal><signal name="B">{b}</signal>"#
    ));
    assert_eq!(
        warned(&out, "Polygon net A: the gap cuts off 1 part(s)"),
        1,
        "{:?}",
        out.notes
    );
    assert_eq!(
        warned(&out, ", 2.000) mm; connect them"),
        1,
        "{:?}",
        out.notes
    );
    assert!(gap(&out, "A", "B") >= 0.5);
}

#[test]
fn three_pours_in_one_place_all_keep_apart() {
    let a = rectangle((0.0, 0.0), (10.0, 10.0), 0.5);
    let b = rectangle((8.0, 0.0), (18.0, 10.0), 0.5);
    let c = rectangle((4.0, 8.0), (14.0, 18.0), 0.5);
    let out = board(&format!(
        r#"<signal name="A">{a}</signal><signal name="B">{b}</signal><signal name="C">{c}</signal>"#
    ));
    for (one, other) in [("A", "B"), ("A", "C"), ("B", "C")] {
        let apart = gap(&out, one, other);
        assert!(apart >= 0.5, "{one} {other}: {apart}");
    }
    assert_eq!(warned(&out, GAP_LEFT), 3, "{:?}", out.notes);
    assert!(out.board.pours.is_empty(), "{:?}", out.board.pours);
}

#[test]
fn older_versions_keep_pen_width_zones_and_fixed_hatch_fallbacks() {
    for version in ["6.4", "7.2.0", "8.0", "9.7.0"] {
        for style in ["solid", "hatch"] {
            let polygon = square(
                0.0,
                &format!(r#"width="0.4" isolate="0.3" thermals="no" pour="{style}""#,),
            );
            // Copper without a contact is an island, which these versions leave out.
            let anchor = via(5.0, 5.0);
            let xml = format!(
                r#"<eagle version="{version}"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><designrules><param name="msWidth" value="0.1mm"/></designrules><signals><signal name="GND">{polygon}{anchor}</signal></signals></board></drawing></eagle>"#,
            );
            let out = Eagle.read(xml.as_bytes()).unwrap();
            assert!(!out.board.copper.is_empty(), "{version}: {style}");
            if style == "hatch" {
                assert!(out.board.pours.is_empty(), "{version}");
                assert!(said(&out, "hatch grid is not established"));
            } else {
                let [pour] = out.board.pours.as_slice() else {
                    panic!("{version}: {:?}", out.notes);
                };
                assert_eq!(pour.min_width, Some(0.4));
                let notes = &out.board.zone_settings.notes[&0];
                assert!(notes.iter().any(|n| n.message.contains(
                    "KiCad leaves out copper narrower than that when it fills them again"
                )));
                assert!(!notes
                    .iter()
                    .any(|n| n.message.contains("less than the polygon's edge width")));
            }
        }
    }
}

/// A star polygon of `corners` corners (an odd number) around (100, 100), drawn in one line. Each
/// of its edges crosses all others but its two neighbors.
fn star(corners: u32) -> String {
    let vertices: String = (0..corners)
        .map(|i| {
            let turns = f64::from(i * (corners / 2) % corners) / f64::from(corners);
            let (sin, cos) = (turns * std::f64::consts::TAU).sin_cos();
            let (x, y) = (100.0 + 20.0 * cos, 100.0 + 20.0 * sin);
            format!(r#"<vertex x="{x:.4}" y="{y:.4}"/>"#)
        })
        .collect();
    format!(
        r#"<polygon layer="1" width="0.2" isolate="0.3" thermals="no" orphans="yes">{vertices}</polygon>"#
    )
}

#[test]
fn a_pour_that_crosses_itself_too_often_is_left_out_by_name() {
    // 2,001 corners, less than 100 kB, make almost two million crossings.
    let good = square(
        0.0,
        r#"width="0.2" isolate="0.3" thermals="no" orphans="yes""#,
    );
    let out = board(&format!(
        r#"<signal name="STAR">{}</signal><signal name="GOOD">{good}</signal>"#,
        star(2_001)
    ));
    assert!(
        said(
            &out,
            "Polygon net STAR on layer 1 omitted: not a readable board file: its outline crosses \
             itself too many times"
        ),
        "{:?}",
        out.notes
    );
    // The pour after it is filled as if the star was not there.
    let alone = board(&format!(r#"<signal name="GOOD">{good}</signal>"#));
    assert_eq!(out.board.copper, alone.board.copper);
    assert_eq!(out.board.copper.len(), 1);
    // A star of five corners is filled.
    let out = board(&format!(r#"<signal name="STAR">{}</signal>"#, star(5)));
    assert!(!said(&out, "omitted"), "{:?}", out.notes);
    assert!(!out.board.copper.is_empty());
}

/// A pour with these corners, alone on the board.
fn drawn(corners: &[(f64, f64)]) -> ReadOutcome {
    let vertices: String = corners
        .iter()
        .map(|(x, y)| format!(r#"<vertex x="{x}" y="{y}"/>"#))
        .collect();
    board(&format!(
        r#"<signal name="EIGHT"><polygon layer="1" width="0.2" isolate="0.3" thermals="no" orphans="yes">{vertices}</polygon></signal>"#
    ))
}

/// How far the pour's copper reaches along X.
fn reach(out: &ReadOutcome) -> (f64, f64) {
    out.board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Region { contour, .. } => Some(contour),
            _ => None,
        })
        .flat_map(|c| &c.segments)
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some(from.x),
            Segment::Arc { .. } => None,
        })
        .fold((f64::MAX, f64::MIN), |(low, high), x| {
            (low.min(x), high.max(x))
        })
}

#[test]
fn a_pour_that_crosses_itself_keeps_every_lobe_and_says_so() {
    // Equal lobes add up to no area, and unequal ones run against each other.
    for last in [(100.0, 115.0), (100.0, 118.0)] {
        let out = drawn(&[(100.0, 105.0), (110.0, 115.0), (110.0, 105.0), last]);
        assert!(
            said(
                &out,
                "Polygon net EIGHT on layer 1: its outline crosses itself near"
            ),
            "{:?}",
            out.notes
        );
        let (low, high) = reach(&out);
        assert!(
            low < 100.2 && high > 109.8,
            "{low} to {high}: {:?}",
            out.notes
        );
    }
    // One that only goes around has no such note.
    let out = drawn(&[
        (100.0, 105.0),
        (110.0, 105.0),
        (110.0, 115.0),
        (100.0, 115.0),
    ]);
    assert!(!said(&out, "crosses itself"), "{:?}", out.notes);
}

/// The limits on crossings are for hostile outlines: none of our own boards comes near them.
#[test]
fn no_pour_of_our_own_boards_is_left_out_for_its_crossings() {
    let boards = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/boards/fusion");
    let (mut read, mut pours) = (0, 0);
    for folder in std::fs::read_dir(boards).unwrap() {
        let folder = folder.unwrap().path();
        if !folder.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&folder).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|e| e != "brd") {
                continue;
            }
            let bytes = std::fs::read(&file).unwrap();
            let out = Eagle.read(&bytes).unwrap();
            assert!(!said(&out, "too many times"), "{}", file.display());
            read += 1;
            pours += bytes.windows(8).filter(|w| *w == b"<polygon").count();
        }
    }
    assert!(read > 0 && pours > 0);
}

/// Whether a filled piece of the net covers the point.
fn filled(out: &ReadOutcome, net: &str, x: f64, y: f64) -> bool {
    let inside = |contour: &Contour| {
        let mut inside = false;
        for segment in &contour.segments {
            if let Segment::Line { from, to } = segment {
                if (from.y > y) != (to.y > y)
                    && x < (to.x - from.x) * (y - from.y) / (to.y - from.y) + from.x
                {
                    inside = !inside;
                }
            }
        }
        inside
    };
    out.board.copper.iter().any(|item| match item {
        CopperItem::Region {
            contour,
            holes,
            net: of,
            ..
        } => of.as_deref() == Some(net) && inside(contour) && !holes.iter().any(inside),
        _ => false,
    })
}

#[test]
fn a_pour_stays_out_of_the_whole_area_of_a_pour_that_goes_first() {
    // A has nothing of its net, so `orphans="no"` leaves it no copper. B still does not fill
    // A's outline, its 0.1 mm of pen, or the 0.5 mm that A states, which is more than B's.
    let lower = r#"<polygon layer="1" width="0.2" isolate="0.1" rank="2" orphans="yes"><vertex x="-5" y="-5"/><vertex x="15" y="-5"/><vertex x="15" y="15"/><vertex x="-5" y="15"/></polygon>"#;
    for orphans in ["yes", "no"] {
        let upper = square(
            0.0,
            &format!(r#"width="0.2" isolate="0.5" rank="1" orphans="{orphans}""#),
        );
        let out = board(&format!(
            r#"<signal name="A">{upper}</signal><signal name="B">{lower}</signal>"#
        ));
        assert_eq!(filled(&out, "A", 5.0, 5.0), orphans == "yes");
        assert!(!filled(&out, "B", 5.0, 5.0), "{:?}", out.notes);
        assert!(!filled(&out, "B", 10.55, 5.0), "{:?}", out.notes);
        assert!(filled(&out, "B", 10.65, 5.0), "{:?}", out.notes);
    }
}

#[test]
fn a_zone_behind_another_says_what_a_refill_in_kicad_adds() {
    let words = "1 copper zone(s) overlap the area of a zone of another net that goes first";
    let says = |out: &ReadOutcome| {
        out.board
            .pour_notes
            .iter()
            .any(|n| n.message.contains(words))
    };
    let upper = square(0.0, r#"width="0.4" isolate="0.5" rank="1" orphans="yes""#);
    for (x, overlaps) in [(5.0, true), (20.0, false)] {
        let lower = square(x, r#"width="0.4" isolate="0.5" rank="2" orphans="yes""#);
        let out = board(&format!(
            r#"<signal name="A">{upper}</signal><signal name="B">{lower}</signal>"#
        ));
        assert_eq!(out.board.pours.len(), 2, "{:?}", out.notes);
        assert_eq!(says(&out), overlaps, "{:?}", out.board.pour_notes);
    }
}
