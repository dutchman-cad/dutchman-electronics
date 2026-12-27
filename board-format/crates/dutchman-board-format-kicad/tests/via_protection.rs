//! Filling, capping, plugging, and covering of vias: the written tokens, in the order and with the
//! words that KiCad 10.0.9 saved. The vias are those of `examples/valid/four-layer-vias.json`, and
//! what KiCad does with these forms is in `docs/neutral-format/kicad-writer.md`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_kicad::encode;
use serde_json::{json, Value};

const WORDS: [&str; 4] = ["(capping ", "(covering ", "(plugging ", "(filling "];

/// The board with this protection on its blind, buried, and micro via.
fn written(protection: &Value) -> (String, Vec<Note>) {
    let mut value: Value =
        serde_json::from_str(include_str!("../../../examples/valid/four-layer-vias.json")).unwrap();
    let vias = value["boards"]["b1"]["vias"].as_object_mut().unwrap();
    assert_eq!(vias.len(), 3);
    for via in vias.values_mut() {
        via["protection"] = protection.clone();
    }
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (String::from_utf8(encoded.bytes).unwrap(), encoded.notes)
}

#[test]
fn each_property_is_written_alone() {
    let (_, plain) = written(&json!({}));
    for (protection, token) in [
        (json!({"filled": true}), "(filling yes)"),
        (json!({"filled": false}), "(filling no)"),
        (json!({"capped": true}), "(capping yes)"),
        (json!({"capped": false}), "(capping no)"),
        (
            json!({"plugged": {"top": true}}),
            "(plugging (front yes) (back none))",
        ),
        (
            json!({"plugged": {"bottom": false}}),
            "(plugging (front none) (back no))",
        ),
        (
            json!({"covered": {"top": false, "bottom": true}}),
            "(covering (front no) (back yes))",
        ),
        (
            json!({"covered": {"bottom": true}}),
            "(covering (front none) (back yes))",
        ),
    ] {
        let (text, notes) = written(&protection);
        assert_eq!(text.matches(token).count(), 3, "{token}: {text}");
        let all: usize = WORDS.iter().map(|word| text.matches(word).count()).sum();
        assert_eq!(all, 3, "{text}");
        assert_eq!(notes, plain, "{token}");
    }
}

#[test]
fn all_properties_stand_in_the_order_kicad_saves() {
    let (text, _) = written(&json!({"filled": true, "capped": false,
        "plugged": {"top": false, "bottom": true}, "covered": {"top": true, "bottom": false}}));
    let tokens = "\"In1.Cu\") (capping no) (covering (front yes) (back no)) \
                  (plugging (front no) (back yes)) (filling yes) (net ";
    assert!(text.contains(tokens), "{text}");
}

/// What is unknown is in neither the via nor the board's own settings, for which KiCad then takes
/// `no`.
#[test]
fn unknown_is_not_written_on_the_via_or_the_board() {
    let (text, _) = written(&json!({}));
    for word in WORDS {
        assert!(!text.contains(word), "{word}: {text}");
    }
    // A known setting of a via is no setting of the board.
    let (text, _) = written(&json!({"filled": true}));
    let before = text.split("(via ").next().unwrap();
    for word in WORDS {
        assert!(!before.contains(word), "{word}: {before}");
    }
}
