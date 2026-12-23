//! Via tenting, the board's mask margin, and the mask settings a KiCad object cannot hold: the
//! written tokens and the notes. The vias are those of the CC0 board `k10-via-tenting-spans`. What
//! KiCad 10.0.9 opens for these forms is in `docs/neutral-format/kicad-writer.md`.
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
    serde_json::from_value(example(id, tenting, margins)).unwrap()
}

fn example(id: &str, tenting: Value, margins: Value) -> Value {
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
    value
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
fn every_kind_of_via_names_its_tenting() {
    let both = json!({"top_mask": true, "bottom_mask": false});
    for id in ["buried", "micro"] {
        let (text, result) = write(&document(id, both.clone(), json!({})));
        assert!(text.contains("(tenting (front yes) (back no))"), "{text}");
        assert_eq!(text.matches("(via ").count(), 4);
        for layer in ["top_mask", "bottom_mask"] {
            let path = format!("{VIAS}/{id}/padstack/tenting/{layer}");
            assert!(lost(&result, &path).is_empty());
        }
    }
    // One side alone: KiCad 10.0.9 saves the other one as `none`, its board's default.
    let (text, result) = write(&document("through", json!({"top_mask": true}), json!({})));
    assert!(text.contains("(tenting (front yes) (back none))"), "{text}");
    let path = format!("{VIAS}/through/padstack/tenting/top_mask");
    assert!(lost(&result, &path).is_empty());
}

#[test]
fn the_board_takes_the_margin_of_most_open_via_faces() {
    let both =
        |size: f64| json!({"top_mask": {"absolute": size}, "bottom_mask": {"absolute": size}});
    // Two faces of the through via have 0.1 mm, and the one face of the blind via 0.2 mm.
    let mut value = example("through", json!({}), both(0.1));
    value["boards"]["b1"]["vias"]["blind"]["padstack"]["margins"] = both(0.2);
    let (text, result) = write(&serde_json::from_value(value).unwrap());
    assert!(text.contains("(pad_to_mask_clearance 0.1)"), "{text}");
    assert_eq!(text.matches("(setup").count(), 1);
    // The through via is open with the board's margin. The blind via is tented on top, under a
    // circle of its own opening: half its 0.8 mm ring, and 0.2 mm.
    assert_eq!(text.matches("(tenting (front no) (back no))").count(), 1);
    assert_eq!(text.matches("(tenting (front yes) (back no))").count(), 1);
    let circle = "(gr_circle (center 130 115) (end 130.6 115) (stroke (width 0) (type solid)) (fill yes) (layer \"F.Mask\"))";
    assert!(text.contains(circle), "{text}");
    assert_eq!(mask_circles(&text), 1);
    drawn(
        &result,
        &[&format!("{VIAS}/blind/padstack/margins/top_mask/absolute")],
    );
    // The blind via does not reach the bottom, so nothing opens there.
    for field in [
        "blind/padstack/margins/top_mask",
        "blind/padstack/margins/bottom_mask",
        "through/padstack/margins/top_mask",
    ] {
        assert!(lost(&result, &format!("{VIAS}/{field}/absolute")).is_empty());
    }
}

#[test]
fn of_two_margins_on_as_many_faces_the_smaller_one_wins() {
    let margins = json!({"top_mask": {"absolute": 0.2}, "bottom_mask": {"absolute": 0.05}});
    let (text, result) = write(&document("through", json!({}), margins));
    assert!(!text.contains("solder_mask_margin"));
    assert!(text.contains("(pad_to_mask_clearance 0.05)"), "{text}");
    assert!(text.contains("(tenting (front yes) (back no))"), "{text}");
    assert!(text.contains("(end 120.6 115)"), "{text}");
    drawn(
        &result,
        &[&format!(
            "{VIAS}/through/padstack/margins/top_mask/absolute"
        )],
    );
}

#[test]
fn an_opening_of_nothing_is_a_tented_side_alone() {
    let margins = json!({"top_mask": {"absolute": -0.4}, "bottom_mask": {"absolute": 0.05}});
    let (text, result) = write(&document("through", json!({}), margins));
    assert!(text.contains("(tenting (front yes) (back no))"), "{text}");
    assert_eq!(mask_circles(&text), 0, "{text}");
    drawn(
        &result,
        &[&format!(
            "{VIAS}/through/padstack/margins/top_mask/absolute"
        )],
    );
}

/// How many circles are drawn on a mask layer. The board has a round cut-out as well.
fn mask_circles(text: &str) -> usize {
    text.lines()
        .filter(|l| l.starts_with("(gr_circle") && l.contains(".Mask\""))
        .count()
}

/// The paths of the one note about openings that are written as circles.
fn drawn(result: &Encoded, paths: &[&str]) {
    let notes: Vec<_> = result
        .notes
        .iter()
        .filter(|n| n.message.contains("saves no mask margin on a via"))
        .collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].code, "target.intent_flattened");
    assert_eq!(notes[0].field_paths, paths);
}

#[test]
fn the_margin_under_a_covered_side_is_no_loss() {
    let covered = json!({"top_mask": true, "bottom_mask": true});
    let margins = json!({"top_mask": {"absolute": 0.2}, "bottom_mask": {"absolute": 0.2}});
    let (text, result) = write(&document("through", covered, margins));
    assert!(!text.contains("pad_to_mask_clearance"), "{text}");
    for layer in ["top_mask", "bottom_mask"] {
        for field in ["", "/absolute"] {
            let path = format!("{VIAS}/through/padstack/margins/{layer}{field}");
            assert!(lost(&result, &path).is_empty());
        }
    }
}

/// Three surface pads beside the through via, whose margin is its own 0.2 mm.
fn beside_a_via(margins: [Value; 2], paste: Value) -> (String, Encoded) {
    let via = json!({"top_mask": {"absolute": 0.2}, "bottom_mask": {"absolute": 0.2}});
    let mut value = example("through", json!({}), via);
    let copper = json!({"state": "shape", "shape": {"type": "rectangle", "width": 2, "height": 1}});
    let pad = |number: &str, x: f64, tenting: Value, margins: Value| {
        json!({"number": number, "position": {"x": x, "y": 0},
            "padstack": {"layers": {"top_cu": copper}, "tenting": tenting, "margins": margins}})
    };
    let [first, second] = margins;
    let board = &mut value["boards"]["b1"];
    board["layers"]["top_paste"] = json!({"kind": "paste", "side": "top"});
    let mut drawn = pad("3", 6.0, json!({"top_mask": false}), json!({}));
    drawn["padstack"]["layers"]["top_paste"] = paste;
    board["footprints"]["masked"] = json!({"pads": {
        "p1": pad("1", 0.0, json!({}), first),
        "p2": pad("2", 3.0, json!({}), second),
        "p3": drawn,
    }});
    board["components"]["masked"] = json!({
        "footprint": "masked", "designator": "U9", "body_mode": "unknown",
        "placement": {"position": {"x": 10, "y": -20}, "side": "top"},
        "pad_nets": {"p1": {"state": "unconnected"}, "p2": {"state": "unconnected"},
            "p3": {"state": "unconnected"}}
    });
    write(&serde_json::from_value(value).unwrap())
}

fn shared_notes(result: &Encoded) -> Vec<&dutchman_board_core::Note> {
    result
        .notes
        .iter()
        .filter(|n| n.message.contains("margin came from a shared setting"))
        .collect()
}

/// The pads that take the board's settings state nothing, so one change in the board's setup
/// reaches them, and the pad that states no setting keeps its opening.
#[test]
fn the_boards_margins_stay_the_boards() {
    let rule = json!({
        "top_mask": {"absolute": 0.1, "inherited_from": "board_rule"},
        "top_paste": {"absolute": -0.05, "ratio": -0.1, "inherited_from": "board_rule"},
    });
    let copper = json!({"state": "shape", "shape": {"type": "rectangle", "width": 2, "height": 1}});
    let (text, result) = beside_a_via([rule.clone(), rule], copper);
    let setup = "(pad_to_mask_clearance 0.1) (pad_to_paste_clearance -0.05) \
                 (pad_to_paste_clearance_ratio -0.1)";
    assert!(text.contains(setup), "{text}");
    // Only the third pad states settings, to keep the board's off: its paste is its copper.
    assert_eq!(text.matches("(solder_mask_margin ").count(), 1, "{text}");
    assert_eq!(text.matches("(solder_mask_margin 0)").count(), 1, "{text}");
    let zero = "(solder_paste_margin 0) (solder_paste_margin_ratio 0)";
    assert_eq!(text.matches(zero).count(), 1, "{text}");
    assert_eq!(text.matches("(solder_paste_margin ").count(), 1, "{text}");
    assert!(shared_notes(&result).is_empty());
}

/// Pads that take different values from "the board" leave us without the board's setting: each
/// states its own, and one note counts them.
#[test]
fn margins_of_an_unclear_origin_are_written_on_the_pads() {
    let rule = |size: f64| json!({"top_mask": {"absolute": size, "inherited_from": "board_rule"}});
    let (text, result) = beside_a_via([rule(0.1), rule(0.15)], json!({"state": "no_copper"}));
    assert!(text.contains("(solder_mask_margin 0.1)"), "{text}");
    assert!(text.contains("(solder_mask_margin 0.15)"), "{text}");
    let counted = shared_notes(&result);
    assert_eq!(counted.len(), 1, "{counted:?}");
    assert_eq!(counted[0].count, 2);
    for pad in ["p1", "p2"] {
        let path = format!(
            "/boards/b1/components/masked/pads/{pad}/padstack/margins/top_mask/inherited_from"
        );
        assert!(counted[0].field_paths.contains(&path), "{path}");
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

#[test]
fn via_tenting_is_written_as_kicad_saves_it() {
    // k10-via-mask.README.txt: KiCad 10.0.9 saved each of these forms.
    let packed = |text: &str| text.split_whitespace().collect::<String>();
    let saved = packed(include_str!("data/k10-via-mask.kicad_pcb"));
    assert!(saved.contains("(pad_to_mask_clearance0.1)"));
    for (id, tenting) in [
        ("through", json!({"top_mask": false, "bottom_mask": false})),
        ("through", json!({"top_mask": false})),
        ("through", json!({"top_mask": true, "bottom_mask": true})),
        ("blind", json!({"top_mask": false, "bottom_mask": false})),
        ("buried", json!({"top_mask": false, "bottom_mask": false})),
        ("micro", json!({"top_mask": false, "bottom_mask": false})),
    ] {
        let (text, _) = write(&document(id, tenting, json!({})));
        let start = text.find("(tenting").unwrap();
        let end = start + text[start..].find("))").unwrap() + 2;
        let token = packed(&text[start..end]);
        assert!(saved.contains(&token), "{id}: {token}");
    }
}
