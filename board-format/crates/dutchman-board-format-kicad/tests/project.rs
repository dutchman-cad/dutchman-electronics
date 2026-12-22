//! The KiCad project file: the keys it holds, and a note for each setting it does not.
//! Numbers come from `project-rules.json` (see the examples' README.md) and from
//! `k10-net-rules.README.txt`, whose project file KiCad 10.0.9 saved.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note, Refusal, RefusalKind, Registry};
use dutchman_board_format_kicad::{combine_notes, encode, encode_project, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const NAME: &str = "rules.kicad_pro";

fn example() -> Value {
    serde_json::from_str(include_str!("../../../examples/valid/project-rules.json")).unwrap()
}

fn document(value: Value) -> Document {
    serde_json::from_value(value).unwrap()
}

fn project(document: &Document) -> Encoded {
    encode_project(document, NAME, &Budget::default(), false).unwrap()
}

fn paths(notes: &[Note]) -> Vec<&str> {
    notes
        .iter()
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect()
}

fn written(document: &Document) -> Value {
    serde_json::from_slice(&project(document).bytes).unwrap()
}

/// The messages of the notes at one path.
fn messages(notes: &[Note], path: &str) -> Vec<String> {
    notes
        .iter()
        .filter(|n| n.field_paths == [path])
        .map(|n| n.message.clone())
        .collect()
}

#[test]
fn the_file_holds_the_classes_their_nets_and_the_minimums() {
    assert_eq!(
        written(&document(example())),
        json!({
            "board": { "design_settings": { "rules": {
                "min_clearance": 0.15,
                "min_track_width": 0.15
            } } },
            "meta": { "filename": "rules.kicad_pro", "version": 3 },
            "net_settings": {
                "classes": [
                    {
                        "name": "Default", "clearance": 0.2, "track_width": 0.25,
                        "via_diameter": 0.6, "via_drill": 0.3
                    },
                    {
                        "name": "USB", "clearance": 0.15, "track_width": 0.2,
                        "via_diameter": 0.5, "via_drill": 0.25,
                        "diff_pair_width": 0.18, "diff_pair_gap": 0.16
                    }
                ],
                "netclass_assignments": {
                    "GND": ["Default"], "USB_N": ["USB"], "USB_P": ["USB"]
                }
            },
            "text_variables": { "BOARD_ID": "${PCB_NUMBER}-A", "PCB_NUMBER": "DN-0200" }
        })
    );
}

/// The README's numbers, written by us, sit under the keys where KiCad saved them.
#[test]
fn every_key_and_value_matches_the_file_kicad_saved() {
    let saved: Value = serde_json::from_str(include_str!("data/k10-net-rules.kicad_pro")).unwrap();
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["netclasses"] = json!({
        "default": {
            "name": "Default", "clearance": 0.21, "track_width": 0.22, "via_diameter": 0.63,
            "via_drill": 0.34, "diff_pair_width": 0.25, "diff_pair_gap": 0.26
        },
        "usb": {
            "name": "Fast", "clearance": 0.31, "track_width": 0.32, "via_diameter": 0.73,
            "via_drill": 0.44, "diff_pair_width": 0.35, "diff_pair_gap": 0.36
        }
    });
    let all = json!([{ "type": "all" }]);
    board["rules"] = json!({
        "a": { "scope": all, "constraint": { "type": "clearance", "min": 0.11 } },
        "b": { "scope": all, "constraint": { "type": "track_width", "min": 0.12 } }
    });
    let ours = written(&document(value));
    let compare = |ours: &Value, saved: &Value, count: usize| {
        let ours = ours.as_object().unwrap();
        assert_eq!(ours.len(), count);
        for (key, value) in ours {
            match value.as_f64() {
                Some(v) => assert!((v - saved[key].as_f64().unwrap()).abs() < 0.001, "{key}"),
                None => assert_eq!(value, &saved[key], "{key}"),
            }
        }
    };
    for i in 0..2 {
        compare(
            &ours["net_settings"]["classes"][i],
            &saved["net_settings"]["classes"][i],
            7,
        );
    }
    compare(
        &ours["board"]["design_settings"]["rules"],
        &saved["board"]["design_settings"]["rules"],
        2,
    );
}

#[test]
fn a_net_name_with_wildcards_is_assigned_exactly() {
    let mut value = example();
    let nets = &mut value["boards"]["b1"]["nets"];
    for (id, name) in [("w1", "/A*"), ("w2", "D[0]"), ("w3", "A?")] {
        nets[id] = json!({ "net_name": name, "classes": ["usb"] });
    }
    nets["w4"] = json!({ "net_name": "AB" });
    let settings = &written(&document(value))["net_settings"];
    assert_eq!(
        settings["netclass_assignments"],
        json!({
            "/A*": ["USB"], "A?": ["USB"], "D[0]": ["USB"], "GND": ["Default"],
            "USB_N": ["USB"], "USB_P": ["USB"]
        })
    );
    assert!(settings.get("netclass_patterns").is_none());
}

#[test]
fn a_net_in_two_classes_keeps_both_with_a_note() {
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["netclasses"]["fast"] = json!({ "name": "Fast", "clearance": 0.31 });
    board["nets"]["n2"]["classes"] = json!(["usb", "fast"]);
    board["nets"]["n3"]["classes"] = json!(["default", "usb"]);
    let doc = document(value);
    let assigned = &written(&doc)["net_settings"]["netclass_assignments"];
    assert_eq!(assigned["USB_P"], json!(["Fast", "USB"]));
    // KiCad gives every net Default; named here it would win over USB.
    assert_eq!(assigned["USB_N"], json!(["USB"]));
    let notes = project(&doc).notes;
    for net in ["n2", "n3"] {
        let found = messages(&notes, &format!("/boards/b1/nets/{net}/classes"));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("no order"), "{found:?}");
    }
}

#[test]
fn nets_that_share_a_name_share_their_classes() {
    let mut value = example();
    value["boards"]["b1"]["nets"]["n3"] = json!({ "net_name": "USB_P" });
    let doc = document(value);
    let assigned = &written(&doc)["net_settings"]["netclass_assignments"];
    assert_eq!(assigned["USB_P"], json!(["USB"]));
    let notes = project(&doc).notes;
    let found = messages(&notes, "/boards/b1/nets/n3/classes");
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("same name"), "{found:?}");
    assert!(messages(&notes, "/boards/b1/nets/n2/classes").is_empty());
}

#[test]
fn a_missing_default_class_is_noted_and_not_invented() {
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["nets"]["n1"]["classes"] = json!([]);
    board["netclasses"] = json!({ "usb": { "name": "USB", "clearance": 0.15 } });
    let doc = document(value);
    assert_eq!(
        written(&doc)["net_settings"]["classes"],
        json!([{ "name": "USB", "clearance": 0.15 }])
    );
    let found = messages(&project(&doc).notes, "/boards/b1/netclasses");
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("clearance 0.2,"), "{found:?}");
}

#[test]
fn a_class_kicad_cannot_hold_is_noted_with_its_nets() {
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["netclasses"]["usb"]["name"] = json!("Default");
    board["netclasses"]["x"] = json!({ "name": "", "clearance": 0.4 });
    board["netclasses"]["y"] = json!({
        "clearance": 3000.0, "track_width": 0.4, "attributes": { "a": "b" }, "locked": true
    });
    let doc = document(value);
    let file = written(&doc);
    let settings = &file["net_settings"];
    // A class without a name of its own goes by its ID.
    assert_eq!(
        settings["classes"][1],
        json!({ "name": "y", "track_width": 0.4 })
    );
    assert_eq!(settings["classes"].as_array().unwrap().len(), 2);
    assert_eq!(
        settings["netclass_assignments"],
        json!({ "GND": ["Default"] })
    );
    let notes = project(&doc).notes;
    for path in [
        "netclasses/usb",
        "netclasses/x",
        "netclasses/y/clearance",
        "netclasses/y/attributes",
        "netclasses/y/locked",
        "nets/n2/classes",
        "nets/n3/classes",
    ] {
        let path = format!("/boards/b1/{path}");
        assert_eq!(messages(&notes, &path).len(), 1, "{path}");
    }
}

#[test]
fn only_a_rule_for_the_whole_board_is_a_minimum() {
    let mut value = example();
    let all = json!([{ "type": "all" }]);
    value["boards"]["b1"]["rules"] = json!({
        "net": {
            "scope": [{ "type": "all" }, { "type": "net", "id": "n1" }],
            "constraint": { "type": "clearance", "min": 0.3 }
        },
        "track": {
            "scope": all, "priority": 2,
            "constraint": { "type": "track_width", "min": 0.1, "preferred": 0.2, "max": 0.3 }
        },
        "small": { "scope": all, "constraint": { "type": "clearance", "min": 0.1 } },
        "large": { "scope": all, "constraint": { "type": "clearance", "min": 0.2 } },
        "via": { "scope": all, "constraint": { "type": "via", "diameter": 0.6, "drill": 0.3 } },
        "length": { "scope": all, "constraint": { "type": "length", "max": 9.0 } }
    });
    let doc = document(value);
    assert_eq!(
        written(&doc)["board"]["design_settings"]["rules"],
        json!({ "min_track_width": 0.1 })
    );
    let notes = project(&doc).notes;
    let found: Vec<&str> = paths(&notes)
        .into_iter()
        .filter_map(|p| p.strip_prefix("/boards/b1/rules/"))
        .collect();
    assert_eq!(
        found,
        [
            "length",
            "net",
            "track/constraint/preferred",
            "track/constraint/max",
            "track/priority",
            "via",
            "large/constraint/min",
            "small/constraint/min",
        ]
    );
}

#[test]
fn a_minimum_kicad_would_replace_is_left_out() {
    for (min, kept) in [(25.0, true), (25.1, false)] {
        let mut value = example();
        value["boards"]["b1"]["rules"] = json!({
            "r": { "scope": [{ "type": "all" }], "constraint": { "type": "clearance", "min": min } }
        });
        let doc = document(value);
        assert_eq!(written(&doc).get("board").is_some(), kept, "{min}");
        let found = messages(&project(&doc).notes, "/boards/b1/rules/r/constraint/min");
        assert_eq!(found.len(), usize::from(!kept), "{min}");
    }
}

#[test]
fn only_what_is_left_out_or_changed_has_a_note() {
    let notes = project(&document(example())).notes;
    assert_eq!(
        paths(&notes),
        [
            "/project/id",
            "/project/name",
            "/boards/b1/rules/expression",
            "/boards/b1/rules/pair",
            "/boards/b1/rules/via",
            "/boards/b1/differential_pairs/usb_data",
        ]
    );
    for note in &notes {
        assert_eq!(note.code, "target.feature_dropped");
        Registry::core().check_note(note).unwrap();
    }
}

#[test]
fn the_same_document_gives_the_same_bytes() {
    let doc = document(example());
    let first = project(&doc);
    assert_eq!(first.bytes, project(&doc).bytes);
    assert_eq!(first.bytes.last(), Some(&b'\n'));
}

#[test]
fn a_project_without_attributes_gets_no_variables() {
    let mut value = example();
    value["project"] = json!({ "id": "p" });
    value["boards"]["b1"] = json!({});
    // A board with no class and no rule adds nothing either.
    assert_eq!(
        written(&document(value)),
        json!({ "meta": { "filename": NAME, "version": 3 } })
    );
}

#[test]
fn an_attribute_no_text_can_name_is_noted() {
    let mut value = example();
    value["project"]["attributes"] = json!({ "": "1", "J1:VALUE": "2", "A}/B": "3", "GOOD": "4" });
    let encoded = project(&document(value));
    let written: Value = serde_json::from_slice(&encoded.bytes).unwrap();
    assert_eq!(written["text_variables"], json!({ "GOOD": "4" }));
    let paths = paths(&encoded.notes);
    for path in ["", "J1:VALUE", "A}~1B"] {
        let path = format!("/project/attributes/{path}");
        assert!(paths.contains(&path.as_str()), "{path}");
    }
}

#[test]
fn the_budget_strict_mode_and_validity_hold_for_the_project() {
    let doc = document(example());
    let small = Budget {
        max_output_bytes: 10,
        ..Budget::default()
    };
    let refusal = |r: Result<Encoded, Refusal>| match r {
        Ok(_) => panic!("not refused"),
        Err(e) => e,
    };
    let over = refusal(encode_project(&doc, NAME, &small, false));
    assert_eq!(over.kind, RefusalKind::Budget);
    let strict = refusal(encode_project(&doc, NAME, &Budget::default(), true));
    assert_eq!(strict.kind, RefusalKind::Unsupported);
    let mut value = example();
    value["boards"]["b1"]["differential_pairs"]["usb_data"]["negative"] = json!("n2");
    let invalid = refusal(encode_project(
        &document(value),
        NAME,
        &Budget::default(),
        false,
    ));
    assert_eq!(invalid.kind, RefusalKind::Invalid);
    let mut value = example();
    value["boards"] = json!({});
    let none = refusal(encode_project(
        &document(value),
        NAME,
        &Budget::default(),
        false,
    ));
    assert_eq!(none.kind, RefusalKind::Unsupported);
}

#[test]
fn the_name_must_be_a_plain_project_file_name() {
    let doc = document(example());
    for name in [
        "",
        ".kicad_pro",
        "a.json",
        "x/a.kicad_pro",
        "x\\a.kicad_pro",
    ] {
        let result = encode_project(&doc, name, &Budget::default(), false);
        assert!(
            matches!(result, Err(e) if e.kind == RefusalKind::Usage),
            "{name}"
        );
    }
}

#[test]
fn a_board_with_its_project_replaces_the_general_notes() {
    let doc = document(example());
    let board = encode(&doc, &Budget::default(), false).unwrap().notes;
    let general = [
        "/project",
        "/boards/b1/netclasses",
        "/boards/b1/rules",
        "/boards/b1/differential_pairs",
    ];
    for path in general {
        assert!(paths(&board).contains(&path), "{path}");
    }
    let count = board.len();
    let extra = project(&doc).notes;
    let expected = count - general.len() + extra.len();
    let all = combine_notes(&doc, board, extra);
    assert_eq!(all.len(), expected);
    for path in general {
        assert!(!paths(&all).contains(&path), "{path}");
    }
    // The board still loses what else its nets hold, and the project's own losses stay.
    assert!(paths(&all).contains(&"/boards/b1/nets"));
    assert!(paths(&all).contains(&"/boards/b1/differential_pairs/usb_data"));
}
