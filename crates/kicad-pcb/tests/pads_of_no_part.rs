//! What our writer of the neutral format puts in a KiCad board for two things KiCad has no word
//! for: pads of no part, and a via's own mask opening. The board is written out here: two pads in
//! such a footprint, and in a part, and four tented vias with circles on the mask layers.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{Board, CopperItem};
use kicad_pcb::{read_with, Variables};

const TOLERANCE: f64 = 0.001;

fn footprint(name: &str, attr: &str, x: f64) -> String {
    format!(
        "(footprint \"{name}\" (layer \"F.Cu\") (at {x} 10)\n\
         (property \"Reference\" \"{name}\" (at 0 0 0) (layer \"F.SilkS\") (hide yes))\n\
         (property \"holds\" \"pads_of_no_part\" (at 0 0 0) (layer \"F.Fab\") (hide yes))\n\
         (property \"Value\" \"\" (at 0 0 0) (layer \"F.Fab\"))\n\
         (attr {attr})\n\
         (pad \"1\" smd rect (at 0 0) (size 1 2) (layers \"F.Cu\")))\n"
    )
}

fn via(x: f64, sides: &str) -> String {
    format!(
        "(via (at {x} 30) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (tenting {sides}))\n"
    )
}

fn disc(x: f64, radius: f64, layer: &str, fill: &str) -> String {
    let edge = x + radius;
    format!(
        "(gr_circle (center {x} 30) (end {edge} 30) (stroke (width 0) (type solid)) \
         (fill {fill}) (layer \"{layer}\"))\n"
    )
}

fn read() -> Board {
    let text = [
        "(kicad_pcb (version 20260206) (generator \"neutral\")\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (1 \"F.Mask\" user) \
         (3 \"B.Mask\" user) (25 \"Edge.Cuts\" user))\n"
            .to_string(),
        footprint(
            "loose-pad-0",
            "exclude_from_pos_files exclude_from_bom",
            10.0,
        ),
        footprint("R1", "exclude_from_bom", 20.0),
        // A circle on the top: that side is open by it, and the bottom stays covered.
        via(10.0, "(front yes) (back yes)"),
        disc(10.0, 0.45, "F.Mask", "yes"),
        // A circle smaller than the ring, on the bottom, before its via in the file.
        disc(20.0, 0.25, "B.Mask", "yes"),
        via(20.0, "(front yes) (back yes)"),
        // An open side: the circle is a drawing of its own.
        via(30.0, "(front no) (back yes)"),
        disc(30.0, 0.45, "F.Mask", "yes"),
        // A circle that is not about the via's middle is a drawing too.
        via(40.0, "(front yes) (back yes)"),
        disc(40.5, 0.45, "F.Mask", "yes"),
        ")\n".to_string(),
    ]
    .concat();
    read_with(text.as_bytes(), &Variables::default())
        .unwrap()
        .board
}

#[test]
fn a_footprint_that_says_it_holds_pads_of_no_part_is_no_part() {
    let board = read();
    let names: Vec<&str> = board
        .components
        .iter()
        .map(|c| c.designator.as_str())
        .collect();
    // One with only one of the two marks is a part.
    assert_eq!(names, ["R1"]);
    let owners: Vec<Option<&str>> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { owner, .. } => Some(owner.as_deref()),
            _ => None,
        })
        .collect();
    assert_eq!(owners, [None, Some("R1")]);
}

#[test]
fn a_circle_over_a_tented_side_is_the_vias_own_opening() {
    let board = read();
    let vias: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                tented,
                mask_expansion,
                ..
            } => Some((*tented, *mask_expansion)),
            _ => None,
        })
        .collect();
    let [top, bottom, open, apart] = vias[..] else {
        panic!("{vias:?}")
    };
    let near =
        |margin: Option<f64>, wanted: f64| margin.is_some_and(|m| (m - wanted).abs() <= TOLERANCE);
    assert_eq!(top.0, [Some(false), Some(true)]);
    assert!(near(top.1[0], 0.15) && top.1[1].is_none(), "{top:?}");
    assert_eq!(bottom.0, [Some(true), Some(false)]);
    assert!(
        near(bottom.1[1], -0.05) && bottom.1[0].is_none(),
        "{bottom:?}"
    );
    assert_eq!(open, ([Some(false), Some(true)], [None, None]));
    assert_eq!(apart, ([Some(true), Some(true)], [None, None]));
    // The two circles that are no via's opening stay.
    assert_eq!(board.mask_openings.len(), 2);
}
