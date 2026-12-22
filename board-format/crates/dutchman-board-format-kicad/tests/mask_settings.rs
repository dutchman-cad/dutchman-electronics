//! Via tenting and the mask settings a KiCad object cannot hold: the written tokens and the loss
//! notes. The vias are those of the CC0 board `k10-via-tenting-spans`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Registry};
use dutchman_board_format_kicad::{encode, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const VIAS: &str = "/boards/b1/vias";

/// The four-layer example with mask layers, and with this mask on one of its vias.
fn document(id: &str, tenting: Value, margins: Value) -> Document {
    let mut value: Value =
        serde_json::from_str(include_str!("../../../examples/valid/four-layer-vias.json")).unwrap();
    let board = &mut value["boards"]["b1"];
    board["layers"]["top_mask"] = json!({"kind": "solder_mask", "side": "top"});
    board["layers"]["bottom_mask"] = json!({"kind": "solder_mask", "side": "bottom"});
    let ring = json!({"state": "shape", "shape": {"type": "circle", "diameter": 0.8}});
    board["vias"]["through"] = json!({
        "position": {"x": 120, "y": -115}, "via_type": "through",
        "net": {"state": "net", "id": "sig"}, "span": {"start": "top_cu", "end": "bot_cu"},
        "padstack": {"layers": {"top_cu": ring, "in1": ring, "in2": ring, "bot_cu": ring}},
        "drills": [{"id": "through-bore", "profile": {"type": "round", "diameter": 0.4},
            "plating": "plated", "span": {"type": "through"}}]
    });
    board["vias"][id]["padstack"]["tenting"] = tenting;
    board["vias"][id]["padstack"]["margins"] = margins;
    serde_json::from_value(value).unwrap()
}

fn write(doc: &Document) -> (String, Encoded) {
    let result = encode(doc, &Budget::default(), false).unwrap();
    for note in &result.notes {
        Registry::core().check_note(note).unwrap();
    }
    (String::from_utf8(result.bytes.clone()).unwrap(), result)
}

/// The messages of the loss notes at a path.
fn lost(result: &Encoded, path: &str) -> Vec<String> {
    result
        .notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped" && n.field_paths.iter().any(|p| p == path))
        .map(|n| n.message.clone())
        .collect()
}

#[test]
fn a_through_or_blind_via_names_both_sides() {
    for (top, bottom, sides) in [
        (true, false, "(front yes) (back no)"),
        (false, false, "(front no) (back no)"),
        (false, true, "(front no) (back yes)"),
        (true, true, "(front yes) (back yes)"),
    ] {
        for (id, ends) in [("through", "\"B.Cu\""), ("blind", "\"In1.Cu\"")] {
            let tenting = json!({"top_mask": top, "bottom_mask": bottom});
            let (text, result) = write(&document(id, tenting, json!({})));
            let form = format!("(layers \"F.Cu\" {ends}) (tenting {sides}) (net \"SIG\")");
            assert!(text.contains(&form), "{form}\n{text}");
            assert_eq!(text.matches("(tenting").count(), 1);
            for layer in ["top_mask", "bottom_mask"] {
                let path = format!("{VIAS}/{id}/padstack/tenting/{layer}");
                assert!(lost(&result, &path).is_empty());
            }
        }
    }
}

#[test]
fn tenting_our_boards_do_not_show_gets_a_note() {
    let both = json!({"top_mask": true, "bottom_mask": false});
    for id in ["buried", "micro"] {
        let (text, result) = write(&document(id, both.clone(), json!({})));
        assert!(!text.contains("(tenting"));
        assert_eq!(text.matches("(via ").count(), 4);
        for (layer, state) in [("top_mask", "tented"), ("bottom_mask", "open")] {
            let found = lost(&result, &format!("{VIAS}/{id}/padstack/tenting/{layer}"));
            assert_eq!(found.len(), 1);
            assert!(found[0].contains(state), "{found:?}");
        }
    }
    // One side alone: the other is unknown, and we do not make it up.
    let (text, result) = write(&document("through", json!({"top_mask": true}), json!({})));
    assert!(!text.contains("(tenting"));
    let path = format!("{VIAS}/through/padstack/tenting/top_mask");
    assert_eq!(lost(&result, &path).len(), 1);
}

#[test]
fn a_via_margin_is_named_in_its_note() {
    let margins = json!({"top_mask": {"absolute": 0.2}, "bottom_mask": {"absolute": 0.05}});
    let (text, result) = write(&document("through", json!({}), margins));
    assert!(!text.contains("solder_mask_margin"));
    for (layer, size) in [("top_mask", "0.2000 mm"), ("bottom_mask", "0.0500 mm")] {
        let found = lost(&result, &format!("{VIAS}/through/padstack/margins/{layer}"));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains(size), "{found:?}");
    }
}

/// A surface pad on the top with these mask settings, and its loss notes on the bottom mask.
fn far(tenting: Value, margins: Value) -> [usize; 2] {
    let mut layers = json!({});
    for (id, kind, side) in [
        ("top", "copper", "top"),
        ("bottom", "copper", "bottom"),
        ("top_mask", "solder_mask", "top"),
        ("bottom_mask", "solder_mask", "bottom"),
    ] {
        layers[id] = json!({"kind": kind, "side": side});
    }
    let copper = json!({"state": "shape", "shape": {"type": "rectangle", "width": 2, "height": 1}});
    let doc: Document = serde_json::from_value(json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "mask"},
        "boards": {"b": {
            "layers": layers,
            "footprints": {"f": {"pads": {"p": {
                "number": "1", "position": {"x": 0, "y": 0},
                "padstack": {"layers": {"top": copper}, "tenting": tenting, "margins": margins}
            }}}},
            "components": {"c": {
                "footprint": "f", "designator": "U1", "body_mode": "unknown",
                "placement": {"position": {"x": 10, "y": -20}, "side": "top"},
                "pad_nets": {"p": {"state": "unconnected"}}
            }}
        }}
    }))
    .unwrap();
    let (_, result) = write(&doc);
    ["tenting", "margins"].map(|field| {
        let path = format!("/boards/b/components/c/pads/p/padstack/{field}/bottom_mask");
        lost(&result, &path).len()
    })
}

#[test]
fn a_surface_pad_notes_only_what_the_far_side_says_differently() {
    let same = json!({"top_mask": {"absolute": 0.2}, "bottom_mask": {"absolute": 0.2}});
    assert_eq!(far(json!({}), same), [0, 0]);
    let other = json!({"top_mask": {"absolute": 0.2}, "bottom_mask": {"absolute": 0.05}});
    let tented = json!({"top_mask": false, "bottom_mask": true});
    assert_eq!(far(tented, other), [1, 1]);
    let board = json!({"bottom_mask": {"absolute": 0.1, "inherited_from": "board_rule"}});
    assert_eq!(far(json!({"top_mask": true}), board), [0, 0]);
}
