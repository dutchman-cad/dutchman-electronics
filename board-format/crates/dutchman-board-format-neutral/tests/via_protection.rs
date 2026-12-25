//! Filling, capping, plugging, and covering of a via in the neutral document: each property alone,
//! what is unknown, and documents that are wrong on purpose.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod common;

use common::*;
use dutchman_board_core::Budget;
use dutchman_board_format_neutral::{decode, encode};
use dutchman_board_model::{validate, Document, Via, ViaProtection, ViaSides};
use serde_json::{json, Value};

/// The full example with this protection on its first via.
fn bytes(protection: Value) -> Vec<u8> {
    let mut value = valid_value("two-layer-board");
    let via = &mut value["boards"]["b1"]["vias"]["via1"];
    via.as_object_mut().unwrap().remove("fill");
    via["protection"] = protection;
    serde_json::to_vec(&value).unwrap()
}

fn via(doc: &Document) -> &Via {
    &doc.boards["b1"].vias["via1"]
}

/// Decodes, checks, writes, and decodes again. Returns the protection as read and as written.
fn trip(protection: Value) -> (ViaProtection, Value) {
    let budget = Budget::default();
    let doc = decode(&bytes(protection), &budget).unwrap().document;
    assert!(validate(&doc, &budget).unwrap().is_empty());
    let written = encode(&doc, &budget).unwrap().bytes;
    let again = decode(&written, &budget).unwrap().document;
    assert_eq!(doc, again);
    let value: Value = serde_json::from_slice(&written).unwrap();
    let member = value["boards"]["b1"]["vias"]["via1"].get("protection");
    (via(&doc).protection, member.cloned().unwrap_or(Value::Null))
}

#[test]
fn each_property_stands_alone() {
    let none = ViaProtection::default();
    let top = |v| ViaSides {
        top: Some(v),
        bottom: None,
    };
    let bottom = |v| ViaSides {
        top: None,
        bottom: Some(v),
    };
    for v in [true, false] {
        let filled = ViaProtection {
            filled: Some(v),
            ..none
        };
        let capped = ViaProtection {
            capped: Some(v),
            ..none
        };
        let plugged = |sides| ViaProtection {
            plugged: sides,
            ..none
        };
        let covered = |sides| ViaProtection {
            covered: sides,
            ..none
        };
        for (value, expected) in [
            (json!({"filled": v}), filled),
            (json!({"capped": v}), capped),
            (json!({"plugged": {"top": v}}), plugged(top(v))),
            (json!({"plugged": {"bottom": v}}), plugged(bottom(v))),
            (json!({"covered": {"top": v}}), covered(top(v))),
            (json!({"covered": {"bottom": v}}), covered(bottom(v))),
        ] {
            // What is unknown is not written.
            assert_eq!(trip(value.clone()), (expected, value));
        }
    }
}

#[test]
fn unknown_stays_unknown_and_is_left_out() {
    for value in [
        json!({}),
        json!({"plugged": {}, "covered": {}}),
        json!({"filled": null, "capped": null, "plugged": {"top": null, "bottom": null}}),
    ] {
        assert_eq!(trip(value), (ViaProtection::default(), Value::Null));
    }
}

/// The examples are older than the field, and none has it.
#[test]
fn a_document_without_the_field_is_valid_and_says_nothing() {
    for name in valid_names() {
        for board in decode_valid(&name).boards.values() {
            let mut vias = board.vias.values();
            assert!(vias.all(|v| v.protection.is_unknown()), "{name}");
        }
    }
}

#[test]
fn a_protection_of_the_wrong_shape_is_refused() {
    for value in [
        json!(null),
        json!(true),
        json!("filled"),
        json!({"filled": "yes"}),
        json!({"filled": 1}),
        json!({"plugged": true}),
        json!({"plugged": null}),
        json!({"plugged": {"front": true}}),
        json!({"plugged": {"top": "none"}}),
        json!({"covered": {"top": true, "internal": true}}),
        json!({"tented": true}),
    ] {
        let refusal = decode(&bytes(value.clone()), &Budget::default()).unwrap_err();
        assert_eq!(refusal.code, "decode.shape", "{value}");
    }
    let twice = String::from_utf8(bytes(json!({"filled": true}))).unwrap();
    let twice = twice.replace("\"filled\":true", "\"filled\":true,\"filled\":false");
    let refusal = decode(twice.as_bytes(), &Budget::default()).unwrap_err();
    assert_eq!(refusal.code, "decode.duplicate_key");
}

/// The older one-word `fill` may stand beside the properties, but may not contradict them.
#[test]
fn the_fill_may_not_contradict_the_protection() {
    let budget = Budget::default();
    for (fill, protection, wrong) in [
        ("filled", json!({"filled": false}), Some("filled")),
        ("filled", json!({"filled": true, "capped": false}), None),
        ("capped", json!({"capped": false}), Some("capped")),
        (
            "plugged",
            json!({"plugged": {"top": false, "bottom": false}}),
            Some("plugged"),
        ),
        (
            "plugged",
            json!({"plugged": {"top": true, "bottom": false}}),
            None,
        ),
        ("plugged", json!({"plugged": {"top": false}}), None),
        ("plugged", json!({"filled": false}), None),
    ] {
        let mut value: Value = serde_json::from_slice(&bytes(protection)).unwrap();
        value["boards"]["b1"]["vias"]["via1"]["fill"] = fill.into();
        let doc = decode(&serde_json::to_vec(&value).unwrap(), &budget).unwrap();
        let found: Vec<_> = validate(&doc.document, &budget)
            .unwrap()
            .into_iter()
            .map(|f| (f.code, f.path))
            .collect();
        let expected: Vec<_> = wrong
            .iter()
            .map(|property| {
                (
                    "via.fill_conflict".to_string(),
                    format!("/boards/b1/vias/via1/protection/{property}"),
                )
            })
            .collect();
        assert_eq!(found, expected, "{value}");
    }
}
