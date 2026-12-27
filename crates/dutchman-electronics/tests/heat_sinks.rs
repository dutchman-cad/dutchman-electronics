//! `--heatsink-map`: the places where a heat sink can sit, in the board data.
#![cfg(all(feature = "kicad", feature = "eagle"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use dutchman_electronics::convert::{self, Target};
use dutchman_electronics::heatsink_map::HeatsinkMap;
use dutchman_electronics::package::{self, Package, Selection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const KICAD: &str = include_str!("boards/surfaces/heat.kicad_pcb");
const EAGLE: &str = include_str!("boards/surfaces/heat.brd");

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/surfaces")
        .join(name)
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn read(name: &str, board: &str, table: Option<&HeatsinkMap>) -> Package {
    package::build_selected(
        &file(name),
        board.as_bytes(),
        &[],
        &[],
        &Selection {
            heatsink_map: table,
            ..Selection::default()
        },
    )
    .unwrap()
}

fn data(package: &Package) -> Option<Value> {
    let (_, bytes) = package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json")?;
    Some(serde_json::from_slice(bytes).unwrap())
}

/// The surfaces of a board with our table, and the notes of its package.
fn surfaces(name: &str, board: &str) -> (Vec<Value>, String) {
    let table = HeatsinkMap::read(&file("heat.csv")).unwrap();
    let package = read(name, board, Some(&table));
    let list = data(&package).unwrap()["surfaces"]
        .as_array()
        .unwrap()
        .clone();
    (list, package.manifest["notes"].to_string())
}

fn of<'a>(list: &'a [Value], reference: &str) -> &'a Value {
    list.iter().find(|s| s["ref"] == reference).unwrap()
}

fn close(got: &Value, want: &[f64], by: f64) {
    let got: Vec<f64> = got
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= by, "{got:?} is not {want:?}");
    }
}

#[test]
fn copper_under_the_mask_is_covered_and_names_its_neighbors() {
    let (list, _) = surfaces("heat.kicad_pcb", KICAD);
    let refs: Vec<_> = list.iter().map(|s| s["ref"].as_str().unwrap()).collect();
    assert_eq!(
        refs,
        ["U1", "U2", "U3", "U4", "U5", "U6", "U7", "U8", "U11", "U12"]
    );
    let u1 = of(&list, "U1");
    close(&u1["at"], &[20.0, -20.0, -0.035], 0.001);
    close(&u1["size"], &[12.0, 8.0], 0.001);
    assert_eq!(u1["normal"], json!([0.0, 0.0, -1.0]));
    assert_eq!(u1["along"], json!([1.0, 0.0, 0.0]));
    assert_eq!(u1["kind"], "copper");
    assert_eq!(u1["chip"], "U1");
    assert_eq!(u1["label"], "HOT");
    assert_eq!(u1["net"], "HEAT1");
    assert_eq!(u1["bare"], false);
    // The net FAR is 3 mm away.
    assert_eq!(u1["beside"], json!(["NEAR"]));
    assert_eq!(
        u1["from"],
        json!({"kind": "map", "label": "layout", "at": "layout", "size": "layout",
               "net": "layout", "bare": "layout", "beside": "layout"})
    );
}

#[test]
fn an_opening_over_all_or_half_of_the_copper_is_told_apart() {
    let (list, notes) = surfaces("heat.kicad_pcb", KICAD);
    let u2 = of(&list, "U2");
    // Cut to the pad and 5 mm around it.
    close(&u2["at"], &[50.0, -20.0, -0.035], 0.001);
    close(&u2["size"], &[15.0, 15.0], 0.001);
    assert_eq!(u2["bare"], true);
    assert_eq!(u2["beside"], json!([]));
    let u3 = of(&list, "U3");
    close(&u3["size"], &[12.0, 8.0], 0.001);
    assert!(u3["bare"].is_null() && u3["from"]["bare"].is_null());
    let said = "the solder mask is open over a part of the heat sink surface only";
    assert!(notes.contains(said), "{notes}");
}

#[test]
fn a_board_that_does_not_say_whether_vias_are_covered_leaves_bare_unknown() {
    let silent = KICAD.replace("(setup (tenting (front yes) (back yes)))", "");
    assert_ne!(silent, KICAD);
    // KiCad 10 takes the vias of such a board as covered.
    let (list, _) = surfaces("heat.kicad_pcb", &silent);
    assert_eq!(of(&list, "U1")["bare"], false);
    // We have not measured what a KiCad 9 board without the setting has.
    let older = silent.replace("(version 20260206)", "(version 20241229)");
    assert_ne!(older, silent);
    let (list, notes) = surfaces("heat.kicad_pcb", &older);
    assert!(of(&list, "U1")["bare"].is_null());
    assert_eq!(of(&list, "U2")["bare"], true);
    let said = "the file does not say whether the solder mask covers the vias";
    assert!(notes.contains(said), "{notes}");
}

#[test]
fn a_turned_chip_and_one_on_the_bottom_keep_their_own_axes() {
    let (list, _) = surfaces("heat.kicad_pcb", KICAD);
    let u4 = of(&list, "U4");
    close(&u4["at"], &[105.0, -20.0, -0.035], 0.001);
    close(&u4["size"], &[10.0, 6.0], 0.001);
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    close(&u4["along"], &[cos, sin, 0.0], 1e-6);
    let u5 = of(&list, "U5");
    close(&u5["at"], &[21.0, -45.0, 1.545], 0.001);
    close(&u5["size"], &[10.0, 6.0], 0.001);
    assert_eq!(u5["normal"], json!([0.0, 0.0, 1.0]));
    assert_eq!(u5["bare"], false);
}

#[test]
fn copper_that_the_file_does_not_prove_is_unknown_with_a_note() {
    let (list, notes) = surfaces("heat.kicad_pcb", KICAD);
    for (reference, net, why) in [
        ("U6", None, "no pad of the chip has a via of its own net"),
        (
            "U7",
            Some("HEAT7"),
            "a pour of its net has no fill in the file",
        ),
        ("U8", Some("HEAT8"), "its net has no copper behind it"),
    ] {
        let entry = of(&list, reference);
        for field in ["at", "size", "bare"] {
            assert!(entry[field].is_null(), "{reference} {field}: {entry}");
            assert!(entry["from"][field].is_null(), "{entry}");
        }
        assert_eq!(entry["net"], json!(net));
        assert_eq!(entry["beside"], json!([]));
        assert!(entry["from"]["beside"].is_null());
        assert!(notes.contains(why), "{why}: {notes}");
    }
    assert!(notes.contains("U6"), "{notes}");
}

#[test]
fn the_lid_of_a_box_body_faces_away_from_the_board() {
    let (list, _) = surfaces("heat.kicad_pcb", KICAD);
    let top = of(&list, "U11");
    assert_eq!(top["kind"], "chip");
    assert_eq!(top["body"], "U11");
    close(&top["at"], &[20.0, -68.0, 3.145], 0.001);
    close(&top["size"], &[4.9, 3.9], 0.001);
    close(&top["along"], &[0.0, 1.0, 0.0], 1e-6);
    assert_eq!(top["normal"], json!([0.0, 0.0, 1.0]));
    assert!(top.get("net").is_none() && top.get("beside").is_none());
    let bottom = of(&list, "U12");
    close(&bottom["at"], &[50.0, -68.0, -1.635], 0.001);
    close(&bottom["size"], &[4.9, 3.9], 0.001);
    assert_eq!(bottom["normal"], json!([0.0, 0.0, -1.0]));
}

#[test]
fn an_eagle_pour_that_we_fill_gives_a_surface() {
    let (list, _) = surfaces("heat.brd", EAGLE);
    assert_eq!(list.len(), 1);
    let u1 = &list[0];
    let at = u1["at"].as_array().unwrap();
    close(&json!([at[0], at[1]]), &[20.0, 15.0], 0.1);
    assert!(at[2].as_f64().unwrap() < 0.0);
    // The corners of the copper are round.
    close(&u1["size"], &[12.0, 8.0], 0.21);
    assert!(u1["size"][0].as_f64().unwrap() <= 12.001);
    assert_eq!(u1["net"], "HEAT");
    assert_eq!(u1["bare"], false);
    assert_eq!(u1["beside"], json!(["NEAR"]));
}

#[test]
fn only_the_table_adds_surfaces() {
    // No option: this board has nothing else to say, so there is no file as before.
    let without = read("heat.kicad_pcb", KICAD, None);
    assert!(data(&without).is_none());
    assert!(without.manifest.get("board_data").is_none());

    // Only the board data and the notes know the table.
    let table = HeatsinkMap::read(&file("heat.csv")).unwrap();
    let with = read("heat.kicad_pcb", KICAD, Some(&table));
    let others = |p: &Package| -> Vec<(String, Vec<u8>)> {
        let kept = p.files.iter().filter(|(name, _)| name != "board-data.json");
        kept.cloned().collect()
    };
    assert_eq!(others(&with), others(&without));
    assert_eq!(with.manifest["parts"], without.manifest["parts"]);

    // On a board with other facts the option only adds its section.
    let controls = include_str!("boards/controls/controls.kicad_pcb");
    let before = data(&read("c.kicad_pcb", controls, None)).unwrap();
    assert!(before.get("surfaces").is_none());
    let mut after = data(&read("c.kicad_pcb", controls, Some(&table))).unwrap();
    // The table names no part of that board: we looked and found none.
    let added = after.as_object_mut().unwrap().remove("surfaces");
    assert_eq!(added, Some(json!([])));
    assert_eq!(after, before);
}

#[test]
fn convert_writes_the_same_section() {
    let folder = folder("heat-sinks-convert");
    let request = convert::Request {
        input: file("heat.kicad_pcb"),
        target: Target::Tscircuit,
        out: folder.join("new.circuit.json"),
        notes: false,
        strict: false,
        force: false,
        board: None,
        project: None,
        entry: None,
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        module_map: None,
        heatsink_map: Some(file("heat.csv")),
    };
    convert::run(&request).written.unwrap();
    let written = std::fs::read(folder.join("new.board-data.json")).unwrap();
    let written: Value = serde_json::from_slice(&written).unwrap();
    let (list, _) = surfaces("heat.kicad_pcb", KICAD);
    assert_eq!(written["surfaces"], json!(list));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_wrong_line_of_the_table_stops_the_command() {
    let folder = folder("heat-sinks-wrong");
    let table = folder.join("wrong.csv");
    std::fs::write(&table, "reference,kind\nU1,copper\nU2,lid\n").unwrap();
    let out = folder.join("package");
    let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(["read", "--json", "--out"])
        .arg(&out)
        .arg(file("heat.kicad_pcb"))
        .arg("--heatsink-map")
        .arg(&table)
        .output()
        .unwrap();
    assert!(!done.status.success());
    assert!(!out.exists());
    let reply: Value = serde_json::from_slice(&done.stdout).unwrap();
    let error = reply["error"].as_str().unwrap();
    assert!(
        error.contains("wrong.csv") && error.contains("line 3: kind is \"lid\""),
        "{error}"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}
