//! The schematic writer against the exact files that KiCad 10.0.9 read with the right nets, each
//! loss note, and the drawings it refuses. Positions are in `tests/schematics/README.txt`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use dutchman_board_core::{Budget, Refusal, Registry};
use dutchman_board_format_kicad::{encode_schematic, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const SHEET: &str = "/schematics/s1/sheets/0";
const NETS: &str = "/schematics/s1/nets";

fn example() -> Value {
    serde_json::from_str(include_str!(
        "../../../examples/valid/schematic-two-resistors.json"
    ))
    .unwrap()
}

fn turned() -> Value {
    serde_json::from_str(include_str!("schematics/turned-symbols.json")).unwrap()
}

/// Sets a member of an existing object, which may be new.
fn set(value: &mut Value, parent: &str, key: &str, new: Value) {
    value
        .pointer_mut(parent)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(key.to_string(), new);
}

fn remove(value: &mut Value, parent: &str, key: &str) {
    let object = value.pointer_mut(parent).unwrap().as_object_mut().unwrap();
    object.remove(key).unwrap();
}

fn try_write(value: &Value) -> Result<Encoded, Refusal> {
    let document: Document = serde_json::from_value(value.clone()).unwrap();
    encode_schematic(&document, &Budget::default(), false)
}

fn write(value: &Value) -> (String, Vec<(String, String)>) {
    let encoded = try_write(value).unwrap();
    let registry = Registry::core();
    let mut notes = Vec::new();
    for note in &encoded.notes {
        registry.check_note(note).unwrap();
        assert_eq!(note.field_paths.len(), 1, "{note:?}");
        notes.push((note.code.clone(), note.field_paths[0].clone()));
    }
    (String::from_utf8(encoded.bytes).unwrap(), notes)
}

fn refusal(value: &Value) -> String {
    match try_write(value) {
        Ok(_) => panic!("the drawing was written"),
        Err(refusal) => refusal.code,
    }
}

/// The notes that a change adds to those of the unchanged document.
fn added(before: &Value, after: &Value) -> Vec<(String, String)> {
    let known = write(before).1;
    let mut notes = write(after).1;
    notes.retain(|n| !known.contains(n));
    notes
}

fn dropped(paths: &[&str]) -> Vec<(String, String)> {
    paths
        .iter()
        .map(|p| ("target.feature_dropped".to_string(), (*p).to_string()))
        .collect()
}

#[test]
fn the_example_gives_the_file_kicad_accepted() {
    let (text, mut notes) = write(&example());
    assert_eq!(text, include_str!("schematics/two-resistors.kicad_sch"));
    assert_eq!(text, write(&example()).0, "the same bytes every time");
    notes.sort();
    let r1 = format!("{SHEET}/occurrences/sym_r1");
    let r2 = format!("{SHEET}/occurrences/sym_r2");
    assert_eq!(
        notes,
        dropped(&[
            "/boards",
            "/project",
            "/schematics/s1/board",
            "/schematics/s1/nets/n_in/board_net",
            "/schematics/s1/nets/n_mid/board_net",
            "/schematics/s1/nets/n_out/board_net",
            &format!("{SHEET}/name"),
            &format!("{r1}/component"),
            &format!("{r1}/pads"),
            &format!("{r2}/component"),
            &format!("{r2}/pads"),
            "/schematics/s1/symbols/resistor/name",
        ])
    );
}

#[test]
fn every_rotation_and_mirror_gives_the_file_kicad_accepted() {
    let (text, notes) = write(&turned());
    assert_eq!(text, include_str!("schematics/turned-symbols.kicad_sch"));
    assert_eq!(notes, dropped(&["/project"]));
    // The same turn, written with a full turn more or less.
    let mut value = turned();
    let place = format!("{SHEET}/occurrences/u6/placement");
    set(&mut value, &place, "rotation", json!(-270));
    assert_eq!(write(&value).0, text);
}

#[test]
fn one_schematic_with_one_sheet_is_the_envelope() {
    let mut value = turned();
    set(
        &mut value,
        "/schematics",
        "s2",
        json!({ "sheets": [{ "id": "x" }] }),
    );
    assert_eq!(refusal(&value), "kicad.envelope");
    remove(&mut value, "/schematics", "s2");
    remove(&mut value, "/schematics", "s1");
    assert_eq!(refusal(&value), "kicad.envelope");

    let mut value = turned();
    let sheets = value.pointer_mut("/schematics/s1/sheets").unwrap();
    sheets.as_array_mut().unwrap().push(json!({ "id": "two" }));
    assert_eq!(refusal(&value), "kicad.schematic_sheets");
    set(&mut value, "/schematics/s1", "sheets", json!([]));
    set(&mut value, "/schematics/s1", "nets", json!({}));
    assert_eq!(refusal(&value), "kicad.schematic_sheets");
}

#[test]
fn invalid_strict_and_oversized_requests_are_refused() {
    let document: Document = serde_json::from_value(example()).unwrap();
    let code = |document: &Document, budget: Budget, strict: bool| {
        encode_schematic(document, &budget, strict)
            .err()
            .unwrap()
            .code
    };
    assert_eq!(code(&document, Budget::default(), true), "kicad.envelope");
    let small = Budget {
        max_output_bytes: 100,
        ..Budget::default()
    };
    assert_eq!(code(&document, small, false), "budget.max_output_bytes");
    let mut value = example();
    let wire = format!("{SHEET}/wires/w_in");
    set(&mut value, &wire, "net", json!("nope"));
    assert_eq!(refusal(&value), "check.invalid");
}

#[test]
fn each_value_that_kicad_would_change_has_a_note() {
    let pins = "/schematics/s1/symbols/resistor/pins";
    let r1 = format!("{SHEET}/occurrences/sym_r1");
    let r2 = format!("{SHEET}/occurrences/sym_r2");
    let (pin1, pin2) = (format!("{pins}/1"), format!("{pins}/2"));
    let wire = format!("{SHEET}/wires/w_in");
    let junction = format!("{SHEET}/junctions/j_mid");
    let label = format!("{SHEET}/labels/l_in");
    for (parent, key, new, noted) in [
        (&pin1, "number", Value::Null, format!("{pin1}/number")),
        (&pin1, "number", json!("[1,3]"), format!("{pin1}/number")),
        (&pin1, "number", json!("1 a"), format!("{pin1}/number")),
        (&pin1, "number", json!("2"), format!("{pin2}/number")),
        (&pin1, "name", json!("~{EN}"), format!("{pin1}/name")),
        (
            &pin1,
            "source_ref",
            json!("p"),
            format!("{pin1}/source_ref"),
        ),
        (&r1, "reference", json!(""), format!("{r1}/reference")),
        (&r1, "reference", json!("#R1"), format!("{r1}/reference")),
        (&r1, "reference", json!("${R}"), format!("{r1}/reference")),
        (&r1, "reference", json!("R2"), format!("{r2}/reference")),
        (&r1, "value", json!("${V}"), format!("{r1}/value")),
        (&r1, "locked", json!(false), format!("{r1}/locked")),
        (&wire, "name", json!("w"), format!("{wire}/name")),
        (&junction, "name", json!("j"), format!("{junction}/name")),
        (
            &label,
            "attributes",
            json!({ "a": "b" }),
            format!("{label}/attributes"),
        ),
        (&label, "rotation", json!(45), format!("{label}/rotation")),
    ] {
        let mut value = example();
        set(&mut value, parent, key, new.clone());
        assert_eq!(
            added(&example(), &value),
            dropped(&[&noted]),
            "{parent}/{key} = {new}"
        );
    }
}

#[test]
fn a_symbol_that_cannot_be_placed_is_left_out_with_its_pins() {
    let r1 = format!("{SHEET}/occurrences/sym_r1");
    let place = format!("{r1}/placement");
    for (key, new) in [
        ("rotation", json!(45)),
        // Pin 2 would be at x = 100005 mm.
        ("position", json!({ "x": 100000, "y": 100 })),
    ] {
        let mut value = example();
        set(&mut value, &place, key, new);
        assert_eq!(
            added(&example(), &value),
            dropped(&[
                &r1,
                &format!("{NETS}/n_in/pins"),
                &format!("{NETS}/n_mid/pins"),
            ])
        );
        assert!(!write(&value).0.contains("\"R1\""));
    }
}

#[test]
fn a_label_that_kicad_would_expand_is_left_out() {
    let label = format!("{SHEET}/labels/l_in");
    for text in ["", "D[0..7]", "${X}", "~{IN}", "A\nB"] {
        let mut value = example();
        set(&mut value, &label, "text", json!(text));
        assert_eq!(
            added(&example(), &value),
            dropped(&[&label, &format!("{NETS}/n_in/net_name")]),
            "{text:?}"
        );
        assert_eq!(write(&value).0.matches("(label ").count(), 2);
    }
}

#[test]
fn coordinates_go_to_the_grid_of_kicad_with_a_note() {
    let label = format!("{SHEET}/labels/l_in");
    let mut value = example();
    let position = json!({ "x": 35.00004, "y": 100 });
    set(&mut value, &label, "position", position);
    let encoded = try_write(&value).unwrap();
    let path = format!("{label}/position");
    let note = encoded
        .notes
        .iter()
        .find(|n| n.field_paths == [path.clone()]);
    let note = note.unwrap();
    assert_eq!(note.code, "numeric.quantized");
    assert_eq!(note.error_bound, Some(0.000_05));
    // Rounded onto the wire end, so the file is the same.
    assert_eq!(
        String::from_utf8(encoded.bytes).unwrap(),
        write(&example()).0
    );

    // 0.0001 mm and 45.72 mm are on the grid.
    let position = json!({ "x": 45.72, "y": 0.0001 });
    set(&mut value, &label, "position", position);
    let (text, notes) = write(&value);
    assert!(
        text.contains("(label \"IN\" (at 45.72 209.9999 0)"),
        "{text}"
    );
    assert!(notes.iter().all(|n| n.0 != "numeric.quantized"));
}

#[test]
fn a_net_the_drawing_leaves_open_or_unnamed_has_a_note() {
    // Without its wire, MID has two pins that nothing joins, and its label reaches neither.
    let mut value = example();
    remove(&mut value, &format!("{SHEET}/wires"), "w_mid");
    assert_eq!(
        added(&example(), &value),
        dropped(&[&format!("{NETS}/n_mid/pins")])
    );
    // Without the dot, the stub only touches the wire and joins nothing. Once the stub and its
    // label name no net either, the pins are still together but nothing gives the name MID.
    let mut value = example();
    remove(&mut value, &format!("{SHEET}/junctions"), "j_mid");
    remove(&mut value, &format!("{SHEET}/wires/w_mid_stub"), "net");
    remove(&mut value, &format!("{SHEET}/labels/l_mid"), "net");
    assert_eq!(
        added(&example(), &value),
        dropped(&[&format!("{NETS}/n_mid/net_name")])
    );
    // A label with another text gives the net another name.
    let mut value = example();
    let label = format!("{SHEET}/labels/l_in");
    set(&mut value, &label, "text", json!("in"));
    assert_eq!(
        added(&example(), &value),
        dropped(&[&format!("{NETS}/n_in/net_name")])
    );
}

#[test]
fn a_drawing_that_joins_other_pins_is_refused() {
    // Two labels with one text.
    let mut value = example();
    let label = format!("{SHEET}/labels/l_out");
    set(&mut value, &label, "text", json!("IN"));
    assert_eq!(refusal(&value), "kicad.schematic_net");

    // A wire across R1, from pin to pin, that names no net.
    let mut value = example();
    let across = json!({ "points": [{ "x": 45, "y": 100 }, { "x": 55, "y": 100 }] });
    set(&mut value, &format!("{SHEET}/wires"), "across", across);
    assert_eq!(refusal(&value), "kicad.schematic_net");

    // A crossing joins nothing until it has a dot.
    let mut value = example();
    let crossing =
        json!({ "points": [{ "x": 40, "y": 90 }, { "x": 40, "y": 110 }], "net": "n_out" });
    set(&mut value, &format!("{SHEET}/wires"), "crossing", crossing);
    assert_eq!(added(&example(), &value), dropped(&[]));
    let dot = json!({ "position": { "x": 40, "y": 100 } });
    set(&mut value, &format!("{SHEET}/junctions"), "dot", dot);
    assert_eq!(refusal(&value), "kicad.schematic_net");
}

#[test]
fn a_pin_no_net_lists_may_stand_alone_but_not_join() {
    let label = format!("{SHEET}/labels/l1a");
    let mut value = turned();
    remove(&mut value, NETS, "P0A");
    remove(&mut value, &label, "net");
    assert_eq!(write(&value).1, dropped(&["/project"]));
    // The label puts the pin on P0B.
    set(&mut value, &label, "net", json!("P0B"));
    assert_eq!(refusal(&value), "kicad.schematic_net");
    // Two such pins at one point: U2 pin 1 is (-1, 2) from its origin, U1 pin 1 at (32, 151).
    let mut value = turned();
    for (net, label) in [("P0A", "l1a"), ("P90A", "l2a")] {
        remove(&mut value, NETS, net);
        remove(&mut value, &format!("{SHEET}/labels"), label);
    }
    assert_eq!(write(&value).1, dropped(&["/project"]));
    let place = format!("{SHEET}/occurrences/u2/placement");
    set(&mut value, &place, "position", json!({ "x": 33, "y": 149 }));
    assert_eq!(refusal(&value), "kicad.schematic_net");
}

#[test]
fn a_label_close_to_a_wire_of_another_net_is_refused() {
    // The wire runs 4 across and 3 up, so the label is 0.8 dy - 0.6 dx grid steps from it.
    let near = |x: f64, y: f64| {
        let mut value = turned();
        let wire = json!({ "points": [{ "x": 0, "y": 0 }, { "x": 40, "y": 30 }], "net": "P0A" });
        set(&mut value, SHEET, "wires", json!({ "w": wire }));
        let label = json!({ "text": "P0B", "position": { "x": x, "y": y }, "net": "P0B" });
        set(&mut value, &format!("{SHEET}/labels"), "extra", label);
        value
    };
    // 0, 1.6, and 1.8 steps: KiCad joined the second.
    for (x, y) in [(20.0, 15.0), (20.0, 15.0002), (20.0001, 15.0003)] {
        assert_eq!(refusal(&near(x, y)), "kicad.schematic_net", "{x}, {y}");
    }
    // 8 steps.
    assert_eq!(write(&near(20.0, 15.001)).1, dropped(&["/project"]));
}

#[test]
fn derived_ids_follow_the_neutral_ids_alone() {
    let ids = |text: &str| -> Vec<String> {
        text.split("(uuid \"")
            .skip(1)
            .map(|rest| rest[..36].to_string())
            .collect()
    };
    let before = ids(&write(&example()).0);
    // The sheet, a junction, three labels, two symbols with two pins each, and five segments.
    assert_eq!(before.len(), 16);
    let unique: std::collections::BTreeSet<_> = before.iter().collect();
    assert_eq!(unique.len(), before.len());
    let mut value = example();
    let r1 = format!("{SHEET}/occurrences/sym_r1");
    set(&mut value, &r1, "reference", json!("R101"));
    set(&mut value, &r1, "value", json!("1k"));
    assert_eq!(ids(&write(&value).0), before);
    set(&mut value, "/project", "id", json!("another"));
    assert!(ids(&write(&value).0).iter().all(|id| !before.contains(id)));
}

#[test]
fn names_and_texts_are_escaped() {
    let mut value = turned();
    let symbol = value["schematics"]["s1"]["symbols"]["corner"].take();
    set(
        &mut value,
        "/schematics/s1",
        "symbols",
        json!({ "a/b:\"1": symbol }),
    );
    let occurrences = value
        .pointer_mut(&format!("{SHEET}/occurrences"))
        .unwrap()
        .as_object_mut()
        .unwrap();
    for occurrence in occurrences.values_mut() {
        occurrence["symbol"] = json!("a/b:\"1");
    }
    let u1 = format!("{SHEET}/occurrences/u1");
    set(&mut value, &u1, "value", json!("5\" \\ 2"));
    let pin = "/schematics/s1/symbols/a~1b:\"1/pins/a";
    set(&mut value, pin, "number", Value::Null);
    let (text, notes) = write(&value);
    assert!(text.contains("(symbol \"neutral:a%2Fb%3A%221\" "));
    assert!(text.contains("(symbol \"a%2Fb%3A%221_1_1\"\n"));
    assert_eq!(text.matches("(lib_id \"neutral:a%2Fb%3A%221\")").count(), 8);
    assert!(text.contains("(property \"Value\" \"5\\\" \\\\ 2\" "));
    assert_eq!(notes, dropped(&["/project", &format!("{pin}/number")]));
}
