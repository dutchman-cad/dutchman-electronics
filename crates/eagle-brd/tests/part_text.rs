#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Printed-layer choices on our hand-written CC0 board, with counts in its README.txt.
use board_model::{Graphic, InputFormat, LayerMap, ReadOutcome, Severity, Side};
use eagle_brd::{Eagle, PartText, ReadOptions};

const BOARD: &[u8] = include_bytes!("written-boards/part-text/part-text.brd");

fn read(part_text: PartText) -> ReadOutcome {
    Eagle
        .read_with_options(
            BOARD,
            &LayerMap::default(),
            &ReadOptions {
                part_text,
                ..Default::default()
            },
        )
        .unwrap()
}

fn selection_notes(out: &ReadOutcome) -> Vec<&str> {
    out.notes
        .iter()
        .filter(|n| n.message.contains("--part-text"))
        .map(|n| {
            assert_eq!(n.severity, Severity::Info);
            n.message.as_str()
        })
        .collect()
}

#[test]
fn each_choice_covers_both_sides_and_counts_source_items_once() {
    for (choice, texts, lines, count) in [
        (PartText::All, 26, 14, None),
        (
            PartText::Names,
            16,
            8,
            Some("0 name texts, 10 value texts, and 6 drawings"),
        ),
        (
            PartText::None,
            6,
            2,
            Some("10 name texts, 10 value texts, and 12 drawings"),
        ),
    ] {
        let out = read(choice);
        assert_eq!(out.board.texts.len(), texts, "{choice:?}");
        assert_eq!(out.board.graphics.len(), lines, "{choice:?}");
        for side in [Side::Top, Side::Bottom] {
            assert_eq!(
                out.board
                    .texts
                    .iter()
                    .filter(|t| out.board.layers[t.layer].side == Some(side))
                    .count(),
                texts / 2,
                "{choice:?}, {side:?}"
            );
            assert_eq!(
                out.board
                    .graphics
                    .iter()
                    .filter(|g| {
                        let layer = match g {
                            Graphic::Line { layer, .. }
                            | Graphic::Arc { layer, .. }
                            | Graphic::Path { layer, .. }
                            | Graphic::Area { layer, .. } => *layer,
                        };
                        out.board.layers[layer].side == Some(side)
                    })
                    .count(),
                lines / 2
            );
        }
        let notes = selection_notes(&out);
        match count {
            None => assert!(notes.is_empty()),
            Some(count) => {
                assert_eq!(notes.len(), 1);
                assert!(notes[0].contains(count), "{}", notes[0]);
                assert!(notes[0].contains("file does not say which of these layers are printed"));
                assert!(notes[0].contains("--part-text all|names|none"));
            }
        }
    }
}

#[test]
fn placeholders_on_place_layers_and_stored_values_survive_every_choice() {
    let all = read(PartText::All);
    assert_eq!(all, Eagle.read(BOARD).unwrap());
    assert_eq!(
        all,
        Eagle
            .read_with_options(BOARD, &LayerMap::default(), &ReadOptions::default())
            .unwrap()
    );
    for choice in [PartText::Names, PartText::None] {
        let out = read(choice);
        assert_eq!(out.board.components, all.board.components);
        // This compares the saved positions, turns, anchors, ownership, and substituted content.
        let place = |out: &ReadOutcome| {
            out.board
                .texts
                .iter()
                .filter(|t| matches!(out.board.layers[t.layer].name.as_str(), "tPlace" | "bPlace"))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(place(&out), place(&all));
        assert!(out.board.texts.iter().any(|t| t.content == ">VALUE"));
        assert!(out.board.texts.iter().any(|t| t.content == "1k"));
        assert!(out.board.texts.iter().any(|t| t.content == "2k"));
        assert_eq!(out.board.components[2].comment, "3k");
        assert_eq!(out.board.components[3].comment, "4k");
        if choice == PartText::Names {
            // Smashed values leave, while their name attributes and both unsmashed names stay.
            for name in ["R1", "R2", "R3", "R4"] {
                assert!(out.board.texts.iter().any(|t| t.content == name));
            }
            assert!(!out
                .board
                .texts
                .iter()
                .any(|t| matches!(t.content.as_str(), "3k" | "4k")));
        }
    }
}

#[test]
fn empty_or_hidden_texts_do_not_count_as_a_printing_omission() {
    // Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
    let xml = br#"<eagle version="9"><drawing><board><plain>
      <text x="1" y="1" size="1" layer="27"> </text>
      <text x="1" y="1" size="1" layer="28" display="off">hidden</text>
      <text x="1" y="1" size="1" layer="21">&gt;VALUE</text>
      </plain></board></drawing></eagle>"#;
    let all = Eagle.read(xml).unwrap();
    for part_text in [PartText::Names, PartText::None] {
        let out = Eagle
            .read_with_options(
                xml,
                &LayerMap::default(),
                &ReadOptions {
                    part_text,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(out, all);
        assert!(selection_notes(&out).is_empty());
    }
}

#[test]
fn the_choice_follows_source_layers_even_with_explicit_layer_mapping() {
    let mut map = LayerMap::default();
    map.push("tValues=mechanical").unwrap();
    let out = Eagle
        .read_with_options(
            BOARD,
            &map,
            &ReadOptions {
                part_text: PartText::Names,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(out.board.texts.len(), 16);
    assert_eq!(out.board.graphics.len(), 8);
    assert_eq!(selection_notes(&out).len(), 1);
}
