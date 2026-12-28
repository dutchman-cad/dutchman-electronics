//! Solder mask settings of Altium pads and vias in the neutral document, against the boards'
//! README.txt numbers.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{CopperItem, InputFormat, ReadOutcome, ViaProtection};
use dutchman_board_core::Note;
use dutchman_board_model::{Document, Inheritance, LayerKind, Padstack, Side};
use std::path::Path;

fn read(name: &str) -> ReadOutcome {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join(name)).unwrap())
        .unwrap()
}

fn convert(source: &ReadOutcome) -> Document {
    board_neutral::convert(&source.board, &source.notes).unwrap()
}

/// The one solder mask layer of a side.
fn mask(doc: &Document, side: Side) -> String {
    let layers = &doc.boards["board"].layers;
    let found: Vec<_> = layers
        .iter()
        .filter(|(_, l)| l.kind == LayerKind::SolderMask && l.side == side)
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(found.len(), 1, "{side:?}");
    found[0].clone()
}

/// The margin on one side, and whether it comes from the board.
fn margin(doc: &Document, stack: &Padstack, side: Side) -> Option<(f64, bool)> {
    stack.margins.get(&mask(doc, side)).map(|m| {
        let board = m.inherited_from == Some(Inheritance::BoardRule);
        assert!(board || m.inherited_from.is_none());
        (m.absolute.unwrap(), board)
    })
}

fn tenting(doc: &Document, stack: &Padstack) -> [Option<bool>; 2] {
    [Side::Top, Side::Bottom].map(|s| stack.tenting.get(&mask(doc, s)).copied())
}

fn same(a: Option<(f64, bool)>, b: Option<(f64, bool)>) -> bool {
    match (a, b) {
        (Some((a, from)), Some((b, wanted))) => (a - b).abs() <= 0.001 && from == wanted,
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// The notes at a path, or below it.
fn notes<'a>(doc: &'a Document, path: &str) -> Vec<&'a Note> {
    let below = format!("{path}/");
    let here = |p: &String| p == path || p.starts_with(&below);
    doc.notes
        .iter()
        .filter(|n| n.field_paths.iter().any(here))
        .collect()
}

#[test]
fn the_board_expansion_reaches_every_pad() {
    for (name, expansion) in [
        ("mask-expansion-0.PcbDoc", 0.0),
        ("mask-expansion-0-05.PcbDoc", 0.05),
        ("mask-expansion-0-15.PcbDoc", 0.15),
        ("mask-expansion-0-2.PcbDoc", 0.2),
    ] {
        let doc = convert(&read(name));
        let pads: Vec<_> = doc.boards["board"]
            .footprints
            .values()
            .flat_map(|f| f.pads.values())
            .collect();
        assert_eq!(pads.len(), 2, "{name}");
        for pad in pads {
            for side in [Side::Top, Side::Bottom] {
                let got = margin(&doc, &pad.padstack, side);
                assert!(same(got, Some((expansion, true))), "{name}: {got:?}");
            }
            assert_eq!(tenting(&doc, &pad.padstack), [None, None]);
        }
        let found = notes(&doc, "/solder_mask_expansion");
        assert_eq!(found.len(), 1, "{name}");
        assert_eq!(found[0].code, "target.intent_flattened");
        assert!(found[0].message.contains(&format!("{expansion:.4} mm")));
        assert!(found[0].message.contains("2 pad(s) and 0 via(s)"));
    }
}

#[test]
fn each_pad_keeps_its_own_settings() {
    let source = read("pad-mask-overrides.PcbDoc");
    let doc = convert(&source);
    let pads: Vec<_> = doc.boards["board"]
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .collect();
    let own = |mm: f64| Some((mm, false));
    let rule = Some((0.1, true));
    // README.txt, "Pad mask overrides". P8 is 0.1 from the edge of its 1.000 hole on a 2.000
    // pad: (1.0 + 0.2 - 2.0) / 2 from the edge of the pad.
    for (number, tented, top, bottom) in [
        ("P1", [None, None], rule, rule),
        ("P2", [None, None], own(0.0), own(0.0)),
        ("P3", [None, None], own(0.2), own(0.2)),
        ("P4", [Some(true), None], own(0.1), own(0.1)),
        ("P5", [None, None], own(0.2), own(0.05)),
        ("P6", [None, Some(true)], own(0.1), own(0.1)),
        ("P7", [None, None], rule, rule),
        ("P8", [None, None], own(-0.4), own(-0.4)),
    ] {
        let pad = pads
            .iter()
            .find(|p| p.number.as_deref() == Some(number))
            .unwrap();
        assert_eq!(tenting(&doc, &pad.padstack), tented, "{number}");
        for (side, wanted) in [(Side::Top, top), (Side::Bottom, bottom)] {
            let got = margin(&doc, &pad.padstack, side);
            assert!(same(got, wanted), "{number} {side:?}: {got:?}");
        }
    }
    let found = notes(&doc, "/solder_mask_expansion");
    assert!(found[0].message.contains("2 pad(s) and 0 via(s)"));
    // Every setting fits, so no pad has a note about its mask. The paste expansion of P7 has no
    // place in the reader model, and the note of the reader stays.
    for i in 0..source.board.copper.len() {
        assert!(notes(&doc, &format!("/copper/{i}/mask")).is_empty());
    }
    let paste = "1 pad(s) have a paste mask expansion of their own";
    assert!(doc.notes.iter().any(|n| n.message.starts_with(paste)));
}

#[test]
fn vias_keep_tenting_and_margins_on_each_side() {
    // README.txt, "Vias and stroke fonts": x, tented on top and bottom, and the expansion.
    let source = read("vias-tenting.PcbDoc");
    let doc = convert(&source);
    let vias = &doc.boards["board"].vias;
    assert_eq!(vias.len(), 5);
    for (x, tented, expansion) in [
        (8.0, [false, false], (0.1, true)),
        (16.0, [true, false], (0.1, false)),
        (24.0, [false, true], (0.1, false)),
        (32.0, [true, true], (0.1, false)),
        (40.0, [false, false], (0.2, false)),
    ] {
        let via = vias
            .values()
            .find(|v| (v.position.x - x).abs() <= 0.001)
            .unwrap();
        assert_eq!(tenting(&doc, &via.padstack), tented.map(Some), "{x}");
        for side in [Side::Top, Side::Bottom] {
            let got = margin(&doc, &via.padstack, side);
            assert!(same(got, Some(expansion)), "{x} {side:?}: {got:?}");
        }
    }
    let found = notes(&doc, "/solder_mask_expansion");
    assert!(found[0].message.contains("0 pad(s) and 1 via(s)"));
    for i in 0..source.board.copper.len() {
        assert!(notes(&doc, &format!("/copper/{i}")).is_empty());
    }

    // The rule tents these, so nothing takes its expansion, and the note says that it is lost.
    let doc = convert(&read("vias-tented-rule.PcbDoc"));
    let vias = &doc.boards["board"].vias;
    assert_eq!(vias.len(), 5);
    for via in vias.values() {
        assert_eq!(tenting(&doc, &via.padstack), [Some(true), Some(true)]);
        assert!(via.padstack.margins.is_empty());
    }
    let found = notes(&doc, "/solder_mask_expansion");
    assert_eq!(found[0].code, "target.feature_dropped");
    assert!(found[0].message.contains("0.1000 mm"));
}

#[test]
fn the_board_expansion_stays_on_the_sides_a_via_reaches() {
    // README.txt, vias-blind-buried: open by the rule, and the span of each at y 25.
    let source = read("vias-blind-buried.PcbDoc");
    let doc = convert(&source);
    let rule = Some((0.1, true));
    for (x, top, bottom) in [
        (10.0, rule, None),
        (20.0, None, rule),
        (30.0, None, None),
        (40.0, rule, None),
    ] {
        let via = doc.boards["board"]
            .vias
            .values()
            .find(|v| (v.position.x - x).abs() <= 0.001 && (v.position.y - 25.0).abs() <= 0.001)
            .unwrap();
        assert!(same(margin(&doc, &via.padstack, Side::Top), top), "{x}");
        assert!(
            same(margin(&doc, &via.padstack, Side::Bottom), bottom),
            "{x}"
        );
    }
    // A partial span may be a microvia, and only such vias carry a note for it.
    for (i, item) in source.board.copper.iter().enumerate() {
        if let CopperItem::Via { layers, .. } = item {
            let found = notes(&doc, &format!("/copper/{i}"));
            assert_eq!(found.len(), usize::from(layers.is_some()));
        }
    }
}

#[test]
fn a_bottom_footprint_swaps_the_sides_and_protection_is_kept() {
    // No board has a bottom part with a mask of its own, so the test gives it one.
    let mut source = read("one-bottom-resistor.PcbDoc");
    for item in &mut source.board.copper {
        if let CopperItem::Pad {
            tented,
            mask_expansion,
            ..
        } = item
        {
            *tented = [Some(true), Some(false)];
            *mask_expansion = [Some(0.3), Some(0.05)];
        }
    }
    let doc = convert(&source);
    let mut count = 0;
    for pad in doc.boards["board"]
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
    {
        count += 1;
        assert_eq!(tenting(&doc, &pad.padstack), [Some(false), Some(true)]);
        let top = margin(&doc, &pad.padstack, Side::Top);
        assert!(same(top, Some((0.05, false))), "{top:?}");
        let bottom = margin(&doc, &pad.padstack, Side::Bottom);
        assert!(same(bottom, Some((0.3, false))), "{bottom:?}");
    }
    assert_eq!(count, 2);

    let mut source = read("one-via.PcbDoc");
    let at = source
        .board
        .copper
        .iter()
        .position(|c| matches!(c, CopperItem::Via { .. }))
        .unwrap();
    let CopperItem::Via { protection, .. } = &mut source.board.copper[at] else {
        panic!("via expected")
    };
    *protection = ViaProtection {
        filled: Some(true),
        ..ViaProtection::default()
    };
    let doc = convert(&source);
    let via = &doc.boards["board"].vias[&format!("copper-{at}")];
    assert_eq!(via.protection.filled, Some(true));
    assert_eq!(via.protection.capped, None);
    assert!(via.protection.plugged.is_unknown() && via.protection.covered.is_unknown());
    assert!(notes(&doc, &format!("/copper/{at}/protection")).is_empty());
}

#[test]
fn a_board_without_settings_gets_no_mask_layer() {
    let mut source = read("one-resistor.PcbDoc");
    source.board.solder_mask_expansion = None;
    // The solder mask sheets of the stack have layers of their own.
    source.board.strata.clear();
    let doc = convert(&source);
    let layers = &doc.boards["board"].layers;
    assert!(layers.values().all(|l| l.kind != LayerKind::SolderMask));
    assert!(notes(&doc, "/solder_mask_expansion").is_empty());
}
