//! Pads that name some copper layers only, and the numbers of pads that name none. The numbers are
//! those of our CC0 `k10-pad-layers` and its README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{CopperItem, InputFormat, Severity};
use kicad_pcb::KiCad;

const BOARD: &str = include_str!("boards/k10-pad-layers.kicad_pcb");

/// Each pad's number, its layer, and whether the file named the two outer layers for it.
fn pads(text: &str) -> Vec<(String, String, bool)> {
    let board = KiCad.read(text.as_bytes()).unwrap().board;
    (board.copper.iter().enumerate())
        .filter_map(|(i, item)| match item {
            CopperItem::Pad { number, layer, .. } => Some((
                number.clone().unwrap(),
                board.layers[*layer].name.clone(),
                board.outer_pads.contains(&i),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_plated_pad_has_copper_on_every_layer() {
    let wanted = [
        ("1", "*.Cu", true),
        ("2", "*.Cu", false),
        ("3", "*.Cu", false),
        ("", "F.Cu", true),
        ("", "B.Cu", false),
        ("5", "F.Cu", true),
        ("5", "B.Cu", false),
    ];
    let wanted: Vec<_> = (wanted.iter())
        .map(|(n, l, o)| (n.to_string(), l.to_string(), *o))
        .collect();
    assert_eq!(pads(BOARD), wanted);
    // Naming the two layers one by one is the same.
    let named = BOARD.replace("\"F&B.Cu\"", "\"F.Cu\" \"B.Cu\"");
    assert_ne!(named, BOARD);
    assert_eq!(pads(&named), wanted);
    let notes = KiCad.read(BOARD.as_bytes()).unwrap().notes;
    let of = |what: &str| {
        let mut found = notes.iter().filter(|n| n.message.contains(what));
        let first = found.next().unwrap_or_else(|| panic!("{what}: {notes:?}"));
        assert!(found.next().is_none());
        first
    };
    let one = of("name only some copper layers");
    assert!(one.message.starts_with("1 plated"), "{}", one.message);
}

#[test]
fn the_number_of_an_opening_is_noted_with_its_pad() {
    let numbers = |text: &str| -> Vec<(Severity, String)> {
        let notes = KiCad.read(text.as_bytes()).unwrap().notes;
        (notes.into_iter())
            .filter(|n| n.message.contains("pad number(s) omitted"))
            .map(|n| (n.severity, n.message))
            .collect()
    };
    let found = numbers(BOARD);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, Severity::Dropped);
    assert!(found[0].1.starts_with("2 pad number(s)"), "{found:?}");
    assert!(
        found[0].1.ends_with(": pad 6 of J1; pad 7 of J1"),
        "{found:?}"
    );
    // Without numbers nothing is lost.
    let bare = (BOARD.replace("(pad \"6\"", "(pad \"\"")).replace("(pad \"7\"", "(pad \"\"");
    assert!(numbers(&bare).is_empty());
    // The note stays short on a board with many of them.
    let more: String = (100..200)
        .map(|n| format!("(pad \"{n}\" smd rect (at {n} 0) (size 0.5 0.5) (layers \"F.Paste\"))"))
        .collect();
    let at = "(pad \"6\"";
    let found = numbers(&BOARD.replace(at, &format!("{more}{at}")));
    assert!(found[0].1.starts_with("102 pad number(s)"), "{found:?}");
    assert!(found[0].1.ends_with("; still more"), "{found:?}");
    assert_eq!(found[0].1.matches(" of J1").count(), 20, "{found:?}");
}
