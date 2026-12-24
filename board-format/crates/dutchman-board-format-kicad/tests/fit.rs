//! Fitted state, properties, and variants in the written KiCad board. The forms are those of the
//! CC0 boards `k10-dnp` and `k10-text-vars`; the resistor is the one `k10-dnp` records.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::{encode, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn document(component: Value, drills: Value, variants: Value) -> Document {
    let mut part = json!({"footprint": "f", "designator": "R1", "value": "10k",
        "placement": {"position": {"x": 110, "y": -110}, "side": "top"},
        "body_mode": "unknown"});
    for (key, value) in component.as_object().unwrap() {
        part[key] = value.clone();
    }
    let copper = json!({"state": "shape",
        "shape": {"type": "rectangle", "width": 0.9, "height": 0.95}});
    let mut layers = json!({"top": copper});
    if drills != json!([]) {
        layers["bottom"] = copper;
    }
    serde_json::from_value(json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "fit"},
        "boards": {"b": {
            "layers": {
                "top": {"kind": "copper", "side": "top"},
                "bottom": {"kind": "copper", "side": "bottom"}
            },
            "footprints": {"f": {"name": "R_0603", "pads": {"p": {
                "number": "1", "position": {"x": 0, "y": 0},
                "padstack": {"layers": layers}, "drills": drills}}}},
            "components": {"c": part},
            "variants": variants
        }}
    }))
    .unwrap()
}

fn written(doc: &Document) -> (String, Encoded) {
    let encoded = encode(doc, &Budget::default(), false).unwrap();
    (String::from_utf8(encoded.bytes.clone()).unwrap(), encoded)
}

fn noted(encoded: &Encoded, path: &str) -> bool {
    encoded
        .notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .any(|p| p == path)
}

#[test]
fn the_mark_is_written_on_every_kind_of_part() {
    let (text, encoded) = written(&document(json!({"fitted": false}), json!([]), json!({})));
    assert_eq!(text.matches("(attr smd dnp)").count(), 1);
    assert!(!noted(&encoded, "/boards/b/components/c/fitted"));

    let drills = json!([{"id": "d", "profile": {"type": "round", "diameter": 0.4},
        "plating": "plated", "span": {"type": "through"}}]);
    let mut drilled = document(json!({"fitted": false}), drills, json!({}));
    let (text, encoded) = written(&drilled);
    assert_eq!(text.matches("(attr through_hole dnp)").count(), 1);
    assert!(!noted(&encoded, "/boards/b/components/c/fitted"));

    let board = drilled.boards.get_mut("b").unwrap();
    board.footprints.get_mut("f").unwrap().pads.clear();
    let (text, encoded) = written(&drilled);
    assert_eq!(text.matches("(attr dnp)").count(), 1);
    assert!(!noted(&encoded, "/boards/b/components/c/fitted"));

    for component in [json!({"fitted": true}), json!({})] {
        let (text, _) = written(&document(component, json!([]), json!({})));
        assert_eq!(text.matches("(attr smd)").count(), 1);
        assert!(!text.contains("dnp"));
    }
}

#[test]
fn the_mounting_kind_follows_the_plated_holes() {
    let hole = |plating: &str| {
        json!([{"id": "d", "profile": {"type": "round", "diameter": 0.4},
            "plating": plating, "span": {"type": "through"}}])
    };
    let (text, _) = written(&document(json!({}), hole("plated"), json!({})));
    assert_eq!(text.matches("(attr through_hole)").count(), 1);

    // A part with nothing but an unplated hole is neither kind.
    let (text, _) = written(&document(json!({}), hole("unplated"), json!({})));
    assert!(!text.contains("(attr"));

    // A surface pad beside a locating peg: the part is surface mount. So is one whose only
    // plated pad has the number of a surface pad, as a via in a thermal pad does.
    for (plating, number) in [("unplated", "2"), ("plated", "1")] {
        let mut doc = document(json!({}), json!([]), json!({}));
        let pads = &mut doc
            .boards
            .get_mut("b")
            .unwrap()
            .footprints
            .get_mut("f")
            .unwrap()
            .pads;
        let mut drilled = document(json!({}), hole(plating), json!({})).boards["b"].footprints["f"]
            .pads["p"]
            .clone();
        drilled.number = Some(number.to_string());
        drilled.position.x = 2.0;
        pads.insert("q".to_string(), drilled);
        let (text, _) = written(&doc);
        assert_eq!(text.matches("(attr smd)").count(), 1, "{plating} {number}");
    }
}

#[test]
fn a_part_named_like_a_holder_of_a_loose_pad_stays_a_part() {
    let (text, _) = written(&document(
        json!({"designator": "loose-pad-7"}),
        json!([]),
        json!({}),
    ));
    assert_eq!(text.matches("(attr smd)").count(), 1);
    assert!(!text.contains("exclude_from"));
}

#[test]
fn properties_become_hidden_fields() {
    let properties = json!({"properties": {
        "MPN": "RC0603-10K", "say \"hi\"": "a\\b", "Value": "other", "a/b": "${REVISION}"}});
    let (text, encoded) = written(&document(properties.clone(), json!([]), json!({})));
    assert!(text.contains(
        "(property \"MPN\" \"RC0603-10K\" (at 0 0 0) (layer \"F.Fab\") (hide yes) \
         (effects (font (size 1.27 1.27))))"
    ));
    assert!(text.contains("(property \"say \\\"hi\\\"\" \"a\\\\b\" "));
    assert!(text.contains("(35 \"F.Fab\" user)"));
    // The value stays the part's own, and the property of that name is noted.
    assert_eq!(text.matches("(property \"Value\"").count(), 1);
    // No text of the part shows the value or the designator, so both fields are hidden.
    assert!(text.contains(
        "(property \"Value\" \"10k\" (at 0 0 0) (layer \"F.Fab\") (hide yes) \
         (effects (font (size 1.27 1.27))))"
    ));
    assert_eq!(text.matches("(property \"Reference\"").count(), 1);
    assert!(text.contains(" (at 0 0 0) (layer \"F.SilkS\") (hide yes) "));
    assert!(noted(&encoded, "/boards/b/components/c/properties/Value"));
    assert!(noted(&encoded, "/boards/b/components/c/properties/a~1b"));
    assert!(!noted(&encoded, "/boards/b/components/c/properties/MPN"));

    let mut bottom = properties;
    bottom["placement"] =
        json!({"position": {"x": 110, "y": -110}, "rotation": 90, "side": "bottom"});
    let (text, _) = written(&document(bottom, json!([]), json!({})));
    assert!(text.contains(
        "(property \"MPN\" \"RC0603-10K\" (at 0 0 90) (layer \"B.Fab\") (hide yes) \
         (effects (font (size 1.27 1.27)) (justify mirror)))"
    ));
}

#[test]
fn a_property_that_kicad_has_a_field_for_takes_its_spelling_or_a_number() {
    let (text, encoded) = written(&document(
        json!({"properties": {"DATASHEET": "d", "Description": "e", "description": "g",
            "Footprint": "f", "MPN": "a", "Mpn": "b", "VALUE": "v", "Value": "x",
            "Value_2": "w"}}),
        json!([]),
        json!({}),
    ));
    for field in [
        "\"Datasheet\" \"d\"",
        "\"Description\" \"e\"",
        "\"description\" \"g\"",
        "\"Footprint_2\" \"f\"",
        "\"MPN\" \"a\"",
        "\"Mpn\" \"b\"",
        "\"VALUE\" \"v\"",
        "\"Value_3\" \"x\"",
        "\"Value_2\" \"w\"",
    ] {
        assert!(text.contains(&format!("(property {field} ")), "{field}");
    }
    let path = "/boards/b/components/c/properties";
    for name in ["Footprint", "Value"] {
        assert!(noted(&encoded, &format!("{path}/{name}")), "{name}");
    }
    for name in ["DATASHEET", "description", "Mpn", "VALUE", "Value_2"] {
        assert!(!noted(&encoded, &format!("{path}/{name}")), "{name}");
    }
}

#[test]
fn variants_hold_only_what_differs() {
    let variants = json!({
        "v1": {"name": "LITE", "overrides": {"c": {"fitted": false, "value": "1k"}}},
        "v2": {"name": "Same", "overrides": {"c": {"fitted": true, "value": "10k"}}},
        "v3": {"overrides": {}},
        "v4": {"name": "LITE", "overrides": {"c": {"fitted": true}}},
        "v5": {"name": "Swap", "overrides": {"c": {"footprint": "f"}}}
    });
    let (text, encoded) = written(&document(json!({"fitted": true}), json!([]), variants));
    assert!(text.contains(
        "(variants (variant (name \"LITE\"))(variant (name \"Same\"))\
         (variant (name \"v3\"))(variant (name \"Swap\")))\n"
    ));
    assert!(text.contains(
        "\n(variant (name \"LITE\") (dnp yes) (field (name \"Value\") (value \"1k\")))\n"
    ));
    assert_eq!(text.matches("\n(variant (name").count(), 1);
    assert!(noted(&encoded, "/boards/b/variants/v4"));
    assert!(noted(
        &encoded,
        "/boards/b/variants/v5/overrides/c/footprint"
    ));
    for path in ["/boards/b/variants", "/boards/b/variants/v1"] {
        assert!(!noted(&encoded, path), "{path}");
    }
}

#[test]
fn a_variant_can_fit_a_part_the_board_leaves_out() {
    let variants = json!({"v": {"name": "LITE", "overrides": {"c": {"fitted": true}}}});
    let (text, _) = written(&document(json!({"fitted": false}), json!([]), variants));
    assert!(text.contains("\n(variant (name \"LITE\") (dnp no))\n"));
}

#[test]
fn a_variable_in_a_designator_or_a_value_is_noted() {
    let component = json!({"designator": "R${LAYER}", "value": "1${LAYER}"});
    let variants = json!({"v": {"overrides": {"c": {"value": "2${LAYER}"}}}});
    let (text, encoded) = written(&document(component, json!([]), variants));
    assert!(
        text.contains("\"R${LAYER}\"") && text.contains("\"2${LAYER}\""),
        "{text}"
    );
    for field in [
        "components/c/designator",
        "components/c/value",
        "variants/v/overrides/c/value",
    ] {
        let path = format!("/boards/b/{field}");
        assert!(noted(&encoded, &path), "{path}: {:?}", encoded.notes);
    }
}
