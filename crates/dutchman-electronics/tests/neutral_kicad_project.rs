//! Written KiCad project files read back, and match the form of our two CC0 KiCad 10 projects.
//! Their values are in k10-all-features.README.txt and k10-text-vars.README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::encode_project;
use dutchman_board_model::{Board, Document};
use serde_json::Value;

/// Names and values.
type Pairs<'a> = &'a [(&'a str, &'a str)];

fn document(attributes: &[(&str, &str)]) -> Document {
    let mut doc = Document::new("p");
    doc.boards.insert("b".into(), Board::default());
    doc.project.attributes = attributes
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    doc
}

#[test]
fn the_written_file_has_the_form_and_values_of_our_projects() {
    let cases: [(&str, &str, Pairs); 2] = [
        (
            "k10-all-features.kicad_pro",
            include_str!("../../kicad-pcb/tests/boards/k10-all-features.kicad_pro"),
            &[("PCB_NUMBER", "DN-0100")],
        ),
        (
            "k10-text-vars.kicad_pro",
            include_str!("../../kicad-pcb/tests/boards/k10-text-vars.kicad_pro"),
            &[
                ("PCB_NUMBER", "DN-0042"),
                ("BOARD_ID", "${PCB_NUMBER}-${REVISION}"),
                ("FINISH", "ENIG"),
            ],
        ),
    ];
    for (name, saved, attributes) in cases {
        let encoded =
            encode_project(&document(attributes), name, &Budget::default(), false).unwrap();
        let written: Value = serde_json::from_slice(&encoded.bytes).unwrap();
        assert_eq!(
            written,
            serde_json::from_str::<Value>(saved).unwrap(),
            "{name}"
        );
        // The reader gives back the variables it finds in the saved file.
        assert_eq!(
            sorted(kicad_pcb::project_variables(&encoded.bytes).unwrap()),
            sorted(kicad_pcb::project_variables(saved.as_bytes()).unwrap()),
            "{name}"
        );
    }
}

fn sorted(mut variables: Vec<(String, String)>) -> Vec<(String, String)> {
    variables.sort();
    variables
}

#[test]
fn attributes_survive_the_trip_through_the_project_file() {
    let doc: Document = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/project-rules.json"
    ))
    .unwrap();
    let encoded = encode_project(&doc, "a.kicad_pro", &Budget::default(), false).unwrap();
    let read = kicad_pcb::project_variables(&encoded.bytes).unwrap();
    assert_eq!(
        sorted(read),
        [
            ("BOARD_ID".to_string(), "${PCB_NUMBER}-A".to_string()),
            ("PCB_NUMBER".to_string(), "DN-0200".to_string()),
        ]
    );
}
