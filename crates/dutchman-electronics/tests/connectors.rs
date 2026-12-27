#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use dutchman_electronics::convert::{self, Target};
use dutchman_electronics::package::{self, Bodies, Selection};
use serde_json::{json, Value};

fn board(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/connectors")
        .join(name)
}

fn read(path: &Path, bytes: &[u8], bodies: Bodies) -> (Value, Value) {
    let package = package::build_selected(
        path,
        bytes,
        &[],
        &[],
        &Selection {
            bodies,
            ..Selection::default()
        },
    )
    .unwrap();
    assert_eq!(package.manifest["board_data"]["file"], "board-data.json");
    let (_, file) = package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json")
        .unwrap();
    (serde_json::from_slice(file).unwrap(), package.manifest)
}

fn at(item: &Value, expected: [f64; 3]) {
    for (axis, want) in expected.into_iter().enumerate() {
        assert!(
            (item["at"][axis].as_f64().unwrap() - want).abs() < 0.001,
            "{item}"
        );
    }
}

fn connector<'a>(data: &'a Value, reference: &str) -> &'a Value {
    data["connectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["ref"] == reference)
        .unwrap()
}

#[test]
fn kicad_centers_on_the_pads_even_without_bodies_or_a_schematic() {
    let path = board("ports.kicad_pcb");
    let bytes = std::fs::read(&path).unwrap();
    let (alone, _) = read(Path::new("alone.kicad_pcb"), &bytes, Bodies::None);
    assert_eq!(alone["leds"], json!([]));
    assert_eq!(alone["connectors"].as_array().unwrap().len(), 2);
    let j = connector(&alone, "J1");
    assert!(j["body"].is_null());
    assert_eq!(j["side"], "top");
    assert_eq!(j["rotation_deg"], 90.0);
    assert_eq!(j["facing"], "up");
    assert_eq!(j["from"], json!({"connector":"layout","facing":"layout"}));
    at(j, [110., -109., 1.51]);
    let first = &j["pins"][0];
    assert_eq!(first["number"], "1");
    assert_eq!(first["name"], "RETURN");
    assert_eq!(first["net"], "GND");
    assert_eq!(first["from"]["name"], "layout");
    at(first, [110., -110., 1.51]);
    at(&j["pins"][1], [110., -108., 1.51]);

    let back = connector(&alone, "CN2");
    assert_eq!(back["facing"], "down");
    assert_eq!(back["side"], "bottom");
    assert_eq!(back["rotation_deg"], -90.0);
    at(back, [120., -111., 0.]);
    at(&back["pins"][0], [120., -110., 0.]);
    at(&back["pins"][1], [120., -112., 0.]);
    assert!(back["pins"][1]["net"].is_null());

    let (with, manifest) = read(&path, &bytes, Bodies::default());
    assert_eq!(with["connectors"].as_array().unwrap().len(), 3);
    let body = &connector(&with, "J1")["body"];
    assert!(body.is_string());
    assert!(manifest["parts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["name"] == *body));
    let p = connector(&with, "P3");
    assert_eq!(p["from"]["connector"], "schematic");
    assert_eq!(p["pins"][0]["name"], "RX");
    assert_eq!(p["pins"][1]["name"], "TX");
    assert_eq!(p["pins"][0]["from"]["name"], "schematic");
    at(p, [130., -110., 1.51]);
}

#[test]
fn eagle_mirrors_after_turning_and_uses_the_symbol_pad_mapping() {
    let path = board("sockets.brd");
    let bytes = std::fs::read(&path).unwrap();
    let (alone, _) = read(Path::new("alone.brd"), &bytes, Bodies::None);
    assert_eq!(alone["connectors"].as_array().unwrap().len(), 1);
    let x = connector(&alone, "X1");
    assert_eq!(x["side"], "bottom");
    assert_eq!(x["facing"], "horizontal");
    at(x, [11., 11., 0.]);
    at(&x["pins"][0], [11., 10., 0.]);
    at(&x["pins"][1], [11., 12., 0.]);
    assert!(x["pins"][0]["name"].is_null());
    assert_eq!(x["pins"][0]["net"], "BUS");

    let (with, _) = read(&path, &bytes, Bodies::None);
    assert_eq!(
        with["source"]["files"],
        json!(["sockets.brd", "sockets.sch"])
    );
    assert_eq!(connector(&with, "X1"), x);
    let p = connector(&with, "P2");
    assert_eq!(p["facing"], "unknown");
    assert_eq!(p["from"], json!({"connector":"schematic","facing":null}));
    at(p, [19., 11., 1.6]);
    at(&p["pins"][0], [19., 10., 1.6]);
    at(&p["pins"][1], [19., 12., 1.6]);
    assert_eq!(p["pins"][0]["name"], "RX");
    assert_eq!(p["pins"][1]["name"], "TX");
    assert_eq!(p["pins"][1]["net"], "BUS");
    assert_eq!(
        p["pins"][1]["from"],
        json!({"name":"schematic","net":"layout"})
    );
}

#[test]
fn conflicting_pad_positions_and_nets_are_reported() {
    let text = std::fs::read_to_string(board("ports.kicad_pcb"))
        .unwrap()
        .replacen("(pad \"2\"", "(pad \"1\"", 1);
    let (data, manifest) = read(Path::new("alone.kicad_pcb"), text.as_bytes(), Bodies::None);
    let j = connector(&data, "J1");
    at(j, [110., -109., 1.51]);
    assert_eq!(j["pins"].as_array().unwrap().len(), 1);
    assert!(j["pins"][0]["at"].is_null());
    assert!(j["pins"][0]["net"].is_null());
    let notes = manifest["notes"].to_string();
    assert!(notes.contains("several positions") && notes.contains("conflicting nets"));
}

#[test]
fn convert_writes_connector_data_without_leds() {
    let folder = std::env::temp_dir().join(format!("connectors-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let result = convert::run(&convert::Request {
        input: board("ports.kicad_pcb"),
        target: Target::Kicad,
        out: folder.join("ports.kicad_pcb"),
        notes: false,
        strict: false,
        force: true,
        board: None,
        project: None,
        entry: None,
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        module_map: None,
        heatsink_map: None,
        layer_map: Default::default(),
    });
    let path = folder.join("ports.board-data.json");
    assert!(result.written.unwrap().contains(&path));
    let data: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    std::fs::remove_dir_all(folder).unwrap();
    let j = connector(&data, "J1");
    assert_eq!(j["body"], "J1");
    at(j, [110., -109., 1.51]);
    at(&connector(&data, "CN2")["pins"][1], [120., -112., 0.]);
}

#[test]
fn a_different_package_does_not_borrow_a_schematic_symbol() {
    let path = board("ports.kicad_pcb");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Test:Pair", "Test:Other");
    let (data, manifest) = read(&path, text.as_bytes(), Bodies::None);
    assert_eq!(data["connectors"].as_array().unwrap().len(), 2);
    assert!(manifest["notes"].to_string().contains("another package"));
}

#[test]
fn disagreement_leaves_the_pin_name_unknown() {
    let path = board("ports.kicad_pcb");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("(net \"SIG\")", "(net \"SIG\") (pinfunction \"TX\")");
    let (data, manifest) = read(&path, text.as_bytes(), Bodies::None);
    let pin = &connector(&data, "P3")["pins"][0];
    assert!(pin["name"].is_null());
    assert!(pin["from"]["name"].is_null());
    assert_eq!(pin["net"], "SIG");
    assert!(manifest["notes"].to_string().contains("pin names disagree"));
}

#[test]
fn pins_beyond_the_limit_get_a_note_and_still_count_toward_the_center() {
    let mut layout = String::from(
        r#"(kicad_pcb (version 20260206) (generator "pcbnew") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 520 10) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts"))
        (footprint "Test:Conn_513" (layer "B.Cu") (at 1 5) (property "Reference" "J1")"#,
    );
    for i in 0..513 {
        layout.push_str(&format!(
            r#" (pad "{i}" smd rect (at {i} 0) (size 0.5 0.5) (layers "B.Cu"))"#
        ));
    }
    layout.push_str("))");
    let (data, manifest) = read(
        Path::new("limit.kicad_pcb"),
        layout.as_bytes(),
        Bodies::None,
    );
    let j = connector(&data, "J1");
    assert_eq!(j["pins"].as_array().unwrap().len(), 512);
    at(j, [257., -5., 0.]);
    assert!(manifest["notes"]
        .to_string()
        .contains("size or count limit"));
}
