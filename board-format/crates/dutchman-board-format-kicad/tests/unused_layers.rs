//! Vias and plated pads without a ring on some layers, compared with the CC0 board
//! `data/k10-unused-layers.kicad_pcb`, which KiCad 10.0.9 saved. The numbers are those of its
//! README.txt, with the page corner (100, 100) as the origin and Y up.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note, Registry};
use dutchman_board_format_kicad::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

const SAVED: &str = include_str!("data/k10-unused-layers.kicad_pcb");
const STACK: [&str; 6] = ["top", "in1", "in2", "in3", "in4", "bottom"];

/// A padstack over these layers, with a round ring on those that `rings` names.
fn padstack(layers: &[&str], rings: &[&str], diameter: f64) -> Value {
    let mut out = json!({});
    for id in layers {
        out[*id] = if rings.contains(id) {
            json!({"state": "shape", "shape": {"type": "circle", "diameter": diameter}})
        } else {
            json!({"state": "no_copper"})
        };
    }
    json!({ "layers": out })
}

fn via(kind: &str, x: f64, sizes: (f64, f64), layers: &[&str], rings: &[&str]) -> Value {
    let (start, end) = (layers[0], layers[layers.len() - 1]);
    let bore = if kind == "through" {
        json!({"type": "through"})
    } else {
        json!({"type": "layers", "start": start, "end": end})
    };
    json!({"net": {"state": "net", "id": "gnd"}, "position": {"x": x, "y": -5}, "via_type": kind,
        "span": {"start": start, "end": end}, "padstack": padstack(layers, rings, sizes.0),
        "drills": [{"id": format!("via-{x}"), "plating": "plated", "span": bore,
            "profile": {"type": "round", "diameter": sizes.1}}]})
}

fn pad(number: &str, x: f64, rings: &[&str]) -> Value {
    json!({"number": number, "position": {"x": x, "y": -15},
        "padstack": padstack(&STACK, rings, 1.6),
        "drills": [{"id": format!("pad-{x}"), "plating": "plated", "span": {"type": "through"},
            "profile": {"type": "round", "diameter": 0.9}}]})
}

/// The board of the README.
fn board() -> Value {
    let mut layers = json!({});
    for id in STACK {
        let side = match id {
            "top" | "bottom" => id,
            _ => "internal",
        };
        layers[id] = json!({"kind": "copper", "side": side});
    }
    let strata = STACK.map(|id| json!({"id": format!("s-{id}"), "layer": id}));
    let signal = ["top", "in2", "in3", "bottom"];
    json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "rings"},
        "boards": {"b": {
            "layers": layers,
            "stackup": {"nominal_thickness": 1.6, "strata": strata},
            "nets": {"gnd": {"net_name": "GND"}},
            "vias": {
                "ends": via("through", 5.0, (0.6, 0.3), &STACK, &["top", "bottom"]),
                "named": via("through", 10.0, (0.7, 0.35), &STACK, &signal),
                "blind": via("blind", 15.0, (0.8, 0.4), &["top", "in1"], &["top"]),
                "bare": via("buried", 20.0, (0.9, 0.45), &["in1", "in2", "in3", "in4"], &[]),
            },
            "footprints": {"f": {"pads": {
                "1": pad("1", 5.0, &["top", "bottom"]),
                "2": pad("2", 10.0, &signal),
            }}},
            "components": {"c": {
                "footprint": "f", "designator": "J1", "body_mode": "unknown",
                "placement": {"position": {"x": 0, "y": 0}, "side": "top"},
                "pad_nets": {"1": {"state": "net", "id": "gnd"}, "2": {"state": "net", "id": "gnd"}}
            }}
        }}
    })
}

fn write(value: &Value) -> (String, Vec<Note>) {
    let doc: Document = serde_json::from_value(value.clone()).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    for note in &result.notes {
        Registry::core().check_note(note).unwrap();
    }
    (String::from_utf8(result.bytes).unwrap(), result.notes)
}

/// The text of each `(head ...)` list, with single spaces.
fn lists(text: &str, head: &str) -> Vec<String> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let open = format!("({head} ");
    flat.match_indices(&open)
        .map(|(start, _)| {
            let mut depth = 0;
            let end = flat[start..]
                .find(|c: char| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    depth == 0
                })
                .unwrap();
            flat[start..=start + end].to_string()
        })
        .collect()
}

/// The one list whose own text holds `part`.
fn one(lists: &[String], part: &str) -> String {
    let found: Vec<_> = lists.iter().filter(|l| l.contains(part)).collect();
    let [only] = found.as_slice() else {
        panic!("{part}: {found:?}")
    };
    (*only).clone()
}

/// The tokens that say which rings a via or pad has.
fn rings(list: &str) -> Vec<String> {
    [
        "remove_unused_layers",
        "keep_end_layers",
        "zone_layer_connections",
    ]
    .iter()
    .map(|token| {
        let start = list
            .find(&format!("({token}"))
            .unwrap_or_else(|| panic!("no {token} in {list}"));
        let end = list[start..].find(')').unwrap();
        list[start..=start + end].to_string()
    })
    .collect()
}

fn flattened(notes: &[Note], path: &str) -> usize {
    let path = format!("/boards/b/{path}/padstack/layers");
    notes
        .iter()
        .filter(|n| n.code == "target.intent_flattened" && n.field_paths.contains(&path))
        .count()
}

#[test]
fn vias_name_their_rings_as_kicad_saves_them() {
    let (text, _) = write(&board());
    let (ours, saved) = (lists(&text, "via"), lists(SAVED, "via"));
    assert_eq!((ours.len(), saved.len()), (4, 4));
    // Hole, span, and named layers of each via; every hole is used once.
    for (drill, layers, named) in [
        ("0.3", "\"F.Cu\" \"B.Cu\"", ""),
        ("0.35", "\"F.Cu\" \"B.Cu\"", " \"In2.Cu\" \"In3.Cu\""),
        ("0.4", "\"F.Cu\" \"In1.Cu\"", " \"F.Cu\""),
        ("0.45", "\"In1.Cu\" \"In4.Cu\"", ""),
    ] {
        let hole = format!("(drill {drill})");
        let (ours, saved) = (one(&ours, &hole), one(&saved, &hole));
        assert_eq!(rings(&ours), rings(&saved), "{drill}");
        assert_eq!(rings(&ours)[2], format!("(zone_layer_connections{named})"));
        for list in [&ours, &saved] {
            assert!(list.contains(&format!("(layers {layers})")), "{list}");
            assert!(list.contains("(net \"GND\")"), "{list}");
        }
    }
    // The place, ring, and hole of the first via, in our coordinates.
    let first = one(&ours, "(drill 0.3)");
    assert!(
        first.starts_with("(via (at 5 5) (size 0.6) (drill 0.3)"),
        "{first}"
    );
}

#[test]
fn plated_pads_name_their_rings_as_kicad_saves_them() {
    let (text, _) = write(&board());
    let (ours, saved) = (lists(&text, "pad"), lists(SAVED, "pad"));
    assert_eq!((ours.len(), saved.len()), (2, 2));
    for number in ["(pad \"1\"", "(pad \"2\""] {
        let (ours, saved) = (one(&ours, number), one(&saved, number));
        assert_eq!(rings(&ours), rings(&saved), "{number}");
        for list in [&ours, &saved] {
            assert!(list.contains("(size 1.6 1.6)"), "{list}");
            assert!(list.contains("(drill 0.9)"), "{list}");
        }
        // The inner rings equal the outer ones, so there is no padstack.
        assert!(!ours.contains("(padstack"), "{ours}");
    }
}

#[test]
fn notes_say_where_kicad_goes_by_connection() {
    let (text, notes) = write(&board());
    // Only rings that KiCad keeps by name get the note, and a via without any ring.
    for (path, count) in [
        ("vias/ends", 0),
        ("vias/named", 1),
        ("vias/blind", 1),
        ("vias/bare", 1),
        ("components/c/pads/1", 0),
        ("components/c/pads/2", 1),
    ] {
        assert_eq!(flattened(&notes, path), count, "{path}");
    }
    // The size of a via without a ring is that of its hole.
    assert!(one(&lists(&text, "via"), "(drill 0.45)").contains("(size 0.45)"));
    // A track of the same net on a layer without a ring brings KiCad's ring back.
    for (layer, net, count) in [("in1", "gnd", 1), ("in2", "gnd", 0), ("in1", "other", 0)] {
        let mut value = board();
        value["boards"]["b"]["nets"]["other"] = json!({"net_name": "OTHER"});
        value["boards"]["b"]["routes"] = json!({"r": {
            "net": {"state": "net", "id": net}, "layer": layer,
            "width": {"type": "fixed", "width": 0.2},
            "path": [{"curve": {"type": "line", "start": {"x": 10, "y": -5}, "end": {"x": 12, "y": -5}}}]
        }});
        let (_, notes) = write(&value);
        assert_eq!(flattened(&notes, "vias/named"), 1 + count, "{layer} {net}");
    }
}

#[test]
fn a_part_on_the_bottom_names_the_layers_of_the_board() {
    let mut value = board();
    let b = &mut value["boards"]["b"];
    // Described from the part's own top: a ring on the layer next to it, which is In4.Cu here.
    b["footprints"]["f"]["pads"] = json!({"1": pad("1", 5.0, &["top", "in1", "bottom"])});
    b["components"]["c"]["placement"]["side"] = "bottom".into();
    b["components"]["c"]["pad_nets"] = json!({"1": {"state": "net", "id": "gnd"}});
    let (text, _) = write(&value);
    let pad = one(&lists(&text, "pad"), "(pad \"1\"");
    assert_eq!(rings(&pad)[2], "(zone_layer_connections \"In4.Cu\")");
}

#[test]
fn a_ring_on_every_layer_needs_no_token() {
    let mut value = board();
    let b = &mut value["boards"]["b"];
    b["vias"] = json!({"all": via("through", 5.0, (0.6, 0.3), &STACK, &STACK)});
    b["footprints"]["f"]["pads"] = json!({"1": pad("1", 5.0, &STACK)});
    b["components"]["c"]["pad_nets"] = json!({"1": {"state": "net", "id": "gnd"}});
    let (text, notes) = write(&value);
    assert_eq!(lists(&text, "via").len() + lists(&text, "pad").len(), 2);
    for token in ["unused", "keep_end", "zone_layer"] {
        assert!(!text.contains(token), "{token}");
    }
    assert_eq!(flattened(&notes, "vias/all"), 0);
}

#[test]
fn a_plated_pad_needs_copper_on_both_faces() {
    let mut value = board();
    value["boards"]["b"]["footprints"]["f"]["pads"]["1"] = pad("1", 5.0, &["top"]);
    let (text, notes) = write(&value);
    assert_eq!(lists(&text, "pad").len(), 1);
    let path = "/boards/b/components/c/pads/1".to_string();
    assert!(notes
        .iter()
        .any(|n| n.code == "target.feature_dropped" && n.field_paths.contains(&path)));
}
