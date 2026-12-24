//! A part's 3D models as STEP files beside the Circuit JSON file, one `cad_component` for each.
//! The board is the CC0 envelope example: 1.6 mm thick, with R1 on top at (-12, 0). Where a
//! model stands follows `docs/neutral-format/tscircuit-writer.md`: its point `v` lands at
//! `position + Rx Ry Rz (scale v - origin)`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_neutral::sha256_hex;
use dutchman_board_format_tscircuit::{encode, encode_with_models, ModelFile};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const STEP: &[u8] = b"ISO-10303-21;";
const STEP_BASE64: &str = "SVNPLTEwMzAzLTIxOw==";

/// The example with the resource `m`, and `models` on its part after `change`.
fn document(models: Vec<Value>, change: impl Fn(&mut Value)) -> Document {
    let mut document: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
    ))
    .unwrap();
    document["resources"] = json!({"m": {
        "media_type": "model/step",
        "byte_length": STEP.len(),
        "sha256": sha256_hex(STEP),
        "original_name": "C:\\Users\\someone\\Box 0603.STEP",
        "data": {"storage": "embedded", "base64": STEP_BASE64},
    }});
    let part = &mut document["boards"]["b"]["components"]["c"];
    part["body_mode"] = json!("shown");
    part["models"] = Value::Array(models);
    change(part);
    serde_json::from_value(document).unwrap()
}

/// A model turned `degrees` about Z, then moved.
fn model(degrees: f64, [x, y, z]: [f64; 3]) -> Value {
    let (s, c) = degrees.to_radians().sin_cos();
    json!({"resource": "m", "transform": {"matrix": [c, -s, 0.0, x, s, c, 0.0, y, 0.0, 0.0, 1.0, z]}})
}

struct Written {
    elements: Vec<Value>,
    files: Vec<ModelFile>,
    lost: Vec<String>,
}

impl Written {
    fn cads(&self) -> Vec<&Value> {
        self.elements
            .iter()
            .filter(|e| e["type"] == "cad_component")
            .collect()
    }
}

fn written(document: &Document) -> Written {
    let (encoded, files) = encode_with_models(document, &Budget::default(), false).unwrap();
    Written {
        elements: serde_json::from_slice(&encoded.bytes).unwrap(),
        files,
        lost: encoded
            .notes
            .into_iter()
            .flat_map(|note| note.field_paths)
            .collect(),
    }
}

fn near(value: &Value, expected: [f64; 3]) {
    for (axis, expected) in ["x", "y", "z"].into_iter().zip(expected) {
        let read = value[axis].as_f64().unwrap();
        assert!((read - expected).abs() < 1e-6, "{value} {axis} {expected}");
    }
}

#[test]
fn a_model_of_a_top_part_stands_beside_the_file() {
    let out = written(&document(vec![model(90.0, [1.0, 2.0, 0.5])], |_| {}));
    let [cad] = out.cads()[..] else {
        panic!("one model");
    };
    near(&cad["position"], [-11.0, 2.0, 1.3]);
    near(&cad["rotation"], [0.0, 0.0, 90.0]);
    near(&cad["model_origin_position"], [0.0, 0.0, 0.0]);
    assert!(cad.get("model_unit_to_mm_scale_factor").is_none());
    assert!(cad.get("footprinter_string").is_none());
    assert_eq!(cad["pcb_component_id"], "b/c");
    let [file] = &out.files[..] else {
        panic!("one file");
    };
    assert_eq!(file.bytes, STEP);
    assert_eq!(cad["model_step_url"], format!("./{}", file.path));
    // Nothing of the folder that the source names stays.
    let digest: String = sha256_hex(STEP).chars().take(12).collect();
    assert_eq!(file.path, format!("3dmodels/Box 0603-{digest}.step"));
    for path in [
        "/boards/b/components/c/models",
        "/boards/b/components/c/body_mode",
    ] {
        assert!(!out.lost.iter().any(|p| p == path), "{path}");
    }
    assert!(!out.lost.iter().any(|p| p.starts_with("/resources")));
}

#[test]
fn a_model_of_a_bottom_part_is_turned_half_round_about_x() {
    let out = written(&document(vec![model(0.0, [1.0, 2.0, 0.5])], |part| {
        part["placement"]["side"] = json!("bottom");
        part["placement"]["rotation"] = json!(30.0);
    }));
    let [cad] = out.cads()[..] else {
        panic!("one model");
    };
    let (s, c) = 30_f64.to_radians().sin_cos();
    near(&cad["position"], [-12.0 + c + 2.0 * s, s - 2.0 * c, -1.3]);
    near(&cad["rotation"], [180.0, 0.0, -30.0]);
}

/// tscircuit's viewer moves a CAD component of a bottom part that stands at or above the middle
/// of the board, so this one stands on its face and its origin takes the height.
#[test]
fn a_model_that_reaches_through_the_board_stays_on_its_side() {
    let out = written(&document(vec![model(0.0, [0.0, 0.0, -3.0])], |part| {
        part["placement"]["side"] = json!("bottom");
    }));
    let [cad] = out.cads()[..] else {
        panic!("one model");
    };
    near(&cad["position"], [-12.0, 0.0, -0.8]);
    // Turned half round about X, (0, 0, 3) of the file is 3 mm below, so the file's origin lands
    // 3 mm above the face.
    near(&cad["model_origin_position"], [0.0, 0.0, 3.0]);
}

#[test]
fn many_models_of_one_file_give_one_file_and_at_most_64_of_one_part() {
    let out = written(&document(vec![model(0.0, [0.0; 3]); 65], |_| {}));
    assert_eq!(out.cads().len(), 64);
    assert_eq!(out.files.len(), 1);
    assert!(out
        .lost
        .iter()
        .any(|p| p == "/boards/b/components/c/models/64"));
}

#[test]
fn a_model_that_circuit_json_cannot_state_is_noted_and_has_no_file() {
    let mut stretched = model(0.0, [0.0; 3]);
    stretched["transform"]["matrix"][0] = json!(2.0);
    let mut hidden = model(0.0, [0.0; 3]);
    hidden["visible"] = json!(false);
    let out = written(&document(vec![stretched, hidden], |_| {}));
    assert!(out.cads().is_empty());
    assert!(out.files.is_empty());
    for path in [
        "/boards/b/components/c/models/0",
        "/boards/b/components/c/models/1",
    ] {
        assert!(out.lost.iter().any(|p| p == path), "{path}");
    }
    assert!(out.lost.iter().any(|p| p == "/resources"));
}

#[test]
fn the_array_alone_has_no_models_and_says_so() {
    let document = document(vec![model(0.0, [0.0; 3])], |_| {});
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    assert!(!elements.iter().any(|e| e["type"] == "cad_component"));
    let lost: Vec<_> = encoded.notes.iter().flat_map(|n| &n.field_paths).collect();
    assert!(lost.iter().any(|p| *p == "/boards/b/components/c/models"));
}

#[test]
fn the_model_files_count_against_the_output_limit() {
    let document = document(vec![model(0.0, [0.0; 3])], |_| {});
    let alone = encode(&document, &Budget::default(), false).unwrap();
    let budget = Budget {
        max_output_bytes: alone.bytes.len() as u64 + STEP.len() as u64,
        ..Budget::default()
    };
    let refusal = encode_with_models(&document, &budget, false).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::Budget);
}
