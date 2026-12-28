//! Small boards of our own that ask for far more work or memory than their size, read the way a
//! conversion to a design reads them. Each must come back quickly, with a note or an error.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::BTreeSet;
use std::fmt::Write as _;

use board_model::{CopperItem, ReadError, ReadOutcome};
use kicad_pcb::{read_for_design, Variables};

/// A KiCad 10 board with `inner` inner copper layers and these items.
fn board(inner: usize, items: &str) -> String {
    let mut layers = String::from("(0 \"F.Cu\" signal)(2 \"B.Cu\" signal)(5 \"F.SilkS\" user)");
    for n in 1..=inner {
        write!(layers, "({} \"In{n}.Cu\" signal)", 2 * n + 2).unwrap();
    }
    format!("(kicad_pcb (version 20260206) (generator \"test\") (layers {layers}) {items})")
}

fn read(text: &str) -> Result<ReadOutcome, ReadError> {
    read_for_design(text.as_bytes(), &Variables::default())
}

fn noted(outcome: &ReadOutcome, what: &str) -> usize {
    outcome
        .notes
        .iter()
        .filter(|n| n.message.contains(what))
        .count()
}

#[test]
fn a_very_long_layer_name_is_refused() {
    for (length, good) in [(4_096, true), (4_097, false)] {
        let name = "n".repeat(length);
        let text = board(0, "").replace("signal)(2", &format!("signal \"{name}\")(2"));
        assert_eq!(read(&text).is_ok(), good, "{length}");
        let stack = format!(
            "(setup (stackup (layer \"{name}\" (thickness 1)) \
             (layer \"d\" (type \"{name}\"))))"
        );
        assert_eq!(read(&board(0, &stack)).is_ok(), good, "{length}");
    }
}

#[test]
fn a_wildcard_said_again_and_again_counts_once() {
    let names = "\"*.Cu\" ".repeat(200_000);
    let items = format!(
        "(footprint \"f\" (layer \"F.Cu\") (at 0 0) \
         (pad \"1\" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers {names}))) \
         (zone (net 0) (layers {names}) (keepout (tracks not_allowed)) \
         (polygon (pts (xy 0 0) (xy 5 0) (xy 5 5))))"
    );
    let read = read(&board(200, &items)).unwrap();
    assert_eq!(read.board.copper.len(), 1);
    assert_eq!(read.board.keepouts.len(), 1);
    assert_eq!(read.board.keepouts[0].layers.len(), 202);
    let front = read.board.layers.iter().find(|l| l.name == "F.Cu").unwrap();
    assert_eq!(front.counts.unwrap().pads, 1);
}

/// One pad names 200 layers, and has the same shape of 2,000 corners on each of them: 40,000
/// numbers would become 80 million.
#[test]
fn a_pads_outline_is_not_copied_without_end() {
    let mut corners = String::new();
    for i in 0..2_000 {
        write!(corners, "(xy {} {})", f64::from(i) * 0.001, i % 2).unwrap();
    }
    let shape = format!(
        "(options (clearance outline) (anchor rect)) \
         (primitives (gr_poly (pts {corners}) (width 0) (fill yes)))"
    );
    let mut layers = String::from("\"F.Cu\"");
    for n in 1..200 {
        write!(layers, " \"In{n}.Cu\"").unwrap();
    }
    let items = format!(
        "(footprint \"f\" (layer \"F.Cu\") (at 0 0) \
         (pad \"1\" smd custom (at 0 0) (size 1 1) (layers {layers}) {shape} \
         (padstack (mode front_inner_back) \
         (layer \"Inner\" (shape custom) (size 1 1) {shape}))))"
    );
    let read = read(&board(199, &items)).unwrap();
    assert!(!read.board.copper.is_empty());
    assert!(read.board.copper.len() < 200);
    assert_eq!(noted(&read, "outline pieces we keep for the pads"), 1);
    let kept: usize = read
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::PolygonPad { shapes, inner, .. } => {
                let inner = inner.iter().flat_map(|(_, contours)| contours);
                Some(
                    shapes
                        .iter()
                        .chain(inner)
                        .map(|c| c.segments.len())
                        .sum::<usize>(),
                )
            }
            _ => None,
        })
        .sum();
    assert!(kept <= 4_000_000, "{kept}");
}

#[test]
fn a_tables_cells_do_not_copy_its_whole_layer_entry() {
    let cell = "(table_cell \"x\" (start 0 0) (end 5 5) (margins 0 0 0 0) \
                (effects (font (size 1 1))))";
    let items = format!(
        "(table (column_count 1) (layer \"F.SilkS\" \"{}\") \
         (border (external yes) (header yes) (stroke (width 0.1) (type solid))) \
         (separators (rows yes) (cols yes) (stroke (width 0.1) (type solid))) \
         (cells {}))",
        "l".repeat(1_000_000),
        cell.repeat(1_000)
    );
    let outcome = read(&board(0, &items)).unwrap();
    assert_eq!(outcome.board.texts.len(), 1_000);
    let lost = read(&board(0, &items.replace("F.SilkS", "No.Such"))).unwrap();
    assert_eq!(noted(&lost, "table(s) without a layer of the board"), 1);
}

#[test]
fn zones_without_copper_share_a_note_after_the_first_thousand() {
    let mut items = String::new();
    for n in 0..1_100 {
        write!(
            items,
            "(zone (net \"N{n}\") (layer \"F.Cu\") (hatch edge 0.5) \
             (connect_pads (clearance 0.5)) (min_thickness 0.25) \
             (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) \
             (polygon (pts (xy 0 0) (xy 5 0) (xy 5 5))))"
        )
        .unwrap();
    }
    let read = read(&board(0, &items)).unwrap();
    assert_eq!(noted(&read, "with no filled copper in the file"), 1_001);
    assert_eq!(
        noted(
            &read,
            "100 zone(s) with no filled copper in the file (on more"
        ),
        1
    );
    assert_eq!(read.board.pours.len(), 1_100);
}

#[test]
fn a_stack_of_too_many_sheets_is_left_out_with_a_note() {
    let sheets = " addsublayer (thickness 0.001)".repeat(1_100);
    let stack = format!(
        "(setup (stackup (layer \"F.Cu\" (type \"copper\") (thickness 0.035)) \
         (layer \"dielectric 1\" (type \"core\") (thickness 0.001){sheets}) \
         (layer \"B.Cu\" (type \"copper\") (thickness 0.035))))"
    );
    let read = read(&board(0, &stack)).unwrap();
    assert!(read.board.strata.is_empty());
    assert_eq!(noted(&read, "its sheets were omitted"), 1);
}

#[test]
fn a_note_lists_a_thousand_details_and_counts_the_rest() {
    let mut fields = String::new();
    for n in 0..1_100 {
        write!(fields, "(field{n} 1)").unwrap();
    }
    let read = read(&board(0, &format!("(setup (stackup {fields}))"))).unwrap();
    assert_eq!(noted(&read, "; and 100 more, omitted from this list"), 1);
}

#[test]
fn a_deeply_nested_project_is_refused_before_it_is_read() {
    let deep = "[".repeat(65);
    let nets = BTreeSet::new();
    assert!(kicad_pcb::project_rules(deep.as_bytes(), &nets)
        .unwrap_err()
        .contains("resource limit"));
    assert!(kicad_pcb::project_variables(deep.as_bytes())
        .unwrap_err()
        .contains("resource limit"));
}

/// 200 tracks share one net name of 2 MiB: a file of 2 MiB would become a board of 400 MiB.
#[test]
fn a_very_long_net_name_is_not_copied_onto_every_track() {
    let name = "N".repeat(2 << 20);
    let tracks = |count: usize| {
        let track = "(segment (start 0 0) (end 1 0) (width 0.2) (layer \"F.Cu\") (net 1))";
        format!("(net 1 \"{name}\") {}", track.repeat(count))
    };
    let few = read(&board(0, &tracks(3))).unwrap();
    assert_eq!(few.board.copper.len(), 3);
    assert!(few
        .board
        .copper
        .iter()
        .all(|c| c.net() == Some(name.as_str())));
    let why = read(&board(0, &tracks(200))).unwrap_err().to_string();
    assert!(why.contains("names that the board's items share"), "{why}");
}
