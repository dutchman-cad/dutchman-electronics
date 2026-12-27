//! Footprint marks, net ties, locks, and groups, on our CC0 board `k10-marks`. The numbers are
//! those of its README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{InputFormat, MarkedItem, ReadOutcome};
use kicad_pcb::KiCad;

const BOARD: &str = include_str!("boards/k10-marks.kicad_pcb");

fn design(text: &str) -> ReadOutcome {
    kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap()
}

fn part(read: &ReadOutcome, designator: &str) -> usize {
    read.board
        .components
        .iter()
        .position(|c| c.designator == designator)
        .unwrap()
}

#[test]
fn every_footprint_mark_is_read() {
    let read = design(BOARD);
    let marks = |name: &str| {
        let found = read.board.marks.parts.get(&part(&read, name));
        let found = found.cloned().unwrap_or_default();
        [
            found.exclude_from_bom,
            found.exclude_from_position_files,
            found.board_only,
            found.allow_missing_courtyard,
            found.allow_solder_mask_bridges,
        ]
    };
    let none = [false; 5];
    assert_eq!(marks("R1"), none);
    assert_eq!(marks("R2"), [true, false, false, false, false]);
    assert_eq!(marks("R3"), [false, true, false, false, false]);
    assert_eq!(marks("R4"), [false, false, true, false, false]);
    assert_eq!(marks("R5"), none);
    assert_eq!(marks("R6"), [false, false, false, true, false]);
    assert_eq!(marks("R7"), [false, false, false, false, true]);
    assert_eq!(marks("R8"), [true, true, true, true, false]);
    for name in ["R5", "R8"] {
        assert!(!read.board.components[part(&read, name)].fitted, "{name}");
    }
    let tie = part(&read, "NT1");
    assert_eq!(
        read.board.marks.parts[&tie].net_tie_pad_groups,
        [vec!["1".to_string(), "2".to_string()]]
    );
    assert_eq!(
        read.board.marks.part_copper.values().collect::<Vec<_>>(),
        [&tie]
    );
}

#[test]
fn locks_and_groups_are_read() {
    let read = design(BOARD);
    let marks = &read.board.marks;
    assert!(marks.locked.contains(&MarkedItem::Part(part(&read, "J1"))));
    let names: Vec<&str> = marks.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Inner", "Power"]);
    assert!(marks.groups.iter().all(|g| g.locked));
    // R2 and R3.
    assert_eq!(marks.groups[0].members.len(), 2);
    // R1, a line, a track, a via, and the inner group.
    assert_eq!(marks.groups[1].members.len(), 5);
    assert!(marks.groups[1].members.contains(&MarkedItem::Group(0)));
}

#[test]
fn a_read_that_keeps_no_design_keeps_no_marks_and_says_so() {
    let read = KiCad.read(BOARD.as_bytes()).unwrap();
    assert_eq!(read.board.marks, Default::default());
    for words in [
        "(the marks are not retained)",
        "locked flag(s)",
        "net-tie pad group(s)",
        "editor group(s) of the board",
    ] {
        assert!(
            read.notes.iter().any(|n| n.message.contains(words)),
            "{words}: {:?}",
            read.notes
        );
    }
}

#[test]
fn an_unknown_mark_is_named() {
    let text = BOARD.replacen("(attr smd dnp)", "(attr smd dnp future_mark)", 1);
    assert_ne!(text, BOARD);
    let read = design(&text);
    assert!(read
        .notes
        .iter()
        .any(|n| n.message.contains("future_mark") && n.message.contains("omitted")));
}

#[test]
fn broken_groups_stay_bounded_and_are_never_a_cycle() {
    let base = BOARD.trim_end().strip_suffix(')').unwrap();
    let many = "\"6d61726b-7300-4000-8000-000000000400\" ".repeat(100_000);
    let text = format!(
        "{base}\n(group \"a\" (uuid \"a\") (members \"b\" \"a\" \"missing\" {many}))\n\
         (group \"b\" (uuid \"b\") (members \"a\"))\n\
         (group \"c\" (members))\n(group)\n)"
    );
    let read = design(&text);
    let groups = &read.board.marks.groups;
    // Follows each group's groups; a cycle would pass the number of groups.
    for start in 0..groups.len() {
        let mut waiting = vec![start];
        let mut seen = 0usize;
        while let Some(at) = waiting.pop() {
            seen += 1;
            assert!(seen <= groups.len(), "a cycle");
            waiting.extend(groups[at].members.iter().filter_map(|m| match m {
                MarkedItem::Group(child) => Some(*child),
                _ => None,
            }));
        }
    }
    assert!(read
        .board
        .marks
        .kept_notes
        .iter()
        .any(|n| n.message.contains("in a cycle")));
}

#[test]
fn a_footprint_opening_keeps_its_part_when_a_via_takes_an_earlier_one() {
    // The first circle is the opening of the via beside it, so it leaves the list of openings.
    let text = r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (25 "Edge.Cuts" user))
        (gr_circle (center 5 30) (end 5.45 30) (stroke (width 0) (type solid)) (fill yes)
            (layer "F.Mask"))
        (via (at 5 30) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (tenting (front yes) (back yes)))
        (footprint "probe:p" (layer "F.Cu") (at 10 10)
            (property "Reference" "U1" (at 0 0 0) (layer "F.SilkS") (hide yes))
            (fp_poly (pts (xy 0 0) (xy 3 0) (xy 3 1)) (stroke (width 0) (type solid)) (fill yes)
                (layer "F.Mask"))))"#;
    let read = design(text);
    assert_eq!(read.board.mask_openings.len(), 1);
    assert_eq!(
        read.board
            .marks
            .part_mask_openings
            .iter()
            .collect::<Vec<_>>(),
        [(&0, &part(&read, "U1"))]
    );
}

fn kept(read: &ReadOutcome) -> Vec<&str> {
    read.board
        .marks
        .kept_notes
        .iter()
        .map(|n| n.message.as_str())
        .collect()
}

/// A board with the given items, on two copper layers.
fn small(items: &str) -> String {
    format!(
        "(kicad_pcb (version 20260206) \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) {items})"
    )
}

#[test]
fn the_locks_inside_a_footprint_are_read() {
    let read = design(&small(
        "(zone (net \"A\") (layer \"F.Cu\") (locked yes) (fill yes) \
           (polygon (pts (xy 0 0) (xy 5 0) (xy 5 5))) \
           (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 5 0) (xy 5 5)))) \
         (footprint \"a:b\" (layer \"F.Cu\") (at 10 10) \
           (property \"Reference\" \"U1\" (locked yes) (at 0 0 0) (layer \"F.SilkS\") (hide yes)) \
           (pad \"1\" smd rect (locked yes) (at 0 0) (size 1 1) (layers \"F.Cu\")) \
           (pad \"2\" smd rect (at 2 0) (size 1 1) (layers \"F.Cu\")) \
           (pad \"3\" smd rect locked (at 4 0) (size 1 1) (layers \"F.Cu\")))",
    ));
    let pads: Vec<&str> = (read.board.marks.locked.iter())
        .filter_map(|item| match item {
            MarkedItem::Copper(i) => match &read.board.copper[*i] {
                board_model::CopperItem::Pad { number, .. } => number.as_deref(),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(pads, ["1", "3"]);
    // Only the hidden reference, which is nothing in the result, loses its lock.
    let lost: Vec<&str> = (kept(&read).into_iter())
        .filter(|n| n.contains("locked flag(s)"))
        .collect();
    assert_eq!(
        lost,
        ["1 locked flag(s) of hidden fields, or of other items that are not in the result, omitted"]
    );
}

#[test]
fn every_lock_of_a_saved_footprint_is_kept() {
    let read = design(include_str!("boards/k10-keeps.kicad_pcb"));
    let marks = &read.board.marks;
    assert!(!marks.locked.contains(&MarkedItem::Part(part(&read, "R1"))));
    let count = |kind: fn(&MarkedItem) -> bool| marks.locked.iter().filter(|m| kind(m)).count();
    // Its reference and the text "HERE", and its copper triangle.
    assert!(count(|m| matches!(m, MarkedItem::Text(_))) >= 2);
    assert_eq!(count(|m| matches!(m, MarkedItem::Copper(_))), 1);
    // A line, an arc, a circle, and a rectangle.
    assert!(count(|m| matches!(m, MarkedItem::Graphic(_))) >= 4);
}

/// 10,000 groups, each in the one before it, and the deepest listing the first one 990,000 times:
/// each listing would make a cycle. Walking the whole chain for each takes about 1e10 steps.
#[test]
fn deeply_nested_groups_listed_many_times_are_read_at_once() {
    let mut items = String::new();
    for i in 0..9_999 {
        items.push_str(&format!(
            "(group \"\" (uuid \"g{i}\") (members \"g{}\"))",
            i + 1
        ));
    }
    let many = "\"g0\" ".repeat(990_000);
    items.push_str(&format!("(group \"\" (uuid \"g9999\") (members {many}))"));
    let read = design(&small(&items));
    assert!(
        kept(&read)
            .iter()
            .any(|n| n.starts_with("990000 editor group(s) or member(s)")),
        "{:?}",
        kept(&read)
    );
}

/// 258 pad groups, two past the 256 kept, the first with 1,027 pads, three past the 1,024.
#[test]
fn net_ties_past_the_limits_are_counted() {
    let long = vec!["1"; 1_027].join(",");
    let others = "\"1,2\" ".repeat(257);
    let read = design(&small(&format!(
        "(footprint \"a:b\" (layer \"F.Cu\") (at 10 10) \
           (property \"Reference\" \"NT1\" (at 0 0 0) (layer \"F.SilkS\") (hide yes)) \
           (net_tie_pad_groups \"{long}\" {others}) \
           (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\")))"
    )));
    assert!(
        kept(&read)
            .iter()
            .any(|n| n.starts_with("5 net-tie pad group(s)")),
        "{:?}",
        kept(&read)
    );
}

#[test]
fn an_item_that_says_it_is_not_locked_has_no_lock_to_lose() {
    let pad = |lock: &str| {
        small(&format!(
            "(footprint \"a:b\" (layer \"F.Cu\") (at 10 10) \
               (property \"Reference\" \"U1\" (at 0 0 0) (layer \"F.SilkS\") (hide yes)) \
               (pad \"1\" smd rect {lock} (at 0 0) (size 1 1) (layers \"F.Cu\")))"
        ))
    };
    let said = |lock: &str| {
        let read = design(&pad(lock));
        let kept = kept(&read).iter().any(|n| n.contains("locked flag"));
        kept || read.notes.iter().any(|n| n.message.contains("locked flag"))
    };
    assert!(said("(locked yes)"));
    assert!(!said("(locked no)"));
}
