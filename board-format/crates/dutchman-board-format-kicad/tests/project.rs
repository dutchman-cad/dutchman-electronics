//! The KiCad project file: the keys it holds, and a note for each setting it does not.
//! Numbers come from `project-rules.json` (see the examples' README.md).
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

#[test]
fn the_file_holds_only_the_keys_our_test_files_show() {
    let doc = document(example());
    let written: Value = serde_json::from_slice(&project(&doc).bytes).unwrap();
    assert_eq!(
        written,
        json!({
            "meta": { "filename": "rules.kicad_pro", "version": 3 },
            "text_variables": { "BOARD_ID": "${PCB_NUMBER}-A", "PCB_NUMBER": "DN-0200" }
        })
    );
}

#[test]
fn every_setting_left_out_has_its_own_note() {
    let notes = project(&document(example())).notes;
    assert_eq!(
        paths(&notes),
        [
            "/project/id",
            "/project/name",
            "/boards/b1/netclasses/default",
            "/boards/b1/netclasses/usb",
            "/boards/b1/nets/n1/classes",
            "/boards/b1/nets/n2/classes",
            "/boards/b1/nets/n3/classes",
            "/boards/b1/rules/clearance",
            "/boards/b1/rules/expression",
            "/boards/b1/rules/pair",
            "/boards/b1/rules/track",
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
    let written: Value = serde_json::from_slice(&project(&document(value)).bytes).unwrap();
    assert_eq!(
        written,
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
    assert!(paths(&all).contains(&"/boards/b1/netclasses/usb"));
}
