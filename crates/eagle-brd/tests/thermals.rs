#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Thermal reliefs in pours, by the rule in "Thermal reliefs" of docs/eagle/format-notes.md.
//! The boards are small hand-made ones with numbers of our own.
use board_model::{
    Contour, CopperItem, InputFormat, PadConnection, PadZone, PourThermal, ReadOutcome, Segment,
};
use eagle_brd::Eagle;

/// Our gap, in millimeters.
const GAP: f64 = 0.3;
const RULES: &str =
    r#"<param name="slThermalIsolate" value="0.3mm"/><param name="slThermalsForVias" value="0"/>"#;
const ROUND: &str = r#"<pad name="1" x="0" y="0" drill="1" diameter="2"/>"#;

/// A square pour of net GND from (0, 0) to (10, 10) with a part U1 at (5, 5), whose pad 1 is on
/// GND. `extra` is more of the GND signal, `other` more signals.
struct Board<'a> {
    rules: &'a str,
    polygon: &'a str,
    pads: &'a str,
    rotation: &'a str,
    extra: &'a str,
    other: &'a str,
}

impl Default for Board<'_> {
    fn default() -> Self {
        Board {
            rules: RULES,
            polygon: r#"width="0.2" isolate="0.3""#,
            pads: ROUND,
            rotation: "R0",
            extra: "",
            other: "",
        }
    }
}

impl Board<'_> {
    fn read(&self) -> ReadOutcome {
        let Board {
            rules,
            polygon,
            pads,
            rotation,
            extra,
            other,
        } = self;
        let contacts: String = (1..=pads.matches("name=").count())
            .map(|n| format!(r#"<contactref element="U1" pad="{n}"/>"#))
            .collect();
        let xml = format!(
            r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P">{pads}</package></packages></library></libraries><designrules>{rules}</designrules><elements><element name="U1" library="L" package="P" x="5" y="5" rot="{rotation}"/></elements><signals><signal name="GND">{contacts}<polygon layer="1" {polygon}><vertex x="0" y="0"/><vertex x="10" y="0"/><vertex x="10" y="10"/><vertex x="0" y="10"/></polygon>{extra}</signal>{other}</signals></board></drawing></eagle>"#
        );
        Eagle.read(xml.as_bytes()).unwrap()
    }
}

fn inside(contour: &Contour, (x, y): (f64, f64)) -> bool {
    let mut odd = false;
    for segment in &contour.segments {
        let Segment::Line { from, to } = *segment else {
            return false;
        };
        if (from.y > y) != (to.y > y)
            && x < (to.x - from.x) * (y - from.y) / (to.y - from.y) + from.x
        {
            odd = !odd;
        }
    }
    odd
}

/// Whether the fill has copper at this place, given from the part's place.
fn filled(out: &ReadOutcome, x: f64, y: f64) -> bool {
    let at = (5.0 + x, 5.0 + y);
    out.board.copper.iter().any(|item| {
        matches!(item, CopperItem::Region { contour, holes, .. }
            if inside(contour, at) && !holes.iter().any(|hole| inside(hole, at)))
    })
}

/// The width of the copper across the middle of the gap beyond a pad that reaches `half` along
/// +X from the part's place.
fn spoke(out: &ReadOutcome, half: f64) -> f64 {
    let step = 0.001;
    let x = half + GAP / 2.0;
    let run = |sign: f64| {
        (0..1000)
            .take_while(|&k| filled(out, x, sign * (f64::from(k) + 0.5) * step))
            .count()
    };
    f64::from(u32::try_from(run(1.0) + run(-1.0)).unwrap()) * step
}

fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

/// The four places in the middle of the gap on the axes, and the four on the diagonals, of a
/// round pad of this radius.
fn ring(out: &ReadOutcome, radius: f64) -> ([bool; 4], [bool; 4]) {
    let r = radius + GAP / 2.0;
    let d = r * std::f64::consts::FRAC_1_SQRT_2;
    (
        [(r, 0.0), (0.0, r), (-r, 0.0), (0.0, -r)].map(|(x, y)| filled(out, x, y)),
        [(d, d), (-d, d), (-d, -d), (d, -d)].map(|(x, y)| filled(out, x, y)),
    )
}

#[test]
fn the_gap_is_the_design_rules_and_four_spokes_run_along_x_and_y() {
    let out = Board {
        polygon: r#"width="0.2" isolate="1""#,
        ..Board::default()
    }
    .read();
    assert_eq!(ring(&out, 1.0), ([true; 4], [false; 4]));
    // The ring is 0.3 wide, although the polygon isolates by 1.
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let at = |r: f64| filled(&out, r * diagonal, r * diagonal);
    assert!(!at(1.0 + GAP - 0.01));
    assert!(at(1.0 + GAP + 0.01));
    assert!(!said(&out, "thermal reliefs"), "{:?}", out.notes);
}

#[test]
fn a_cutout_takes_the_spoke_that_it_covers() {
    // Its line is 0.2 wide, so copper stops at x = 6.05, inside the gap along +X.
    let cutout = r#"<signal name="CUT"><polygon width="0.2032" layer="1" pour="cutout"><vertex x="6.15" y="4.5"/><vertex x="7" y="4.5"/><vertex x="7" y="5.5"/><vertex x="6.15" y="5.5"/></polygon></signal>"#;
    let out = Board {
        other: cutout,
        ..Board::default()
    }
    .read();
    assert_eq!(ring(&out, 1.0), ([false, true, true, true], [false; 4]));
}

#[test]
fn the_spoke_width_follows_the_drill_or_the_smaller_side_and_the_pen() {
    for (pad, half, width) in [
        // With a hole: twice the pen, at most half the drill, at least the pen.
        (ROUND, 1.0, 0.4),
        (
            r#"<pad name="1" x="0" y="0" drill="0.6" diameter="1.4"/>"#,
            0.7,
            0.3,
        ),
        // A spoke as wide as the pen stays after the pen fit.
        (
            r#"<pad name="1" x="0" y="0" drill="0.3" diameter="1"/>"#,
            0.5,
            0.2,
        ),
        // On the surface: the same, with the smaller side.
        (
            r#"<smd name="1" x="0" y="0" dx="2" dy="1" layer="1"/>"#,
            1.0,
            0.4,
        ),
        (
            r#"<smd name="1" x="0" y="0" dx="1.5" dy="0.6" layer="1"/>"#,
            0.75,
            0.3,
        ),
        (
            r#"<smd name="1" x="0" y="0" dx="1" dy="0.3" layer="1"/>"#,
            0.5,
            0.2,
        ),
    ] {
        let out = Board {
            pads: pad,
            ..Board::default()
        }
        .read();
        let got = spoke(&out, half);
        assert!((got - width).abs() <= 0.007, "{pad}: {got}");
        assert!(!said(&out, "thermal reliefs"), "{:?}", out.notes);
    }
}

#[test]
fn a_via_joins_solidly_and_another_setting_is_not_measured() {
    let via = r#"<via x="2" y="2" drill="0.3" diameter="1" extent="1-16"/>"#;
    let read = |rules: &str| {
        Board {
            rules,
            extra: via,
            ..Board::default()
        }
        .read()
    };
    let gap = r#"<param name="slThermalIsolate" value="0.3mm"/>"#;
    for (rules, noted) in [
        (RULES.to_string(), false),
        (
            format!(r#"{gap}<param name="slThermalsForVias" value="1"/>"#),
            true,
        ),
        (gap.to_string(), true),
    ] {
        let out = read(&rules);
        // Where the ring of a relief would be.
        assert!(filled(&out, -3.0 + 0.46, -3.0 + 0.46), "{rules}");
        assert_eq!(
            said(&out, "were not drawn for 1 via(s)"),
            noted,
            "{:?}",
            out.notes
        );
    }
}

#[test]
fn a_pad_or_a_polygon_without_thermals_joins_solidly() {
    let off = Board {
        pads: r#"<pad name="1" x="0" y="0" drill="1" diameter="2" thermals="no"/>"#,
        ..Board::default()
    }
    .read();
    assert_eq!(ring(&off, 1.0), ([true; 4], [true; 4]));
    assert!(!said(&off, "thermal"), "{:?}", off.notes);
    let [(&index, settings)] = off.board.zone_settings.pads.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", off.board.zone_settings.pads);
    };
    assert!(matches!(off.board.copper[index], CopperItem::Pad { .. }));
    assert_eq!(settings.connection, Some(PadConnection::Solid));

    let solid = Board {
        polygon: r#"width="0.2" isolate="0.3" thermals="no""#,
        ..Board::default()
    }
    .read();
    assert_eq!(ring(&solid, 1.0), ([true; 4], [true; 4]));
    assert!(!said(&solid, "thermal"), "{:?}", solid.notes);
    assert_eq!(solid.board.pours[0].thermal, Some(PourThermal::Solid));
    assert!(solid.board.zone_settings.pads.is_empty());
}

#[test]
fn a_turned_pad_stays_solid_and_a_quarter_turn_does_not() {
    let pads = r#"<smd name="1" x="0" y="0" dx="2" dy="1" layer="1"/>"#;
    let read = |rotation: &str| {
        Board {
            pads,
            rotation,
            ..Board::default()
        }
        .read()
    };
    let turned = read("R45");
    assert!(
        said(&turned, "turned by other than a quarter turn"),
        "{:?}",
        turned.notes
    );
    // Beyond the middle of the long side, along the pad's own turned axis.
    let at = (0.5 + GAP / 2.0) * std::f64::consts::FRAC_1_SQRT_2;
    assert!(filled(&turned, -at - 0.3, at - 0.3));

    let quarter = read("R90");
    assert!(!said(&quarter, "thermal reliefs"), "{:?}", quarter.notes);
    // The long side lies along Y now, so the pad reaches 0.5 along X.
    assert!((spoke(&quarter, 0.5) - 0.4).abs() <= 0.007);
    assert!(!filled(&quarter, 0.5 + GAP / 2.0, 0.5));
}

#[test]
fn an_offset_pad_with_a_hole_stays_solid() {
    let out = Board {
        pads: r#"<pad name="1" x="0" y="0" drill="1" diameter="1.5" shape="offset"/>"#,
        ..Board::default()
    }
    .read();
    assert!(
        said(&out, "spokes on offset pads with a hole"),
        "{:?}",
        out.notes
    );
    assert!(filled(&out, 1.5, 0.8));
}

#[test]
fn a_long_pad_takes_spokes_from_its_ends_and_from_the_middle_of_its_sides() {
    // 1.6 high and twice that long, on a drill of 1 under a pen of 0.2: spokes 0.4 wide.
    let pads = r#"<pad name="1" x="0" y="0" drill="1" diameter="1.6" shape="long"/>"#;
    for (rotation, turned) in [("R0", false), ("R90", true), ("R180", false)] {
        let out = Board {
            pads,
            rotation,
            ..Board::default()
        }
        .read();
        // A place given along and across the pad's axis.
        let at = |along: f64, across: f64| {
            if turned {
                filled(&out, across, along)
            } else {
                filled(&out, along, across)
            }
        };
        for sign in [1.0, -1.0] {
            assert!(
                at(sign * (1.6 + GAP / 2.0), 0.0),
                "{rotation}: an end spoke"
            );
            assert!(
                at(0.0, sign * (0.8 + GAP / 2.0)),
                "{rotation}: a side spoke"
            );
            // The side spokes are 0.4 wide, and the rest of each side is open.
            assert!(at(0.19, sign * (0.8 + GAP / 2.0)), "{rotation}");
            assert!(!at(0.22, sign * (0.8 + GAP / 2.0)), "{rotation}");
            assert!(!at(0.8, sign * (0.8 + GAP / 2.0)), "{rotation}");
            assert!(!at(-0.8, sign * (0.8 + GAP / 2.0)), "{rotation}");
            assert!(!at(sign * (1.6 + GAP / 2.0), 0.4), "{rotation}");
        }
        if !turned {
            assert!((spoke(&out, 1.6) - 0.4).abs() <= 0.007, "{rotation}");
        }
        assert!(!said(&out, "thermal reliefs"), "{:?}", out.notes);
    }
}

#[test]
fn a_long_pad_is_round_inside_and_its_spokes_start_at_that_ring() {
    // The inner ring is 1 + 2 x 0.25 across, so it reaches 0.75 from the center.
    let xml = format!(
        r#"<eagle version="9"><drawing><layers/><board><designrules><param name="layerSetup" value="(1+2*15+16)"/>{RULES}<param name="rvPadInner" value="0.25"/><param name="rlMinPadInner" value="0.1mm"/><param name="rlMaxPadInner" value="0.5mm"/></designrules><libraries><library name="L"><packages><package name="P"><pad name="1" x="0" y="0" drill="1" diameter="1.6" shape="long"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="5" y="5"/></elements><signals><signal name="GND"><contactref element="U1" pad="1"/><polygon layer="2" width="0.2" isolate="0.3"><vertex x="0" y="0"/><vertex x="10" y="0"/><vertex x="10" y="10"/><vertex x="0" y="10"/></polygon></signal></signals></board></drawing></eagle>"#
    );
    let out = Eagle.read(xml.as_bytes()).unwrap();
    assert!((spoke(&out, 0.75) - 0.4).abs() <= 0.007);
    let r = 0.75 + GAP / 2.0;
    for (x, y) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
        assert!(filled(&out, x, y), "{x} {y}");
    }
    let d = r * std::f64::consts::FRAC_1_SQRT_2;
    assert!(!filled(&out, d, d));
    // Beyond the ring and its gap there is pour, although the outer shape reaches 1.6.
    assert!(filled(&out, 1.2, 0.4));
    assert!(!said(&out, "thermal reliefs"), "{:?}", out.notes);
}

#[test]
fn without_a_gap_rule_pads_stay_solid_with_a_note() {
    for rules in [
        "",
        r#"<param name="slThermalIsolate" value="0mil"/>"#,
        r#"<param name="slThermalIsolate" value="wide"/>"#,
    ] {
        let out = Board {
            rules,
            ..Board::default()
        }
        .read();
        assert_eq!(ring(&out, 1.0), ([true; 4], [true; 4]), "{rules}");
        assert!(said(&out, "no readable slThermalIsolate"), "{rules}");
        assert_eq!(out.board.pours[0].thermal, Some(PourThermal::Solid));
    }
}

#[test]
fn a_pad_whose_four_spokes_are_blocked_is_named() {
    // A short track of another net across the end of each spoke.
    let track = |x1: f64, y1: f64, x2: f64, y2: f64| {
        format!(r#"<wire x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" width="0.2" layer="1"/>"#)
    };
    let other = format!(
        r#"<signal name="SIG">{}{}{}{}</signal>"#,
        track(6.6, 4.7, 6.6, 5.3),
        track(3.4, 4.7, 3.4, 5.3),
        track(4.7, 6.6, 5.3, 6.6),
        track(4.7, 3.4, 5.3, 3.4),
    );
    let out = Board {
        other: &other,
        ..Board::default()
    }
    .read();
    assert!(
        said(&out, "1 pad(s) with no spoke to their pour (first: U1.1)"),
        "{:?}",
        out.notes
    );
    // Three blocked spokes still leave one, and no note.
    let other = other.replace(&track(4.7, 3.4, 5.3, 3.4), "");
    let out = Board {
        other: &other,
        ..Board::default()
    }
    .read();
    assert!(!said(&out, "with no spoke"), "{:?}", out.notes);
}

#[test]
fn zones_say_the_reliefs_and_each_pad_that_differs() {
    let pads = r#"<smd name="1" x="-3" y="0" dx="2" dy="1" layer="1"/><smd name="2" x="0" y="0" dx="1" dy="0.6" layer="1"/><pad name="3" x="3" y="0" drill="1" diameter="1.8" shape="octagon"/>"#;
    let out = Board {
        pads,
        ..Board::default()
    }
    .read();
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?} {:?}", out.board.pours, out.notes);
    };
    assert_eq!(
        pour.thermal,
        Some(PourThermal::Relief {
            gap: GAP,
            spoke_width: 0.4,
            spoke_count: 4,
            spoke_angle: Some(90.0),
        })
    );
    let number = |index: usize| match &out.board.copper[index] {
        CopperItem::Pad { number, .. } | CopperItem::PolygonPad { number, .. } => {
            number.clone().unwrap()
        }
        item => panic!("{item:?}"),
    };
    let settings: Vec<(String, PadZone)> = out
        .board
        .zone_settings
        .pads
        .iter()
        .map(|(&index, settings)| (number(index), *settings))
        .collect();
    let angle = PadZone {
        spoke_angle: Some(90.0),
        ..PadZone::default()
    };
    let narrow = PadZone {
        spoke_width: Some(0.3),
        ..angle
    };
    assert_eq!(settings, [("2".into(), narrow), ("3".into(), angle)]);
    assert!(out.board.pour_notes.iter().all(|n| {
        !n.message.contains("thermal reliefs") && !n.message.contains("spoke widths")
    }));
}

#[test]
fn a_pad_under_polygons_of_two_widths_takes_the_narrower_spoke() {
    let bottom = r#"<polygon width="0.1" isolate="0.3" layer="16"><vertex x="0" y="0"/><vertex x="10" y="0"/><vertex x="10" y="10"/><vertex x="0" y="10"/></polygon>"#;
    let out = Board {
        extra: bottom,
        ..Board::default()
    }
    .read();
    assert_eq!(out.board.pours.len(), 2, "{:?}", out.notes);
    let widths: Vec<_> = out
        .board
        .zone_settings
        .pads
        .values()
        .map(|p| p.spoke_width)
        .collect();
    assert_eq!(widths, [Some(0.2)]);
    assert!(out
        .board
        .pour_notes
        .iter()
        .any(|n| n.message.contains("take the narrower one")));
}
