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
use dutchman_board_core::{Budget, Note, Refusal, RefusalKind, Registry, Severity};
use dutchman_board_format_kicad::{
    combine_notes, encode, encode_project, encode_with_project, Encoded,
};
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
        .filter(|n| n.field_paths.iter().any(|p| p == path))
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
fn a_second_net_of_a_name_keeps_its_own_classes() {
    let mut value = example();
    value["boards"]["b1"]["nets"]["n3"] = json!({ "net_name": "USB_P", "classes": ["default"] });
    let doc = document(value);
    let assigned = &written(&doc)["net_settings"]["netclass_assignments"];
    assert_eq!(assigned["USB_P"], json!(["USB"]));
    assert_eq!(assigned["USB_P_2"], json!(["Default"]));
    let notes = project(&doc).notes;
    for net in ["n2", "n3"] {
        assert!(messages(&notes, &format!("/boards/b1/nets/{net}/classes")).is_empty());
    }
}

#[test]
fn a_missing_default_class_is_noted_and_not_invented() {
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["nets"]["n1"]["classes"] = json!([]);
    board["netclasses"] = json!({ "usb": { "name": "USB", "clearance": 0.15 } });
    board["rules"] = json!({});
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
    // The second class of the name gets a new one.
    assert_eq!(settings["classes"][1]["name"], "Default_2");
    // A class without a name of its own goes by its ID.
    assert_eq!(
        settings["classes"][2],
        json!({ "name": "y", "track_width": 0.4 })
    );
    assert_eq!(settings["classes"].as_array().unwrap().len(), 3);
    assert_eq!(
        settings["netclass_assignments"],
        json!({ "GND": ["Default"], "USB_N": ["Default_2"], "USB_P": ["Default_2"] })
    );
    let notes = project(&doc).notes;
    for path in [
        "netclasses/usb/name",
        "netclasses/x",
        "netclasses/y/clearance",
        "netclasses/y/attributes",
        "netclasses/y/locked",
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

/// The neutral format has no constraint for the distance between holes or for the ring around
/// one: a rule in the `board-minimum` language states each.
#[test]
fn stated_hole_distances_and_ring_widths_are_minimums() {
    let all = json!([{ "type": "all" }]);
    let opaque = |scope: &Value, expression: &str| {
        json!({ "scope": scope, "constraint": {
            "type": "opaque", "language": "board-minimum", "expression": expression
        } })
    };
    let mut value = example();
    value["boards"]["b1"]["rules"] = json!({
        "holes": opaque(&all, "hole_to_hole 0.3"),
        "ring": opaque(&all, "annular_ring 0.12")
    });
    let doc = document(value);
    assert_eq!(
        written(&doc)["board"]["design_settings"]["rules"],
        json!({ "min_hole_to_hole": 0.3, "min_via_annular_width": 0.12 })
    );

    for (scope, expression) in [
        (json!([{ "type": "net", "id": "n1" }]), "hole_to_hole 0.3"),
        (all.clone(), "hole_to_hole 26"),
        (all.clone(), "hole_to_hole -1"),
        (all.clone(), "hole_to_hole NaN"),
        (all.clone(), "hole_to_hole"),
        (all.clone(), "courtyard 0.3"),
    ] {
        let mut value = example();
        value["boards"]["b1"]["rules"] = json!({ "r": opaque(&scope, expression) });
        let doc = document(value);
        assert_eq!(written(&doc).get("board"), None, "{expression}");
        let notes = project(&doc).notes;
        assert!(
            paths(&notes)
                .iter()
                .any(|p| p.starts_with("/boards/b1/rules/r")),
            "{expression}"
        );
    }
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
            "/project/name",
            "/boards/b1/rules/expression",
            "/boards/b1/rules/pair",
            "/boards/b1/rules/via",
        ]
    );
    for note in &notes {
        assert_eq!(note.code, "target.feature_dropped");
        Registry::core().check_note(note).unwrap();
    }
}

/// A minimum that a KiCad project stated is named after its setting, and that setting has it.
#[test]
fn a_rule_named_after_kicads_setting_loses_no_name() {
    for (name, noted) in [("min_clearance", 0), ("Clearance around power", 1)] {
        let mut value = example();
        value["boards"]["b1"]["rules"] = json!({
            "r": { "name": name, "scope": [{ "type": "all" }],
                "constraint": { "type": "clearance", "min": 0.2 } }
        });
        let encoded = project(&document(value));
        let found = messages(&encoded.notes, "/boards/b1/rules/r/name");
        assert_eq!(found.len(), noted, "{name}");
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
        "/project/name",
        "/project/attributes/BOARD_ID",
        "/project/attributes/PCB_NUMBER",
        "/boards/b1/netclasses",
        "/boards/b1/rules/clearance",
        "/boards/b1/rules/expression",
        "/boards/b1/rules/pair",
        "/boards/b1/rules/track",
        "/boards/b1/rules/via",
        "/boards/b1/differential_pairs",
        "/boards/b1/nets/n1/classes",
        "/boards/b1/nets/n2/classes",
        "/boards/b1/nets/n3/classes",
    ];
    for path in general {
        assert!(paths(&board).contains(&path), "{path}");
    }
    let count = paths(&board).len();
    let extra = project(&doc).notes;
    let all = combine_notes(&doc, board, extra.clone());
    let (kept, added) = all.split_at(all.len() - extra.len());
    // One note can tell of several objects, so we count those.
    assert_eq!(paths(kept).len(), count - general.len());
    for note in kept.iter().filter(|n| !n.field_paths.is_empty()) {
        assert!(note.count >= note.field_paths.len() as u64, "{note:?}");
    }
    assert_eq!(added, extra);
    for path in general {
        assert!(!paths(kept).contains(&path), "{path}");
    }
    // The board still loses the nets that nothing is on, and the project's own losses stay.
    assert!(paths(kept).contains(&"/boards/b1/nets/n4/net_name"));
}

#[test]
fn a_pair_kicad_does_not_find_by_its_names_has_a_note() {
    let path = "/boards/b1/differential_pairs/usb_data";
    for (positive, negative, found) in [
        ("USB_P", "USB_N", true),
        ("CLK+", "CLK-", true),
        ("DQ_P7", "DQ_N7", true),
        ("L_P_0", "L_N_0", true),
        ("u_p", "u_n", false),
        ("D_P.1", "D_N.1", false),
        ("MIX+", "MIX_N", false),
        ("USB_N", "USB_P", false),
        ("USB_DP", "USB_DM", false),
    ] {
        let mut value = example();
        value["boards"]["b1"]["nets"]["n2"]["net_name"] = json!(positive);
        value["boards"]["b1"]["nets"]["n3"]["net_name"] = json!(negative);
        let notes = project(&document(value)).notes;
        let said = messages(&notes, path);
        assert_eq!(said.len(), usize::from(!found), "{positive} {negative}");
        assert!(said
            .iter()
            .all(|m| m.starts_with("KiCad will not recognize")));
    }
}

// ---- the minimums and priorities of a KiCad source ------------------------------------------

#[test]
fn external_fillets_of_the_source_go_into_the_project() {
    let mut value = example();
    value["extensions"] = json!({ "kicad.design_rules": { "version": "1", "required": false,
        "value": { "zones_allow_external_fillets": true } } });
    let encoded = project(&document(value));
    let written: Value = serde_json::from_slice(&encoded.bytes).unwrap();
    let settings = &written["board"]["design_settings"];
    assert_eq!(settings["zones_allow_external_fillets"], json!(true));
    let path = "/extensions/kicad.design_rules/zones_allow_external_fillets";
    assert!(
        !paths(&encoded.notes).contains(&path),
        "{:?}",
        encoded.notes
    );
}

#[test]
fn the_minimums_of_a_kicad_project_go_in_as_they_are_and_classes_keep_their_priority() {
    let mut value = example();
    value["extensions"] = json!({ "kicad.design_rules": { "version": "1", "required": false,
        "value": { "minimums": {
            "min_clearance": 0.15, "min_copper_edge_clearance": 0.23, "min_resolved_spokes": 2,
            "min_via_diameter": 30, "max_error": 0.005
        }, "severities": { "hole_clearance": "ignore", "clearance": "loud" },
        "other": true } } });
    let board = &mut value["boards"]["b1"];
    board["netclasses"]["usb"]["attributes"] = json!({ "kicad_priority": "0" });
    board["netclasses"]["fast"] =
        json!({ "name": "Fast", "clearance": 0.3, "attributes": { "kicad_priority": "1" } });
    board["nets"]["n2"]["classes"] = json!(["fast", "usb"]);
    let doc = document(value);
    let encoded = project(&doc);
    let written: Value = serde_json::from_slice(&encoded.bytes).unwrap();
    // min_track_width comes from the board's own rule, which the source's minimums do not hold.
    assert_eq!(
        written["board"]["design_settings"]["rules"],
        json!({
            "min_clearance": 0.15, "min_copper_edge_clearance": 0.23, "min_resolved_spokes": 2,
            "min_track_width": 0.15
        })
    );
    assert_eq!(
        written["board"]["design_settings"]["rule_severities"],
        json!({ "hole_clearance": "ignore" })
    );
    let classes = written["net_settings"]["classes"].as_array().unwrap();
    let priority = |name: &str| {
        let class = classes.iter().find(|c| c["name"] == name).unwrap();
        class.get("priority").cloned()
    };
    assert_eq!(priority("Default"), None);
    assert_eq!(priority("USB"), Some(json!(0)));
    assert_eq!(priority("Fast"), Some(json!(1)));
    assert_eq!(
        written["net_settings"]["netclass_assignments"]["USB_P"],
        json!(["Fast", "USB"])
    );
    let lost = paths(&encoded.notes);
    for path in [
        "/extensions/kicad.design_rules/other",
        "/extensions/kicad.design_rules/minimums/max_error",
        "/extensions/kicad.design_rules/minimums/min_via_diameter",
        "/extensions/kicad.design_rules/severities/clearance",
    ] {
        assert!(lost.contains(&path), "{path}: {lost:?}");
    }
    // Priorities leave KiCad nothing to choose, and no class attribute is lost.
    assert!(messages(&encoded.notes, "/boards/b1/nets/n2/classes").is_empty());
    assert!(!lost.iter().any(|p| p.ends_with("/attributes")));
    // The board's note on the extension gives way to the project's.
    let board = encode(&doc, &Budget::default(), false).unwrap().notes;
    let all = combine_notes(&doc, board, encoded.notes);
    assert!(!paths(&all).contains(&"/extensions/kicad.design_rules"));
}

// ---- the smallest objects of the board ----------------------------------------------------

/// A bare board with four copper layers, and no rule and no net class.
fn plain_board() -> Value {
    json!({
        "format": "name.pcb", "format_version": "1.0", "project": { "id": "p" },
        "boards": { "b": {
            "layers": {
                "top": { "kind": "copper", "side": "top" },
                "in1": { "kind": "copper", "side": "internal" },
                "in2": { "kind": "copper", "side": "internal" },
                "bot": { "kind": "copper", "side": "bottom" }
            },
            "stackup": { "strata": [
                { "id": "s1", "layer": "top" }, { "id": "s2", "layer": "in1" },
                { "id": "s3", "layer": "in2" }, { "id": "s4", "layer": "bot" }
            ] }
        } }
    })
}

const COPPER: [&str; 4] = ["top", "in1", "in2", "bot"];

fn round(diameter: f64) -> Value {
    json!({ "state": "shape", "shape": { "type": "circle", "diameter": diameter } })
}

fn track(width: f64) -> Value {
    json!({
        "net": { "state": "unconnected" }, "layer": "top",
        "width": { "type": "fixed", "width": width },
        "path": [{ "curve": {
            "type": "line", "start": { "x": 0, "y": -20 }, "end": { "x": 5, "y": -20 }
        } }]
    })
}

/// A via at `x` that joins the copper layers `from` to `to`, by their place in the stack.
fn via(kind: &str, x: f64, (diameter, drill): (f64, f64), (from, to): (usize, usize)) -> Value {
    let layers: serde_json::Map<_, _> = COPPER[from..=to]
        .iter()
        .map(|layer| (layer.to_string(), round(diameter)))
        .collect();
    let (start, end) = (COPPER[from], COPPER[to]);
    let span = if (from, to) == (0, 3) {
        json!({ "type": "through" })
    } else {
        json!({ "type": "layers", "start": start, "end": end })
    };
    json!({
        "position": { "x": x, "y": 0 }, "via_type": kind, "net": { "state": "unconnected" },
        "span": { "start": start, "end": end }, "padstack": { "layers": layers },
        "drills": [{
            "id": format!("bore-{x}"), "plating": "plated", "span": span,
            "profile": { "type": "round", "diameter": drill }
        }]
    })
}

fn through(x: f64, diameter: f64, drill: f64) -> Value {
    via("through", x, (diameter, drill), (0, 3))
}

/// A plated pad at (0, 10) with this copper on every layer.
fn with_pad(copper: &Value, profile: Value, offset: f64) -> Value {
    let layers: serde_json::Map<_, _> = COPPER
        .iter()
        .map(|layer| (layer.to_string(), copper.clone()))
        .collect();
    let mut value = plain_board();
    let board = &mut value["boards"]["b"];
    board["footprints"] = json!({ "f": { "pads": { "p": {
        "number": "1", "position": { "x": 0, "y": 0 }, "padstack": { "layers": layers },
        "drills": [{
            "id": "bore", "plating": "plated", "span": { "type": "through" },
            "offset": { "x": offset, "y": 0 }, "profile": profile
        }]
    } } } });
    board["components"] = json!({ "c": {
        "footprint": "f", "designator": "J1", "body_mode": "unknown",
        "placement": { "position": { "x": 0, "y": 10 }, "rotation": 0, "side": "top" }
    } });
    value
}

fn with_vias(vias: &[Value]) -> Value {
    let mut value = plain_board();
    for (i, via) in vias.iter().enumerate() {
        value["boards"]["b"]["vias"][format!("v{i}")] = via.clone();
    }
    value
}

/// The board minimums in the project file, after a check that the board has every object.
fn minimums(value: &Value) -> Value {
    let doc = document(value.clone());
    let board = String::from_utf8(encode(&doc, &Budget::default(), false).unwrap().bytes).unwrap();
    let parts = &value["boards"]["b"];
    let count = |key: &str| {
        let objects = parts.get(key);
        objects.map_or(0, |o| match o {
            Value::Object(objects) => objects.len(),
            _ => o.as_array().unwrap().len(),
        })
    };
    for (token, expected) in [
        ("(segment ", count("routes")),
        ("(via ", count("vias")),
        ("(pad ", count("components") + count("drills")),
    ] {
        assert_eq!(board.matches(token).count(), expected, "{token}\n{board}");
    }
    let rules = &written(&doc)["board"]["design_settings"]["rules"];
    if rules.is_null() {
        json!({})
    } else {
        rules.clone()
    }
}

/// Our note codes with their severities at one path.
fn codes(notes: &[Note], path: &str) -> Vec<(String, Severity)> {
    notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == path))
        .map(|n| (n.code.clone(), n.severity))
        .collect()
}

#[test]
fn small_objects_without_a_rule_give_measured_minimums() {
    let mut value = with_vias(&[through(0.0, 0.4, 0.2), through(5.0, 0.8, 0.4)]);
    value["boards"]["b"]["routes"] = json!({ "a": track(0.1), "b": track(0.5) });
    assert_eq!(
        minimums(&value),
        json!({
            "min_through_hole_diameter": 0.2,
            "min_track_width": 0.1,
            "min_via_diameter": 0.4
        })
    );
    let notes = project(&document(value)).notes;
    let derived = ("target.setting_derived".to_string(), Severity::Info);
    assert_eq!(codes(&notes, "/boards/b/rules"), vec![derived; 3]);
    for (message, size) in messages(&notes, "/boards/b/rules")
        .iter()
        .zip(["0.1 mm", "0.4 mm", "0.2 mm"])
    {
        assert!(message.contains(&format!("has {size}")), "{message}");
        assert!(message.contains("measured on the board"), "{message}");
        assert!(message.contains("not a rule"), "{message}");
    }
    for note in &notes {
        Registry::core().check_note(note).unwrap();
    }
}

#[test]
fn objects_as_large_as_kicads_minimums_add_nothing() {
    // The vias are 0.25 mm apart from hole to hole, and leave a ring of 0.1 mm.
    let mut value = with_vias(&[through(0.0, 0.5, 0.3), through(0.55, 0.5, 0.3)]);
    value["boards"]["b"]["routes"] = json!({ "a": track(0.2) });
    let doc = document(value);
    assert_eq!(
        String::from_utf8(project(&doc).bytes).unwrap(),
        "{\n  \"meta\": {\n    \"filename\": \"rules.kicad_pro\",\n    \"version\": 3\n  }\n}\n"
    );
    assert!(codes(&project(&doc).notes, "/boards/b/rules").is_empty());
}

#[test]
fn a_rule_the_board_keeps_is_the_minimum_as_stated() {
    let all = json!([{ "type": "all" }]);
    let mut value = with_vias(&[through(0.0, 0.6, 0.2)]);
    value["boards"]["b"]["routes"] = json!({ "a": track(0.15) });
    value["boards"]["b"]["rules"] = json!({
        "hole": { "scope": all, "constraint": { "type": "hole_size", "min": 0.1, "max": 3.5 } },
        "track": { "scope": all, "constraint": { "type": "track_width", "min": 0.15 } }
    });
    // Neither is moved up to what the board has.
    assert_eq!(
        minimums(&value),
        json!({ "min_through_hole_diameter": 0.1, "min_track_width": 0.15 })
    );
    let notes = project(&document(value)).notes;
    assert!(codes(&notes, "/boards/b/rules").is_empty());
    assert!(codes(&notes, "/boards/b/rules/track/constraint/min").is_empty());
    assert_eq!(
        messages(&notes, "/boards/b/rules/hole/constraint/max"),
        ["KiCad's board settings hold only the smallest hole"]
    );
}

#[test]
fn a_rule_larger_than_the_smallest_object_is_lowered_to_it() {
    // Such an object may be an exception the source allows, and KiCad has no exceptions here.
    let all = json!([{ "type": "all" }]);
    let mut value = plain_board();
    value["boards"]["b"]["routes"] = json!({ "a": track(0.25), "b": track(0.5) });
    value["boards"]["b"]["rules"] = json!({
        "r": { "scope": all, "constraint": { "type": "track_width", "min": 0.3 } }
    });
    assert_eq!(minimums(&value), json!({ "min_track_width": 0.25 }));
    let notes = project(&document(value)).notes;
    let path = "/boards/b/rules/r/constraint/min";
    assert_eq!(
        codes(&notes, path),
        [("target.intent_flattened".to_string(), Severity::Degraded)]
    );
    let message = &messages(&notes, path)[0];
    assert!(message.contains("0.3 mm"), "{message}");
    assert!(message.contains("0.25 mm"), "{message}");
}

#[test]
fn rules_that_disagree_leave_the_minimum_to_the_board() {
    let all = json!([{ "type": "all" }]);
    let mut value = plain_board();
    value["boards"]["b"]["routes"] = json!({ "a": track(0.12) });
    value["boards"]["b"]["rules"] = json!({
        "a": { "scope": all, "constraint": { "type": "track_width", "min": 0.1 } },
        "b": { "scope": all, "constraint": { "type": "track_width", "min": 0.11 } }
    });
    assert_eq!(minimums(&value), json!({ "min_track_width": 0.12 }));
    let notes = project(&document(value)).notes;
    for rule in ["a", "b"] {
        let path = format!("/boards/b/rules/{rule}/constraint/min");
        assert_eq!(messages(&notes, &path).len(), 1, "{rule}");
    }
    assert_eq!(codes(&notes, "/boards/b/rules").len(), 1);
}

#[test]
fn a_clearance_rule_below_kicads_default_class_states_that_class() {
    let all = json!([{ "type": "all" }]);
    for (min, stated) in [(0.1, true), (0.2, false), (0.254, false)] {
        let mut value = plain_board();
        value["boards"]["b"]["rules"] = json!({
            "r": { "scope": all, "constraint": { "type": "clearance", "min": min } }
        });
        let doc = document(value);
        let file = written(&doc);
        assert_eq!(
            file["board"]["design_settings"]["rules"],
            json!({ "min_clearance": min })
        );
        let settings = file.get("net_settings");
        let found = codes(&project(&doc).notes, "/boards/b/netclasses");
        if stated {
            assert_eq!(
                settings,
                Some(&json!({ "classes": [{ "name": "Default", "clearance": min }] }))
            );
            assert_eq!(
                found,
                [("target.setting_derived".to_string(), Severity::Info)]
            );
        } else {
            assert!(settings.is_none(), "{min}");
            assert_eq!(
                found,
                [("target.feature_dropped".to_string(), Severity::Dropped)]
            );
        }
    }
    // A Default class of the document stays as it is.
    let file = written(&document(example()));
    assert_eq!(file["net_settings"]["classes"][0]["clearance"], json!(0.2));
}

#[test]
fn an_edge_clearance_rule_is_the_board_minimum_to_the_edge() {
    let mut value = plain_board();
    value["boards"]["b"]["rules"] = json!({
        "r": { "scope": [{ "type": "all" }],
               "constraint": { "type": "edge_clearance", "min": 0.3 } }
    });
    assert_eq!(
        written(&document(value))["board"]["design_settings"]["rules"],
        json!({ "min_copper_edge_clearance": 0.3 })
    );
}

#[test]
fn the_distance_of_two_holes_follows_what_kicad_compares() {
    // Holes of 0.4 mm whose edges are 0.1 mm apart.
    let size = (0.8, 0.4);
    let near = |first: Value, second: Value| minimums(&with_vias(&[first, second]));
    let closest = json!({ "min_hole_to_hole": 0.1 });
    assert_eq!(
        near(through(0.0, 0.8, 0.4), through(0.5, 0.8, 0.4)),
        closest
    );
    // Blind and through, and two spans that share an inner layer.
    let blind = via("blind", 0.0, size, (0, 1));
    assert_eq!(near(blind.clone(), through(0.5, 0.8, 0.4)), closest);
    assert_eq!(
        near(blind.clone(), via("buried", 0.5, size, (1, 2))),
        closest
    );
    // Two spans with no layer in common, two microvias, and holes that touch or share a place.
    let micro = |x| via("micro", x, size, (0, 1));
    assert_eq!(near(blind, via("blind", 0.5, size, (2, 3))), json!({}));
    assert_eq!(near(micro(0.0), micro(0.5)), json!({}));
    assert_eq!(near(micro(0.0), through(0.5, 0.8, 0.4)), closest);
    for x in [0.0, 0.3, 0.4] {
        let other = through(x, 0.8, 0.4);
        // Two drills cannot share an ID.
        let mut first = through(0.0, 0.8, 0.4);
        first["drills"][0]["id"] = json!("first");
        assert_eq!(near(first, other), json!({}), "{x}");
    }
}

#[test]
fn microvias_count_for_the_ring_alone() {
    // KiCad has minimums of its own for their diameter and drill.
    let micro = via("micro", 0.0, (0.25, 0.15), (0, 1));
    assert_eq!(
        minimums(&with_vias(&[micro])),
        json!({ "min_via_annular_width": 0.05 })
    );
}

#[test]
fn pads_and_board_holes_count_like_vias() {
    let hole = json!({ "type": "round", "diameter": 0.25 });
    let ring =
        |size: f64| json!({ "min_through_hole_diameter": 0.25, "min_via_annular_width": size });
    assert_eq!(
        minimums(&with_pad(&round(0.35), hole.clone(), 0.0)),
        ring(0.05)
    );
    // The narrow side of a rectangle.
    let rectangle = json!({
        "state": "shape", "shape": { "type": "rectangle", "width": 0.4, "height": 1.0 }
    });
    assert_eq!(
        minimums(&with_pad(&rectangle, hole.clone(), 0.0)),
        ring(0.075)
    );
    // We do not measure the ring of a hole that is off the middle of its copper.
    assert_eq!(
        minimums(&with_pad(&round(0.35), hole, 0.02)),
        json!({ "min_through_hole_diameter": 0.25 })
    );
    // A slot counts by its width, and each side of the pad by the side of the slot along it.
    let slot = json!({ "type": "slot", "width": 0.25, "length": 0.8, "rotation": 90 });
    let oval = json!({
        "state": "shape", "shape": { "type": "oval", "width": 0.45, "height": 0.9 }
    });
    assert_eq!(minimums(&with_pad(&oval, slot, 0.0)), ring(0.05));

    // A hole of the board has no copper, and its distance to a pad's hole counts.
    let mut value = with_pad(
        &round(1.0),
        json!({ "type": "round", "diameter": 0.4 }),
        0.0,
    );
    value["boards"]["b"]["drills"] = json!([{
        "id": "bare", "plating": "unplated", "span": { "type": "through" },
        "offset": { "x": 0.5, "y": 10 }, "profile": { "type": "round", "diameter": 0.28 }
    }]);
    assert_eq!(
        minimums(&value),
        json!({ "min_hole_to_hole": 0.16, "min_through_hole_diameter": 0.28 })
    );
}

#[test]
fn a_size_is_rounded_the_way_kicad_rounds_it() {
    for (width, expected) in [
        (0.1999996, json!({})),
        (0.1999994, json!({ "min_track_width": 0.199999 })),
        (0.10000004, json!({ "min_track_width": 0.1 })),
    ] {
        let mut value = plain_board();
        value["boards"]["b"]["routes"] = json!({ "a": track(width) });
        assert_eq!(minimums(&value), expected, "{width}");
    }
}

/// Track width 0.12 and hole 0.24 are numbers of `k10-net-rules`; for the rest we compare the keys.
#[test]
fn every_measured_key_is_one_kicad_saved() {
    let saved: Value = serde_json::from_str(include_str!("data/k10-net-rules.kicad_pro")).unwrap();
    let saved = &saved["board"]["design_settings"]["rules"];
    let mut value = with_vias(&[through(0.0, 0.3, 0.24), through(0.4, 0.3, 0.24)]);
    value["boards"]["b"]["routes"] = json!({ "a": track(0.12) });
    let ours = minimums(&value);
    assert_eq!(
        ours,
        json!({
            "min_hole_to_hole": 0.16, "min_through_hole_diameter": 0.24, "min_track_width": 0.12,
            "min_via_annular_width": 0.03, "min_via_diameter": 0.3
        })
    );
    for key in ours.as_object().unwrap().keys() {
        assert!(saved[key].is_f64(), "{key}");
    }
}

#[test]
fn a_board_and_its_project_written_together_are_the_same_as_apart() {
    let mut value = with_vias(&[through(0.0, 0.4, 0.2)]);
    value["boards"]["b"]["routes"] = json!({ "a": track(0.1) });
    for doc in [document(value), document(example())] {
        let budget = Budget::default();
        let (board, beside) = encode_with_project(&doc, NAME, &budget, false).unwrap();
        let alone = encode(&doc, &budget, false).unwrap();
        assert_eq!(board.bytes, alone.bytes);
        assert_eq!(board.notes, alone.notes);
        let alone = project(&doc);
        assert_eq!(beside.bytes, alone.bytes);
        assert_eq!(beside.notes, alone.notes);
    }
}

/// A class that only groups nets, as an Altium board has them, may be called Default too. KiCad
/// 10.0.9 checks no clearance at all when its Default class states none, so we always state one:
/// 0.2 mm is KiCad's own, and a smaller rule for the whole board goes before it.
#[test]
fn a_default_class_without_a_clearance_gets_one() {
    let all = json!([{ "type": "all" }]);
    for (rule, clearance) in [(None, 0.2), (Some(0.3), 0.2), (Some(0.1), 0.1)] {
        let mut value = example();
        let board = &mut value["boards"]["b1"];
        board["netclasses"] = json!({ "a": { "name": "Default" }, "b": { "name": "POWER" } });
        board["nets"] = json!({
            "n1": { "net_name": "GND", "classes": ["a"] },
            "n2": { "net_name": "VCC", "classes": ["a", "b"] },
            "n3": { "net_name": "SIG" }
        });
        board["rules"] = json!({});
        if let Some(min) = rule {
            board["rules"]["r"] = json!({
                "scope": all, "constraint": { "type": "clearance", "min": min }
            });
        }
        let doc = document(value);
        let settings = &written(&doc)["net_settings"];
        assert_eq!(
            settings["classes"],
            json!([{ "name": "Default", "clearance": clearance }, { "name": "POWER" }])
        );
        assert_eq!(
            settings["netclass_assignments"],
            json!({ "GND": ["Default"], "VCC": ["POWER"] })
        );
        let notes = project(&doc).notes;
        assert_eq!(
            codes(&notes, "/boards/b1/netclasses/a/clearance"),
            [("target.setting_derived".to_string(), Severity::Info)]
        );
        // SIG is in no class of the board, and KiCad puts it in Default as well.
        assert_eq!(
            codes(&notes, "/boards/b1/netclasses/a"),
            [("target.intent_flattened".to_string(), Severity::Degraded)]
        );
        assert!(messages(&notes, "/boards/b1/netclasses").is_empty());
    }
}

#[test]
fn a_rule_left_out_later_still_blocks_the_rules_below_it() {
    // Numbers: rank 5 for the class is written, rank 4 for a net of the class cannot be named,
    // so rank 3 for the class is left out too.
    let mut value = example();
    value["boards"]["b1"]["nets"]["n2"]["net_name"] = json!("USB'P");
    let rule = |scope: Value, rank: i32, min: f64| {
        json!({ "scope": [scope], "priority": rank,
            "constraint": { "type": "clearance", "min": min } })
    };
    let class = json!({ "type": "net_class", "id": "usb" });
    value["boards"]["b1"]["rules"] = json!({
        "high": rule(class.clone(), 5, 0.3),
        "mid": rule(json!({ "type": "net", "id": "n2" }), 4, 0.25),
        "low": rule(class, 3, 0.2)
    });
    let notes = project(&document(value)).notes;
    let found = |id: &str| messages(&notes, &format!("/boards/b1/rules/{id}")).join(" ");
    assert!(found("high").contains("custom rules file"));
    assert!(found("mid").contains("cannot name"));
    assert!(found("low").contains("is left out too"));
}

/// Writing the board checks the document once, and the project file relies on that check.
#[test]
fn an_invalid_document_or_a_bad_name_is_refused_for_the_project_too() {
    let mut value = example();
    value["boards"]["b1"]["netclasses"] = json!({"x":{"clearance":-1.0}});
    let invalid = document(value);
    let budget = Budget::default();
    let code = |refused: Refusal| refused.code;
    let alone = encode_project(&invalid, NAME, &budget, false).unwrap_err();
    assert_eq!(code(alone), "check.invalid");
    let both = encode_with_project(&invalid, NAME, &budget, false).unwrap_err();
    assert_eq!(code(both), "check.invalid");
    let name = encode_project(&invalid, "rules.txt", &budget, false).unwrap_err();
    assert_eq!(code(name), "kicad.project_name");
    let name = encode_with_project(&document(example()), "rules.txt", &budget, false).unwrap_err();
    assert_eq!(code(name), "kicad.project_name");
}
