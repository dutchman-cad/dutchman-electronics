#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(feature = "eagle")]
//! Printed Eagle text choices, independent of stored values and design conversion.
use board_model::InputFormat;
use dutchman_electronics::{look::Look, package};
use std::path::{Path, PathBuf};
use std::process::Command;

const BOARD: &[u8] = include_bytes!("../../eagle-brd/tests/written-boards/part-text/part-text.brd");

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eagle-brd/tests/written-boards/part-text/part-text.brd")
}

fn look(word: Option<&str>) -> Look {
    let mut look = Look::default();
    if let Some(word) = word {
        assert!(look.option("--part-text", || Some(word)).unwrap());
    }
    look
}

fn build(look: &Look) -> package::Package {
    package::build_selected(
        Path::new("part-text.brd"),
        BOARD,
        &[],
        &[],
        &package::Selection {
            look: Some(look),
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn read_defaults_to_names_and_only_the_print_changes() {
    let names = build(&look(Some("names")));
    assert_eq!(build(&look(None)), names);
    let all = build(&look(Some("all")));
    assert_eq!(
        all,
        package::build(
            Path::new("part-text.brd"),
            BOARD,
            &[],
            &[],
            Default::default()
        )
        .unwrap()
    );
    for word in ["names", "none"] {
        let selected = build(&look(Some(word)));
        for field in ["parts", "models", "groups", "connectivity"] {
            assert_eq!(
                selected.manifest[field], all.manifest[field],
                "{word}: {field}"
            );
        }
        assert_eq!(selected.without_model, all.without_model);
        assert_eq!(
            selected.files, all.files,
            "body files must keep their original outline"
        );
        assert_ne!(selected.manifest["overlays"], all.manifest["overlays"]);
        assert!(selected
            .without_model
            .iter()
            .any(|p| p["designator"] == "R3" && p["value"] == "3k"));
        let notes: Vec<_> = selected.manifest["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| {
                n["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("--part-text"))
            })
            .collect();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0]["severity"], "Info");
    }
}

#[test]
fn the_convert_input_keeps_every_text_and_value() {
    let input = package::Input {
        path: fixture(),
        bytes: BOARD.to_vec(),
        circuit_json_source: None,
        parameters: Vec::new(),
        variants: Vec::new(),
        notes: Vec::new(),
    };
    let (_, converted) = package::read_design(&input, None, None).unwrap();
    let mut expected = eagle_brd::Eagle.read(BOARD).unwrap().board;
    expected.name = "part-text".into();
    assert_eq!(converted.board, expected);
    assert_eq!(converted.board.texts.len(), 26);
    assert!(converted.board.texts.iter().any(|t| t.content == "3k"));
    assert!(converted.board.texts.iter().any(|t| t.content == "4k"));
    let request = ["part-text.brd", "--to", "neutral", "--out", "board.json"];
    assert!(dutchman_electronics::convert::parse(&request).is_ok());
    let mut with_option = request.to_vec();
    with_option.extend(["--part-text", "none"]);
    assert_eq!(
        dutchman_electronics::convert::parse(&with_option).unwrap_err(),
        "unknown option --part-text"
    );
}

#[test]
fn a_model_map_still_matches_the_stored_part_value() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("part-text-model-map-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("models.csv");
    std::fs::write(&path, "footprint,value,model\nP,3k,none\n").unwrap();
    let map = dutchman_electronics::model_map::ModelMap::read(&path).unwrap();
    let mut original = None;
    for word in ["all", "names", "none"] {
        let look = look(Some(word));
        let selected = package::build_selected(
            Path::new("part-text.brd"),
            BOARD,
            &[],
            &[],
            &package::Selection {
                look: Some(&look),
                model_map: Some(&map),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(selected.manifest["notes"]
            .to_string()
            .contains("1 part(s) have no 3D body, as the user's model map says: R3"));
        let bodies = (
            selected.manifest["parts"].clone(),
            selected.files,
            selected.without_model,
        );
        if let Some(original) = &original {
            assert_eq!(&bodies, original);
        } else {
            original = Some(bodies);
        }
    }
}

#[test]
fn read_command_passes_each_choice_and_layer_mappings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("part-text-command-{}", std::process::id()));
    let mut defaults = None;
    for word in [None, Some("names"), Some("all"), Some("none")] {
        let output = root.join(word.unwrap_or("default"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"));
        command
            .env("DUTCHMAN_NO_DOWNLOADS", "1")
            .arg("read")
            .arg(fixture())
            .arg("--out")
            .arg(output)
            .arg("--json")
            .args(["--bodies", "none", "--layer", "tValues=mechanical"]);
        if let Some(word) = word {
            command.args(["--part-text", word]);
        }
        let output = command.output().unwrap();
        let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(output.status.success(), "{reply}");
        let notes: Vec<_> = reply["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["message"].as_str())
            .filter(|m| m.contains("--part-text"))
            .collect();
        if word == Some("all") {
            assert!(notes.is_empty());
        } else {
            assert_eq!(notes.len(), 1);
            assert!(notes[0].contains("10 value texts"));
        }
        if word.is_none() {
            defaults = Some(reply["overlays"].clone());
        } else if word == Some("names") {
            assert_eq!(defaults.as_ref(), Some(&reply["overlays"]));
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn explicit_part_text_is_ignored_for_another_format_with_one_info_note() {
    // Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/
    let bytes = br#"(kicad_pcb (version 20241229) (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 10 5) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts")))"#;
    let build = |look: &Look| {
        package::build_selected(
            Path::new("other.kicad_pcb"),
            bytes,
            &[],
            &[],
            &package::Selection {
                look: Some(look),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let original = build(&look(None));
    for word in ["all", "names", "none"] {
        let mut selected = build(&look(Some(word)));
        let notes = selected.manifest["notes"].as_array_mut().unwrap();
        let at = notes
            .iter()
            .position(|n| {
                n["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("ignored --part-text"))
            })
            .unwrap();
        let note = notes.remove(at);
        assert_eq!(note["severity"], "Info");
        assert!(note["message"]
            .as_str()
            .unwrap()
            .contains("format states what is printed"));
        assert_eq!(selected, original);
    }
}
