//! Boards of KiCad 4 and 5, checked against what KiCad 10.0.9 saves after opening them (the
//! `k5-*` boards in `tests/boards`; their README files have the numbers).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{
    Board, Contour, CopperItem, Graphic, InputFormat, ModelRef, ReadOutcome, Segment, Severity,
    Text,
};
use kicad_pcb::{board_rules, KiCad};

fn bytes(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(format!("{name}.kicad_pcb"));
    std::fs::read(path).unwrap()
}

fn read(name: &str) -> ReadOutcome {
    KiCad.read(&bytes(name)).unwrap()
}

/// An item as text with its numbers to a thousandth.
fn short(item: impl std::fmt::Debug) -> String {
    format!("{item:.3?}")
        .replace("-0.000", "0.000")
        .replace("360.000", "0.000")
}

fn sorted<T: std::fmt::Debug>(items: &[T]) -> Vec<String> {
    let mut all: Vec<String> = items.iter().map(short).collect();
    all.sort();
    all
}

/// The texts, each with the name of its part: KiCad 10 saves the parts in another order.
fn texts(board: &Board) -> Vec<String> {
    let named = board.texts.iter().map(|text| {
        let part = text.component.map(|i| &board.components[i].designator);
        let text = Text {
            component: None,
            ..text.clone()
        };
        short((part, text))
    });
    let mut all: Vec<String> = named.collect();
    all.sort();
    all
}

/// The copper that is not a zone's fill, each with its paste and zone settings. KiCad 10 states
/// the protection of every via, so that is left aside.
fn copper(board: &Board) -> Vec<String> {
    let mut all: Vec<String> = board
        .copper
        .iter()
        .enumerate()
        .filter(|(_, item)| !matches!(item, CopperItem::Region { .. }))
        .map(|(i, item)| {
            let mut item = item.clone();
            if let CopperItem::Via { protection, .. } = &mut item {
                *protection = Default::default();
            }
            short((
                item,
                board.pad_paste.get(&i),
                board.hole_paste.get(&i),
                board.zone_settings.pads.get(&i),
            ))
        })
        .collect();
    all.sort();
    all
}

/// The box of a contour of straight pieces.
fn bounds(contour: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for segment in &contour.segments {
        let Segment::Line { from, to } = segment else {
            unreachable!("a fill has straight pieces")
        };
        for p in [from, to] {
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
    }
    b
}

fn area(contour: &Contour) -> f64 {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            Segment::Arc { .. } => unreachable!("a fill has straight pieces"),
        })
        .sum::<f64>()
        .abs()
}

/// Each fill's box, area, and hole boxes, by where it lies.
fn fills(board: &Board) -> Vec<([f64; 4], f64, Vec<[f64; 4]>)> {
    let mut all: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            // The drawn copper triangle has no net and is no fill.
            CopperItem::Region {
                contour,
                holes,
                net: Some(_),
                ..
            } => Some((
                bounds(contour),
                area(contour),
                holes.iter().map(bounds).collect::<Vec<_>>(),
            )),
            _ => None,
        })
        .collect();
    all.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    all
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.001)
}

fn no_dropped(outcome: &ReadOutcome, allowed: &[&str]) {
    for note in &outcome.notes {
        assert!(
            note.severity != Severity::Dropped
                || allowed.iter().any(|word| note.message.contains(word)),
            "{}",
            note.message
        );
    }
}

#[test]
fn a_kicad_5_board_reads_as_kicad_10_saves_it() {
    let (old, new) = (read("k5-board"), read("k5-board-upgraded"));
    // Both copies have the same drawings on layers that are not read. The board model has no
    // place for the title block and the smallest mask web.
    let lost = [
        "Dwgs.User",
        "F.Fab",
        "B.Fab",
        "title block",
        "solder_mask_min_width",
    ];
    no_dropped(&old, &lost);
    let (old, new) = (old.board, new.board);
    assert_eq!(copper(&old), copper(&new));
    assert_eq!(sorted(&old.graphics), sorted(&new.graphics));
    assert_eq!(texts(&old), texts(&new));
    assert_eq!(sorted(&old.mask_openings), sorted(&new.mask_openings));
    // KiCad 10 saves every part with a `Datasheet` and a `Description` field, both empty, which
    // the old file does not have. R1's hidden `user` text is the field `Field4` in both.
    let mut saved_parts = new.components.clone();
    for part in &mut saved_parts {
        for name in ["Datasheet", "Description"] {
            assert_eq!(part.properties.remove(name).as_deref(), Some(""));
        }
        let hidden = part.properties.get("Field4").map(String::as_str);
        let wanted = (part.designator == "R1").then_some("hidden");
        assert_eq!(hidden, wanted, "{}", part.designator);
        assert_eq!(part.properties.len(), usize::from(wanted.is_some()));
    }
    assert_eq!(sorted(&old.components), sorted(&saved_parts));
    assert_eq!(sorted(&old.keepouts), sorted(&new.keepouts));
    assert_eq!(old.outline.outer.segments.len(), 5);
    assert_eq!(
        sorted(&old.outline.outer.segments).len(),
        sorted(&new.outline.outer.segments).len()
    );
    assert_eq!(old.thickness, new.thickness);
    assert_eq!(old.solder_mask_expansion, Some(0.07));
    let names = |b: &Board| b.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&old), names(&new));

    // The fills, widened by half the minimum width, as KiCad widens them.
    let (a, b) = (fills(&old), fills(&new));
    assert_eq!(a.len(), 2);
    assert_eq!(b.len(), 2);
    for (ours, kicad) in a.iter().zip(&b) {
        assert!(near(ours.0, kicad.0), "{:?} {:?}", ours.0, kicad.0);
        assert!((ours.1 - kicad.1).abs() < 0.01, "{} {}", ours.1, kicad.1);
        assert_eq!(ours.2.len(), kicad.2.len());
        assert!(ours.2.iter().zip(&kicad.2).all(|(a, b)| near(*a, *b)));
    }
    assert!(near(a[0].0, [112.0, -136.0, 124.0, -126.0]), "{:?}", a[0].0);
    assert!(near(a[1].0, [112.0, -122.0, 124.0, -112.0]), "{:?}", a[1].0);
    assert!(near(a[1].2[0], [116.2, -118.8, 118.8, -115.2]));

    // The zones stay zones.
    assert_eq!(old.pours.len(), 2);
    assert_eq!(new.pours.len(), 2);
    let settings = |b: &Board| {
        let mut all: Vec<String> = b
            .pours
            .iter()
            .enumerate()
            .map(|(i, p)| {
                // The settings hold the ID that KiCad 10 makes from the zone's old time stamp.
                let own = b.zone_settings.pours.get(&i);
                short((&p.outline, &p.net, p.clearance, p.thermal, own))
            })
            .collect();
        all.sort();
        all
    };
    assert_eq!(settings(&old), settings(&new));
    assert!(settings(&old)
        .iter()
        .all(|s| s.contains("00000000-0000-0000-0000-00005f00000")));
}

#[test]
fn hidden_texts_of_a_footprint_are_the_fields_kicad_10_makes_of_them() {
    let (old, new) = (read("k5-hidden-texts"), read("k5-hidden-texts-upgraded"));
    let fields = |board: &Board, name: &str| {
        let part = board.components.iter().find(|c| c.designator == name);
        let mut fields = part.unwrap().properties.clone();
        fields.retain(|name, _| name.starts_with("Field"));
        fields.into_iter().collect::<Vec<_>>()
    };
    let wanted = |all: &[(&str, &str)]| {
        let own = |(name, value): &(&str, &str)| (name.to_string(), value.to_string());
        all.iter().map(own).collect::<Vec<_>>()
    };
    let first = wanted(&[
        ("Field4", "first"),
        ("Field5", "second"),
        ("Field6", "${REFERENCE}"),
        ("Field7", ""),
        ("Field8", "first"),
    ]);
    let second = wanted(&[("Field4", "early"), ("Field5", "late")]);
    for board in [&old.board, &new.board] {
        assert_eq!(fields(board, "U1"), first);
        assert_eq!(fields(board, "U2"), second);
    }
    assert_eq!(texts(&old.board), texts(&new.board));
    // Nothing of them is lost, so no note says that a hidden text is.
    assert!(!old.notes.iter().any(|n| n.message.contains("hidden text")));
}

#[test]
fn a_3d_model_position_is_read_in_inches() {
    let board = read("k5-board").board;
    let r1 = board
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let ModelRef { offset, .. } = &r1.models[0];
    for (got, want) in offset.iter().zip([2.54, 5.08, 7.62]) {
        assert!((got - want).abs() < 0.001, "{got} {want}");
    }
}

#[test]
fn net_classes_and_minimums_come_from_the_board() {
    let board = read("k5-board").board;
    assert_eq!(board.net_classes.len(), 1);
    assert_eq!(board.net_classes[0].name, "Power");
    assert!(board.net_classes[0].nets.contains("VCC"));
    let rules = board_rules(&bytes("k5-board")).unwrap();
    let [default, power] = rules.classes.as_slice() else {
        panic!("{:?}", rules.classes)
    };
    assert_eq!(default.name, "Default");
    assert_eq!(default.clearance, Some(0.2));
    assert_eq!(default.nets.len(), 2);
    assert_eq!(power.clearance, Some(0.3));
    assert_eq!(power.track_width, Some(0.6));
    assert_eq!(power.via_diameter, Some(1.0));
    assert_eq!(power.via_drill, Some(0.5));
    assert_eq!(power.diff_pair_width, Some(0.2));
    assert_eq!(power.diff_pair_gap, Some(0.25));
    for (key, value) in [
        ("min_track_width", 0.15),
        ("min_via_diameter", 0.4),
        ("min_through_hole_diameter", 0.3),
        ("min_microvia_diameter", 0.2),
        ("min_microvia_drill", 0.1),
    ] {
        assert_eq!(rules.minimums[key].as_f64(), Some(value), "{key}");
    }
    assert!(board_rules(&bytes("k5-board-upgraded")).is_none());
}

#[test]
fn renamed_copper_layers_get_their_standard_names() {
    let (old, new) = (read("k5-names"), read("k5-names-upgraded"));
    no_dropped(&old, &["their tie to the part is omitted"]);
    let (old, new) = (old.board, new.board);
    assert_eq!(copper(&old), copper(&new));
    for name in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"] {
        assert!(old.layers.iter().any(|l| l.name == name), "{name}");
    }
    let mut shown: Vec<_> = old.shown_names.iter().collect();
    shown.sort();
    let mut kicad: Vec<_> = new.shown_names.iter().collect();
    kicad.sort();
    assert_eq!(shown, kicad);
    assert_eq!(shown.len(), 4);
    let (a, b) = (fills(&old), fills(&new));
    assert!(near(a[0].0, [0.875, -8.125, 8.125, -0.875]), "{:?}", a[0].0);
    assert!(near(a[0].0, b[0].0));
    assert!((a[0].1 - b[0].1).abs() < 0.01);
}

#[test]
fn old_text_markup_reads_as_kicad_10_writes_it() {
    let (old, new) = (read("k5-text").board, read("k5-text-upgraded").board);
    // The dimension's text is the stored one, which KiCad 10 computes again.
    let words = |b: &Board| {
        let mut all: Vec<String> = b
            .texts
            .iter()
            .map(|t| t.content.clone())
            .filter(|t| !t.ends_with(" mm") && !t.ends_with(" in"))
            .collect();
        all.sort();
        all
    };
    assert_eq!(words(&old), words(&new));
    assert!(words(&old).iter().any(|w| w == "~{AB} CD"));
    assert!(old.texts.iter().any(|t| t.content == "20.000 mm"));
    let nets = |b: &Board| {
        let mut all: Vec<String> = b
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Pad { net, .. } => net.clone(),
                _ => None,
            })
            .collect();
        all.sort();
        all
    };
    assert_eq!(nets(&old), ["GND", "~{CS}"]);
    assert_eq!(nets(&old), nets(&new));
}

#[test]
fn a_saved_dimension_is_drawn_from_its_lines() {
    let outcome = read("k5-text");
    let dimension = outcome
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Line { width, .. } if (width - 0.3).abs() < 0.001))
        .count();
    assert_eq!(dimension, 7);
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.message.contains("KiCad 5 dimension(s)")));
}

#[test]
fn old_fill_modes_keep_what_can_be_filled_again() {
    let (old, new) = (read("k5-text").board, read("k5-text-upgraded").board);
    // The zone with the segment fill stays a zone; the hatch smoothing is a setting we do not
    // carry, so that zone stays fixed copper in both.
    assert_eq!(old.pours.len(), 1);
    assert_eq!(new.pours.len(), 1);
    let (a, b) = (fills(&old), fills(&new));
    assert_eq!(a.len(), 2);
    for (ours, kicad) in a.iter().zip(&b) {
        assert!(near(ours.0, kicad.0), "{:?} {:?}", ours.0, kicad.0);
    }
}

#[test]
fn every_read_version_reads_and_the_others_say_what_to_do() {
    let text = String::from_utf8(bytes("k5-board")).unwrap();
    for version in [4, 20160815, 20170123, 20170920, 20171114, 20171130] {
        let text = text.replace("(version 20171130)", &format!("(version {version})"));
        let board = KiCad.read(text.as_bytes()).unwrap().board;
        assert_eq!(board.components.len(), 3, "{version}");
    }
    for version in [3, 20160814, 20171129, 20171131] {
        let text = text.replace("(version 20171130)", &format!("(version {version})"));
        let outcome = KiCad.read(text.as_bytes()).unwrap();
        assert!(outcome.board.copper.is_empty(), "{version}");
        assert!(outcome.notes[0].message.contains("KiCad 6 or newer"));
    }
}

/// A board of our own in the form KiCad 5 saves, whose vias mostly state no drill. KiCad
/// 11.0.0-rc1, run as a program on it (`kicad-cli pcb upgrade` and `pcb export drill`), gives
/// each via without one the drill of its net's class: 0.4 (Default) for `GND`, for `LOOSE`,
/// which no class lists, and for no net, 0.6 (Power) for `VCC`, and Power's `uvia_drill` of 0.2
/// for the micro via. The `via_drill` of 0.25 under `setup` is used for none of them.
#[test]
fn a_via_without_a_drill_has_the_drill_of_its_net_class() {
    let classes = |power: &str| {
        format!(
            "(kicad_pcb (version 20171130) (host pcbnew \"(5.1.12)\")
  (layers (0 F.Cu signal) (1 In1.Cu signal) (2 In2.Cu signal) (31 B.Cu signal))
  (setup (via_size 0.8) (via_drill 0.25) (uvia_size 0.5) (uvia_drill 0.12))
  (net 0 \"\") (net 1 GND) (net 2 VCC) (net 3 LOOSE)
  (net_class Default \"\" (via_dia 0.8) (via_drill 0.4) (uvia_drill 0.15) (add_net GND))
  (net_class Power \"\" (via_dia 1.2) {power} (add_net VCC))
  (via (at 110 110) (size 0.8) (layers F.Cu B.Cu) (net 1))
  (via (at 120 110) (size 1.2) (layers F.Cu B.Cu) (net 2))
  (via (at 130 110) (size 1.2) (drill 0.3) (layers F.Cu B.Cu) (net 2))
  (via (at 140 110) (size 0.8) (layers F.Cu B.Cu) (net 3))
  (via (at 150 110) (size 0.8) (layers F.Cu B.Cu) (net 0))
  (via micro (at 110 120) (size 0.6) (layers F.Cu In1.Cu) (net 2))
  (via blind (at 120 120) (size 1.2) (layers F.Cu In2.Cu) (net 2))
)"
        )
    };
    let drills = |text: String| {
        let outcome = KiCad.read(text.as_bytes()).unwrap();
        let drills: Vec<f64> = outcome
            .board
            .copper
            .iter()
            .filter_map(|item| match item {
                CopperItem::Via { drill, .. } => Some(*drill),
                _ => None,
            })
            .collect();
        let dropped = outcome
            .notes
            .iter()
            .any(|n| n.message.contains("via(s) with unreadable numbers"));
        (drills, dropped)
    };
    assert_eq!(
        drills(classes("(via_drill 0.6) (uvia_drill 0.2)")),
        (vec![0.4, 0.6, 0.3, 0.4, 0.4, 0.2, 0.6], false)
    );
    // A class that states no drill: we don't guess one for its vias, and say so.
    assert_eq!(
        drills(classes("(uvia_drill 0.2)")),
        (vec![0.4, 0.3, 0.4, 0.4, 0.2], true)
    );
}
