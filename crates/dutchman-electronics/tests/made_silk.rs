#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(feature = "eagle")]
//! Printed-layer switches stay separate from editable design conversion.
use dutchman_electronics::{look::Look, package};
use std::path::Path;
const BOARD: &[u8] = include_bytes!("../../eagle-brd/tests/written-boards/made-silk/full.brd");
fn build(word: Option<&str>) -> package::Package {
    let mut look = Look::default();
    if let Some(word) = word {
        look.option("--silk-from", || Some(word)).unwrap();
    }
    package::build_selected(
        Path::new("made.brd"),
        BOARD,
        &[],
        &[],
        &package::Selection {
            look: Some(&look),
            ..Default::default()
        },
    )
    .unwrap()
}
#[test]
fn switches_validate_and_convert_refuses_them() {
    for word in ["auto", "drawing", "made", "both"] {
        let mut look = Look::default();
        assert!(look.option("--silk-from", || Some(word)).unwrap());
        let args = [
            "board.brd",
            "--to",
            "neutral",
            "--out",
            "board.json",
            "--silk-from",
            word,
        ];
        assert_eq!(
            dutchman_electronics::convert::parse(&args).unwrap_err(),
            "unknown option --silk-from"
        );
    }
    for word in [None, Some("neither"), Some("AUTO")] {
        assert_eq!(
            Look::default().option("--silk-from", || word).unwrap_err(),
            "--silk-from needs auto, drawing, made, or both"
        );
    }
}
#[test]
fn read_defaults_to_auto_and_bodies_and_values_stay_the_same() {
    let auto = build(None);
    assert_eq!(auto, build(Some("auto")));
    let drawing = build(Some("drawing"));
    let made = build(Some("made"));
    assert_ne!(auto.manifest["overlays"], drawing.manifest["overlays"]);
    assert_eq!(auto.manifest["overlays"], made.manifest["overlays"]);
    assert_eq!(auto.files, drawing.files);
    assert_eq!(auto.without_model, drawing.without_model);
    for key in ["parts", "models", "groups", "connectivity"] {
        assert_eq!(auto.manifest[key], drawing.manifest[key]);
    }
    let input = package::Input {
        path: Path::new("made.brd").to_path_buf(),
        bytes: BOARD.to_vec(),
        circuit_json_source: None,
        parameters: vec![],
        variants: vec![],
        notes: vec![],
    };
    let (_, design) = package::read_design(&input, None, None).unwrap();
    assert!(design
        .board
        .texts
        .iter()
        .any(|t| t.content == "REV-DRAWING-TOP"));
    assert!(design.board.texts.iter().any(|t| t.content == "value-A"));
    assert!(design
        .board
        .texts
        .iter()
        .any(|t| t.content == "REV-MADE-TOP"));
}
