//! The board data file of our CC0 boards in `tests/boards/board-data`, whose README.txt lists
//! the answers.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::path::{Path, PathBuf};

use dutchman_electronics::convert::{self, Target};
use dutchman_electronics::package::{self, Bodies, Package, Selection};
use serde_json::{json, Value};

fn board(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/board-data")
        .join(name)
}

fn read(path: &Path, bytes: &[u8], bodies: Bodies) -> Package {
    package::build_selected(
        path,
        bytes,
        &[],
        &[],
        &Selection {
            bodies,
            ..Selection::default()
        },
    )
    .unwrap()
}

fn data(package: &Package) -> Option<Value> {
    package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json")
        .map(|(_, bytes)| serde_json::from_slice(bytes).unwrap())
}

fn of(name: &str) -> Value {
    let path = board(name);
    let package = read(&path, &std::fs::read(&path).unwrap(), Bodies::default());
    assert_eq!(
        package.manifest["board_data"],
        json!({"schema": "dutchman.board-data/1", "file": "board-data.json"})
    );
    data(&package).unwrap()
}

fn led<'a>(data: &'a Value, reference: &str) -> &'a Value {
    data["leds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["ref"] == reference)
        .unwrap_or_else(|| panic!("no LED {reference}"))
}

/// A channel's color, level, net, rail, resistance, and parts on the way.
fn channel(led: &Value, index: usize) -> Value {
    let c = &led["channels"][index];
    json!([
        c["color"],
        c["lit_when"],
        c["net"],
        c["rail"],
        c["series_ohm"],
        c["through"]
    ])
}

fn at(led: &Value, expected: [f64; 3]) {
    for (axis, want) in expected.into_iter().enumerate() {
        let got = led["at"][axis].as_f64().unwrap();
        assert!((got - want).abs() < 0.001, "{}: {}", led["ref"], led["at"]);
    }
}

#[test]
fn kicad_leds_have_the_answers_of_the_readme() {
    let data = of("leds.kicad_pcb");
    assert_eq!(data["connectors"], json!([]));
    assert_eq!(data["schema"], "dutchman.board-data/1");
    assert_eq!(
        data["source"],
        json!({"format": "kicad_pcb", "files": ["leds.kicad_pcb"]})
    );
    let refs: Vec<&str> = data["leds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["ref"].as_str().unwrap())
        .collect();
    assert_eq!(
        refs,
        ["D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "U3", "U2"]
    );
    let expect = |reference: &str, want: Value| {
        assert_eq!(channel(led(&data, reference), 0), want, "{reference}");
    };
    expect("D1", json!(["red", "low", "/LED1", "+3V3", 330.0, ["R1"]]));
    expect(
        "D2",
        json!(["green", "high", "/LED2", null, 1000.0, ["R2"]]),
    );
    expect(
        "D3",
        json!(["unknown", "always", null, "+5V", 4700.0, ["R3"]]),
    );
    expect(
        "D4",
        json!(["blue", "high", "/CTRL", "+5V", 220.0, ["R4", "Q1", "R5"]]),
    );
    expect("D5", json!(["red", "unknown", null, "+3V3", 330.0, ["R7"]]));
    expect("D6", json!(["unknown", "low", "/LED6", "+3V3", null, []]));
    expect("D7", json!(["red", "low", "/R", "+3V3", 330.0, ["R8"]]));
    assert_eq!(
        channel(led(&data, "D7"), 1),
        json!(["green", "low", "/G", "+3V3", 470.0, ["R9"]])
    );
    expect(
        "D8",
        json!(["yellow", "low", "/LED8", "+3V3", 330.0, ["R10"]]),
    );
    assert_eq!(led(&data, "D9")["channels"][0]["lit_when"], "unknown");

    let d1 = led(&data, "D1");
    assert_eq!(d1["body"], "D1");
    assert_eq!(d1["label"], "PWR");
    assert_eq!(d1["type"], "red-0603");
    assert_eq!(d1["side"], "top");
    assert_eq!(
        d1["channels"][0]["from"],
        json!({"color": "layout", "circuit": "layout", "series_ohm": "layout"})
    );
    // The README's heights are for the 0.45 mm body we drew before; the LED is 0.7 mm high now,
    // so its light is 0.25 mm farther from the board on both faces.
    at(d1, [110.0, -110.0, 2.295]);
    let d8 = led(&data, "D8");
    assert_eq!(d8["side"], "bottom");
    at(d8, [140.0, -118.0, -0.785]);
    assert_eq!(
        data["led_types"]["red-0603"],
        json!({
            "package": "0603",
            "lens": "unknown",
            "off": {"color": "#efe8b8", "opacity": 1.0},
            "on": {"red": {"color": "#ff2a1a", "strength": 1}},
        })
    );
    assert_eq!(data["led_types"]["unknown-0603"]["on"], json!({}));

    for (reference, input, output, index) in [
        ("U2", json!("/DATA"), json!("CHAIN"), 1),
        ("U3", json!("CHAIN"), json!(null), 2),
    ] {
        let part = led(&data, reference);
        assert_eq!(part["protocol"], "ws2812");
        assert_eq!(
            part["chain"],
            json!({"data_in_net": input, "data_out_net": output, "index": index})
        );
        assert_eq!(
            channel(part, 2),
            json!(["blue", "unknown", null, "+5V", null, []])
        );
    }
}

#[test]
fn eagle_leds_have_the_answers_of_the_readme() {
    let data = of("eagle-leds.brd");
    assert_eq!(data["leds"].as_array().unwrap().len(), 4);
    let expect = |reference: &str, want: Value| {
        assert_eq!(channel(led(&data, reference), 0), want, "{reference}");
    };
    expect("D1", json!(["red", "low", "LED1", "+3V3", 330.0, ["R1"]]));
    expect("D2", json!(["green", "high", "LED2", null, 1000.0, ["R2"]]));
    expect("D3", json!(["unknown", "always", null, "+3V3", null, []]));
    expect("D4", json!(["red", "unknown", null, "+3V3", 220.0, ["R4"]]));
    assert_eq!(led(&data, "D3")["side"], "bottom");
}

#[test]
fn an_eagle_schematic_beside_the_board_names_the_pins() {
    let data = of("eagle-sch.brd");
    assert_eq!(data["connectors"][0]["ref"], "J1");
    assert_eq!(
        data["source"]["files"],
        json!(["eagle-sch.brd", "eagle-sch.sch"])
    );
    let d1 = led(&data, "D1");
    assert_eq!(
        channel(d1, 0),
        json!(["red", "high", "CTRL", "+3V3", 330.0, ["R1", "Q1", "R2"]])
    );
    assert_eq!(d1["channels"][0]["from"]["circuit"], "schematic");
    assert_eq!(d1["channels"][0]["from"]["color"], "layout");
    let d2 = led(&data, "D2");
    assert_eq!(
        channel(d2, 0),
        json!(["green", "high", "LED2", null, null, []])
    );
    assert_eq!(d2["channels"][0]["from"]["color"], "schematic");

    // Without the schematic, the numbers of the pads prove nothing.
    let path = board("eagle-sch.brd");
    let bytes = std::fs::read(&path).unwrap();
    let alone = data_of_alone(&bytes);
    assert_eq!(led(&alone, "D1")["channels"][0]["lit_when"], "unknown");
}

#[test]
fn a_kicad_schematic_beside_the_board_fills_in_what_the_board_leaves_out() {
    let data = of("kicad-sch.kicad_pcb");
    assert_eq!(
        data["source"]["files"],
        json!(["kicad-sch.kicad_pcb", "kicad-sch.kicad_sch"])
    );
    let d1 = led(&data, "D1");
    assert_eq!(
        channel(d1, 0),
        json!(["green", "low", "/SIG", "MAIN", 330.0, ["R1"]])
    );
    assert_eq!(
        d1["channels"][0]["from"],
        json!({"color": "schematic", "circuit": "schematic", "series_ohm": "schematic"})
    );
}

fn data_of_alone(bytes: &[u8]) -> Value {
    data(&read(Path::new("alone.brd"), bytes, Bodies::default())).unwrap()
}

#[test]
fn a_board_without_leds_gets_nothing() {
    let path = board("no-leds.kicad_pcb");
    let package = read(&path, &std::fs::read(&path).unwrap(), Bodies::default());
    assert!(data(&package).is_none());
    assert!(package.manifest.get("board_data").is_none());
    assert!(!package.manifest.to_string().contains("Board data"));
}

#[test]
fn without_bodies_there_is_no_body_and_no_place() {
    let path = board("leds.kicad_pcb");
    let package = read(&path, &std::fs::read(&path).unwrap(), Bodies::None);
    let data = data(&package).unwrap();
    assert_eq!(led(&data, "D1")["body"], Value::Null);
    assert_eq!(led(&data, "D1")["at"], Value::Null);
    assert!(package.manifest["notes"]
        .to_string()
        .contains("--bodies none"));
}

#[test]
fn convert_writes_the_file_beside_its_output() {
    let folder = std::env::temp_dir().join(format!("board-data-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let words = [
        board("leds.kicad_pcb"),
        folder.join("out.kicad_pcb"),
        folder.join("out.board-data.json"),
    ];
    let request = convert::Request {
        input: words[0].clone(),
        target: Target::Kicad,
        out: words[1].clone(),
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
    };
    let outcome = convert::run(&request);
    assert!(outcome.written.unwrap().contains(&words[2]));
    let data: Value = serde_json::from_slice(&std::fs::read(&words[2]).unwrap()).unwrap();
    assert_eq!(led(&data, "D1")["body"], "D1");
    at(led(&data, "D1"), [110.0, -110.0, 2.295]);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn convert_keeps_the_same_data_file_and_refuses_a_different_one() {
    let folder = std::env::temp_dir().join(format!("board-data-kept-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let data = folder.join("out.board-data.json");
    let request = |target, name: &str| convert::Request {
        input: board("leds.kicad_pcb"),
        target,
        out: folder.join(name),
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
        heatsink_map: None,
        layer_map: Default::default(),
    };
    let first = convert::run(&request(Target::Kicad, "out.kicad_pcb"));
    assert!(first.written.unwrap().contains(&data));
    let held = std::fs::read(&data).unwrap();

    // The same board to another target gives the same bytes, so the file is no obstacle.
    let second = convert::run(&request(Target::Tscircuit, "out.circuit.json"));
    assert!(!second.written.unwrap().contains(&data));
    assert_eq!(std::fs::read(&data).unwrap(), held);

    std::fs::write(&data, b"mine\n").unwrap();
    let third = convert::run(&request(Target::Neutral, "out.json"));
    let why = third.written.unwrap_err();
    assert!(
        why.contains("out.board-data.json") && why.contains("--force"),
        "{why}"
    );
    assert_eq!(std::fs::read(&data).unwrap(), b"mine\n");
    assert!(!folder.join("out.json").exists());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_net_with_very_many_leds_and_resistors_is_bounded() {
    let mut text = String::from(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         (gr_rect (start 0 0) (end 500 500) (stroke (width 0.05) (type solid)) (fill no) \
         (layer \"Edge.Cuts\"))\n",
    );
    for i in 0..1500 {
        for (reference, name, x) in [("D", "LED:LED_0603", 1), ("R", "R:R_0603", 4)] {
            text.push_str(&format!(
                "(footprint \"{name}\" (layer \"F.Cu\") (at {x} {y}) \
                 (property \"Reference\" \"{reference}{i}\") (property \"Value\" \"1k\")\n\
                 (pad \"1\" smd rect (at -0.8 0) (size 0.9 0.95) (layers \"F.Cu\") (net \"BUS\"))\n\
                 (pad \"2\" smd rect (at 0.8 0) (size 0.9 0.95) (layers \"F.Cu\") (net \"N{i}\")))\n",
                y = f64::from(i) * 0.3,
            ));
        }
    }
    text.push(')');
    let package = read(Path::new("big.kicad_pcb"), text.as_bytes(), Bodies::None);
    let data = data(&package).unwrap();
    assert_eq!(data["leds"].as_array().unwrap().len(), 1500);
    assert_eq!(data["leds"][7]["channels"][0]["lit_when"], "unknown");
}
