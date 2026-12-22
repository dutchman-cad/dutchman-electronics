//! The schematic of the two-resistor example: its known positions, its links to the board, and
//! what validation accepts as unknown and refuses as a contradiction.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use dutchman_board_core::{Budget, Finding};
use dutchman_board_model::{validate, Document, Point, Sheet, SymbolPlacement};
use serde_json::{json, Value};

fn example() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/valid/schematic-two-resistors.json"
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn findings(value: Value) -> Vec<Finding> {
    let doc: Document = serde_json::from_value(value).unwrap();
    validate(&doc, &Budget::default()).unwrap()
}

/// The findings after one value of the example is replaced, as codes and paths.
fn after(pointer: &str, replacement: Value) -> Vec<(String, String)> {
    let mut value = example();
    *value.pointer_mut(pointer).unwrap() = replacement;
    findings(value)
        .into_iter()
        .map(|f| (f.code, f.path))
        .collect()
}

fn found(code: &str, path: &str) -> (String, String) {
    (code.to_string(), path.to_string())
}

fn remove(value: &mut Value, parent: &str, key: &str) {
    let map = value.pointer_mut(parent).unwrap().as_object_mut().unwrap();
    map.remove(key).unwrap();
}

fn near(a: Point, x: f64, y: f64) {
    assert!(
        a.distance(Point::new(x, y)) < 0.001,
        "{a:?} is not {x}, {y}"
    );
}

#[test]
fn the_pins_are_at_their_known_sheet_positions() {
    let doc: Document = serde_json::from_value(example()).unwrap();
    let schematic = &doc.schematics["s1"];
    assert_eq!((schematic.sheets.len(), schematic.nets.len()), (1, 3));
    let sheet: &Sheet = &schematic.sheets[0];
    for (id, pin, x, y) in [
        ("sym_r1", "1", 45.0, 100.0),
        ("sym_r1", "2", 55.0, 100.0),
        ("sym_r2", "1", 70.0, 100.0),
        ("sym_r2", "2", 70.0, 90.0),
    ] {
        let occurrence = &sheet.occurrences[id];
        let local = schematic.symbols[&occurrence.symbol].pins[pin].position;
        near(occurrence.placement.apply_point(local), x, y);
    }
    near(sheet.wires["w_out"].points[1], 70.0, 80.0);
    near(sheet.junctions["j_mid"].position, 62.0, 100.0);
    near(sheet.labels["l_mid"].position, 62.0, 108.0);
}

#[test]
fn a_mirror_applies_before_the_rotation() {
    let placement = SymbolPlacement {
        position: Point::new(10.0, 20.0),
        rotation: 90.0,
        mirror: Some(true),
    };
    // (1, 2) mirrors to (-1, 2), turns to (-2, -1), and moves to (8, 19).
    near(placement.apply_point(Point::new(1.0, 2.0)), 8.0, 19.0);
}

#[test]
fn the_links_lead_from_each_pin_to_its_pad_on_the_board() {
    let doc: Document = serde_json::from_value(example()).unwrap();
    let (schematic, board) = (&doc.schematics["s1"], &doc.boards["b1"]);
    let mut seen = Vec::new();
    for net in schematic.nets.values() {
        for pin in &net.pins {
            let occurrence = &schematic.sheets[0].occurrences[&pin.occurrence];
            let component = &board.components[occurrence.component.as_ref().unwrap()];
            for id in &occurrence.pads[&pin.pin] {
                let pad = &board.footprints[&component.footprint].pads[id];
                let at = component.placement.apply_point(pad.position);
                let board_net = &board.nets[net.board_net.as_ref().unwrap()];
                seen.push((board_net.net_name.as_str(), at));
            }
        }
    }
    assert_eq!(seen.len(), 4);
    for ((name, at), (want, x)) in
        seen.into_iter()
            .zip([("IN", 5.2), ("MID", 6.8), ("MID", 13.5), ("OUT", 14.5)])
    {
        assert_eq!(name, want);
        near(at, x, 5.0);
    }
}

#[test]
fn an_id_is_unique_across_the_sheets() {
    let mut value = example();
    let sheets = value.pointer_mut("/schematics/s1/sheets").unwrap();
    sheets.as_array_mut().unwrap().push(json!({
        "id": "sheet2",
        "wires": { "w_in": { "points": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }] } },
        "junctions": { "j_mid": { "position": { "x": 0, "y": 0 } } },
        "labels": { "l_in": { "text": "IN", "position": { "x": 0, "y": 0 } } }
    }));
    let all = findings(value);
    assert_eq!(all.len(), 3, "{all:?}");
    assert!(all.iter().all(|f| f.code == "id.duplicate"), "{all:?}");
}

#[test]
fn every_reference_must_exist() {
    let s = "/schematics/s1";
    for path in [
        "board",
        "sheets/0/occurrences/sym_r1/symbol",
        "sheets/0/occurrences/sym_r1/component",
        "sheets/0/wires/w_in/net",
        "sheets/0/junctions/j_mid/net",
        "sheets/0/labels/l_in/net",
        "nets/n_in/board_net",
    ] {
        let path = format!("{s}/{path}");
        let all = after(&path, json!("nope"));
        assert!(
            all.contains(&found("ref.missing", &path)),
            "{path}: {all:?}"
        );
    }
    let path = format!("{s}/sheets/0/occurrences/sym_r1/pads");
    let all = after(&path, json!({ "3": ["p1"] }));
    assert!(all.contains(&found("ref.missing", &format!("{path}/3"))));
    let all = after(&path, json!({ "1": ["p9"] }));
    assert!(all.contains(&found("ref.missing", &format!("{path}/1"))));
    let path = "/boards/b1/components/c_r1/schematic/id";
    assert_eq!(after(path, json!("nope")), [found("ref.missing", path)]);
}

#[test]
fn a_pin_is_on_at_most_one_net() {
    let all = after(
        "/schematics/s1/nets/n_out",
        json!({ "net_name": "OUT", "pins": [
            { "occurrence": "sym_r1", "pin": "2" }, { "occurrence": "sym_r2", "pin": "2" }
        ] }),
    );
    let path = "/schematics/s1/nets/n_out/pins";
    assert_eq!(all, [found("schematic.pin_net", path)]);
}

#[test]
fn linked_nets_must_have_the_same_pins_in_both_directions() {
    let pins = "/schematics/s1/nets/n_mid/pins";
    let mismatch = [found("schematic.net_mismatch", pins)];
    // The board net has R2 pad 1, the schematic net does not.
    let r1 = json!({ "occurrence": "sym_r1", "pin": "2" });
    assert_eq!(after(pins, json!([r1])), mismatch);
    // The schematic net has R2 pin 1, the board leaves its pad unconnected.
    let mut value = example();
    let board = value.pointer_mut("/boards/b1").unwrap();
    board["nets"]["b_mid"]["pins"] = json!([{ "component": "c_r1", "pad": "p2" }]);
    board["components"]["c_r2"]["pad_nets"]["p1"] = json!({ "state": "unconnected" });
    let all: Vec<_> = findings(value)
        .into_iter()
        .map(|f| (f.code, f.path))
        .collect();
    assert_eq!(all, mismatch);
}

#[test]
fn the_board_pin_list_and_the_pad_nets_each_serve_as_the_evidence() {
    let mut value = example();
    for net in ["b_in", "b_mid", "b_out"] {
        remove(&mut value, &format!("/boards/b1/nets/{net}"), "pins");
    }
    assert!(findings(value.clone()).is_empty(), "pad nets alone");
    for component in ["c_r1", "c_r2"] {
        let path = format!("/boards/b1/components/{component}");
        remove(&mut value, &path, "pad_nets");
    }
    assert!(findings(value).is_empty(), "unknown is not a disagreement");

    let mut value = example();
    for component in ["c_r1", "c_r2"] {
        let path = format!("/boards/b1/components/{component}");
        remove(&mut value, &path, "pad_nets");
    }
    assert!(findings(value.clone()).is_empty(), "pin lists alone");
    value["boards"]["b1"]["nets"]["b_mid"]["pins"] = json!([{ "component": "c_r1", "pad": "p2" }]);
    assert_eq!(findings(value)[0].code, "schematic.net_mismatch");
}

#[test]
fn a_schematic_without_links_or_a_board_is_valid() {
    let mut value = example();
    value["boards"] = json!({});
    remove(&mut value, "/schematics/s1", "board");
    for id in ["sym_r1", "sym_r2"] {
        let path = format!("/schematics/s1/sheets/0/occurrences/{id}");
        remove(&mut value, &path, "component");
        remove(&mut value, &path, "pads");
    }
    for net in ["n_in", "n_mid", "n_out"] {
        remove(
            &mut value,
            &format!("/schematics/s1/nets/{net}"),
            "board_net",
        );
    }
    assert!(findings(value).is_empty());
}

#[test]
fn renaming_a_part_or_a_net_breaks_no_link() {
    let mut value = example();
    value["boards"]["b1"]["components"]["c_r1"]["designator"] = json!("R101");
    value["boards"]["b1"]["nets"]["b_mid"]["net_name"] = json!("SENSE");
    assert!(findings(value).is_empty());
}

#[test]
fn a_board_and_a_board_net_are_each_linked_once() {
    let mut value = example();
    value["schematics"]["s2"] = json!({ "board": "b1", "nets": {} });
    let all = findings(value);
    assert!(
        all.iter()
            .any(|f| f.code == "schematic.link" && f.path == "/schematics/s2/board"),
        "{all:?}"
    );
    let path = "/schematics/s1/nets/n_out/board_net";
    let all = after(path, json!("b_mid"));
    assert!(all.contains(&found("schematic.link", path)), "{all:?}");
}
