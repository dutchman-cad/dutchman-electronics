//! Solder paste of Altium pads in the neutral document, against the boards' README.txt numbers.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
use dutchman_board_model::{Document, Inheritance, LayerKind, LayerShape, Pad, Side};
use std::path::Path;

fn convert(name: &str) -> Document {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let source = altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join(name)).unwrap())
        .unwrap();
    board_neutral::convert(&source.board, &source.notes).unwrap()
}

/// The one paste layer of a side.
fn layer(doc: &Document, side: Side) -> &str {
    let mut found = doc.boards["board"]
        .layers
        .iter()
        .filter(|(_, l)| l.kind == LayerKind::Paste && l.side == side)
        .map(|(id, _)| id.as_str());
    let first = found.next().unwrap();
    assert!(found.next().is_none(), "{side:?}");
    first
}

fn pads(doc: &Document) -> impl Iterator<Item = &Pad> {
    doc.boards["board"]
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
}

#[test]
fn pads_take_the_rule_or_keep_their_own_paste() {
    let doc = convert("paste.PcbDoc");
    let (top, bottom) = (layer(&doc, Side::Top), layer(&doc, Side::Bottom));
    let mut found = 0;
    for pad in pads(&doc) {
        let number = pad.number.as_deref().unwrap();
        // The board's rule is -0.05, B has 0.1, and C gets no paste.
        let wanted = match number {
            "1" | "2" | "A" => Some((-0.05, Some(Inheritance::BoardRule))),
            "B" => Some((0.1, None)),
            "C" => None,
            other => panic!("{other}"),
        };
        let stack = &pad.padstack;
        match (stack.margins.get(top), wanted) {
            (Some(margin), Some((expansion, from))) => {
                let got = margin.absolute.unwrap();
                assert!((got - expansion).abs() <= 0.001, "{number}: {got}");
                assert_eq!(margin.inherited_from, from, "{number}");
                assert!(!stack.layers.contains_key(top), "{number}");
            }
            (None, None) => {
                assert_eq!(stack.layers[top], LayerShape::NoCopper, "{number}");
            }
            (got, _) => panic!("{number}: {got:?}"),
        }
        assert!(!stack.margins.contains_key(bottom), "{number}");
        found += 1;
    }
    assert_eq!(found, 5);
    let note = doc
        .notes
        .iter()
        .find(|n| n.field_paths.iter().any(|p| p == "/pad_paste"))
        .unwrap();
    assert_eq!(note.code, "target.intent_flattened");
    assert!(note.message.contains("-0.0500 mm was applied to 3 pad(s)"));
}

/// A part on the bottom is described as if it were on top, so its paste is on the top layer.
#[test]
fn a_part_on_the_bottom_has_its_paste_on_its_own_side() {
    let doc = convert("one-bottom-resistor.PcbDoc");
    let mut found = 0;
    for pad in pads(&doc) {
        let margin = &pad.padstack.margins[layer(&doc, Side::Top)];
        assert_eq!(margin.absolute, Some(0.0));
        assert!(!pad.padstack.margins.contains_key(layer(&doc, Side::Bottom)));
        found += 1;
    }
    assert_eq!(found, 2);
}
