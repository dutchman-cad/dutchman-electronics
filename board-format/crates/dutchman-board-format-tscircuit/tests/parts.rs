//! A part keeps its value, part number, and footprint name where Circuit JSON has a field. The
//! board is the CC0 envelope example: 1.6 mm thick, with R1 on top at (-12, 0).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

const VALUE: &str = "/boards/b/components/c/value";
const KIND: &str = "/boards/b/components/c/properties/source_kind";
const NAME: &str = "/boards/b/components/c/footprint/name";

struct Written {
    elements: Vec<Value>,
    lost: Vec<String>,
    /// Each lost path with the words of its note.
    said: Vec<(String, String)>,
}

impl Written {
    fn all(&self, kind: &str) -> Vec<&Value> {
        self.elements.iter().filter(|e| e["type"] == kind).collect()
    }
    fn part(&self) -> &Value {
        self.all("source_component")[0]
    }
    /// The whole metadata of the only `pcb_component`.
    fn metadata(&self) -> Option<&Value> {
        self.all("pcb_component")[0].get("metadata")
    }
    fn lost(&self, path: &str) -> bool {
        self.lost.iter().any(|p| p == path)
    }
}

/// Writes the example after giving its part a value, a kind, and a footprint name.
fn written(kind: Option<&str>, value: &str, name: &str, change: impl Fn(&mut Value)) -> Written {
    written_named(kind, value, json!(name), change)
}

fn written_named(
    kind: Option<&str>,
    value: &str,
    name: Value,
    change: impl Fn(&mut Value),
) -> Written {
    let mut document: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
    ))
    .unwrap();
    let board = &mut document["boards"]["b"];
    board["footprints"]["fp"]["name"] = name;
    let part = &mut board["components"]["c"];
    part["value"] = json!(value);
    if let Some(kind) = kind {
        part["properties"] = json!({ "source_kind": kind });
    }
    change(part);
    let document = serde_json::from_value(document).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let said: Vec<(String, String)> = encoded
        .notes
        .into_iter()
        .flat_map(|note| {
            let message = note.message;
            let paths = note.field_paths.into_iter();
            paths.map(move |path| (path, message.clone()))
        })
        .collect();
    Written {
        elements: serde_json::from_slice(&encoded.bytes).unwrap(),
        lost: said.iter().map(|(path, _)| path.clone()).collect(),
        said,
    }
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

fn named(name: &str) -> Value {
    json!({ "kicad_footprint": { "footprintName": name } })
}

#[test]
fn an_inductor_keeps_its_value_in_henries() {
    let out = written(Some("simple_inductor"), "10uH", "ind0603", |_| {});
    assert_eq!(out.part()["ftype"], "simple_inductor");
    let henries = out.part()["inductance"].as_f64().unwrap();
    assert!((henries - 1e-5).abs() < 1e-12, "{henries}");
    assert_eq!(out.part()["display_inductance"], "10uH");
    assert!(!out.lost(KIND));
    // Without the unit, we do not know what the number counts.
    let out = written(Some("simple_inductor"), "10u", "ind0603", |_| {});
    assert_eq!(out.part()["ftype"], "simple_chip");
    assert!(out.lost(KIND));
}

#[test]
fn a_resistor_keeps_its_value_and_footprint_name() {
    let out = written(Some("simple_resistor"), "10k\u{3a9}", "res0603", |_| {});
    assert_eq!(out.part()["ftype"], "simple_resistor");
    near(&out.part()["resistance"], 10000.0);
    assert_eq!(out.part()["display_resistance"], "10k\u{3a9}");
    assert_eq!(out.part()["display_value"], "10k\u{3a9}");
    let [body] = out.all("cad_component")[..] else {
        panic!("one body");
    };
    assert_eq!(body["footprinter_string"], "res0603");
    assert_eq!(out.metadata(), Some(&named("res0603")));
    assert_eq!(body["pcb_component_id"], "b/c");
    near(&body["position"]["x"], -12.0);
    near(&body["position"]["y"], 0.0);
    near(&body["position"]["z"], 0.8);
    near(&body["rotation"]["z"], 0.0);
    for path in [VALUE, KIND, NAME] {
        assert!(!out.lost(path), "{path}");
    }
}

#[test]
fn a_capacitor_value_is_read_in_farads() {
    for (text, farads) in [("100nF", 1e-7), ("4.7\u{b5}F", 4.7e-6), ("22pF", 22e-12)] {
        let out = written(Some("simple_capacitor"), text, "cap0805", |_| {});
        assert_eq!(out.part()["ftype"], "simple_capacitor", "{text}");
        assert_eq!(out.part()["capacitance"].as_f64(), Some(farads), "{text}");
        assert_eq!(out.part()["display_capacitance"], text);
    }
}

#[test]
fn an_incomplete_value_leaves_a_plain_chip_with_a_note() {
    let long = "1".repeat(100_000);
    let cases = [
        ("simple_resistor", ""),
        ("simple_resistor", "10k 1%"),
        ("simple_resistor", "10k\"\n"),
        ("simple_resistor", "1.2.3"),
        ("simple_resistor", ".5"),
        ("simple_resistor", "4k7"),
        ("simple_resistor", long.as_str()),
        ("simple_capacitor", "100n"),
        ("simple_capacitor", "0F"),
        ("simple_led", "10k"),
    ];
    for (kind, value) in cases {
        let out = written(Some(kind), value, "res0603", |_| {});
        let label: String = value.chars().take(20).collect();
        assert_eq!(out.part()["ftype"], "simple_chip", "{kind} {label:?}");
        // The text is kept whatever it says; only the kind is lost.
        assert_eq!(out.part()["display_value"], value, "{kind} {label:?}");
        assert!(!out.lost(VALUE) && out.lost(KIND), "{kind} {label:?}");
    }
}

#[test]
fn a_designator_or_a_value_alone_states_no_kind_and_no_tscircuit_name() {
    let out = written(None, "10k", "R_0603_1608Metric", |_| {});
    assert_eq!(out.part()["name"], "R1");
    assert_eq!(out.part()["ftype"], "simple_chip");
    assert_eq!(out.part()["display_value"], "10k");
    assert!(out.part().get("manufacturer_part_number").is_none());
    assert!(out.all("cad_component").is_empty());
    assert_eq!(out.metadata(), Some(&named("R_0603_1608Metric")));
    assert!(!out.lost(VALUE) && !out.lost(NAME));
}

#[test]
fn a_part_without_a_footprint_name_has_no_metadata_and_no_note() {
    for name in [json!(null), json!("")] {
        let out = written_named(None, "10k", name.clone(), |_| {});
        assert_eq!(out.metadata(), None, "{name}");
        assert!(!out.lost(NAME), "{name}");
    }
}

#[test]
fn a_footprint_name_with_quotes_and_non_ascii_text_is_kept_as_it_is() {
    let odd = "Lib:\"0,1\u{b5}F\" \\ \u{5c01}\u{88c5}\n";
    let out = written(None, "10k", odd, |_| {});
    assert_eq!(out.metadata(), Some(&named(odd)));
    assert!(!out.lost(NAME));
}

#[test]
fn a_footprint_name_over_256_bytes_is_noted_with_the_reason() {
    let out = written(None, "10k", &"n".repeat(256), |_| {});
    assert!(out.metadata().is_some() && !out.lost(NAME));
    let out = written(None, "10k", &"n".repeat(257), |_| {});
    assert_eq!(out.metadata(), None);
    let at_name: Vec<&str> = out
        .said
        .iter()
        .filter(|(path, _)| path == NAME)
        .map(|(_, message)| message.as_str())
        .collect();
    let expected = "The footprint name is not written: we write a name of at most 256 bytes";
    assert_eq!(at_name, [expected]);
}

#[test]
fn only_a_stated_manufacturer_part_number_is_written_as_one() {
    let stated = written(None, "TL072", "SOIC8", |part| {
        part["properties"] = json!({ "manufacturer_part_number": "TL072CDR", "MPN": "x" });
    });
    assert_eq!(stated.part()["manufacturer_part_number"], "TL072CDR");
    let path = "/boards/b/components/c/properties";
    assert!(!stated.lost(&format!("{path}/manufacturer_part_number")));
    assert!(stated.lost(&format!("{path}/MPN")));
}

#[test]
fn a_property_named_as_a_part_number_is_written_as_one() {
    let path = "/boards/b/components/c/properties";
    for (properties, number, used) in [
        (json!({ "MPN": "a" }), "a", "MPN"),
        (
            json!({ "MPN": "a", "MANUFACTURER_PART_NUMBER": "b" }),
            "b",
            "MANUFACTURER_PART_NUMBER",
        ),
        (
            json!({ "MPN": "a", "MANUFACTURER_PART_NUMBER": "" }),
            "a",
            "MPN",
        ),
    ] {
        let out = written(None, "10k", "res0603", |part| {
            part["properties"] = properties.clone();
        });
        assert_eq!(out.part()["manufacturer_part_number"], number);
        assert!(!out.lost(&format!("{path}/{used}")), "{used}");
    }
    let empty = written(None, "10k", "res0603", |part| {
        part["properties"] = json!({ "MPN": "" });
    });
    assert!(empty.part().get("manufacturer_part_number").is_none());
}

#[test]
fn a_hostile_footprint_name_is_escaped_or_noted() {
    let odd = "a \"b\"\nc";
    let out = written(Some("simple_chip"), "x", odd, |_| {});
    assert_eq!(out.all("cad_component")[0]["footprinter_string"], odd);
    // A blank name asks tscircuit for no body; it is still the name the document states.
    for name in [String::new(), "  ".into(), "n".repeat(100_000)] {
        let out = written(Some("simple_chip"), "x", &name, |_| {});
        assert!(out.all("cad_component").is_empty());
        assert_eq!(out.lost(NAME), name.len() > 256);
    }
}

#[test]
fn a_part_on_the_bottom_has_a_body_only_at_the_turn_our_board_shows() {
    let under = |turn: f64| {
        written(Some("simple_resistor"), "1k", "res0603", move |part| {
            part["placement"]["side"] = json!("bottom");
            part["placement"]["rotation"] = json!(turn);
        })
    };
    let flat = under(0.0);
    let body = flat.all("cad_component")[0];
    near(&body["position"]["z"], -0.8);
    near(&body["rotation"]["y"], 180.0);
    let turned = under(90.0);
    assert!(turned.all("cad_component").is_empty());
    assert_eq!(turned.metadata(), Some(&named("res0603")));
    assert!(!turned.lost(NAME));
}
