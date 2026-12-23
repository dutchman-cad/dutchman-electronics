//! Solder paste of pads, on copies of our CC0 boards with paste tokens added in memory. The
//! sizes these tokens give were measured: KiCad 10.0.9, run as a program, plotted the paste
//! layers of the changed `k10-one-thru-hole-pads` (pad "1" is 1.8 mm round, pad "2" a 2.0 x 1.4
//! oval, both plated).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, CopperItem, InputFormat, LayerMap, PadPaste};
use kicad_pcb::KiCad;

const HOLES: &str = include_str!("boards/k10-one-thru-hole-pads.kicad_pcb");
const LAYERS: &str = r#"(layers "*.Cu" "*.Mask")"#;

fn read(text: &str) -> (Board, Vec<String>) {
    let out = KiCad.read(text.as_bytes()).unwrap();
    let notes = out.notes.iter().map(|n| n.message.clone()).collect();
    (out.board, notes)
}

/// The text with `with` in place of the layers of the pad of this number.
fn pad_layers(text: &str, number: &str, with: &str) -> String {
    let pad = text.find(&format!(r#"(pad "{number}" thru_hole"#)).unwrap();
    let at = pad + text[pad..].find(LAYERS).unwrap();
    format!("{}{with}{}", &text[..at], &text[at + LAYERS.len()..])
}

/// Pad "1" with paste on the front and a margin of its own, pad "2" with paste on both sides.
fn pasted(margin: f64) -> String {
    let one = pad_layers(
        HOLES,
        "1",
        &format!(r#"(layers "*.Cu" "*.Mask" "F.Paste") (solder_paste_margin {margin})"#),
    );
    pad_layers(&one, "2", r#"(layers "*.Cu" "*.Mask" "F.Paste" "B.Paste")"#)
}

/// The paste of the pad with a hole of this number.
fn holed(board: &Board, wanted: &str) -> [Option<PadPaste>; 2] {
    let at = board
        .copper
        .iter()
        .position(|c| matches!(c, CopperItem::Pad { number: Some(n), .. } if n == wanted))
        .unwrap();
    board.hole_paste.get(&at).copied().unwrap_or_default()
}

#[test]
fn a_pad_with_a_hole_keeps_the_paste_of_each_side_it_names() {
    assert!(read(HOLES).0.hole_paste.is_empty());
    let (board, _) = read(&pasted(-0.1));
    assert_eq!(holed(&board, "1"), [Some(PadPaste::Own(-0.1)), None]);
    let rule = Some(PadPaste::Rule(0.0));
    assert_eq!(holed(&board, "2"), [rule, rule]);
    assert!(board.pad_paste.is_empty());
}

/// KiCad plotted 1.8 mm for pad "1" (its own margin of 0 wins over the board's -0.2) and
/// 1.6 x 1.0 mm on both sides for pad "2".
#[test]
fn a_pad_without_a_margin_follows_the_boards_paste_clearance() {
    let text = pasted(0.0).replace(
        "(pad_to_mask_clearance 0)",
        "(pad_to_mask_clearance 0) (pad_to_paste_clearance -0.2)",
    );
    let (board, _) = read(&text);
    assert_eq!(holed(&board, "1"), [Some(PadPaste::Own(0.0)), None]);
    let rule = Some(PadPaste::Rule(-0.2));
    assert_eq!(holed(&board, "2"), [rule, rule]);
}

/// KiCad plotted 1.6 mm for pad "1" and 1.4 x 0.8 mm for pad "2": the pad's margin wins over the
/// footprint's, which wins over the board's.
#[test]
fn a_footprints_paste_margin_wins_over_the_boards() {
    let text = pasted(-0.1)
        .replace(
            "(pad_to_mask_clearance 0)",
            "(pad_to_mask_clearance 0) (pad_to_paste_clearance -0.2)",
        )
        .replace(r#"(pad "" "#, r#"(solder_paste_margin -0.3) (pad "" "#);
    let (board, _) = read(&text);
    assert_eq!(holed(&board, "1"), [Some(PadPaste::Own(-0.1)), None]);
    let footprint = Some(PadPaste::Own(-0.3));
    assert_eq!(holed(&board, "2"), [footprint, footprint]);
}

#[test]
fn a_pad_keeps_its_margin_ratio() {
    let text = pasted(-0.1).replace(
        "(solder_paste_margin -0.1)",
        "(solder_paste_margin -0.1) (solder_paste_margin_ratio -0.1)",
    );
    let (board, notes) = read(&text);
    let scaled = PadPaste::Scaled {
        expansion: -0.1,
        ratio: -0.1,
        ruled: false,
    };
    assert_eq!(holed(&board, "1"), [Some(scaled), None]);
    assert!(!notes.iter().any(|n| n.contains("ratio")), "{notes:?}");
}

/// k9-paste-ratio.README.txt: each pad's margin and ratio come from the pad, else the board.
#[test]
fn margin_and_ratio_are_resolved_apart() {
    let (board, _) = read(include_str!("boards/k9-paste-ratio.kicad_pcb"));
    let paste: Vec<_> = board.pad_paste.values().copied().collect();
    let scaled = |expansion, ratio, ruled| PadPaste::Scaled {
        expansion,
        ratio,
        ruled,
    };
    let ruled = scaled(-0.02, -0.08, true);
    assert_eq!(
        paste,
        [
            ruled,
            ruled,
            ruled,
            scaled(-0.1, -0.08, false),
            scaled(-0.02, -0.1, false),
            ruled
        ]
    );
}

/// k9-custom-paste.README.txt: KiCad moves a custom pad's outline by the margin plus the ratio of
/// the anchor's width. We keep that distance, as the pad's own.
#[test]
fn a_custom_pads_margin_ratio_becomes_millimeters_of_its_anchor_width() {
    let (board, notes) = read(include_str!("boards/k9-custom-paste.kicad_pcb"));
    let own = |number: &str| {
        let at = board
            .copper
            .iter()
            .position(|c| match c {
                CopperItem::Pad { number: n, .. } | CopperItem::PolygonPad { number: n, .. } => {
                    n.as_deref() == Some(number)
                }
                _ => false,
            })
            .unwrap();
        assert!(!board.footprint_paste.contains(&at), "pad {number}");
        match board.pad_paste.get(&at) {
            Some(PadPaste::Own(margin)) => *margin,
            None => match board.hole_paste.get(&at) {
                Some([Some(PadPaste::Own(margin)), None]) => *margin,
                other => panic!("pad {number}: {other:?}"),
            },
            other => panic!("pad {number}: {other:?}"),
        }
    };
    for (number, margin) in [
        ("1", -0.1),
        ("2", -0.06),
        ("3", -0.068),
        ("4", -0.22),
        ("5", -0.1),
        ("6", 0.2),
        ("7", -0.17),
        ("8", -0.17),
        ("9", -0.32),
        ("10", -0.18),
        ("11", -0.18),
        ("13", -0.148),
    ] {
        assert!((own(number) - margin).abs() < 1e-9, "pad {number}");
    }
    // Pad "5" states a ratio of 0, so it has none to resolve.
    let note = "custom pad(s) with a paste margin ratio";
    assert!(notes.iter().any(|n| n.contains(note)), "{notes:?}");
}

/// k10-one-resistor.README.txt: R1's two surface pads are each on F.Cu, F.Paste, and F.Mask.
#[test]
fn a_surface_pad_has_paste_where_it_names_its_paste_layer() {
    let text = include_str!("boards/k10-one-resistor.kicad_pcb");
    let (board, _) = read(text);
    let paste: Vec<_> = board.pad_paste.values().copied().collect();
    assert_eq!(paste, [PadPaste::Rule(0.0); 2]);
    let (bare, _) = read(&text.replace(r#" "F.Mask" "F.Paste")"#, r#" "F.Mask")"#));
    let paste: Vec<_> = bare.pad_paste.values().copied().collect();
    assert_eq!(paste, [PadPaste::Off; 2]);
}

/// A mapping takes the B.Cu track, which comes before the pads, out of the copper. Each pad keeps
/// its own paste.
#[test]
fn a_mapping_that_moves_an_earlier_item_keeps_the_paste_with_its_pad() {
    let track = r#"(segment (start 100 100) (end 105 100) (width 0.2) (layer "B.Cu"))"#;
    let text = include_str!("boards/k10-one-resistor.kicad_pcb")
        .replacen(
            r#"(layers "F.Cu" "F.Mask" "F.Paste")"#,
            r#"(layers "F.Cu" "F.Mask")"#,
            1,
        )
        .replacen(
            r#"(layers "F.Cu" "F.Mask" "F.Paste")"#,
            r#"(layers "F.Cu" "F.Mask" "F.Paste") (solder_paste_margin -0.1)"#,
            1,
        )
        .replacen("(footprint ", &format!("{track}\n\t(footprint "), 1);
    let mapping = LayerMap::parse("B.Cu=silkscreen-bottom").unwrap();
    let (plain, _) = read(&text);
    let mapped = KiCad.read_mapped(text.as_bytes(), &mapping).unwrap().board;
    assert_eq!(mapped.copper.len() + 1, plain.copper.len());
    let paste = |board: &Board, wanted: &str| {
        let at = board
            .copper
            .iter()
            .position(|c| matches!(c, CopperItem::Pad { number: Some(n), .. } if n == wanted))
            .unwrap();
        board.pad_paste.get(&at).copied()
    };
    for board in [&plain, &mapped] {
        assert_eq!(paste(board, "1"), Some(PadPaste::Off));
        assert_eq!(paste(board, "2"), Some(PadPaste::Own(-0.1)));
    }
}

/// A pad that the mapping changes loses its paste, with a note.
#[test]
fn a_pad_that_the_mapping_changes_says_that_its_paste_is_omitted() {
    let text = include_str!("boards/k10-one-resistor.kicad_pcb");
    let mapping = LayerMap::parse("F.Cu=copper-B.Cu").unwrap();
    let out = KiCad.read_mapped(text.as_bytes(), &mapping).unwrap();
    assert!(out.board.pad_paste.is_empty());
    assert!(
        out.notes
            .iter()
            .any(|n| n.message.contains("their solder paste was omitted")),
        "{:?}",
        out.notes
    );
}

/// The pads of `k10-one-resistor` state the angle of their thermal spokes. A pad that moves to the
/// other side keeps it, and one that becomes a drawing says that it is omitted.
#[test]
fn zone_settings_follow_a_moved_pad_and_are_noted_when_the_pad_is_gone() {
    let text = include_str!("boards/k10-one-resistor.kicad_pcb");
    let read = |mapping: &str| {
        let mapping = LayerMap::parse(mapping).unwrap();
        KiCad.read_mapped(text.as_bytes(), &mapping).unwrap()
    };
    let note =
        "2 pad(s) that the layer mapping changes: their zone connection settings were omitted";
    let moved = read("F.Cu=copper-B.Cu");
    assert_eq!(moved.board.zone_settings.pads.len(), 2);
    for (i, zone) in &moved.board.zone_settings.pads {
        assert!(matches!(
            moved.board.copper[*i],
            CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }
        ));
        assert_eq!(zone.spoke_angle, Some(45.0));
    }
    assert!(
        moved.notes.iter().all(|n| n.message != note),
        "{:?}",
        moved.notes
    );
    let drawn = read("F.Cu=silkscreen-top");
    assert!(drawn.board.zone_settings.pads.is_empty());
    assert!(
        drawn.notes.iter().any(|n| n.message == note),
        "{:?}",
        drawn.notes
    );
}

/// KiCad 10.0.9 plotted 1.8 mm paste for pad "1" on both sides when it names `*.Paste`, and
/// saves a pad with paste on both sides that way.
#[test]
fn a_wildcard_names_the_paste_of_both_sides() {
    let text = pad_layers(HOLES, "1", r#"(layers "*.Cu" "*.Paste" "*.Mask")"#);
    let (board, _) = read(&text);
    let rule = Some(PadPaste::Rule(0.0));
    assert_eq!(holed(&board, "1"), [rule, rule]);
}

/// KiCad 10.0.9 reads a footprint's `solder_paste_ratio` as its margin ratio, and plotted pad "1"
/// smaller for it: 1.44 mm at -0.1.
#[test]
fn a_footprints_margin_ratio_is_read_under_either_name() {
    for name in ["solder_paste_ratio", "solder_paste_margin_ratio"] {
        let text = pasted(0.0).replace(r#"(pad "" "#, &format!(r#"({name} -0.1) (pad "" "#));
        let (board, _) = read(&text);
        let scaled = Some(PadPaste::Scaled {
            expansion: 0.0,
            ratio: -0.1,
            ruled: false,
        });
        assert_eq!(holed(&board, "2"), [scaled, scaled], "{name}");
    }
}
