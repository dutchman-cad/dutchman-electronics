#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};

use dutchman_electronics::convert::{self, Target};
use dutchman_electronics::model_map::ModelMap;
use dutchman_electronics::package::{self, Package, Selection};
use serde_json::{json, Value};

fn folder(name: &str) -> PathBuf {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("light-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn table(dir: &Path, text: &str) -> ModelMap {
    let path = dir.join("parts.csv");
    std::fs::write(&path, text).unwrap();
    ModelMap::read(&path).unwrap()
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/board-data")
        .join(name)
}

fn read(path: &Path, map: Option<&ModelMap>) -> Package {
    package::build_selected(
        path,
        &std::fs::read(path).unwrap(),
        &[],
        &[],
        &Selection {
            model_map: map,
            altium_board_data: true,
            ..Selection::default()
        },
    )
    .unwrap()
}

fn data(pkg: &Package) -> Value {
    serde_json::from_slice(
        &pkg.files
            .iter()
            .find(|(name, _)| name == "board-data.json")
            .unwrap()
            .1,
    )
    .unwrap()
}

fn led<'a>(data: &'a Value, reference: &str) -> &'a Value {
    data["leds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["ref"] == reference)
        .unwrap()
}

#[test]
fn unknown_becomes_stated_and_stated_beats_found_without_changing_the_body() {
    let dir = folder("stated");
    let input = fixture("leds.kicad_pcb");
    let before = read(&input, None);
    let map = table(
        &dir,
        "board,reference,light\nother.*,D3,red\nleds.*,D3,AmBeR\nleds.*,D1,BLUE\n",
    );
    let after = read(&input, Some(&map));
    assert_eq!(before.manifest["parts"], after.manifest["parts"]);
    for (name, bytes) in &before.files {
        if name != "board-data.json" {
            assert_eq!(
                after.files.iter().find(|(n, _)| n == name).unwrap().1,
                *bytes
            );
        }
    }
    let data = data(&after);
    for (reference, color, lit) in [("D3", "amber", "#ffae00"), ("D1", "blue", "#2060ff")] {
        let part = led(&data, reference);
        assert_eq!(part["channels"][0]["color"], color);
        assert_eq!(part["channels"][0]["from"]["color"], "parts table");
        assert_eq!(part["type"], format!("{color}-0603"));
        assert_eq!(
            data["led_types"][format!("{color}-0603")]["on"][color]["color"],
            lit
        );
    }
    assert!(after.manifest["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["severity"] == "Info"
            && n["message"]
                .as_str()
                .unwrap()
                .contains("D1 states blue; it replaces red")));
}

#[test]
fn unsupported_parts_warn_and_keep_their_data() {
    let dir = folder("unsupported");
    let input = fixture("leds.kicad_pcb");
    let before = read(&input, None);
    let map = table(&dir, "reference,light\nR1,red\nD7,white\nU2,pink\n");
    let after = read(&input, Some(&map));
    assert_eq!(data(&before), data(&after));
    assert_eq!(before.manifest["parts"], after.manifest["parts"]);
    let notes = after.manifest["notes"].as_array().unwrap();
    for (reference, line, reason) in [
        ("R1", 2, "not a listed LED"),
        ("D7", 3, "several channels"),
        ("U2", 4, "addressable"),
    ] {
        assert!(
            notes.iter().any(|n| n["severity"] == "Degraded" && {
                let msg = n["message"].as_str().unwrap();
                msg.contains(reference)
                    && msg.contains(&format!("line {line}"))
                    && msg.contains(reason)
            }),
            "{notes:?}"
        );
    }
    let plain = fixture("no-leds.kicad_pcb");
    let pkg = read(&plain, Some(&map));
    assert!(pkg.manifest.get("board_data").is_none());
    assert!(pkg.manifest["notes"]
        .to_string()
        .contains("light for R1 is ignored"));
}

#[test]
fn full_color_words_are_case_insensitive_and_bad_words_name_the_line() {
    let dir = folder("words");
    for color in [
        "RED", "orange", "Amber", "yellow", "green", "Blue", "purple", "pink", "white",
    ] {
        table(&dir, &format!("reference,light\nD1,{color}\n"));
    }
    for bad in ["grn", "unknown", "rgb", "#ff0000", "none"] {
        let path = dir.join("bad.csv");
        std::fs::write(&path, format!("reference,light\nD1,red\nD3,{bad}\n")).unwrap();
        let error = ModelMap::read(&path).unwrap_err();
        assert!(
            error.contains("line 3") && error.contains("light is"),
            "{error}"
        );
    }
}

#[test]
fn the_winning_rows_state_one_color_and_none_still_removes_the_body() {
    let dir = folder("precedence");
    let map = table(
        &dir,
        "reference,model,light\nD3,,green\nD3,,blue\nD*,none,red\n",
    );
    let pkg = read(&fixture("leds.kicad_pcb"), Some(&map));
    let data = data(&pkg);
    assert_eq!(led(&data, "D3")["channels"][0]["color"], "green");
    assert_eq!(led(&data, "D3")["body"], "D3");
    assert_eq!(led(&data, "D1")["body"], Value::Null);
    assert_eq!(led(&data, "D1")["channels"][0]["color"], "red");
    assert!(pkg.manifest["notes"]
        .to_string()
        .contains("we keep green from the first matching row at line 2"));
}

#[test]
fn no_column_and_an_empty_column_have_identical_package_bytes() {
    let dir = folder("unchanged");
    let input = fixture("leds.kicad_pcb");
    let old = table(&dir, "reference,model,color\nD1,,#aa5533\n");
    let before = read(&input, Some(&old));
    let empty = table(&dir, "reference,model,color,light\nD1,,#aa5533,\n");
    let after = read(&input, Some(&empty));
    assert_eq!(before.manifest, after.manifest);
    assert_eq!(before.files, after.files);
    let unused = table(&dir, "reference,light\nabsent,red\n");
    assert_eq!(read(&input, None).files, read(&input, Some(&unused)).files);
}

#[test]
fn convert_uses_the_stated_color_in_each_target() {
    let dir = folder("convert");
    let path = dir.join("parts.csv");
    table(&dir, "reference,light\nD3,white\n");
    for (target, out) in [
        (Target::Neutral, "out.json"),
        (Target::Kicad, "out.kicad_pcb"),
        (Target::Tscircuit, "out.circuit.json"),
    ] {
        // A folder each: a board data file that is already there is not written again.
        let folder = dir.join(format!("to-{out}"));
        std::fs::create_dir_all(&folder).unwrap();
        let request = convert::Request {
            input: fixture("leds.kicad_pcb"),
            target,
            out: folder.join(out),
            notes: false,
            strict: false,
            force: true,
            board: None,
            project: None,
            entry: None,
            layer_map: Default::default(),
            look: Default::default(),
            model_map: Some(path.clone()),
            module_map: None,
            heatsink_map: None,
            layer_map: Default::default(),
        };
        let result = convert::run(&request);
        let paths = result.written.unwrap();
        let file = paths
            .iter()
            .find(|p| p.to_string_lossy().ends_with(".board-data.json"))
            .unwrap();
        let data: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(
            led(&data, "D3")["channels"][0]["from"]["color"],
            "parts table"
        );
        assert_eq!(
            data["led_types"]["white-0603"]["on"]["white"],
            json!({"color": "#ffffff", "strength": 1})
        );
    }
}

#[test]
fn the_shared_path_applies_to_other_board_formats() {
    let dir = folder("formats");
    let map = table(&dir, "reference,light\nD*,purple\n");
    for input in [
        fixture("eagle-leds.brd"),
        fixture("formats/amber.xml"),
        fixture("formats/rail.cad"),
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tscircuit-json/tests/boards/components.circuit.json"),
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/dense-board.PcbDoc"),
    ] {
        let data = data(&read(&input, Some(&map)));
        for part in data["leds"].as_array().unwrap() {
            assert_eq!(part["channels"][0]["color"], "purple", "{input:?}");
            assert_eq!(part["channels"][0]["from"]["color"], "parts table");
        }
    }
}

#[test]
fn the_unlit_body_and_emitted_light_have_independent_colors() {
    let dir = folder("independent");
    let map = table(&dir, "reference,color,light\nD3,#ff0000,white\n");
    let pkg = read(&fixture("leds.kicad_pcb"), Some(&map));
    let data = data(&pkg);
    let part = led(&data, "D3");
    assert_eq!(part["channels"][0]["color"], "white");
    let look = &data["led_types"][part["type"].as_str().unwrap()];
    assert_eq!(look["off"]["color"], "#ff0000");
    assert_eq!(look["on"]["white"]["color"], "#ffffff");
}

#[test]
fn a_disabled_data_file_reports_where_light_matters() {
    let dir = folder("no-data");
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards/dense-board.PcbDoc");
    let map = table(&dir, "reference,light\nD1,red\n");
    let pkg = package::build_selected(
        &input,
        &std::fs::read(&input).unwrap(),
        &[],
        &[],
        &Selection {
            model_map: Some(&map),
            ..Selection::default()
        },
    )
    .unwrap();
    assert!(pkg.manifest.get("board_data").is_none());
    assert!(pkg.manifest["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["severity"] == "Info"
            && n["message"]
                .as_str()
                .unwrap()
                .contains("line 2: light for D1 only matters for board data")));
}
