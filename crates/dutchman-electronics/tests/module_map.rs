//! `--module-map`: the sockets and plugs in the board data file. The README.txt in
//! `tests/boards/modules` lists the numbers.
#![cfg(all(feature = "kicad", feature = "eagle"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::Command;

use dutchman_electronics::convert::{self, Target};
use dutchman_electronics::module_map::ModuleMap;
use dutchman_electronics::package::{self, Bodies, Selection};
use serde_json::{json, Value};

/// The positions of the interface in the order of the README.
const NAMES: [&str; 16] = [
    "EN", "MS1", "MS2", "MS3", "RST", "SLP", "STEP", "DIR", "VM", "GND", "2B", "2A", "1A", "1B",
    "VDD", "GND2",
];

fn board(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/modules")
        .join(name)
}

fn text(name: &str) -> String {
    std::fs::read_to_string(board(name)).unwrap()
}

/// A folder of the test's own with the interface file and a table.
struct Table(PathBuf);

impl Table {
    fn new(test: &str, rows: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("modules-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy(board("grid.json"), folder.join("grid.json")).unwrap();
        std::fs::write(folder.join("table.csv"), rows).unwrap();
        Table(folder)
    }

    fn path(&self) -> PathBuf {
        self.0.join("table.csv")
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The board data and the notes of a board that has the name of one of ours.
fn read(name: &str, input: &str, table: Option<&Path>) -> (Option<Value>, String) {
    let map = table.map(|path| ModuleMap::read(path).unwrap());
    let package = package::build_selected(
        &board(name),
        input.as_bytes(),
        &[],
        &[],
        &Selection {
            bodies: Bodies::None,
            module_map: map.as_ref(),
            ..Selection::default()
        },
    )
    .unwrap();
    let file = package.files.iter().find(|(n, _)| n == "board-data.json");
    let data = file.map(|(_, bytes)| serde_json::from_slice(bytes).unwrap());
    (data, package.manifest["notes"].to_string())
}

fn of(name: &str) -> (Value, String) {
    let (data, notes) = read(name, &text(name), Some(&board("modules.csv")));
    (data.unwrap(), notes)
}

fn near(value: &Value, wanted: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - wanted).abs() < 0.001)
}

/// What the README says about position `k`: the pad's part and number, its net, and its place.
type Expected = (String, String, Option<String>, [f64; 3]);

fn check_pins(entry: &Value, expected: impl Fn(usize) -> Expected) {
    let pins = entry["pins"].as_array().unwrap();
    assert_eq!(pins.len(), NAMES.len());
    for (k, name) in NAMES.iter().enumerate() {
        let pin = pins.iter().find(|p| p["position"] == *name).unwrap();
        let (reference, number, net, at) = expected(k);
        assert_eq!(pin["pad"], json!({"ref": reference, "number": number}));
        assert_eq!(pin["net"], json!(net), "{pin}");
        for (axis, wanted) in at.into_iter().enumerate() {
            assert!(near(&pin["at"][axis], wanted), "{pin}: {at:?}");
        }
    }
}

/// The row of position `k`, 0 or 1, and its place in the row.
fn row(k: usize) -> (usize, f64) {
    (k / 8, (k % 8) as f64 * 2.54)
}

#[test]
fn a_kicad_carrier_has_three_sockets_on_two_faces() {
    let (data, notes) = of("carrier.kicad_pcb");
    assert_eq!(data["thickness"], 1.6);
    assert_eq!(data["plugs"], json!([]));
    let sockets = data["sockets"].as_array().unwrap();
    let names: Vec<&Value> = sockets.iter().map(|s| &s["ref"]).collect();
    assert_eq!(names, ["J1+J2", "J3+J4", "J5"]);
    let sides: Vec<&Value> = sockets.iter().map(|s| &s["side"]).collect();
    assert_eq!(sides, ["top", "top", "bottom"]);
    for socket in sockets {
        assert_eq!(socket["interface"], "GRID16");
        assert!(socket["seat_z"].is_null());
    }

    check_pins(&sockets[0], |k| {
        let (side, along) = row(k);
        (
            ["J1", "J2"][side].into(),
            (k % 8 + 1).to_string(),
            (k < 15).then(|| format!("XA{}", k + 1)),
            [120.0 + along, [-130.0, -117.3][side], 1.51],
        )
    });
    assert_eq!(sockets[0]["label"], "X-AXIS");
    assert_eq!(
        sockets[0]["from"],
        json!({
            "interface": "map", "side": "layout", "position": "map", "name": null,
            "net": "layout", "at": "layout", "label": "layout", "seat_z": null
        })
    );

    check_pins(&sockets[1], |k| {
        let (side, along) = row(k);
        let number = if side == 0 { k + 1 } else { 16 - k };
        (
            ["J3", "J4"][side].into(),
            number.to_string(),
            Some(format!("XB{}", k + 1)),
            [[170.0, 157.3][side], -140.0 + along, 1.51],
        )
    });
    assert!(sockets[1]["label"].is_null());

    check_pins(&sockets[2], |k| {
        let (side, along) = row(k);
        (
            "J5".into(),
            (k + 1).to_string(),
            Some(format!("XC{}", k + 1)),
            [[195.0, 182.3][side], -110.0 - along, 0.0],
        )
    });
    // The board calls the pin on EN something else. That is told, and joins nothing.
    let pins = sockets[2]["pins"].as_array().unwrap();
    let en = pins.iter().find(|p| p["position"] == "EN").unwrap();
    assert_eq!(en["name"], "ENABLE");
    assert_eq!(sockets[2]["from"]["name"], "layout");
    assert!(
        notes.contains("pads without a number take no part in a socket or plug: J5"),
        "{notes}"
    );
    assert!(notes.contains("that we do not use: source"), "{notes}");
}

#[test]
fn a_modules_pins_may_stick_out_of_either_face() {
    let (down, _) = of("module-down.kicad_pcb");
    assert_eq!(down["thickness"], 1.0);
    assert_eq!(down["sockets"], json!([]));
    let plug = &down["plugs"][0];
    assert_eq!(plug["side"], "bottom");
    assert!(plug["shoulder"].is_null() && plug.get("ref").is_none());
    check_pins(plug, |k| {
        let (side, along) = row(k);
        (
            "J1".into(),
            (16 - k).to_string(),
            Some(format!("M{}", k + 1)),
            [[105.0, 117.7][side], -102.5 - along, 0.0],
        )
    });

    let (up, _) = of("module-up.kicad_pcb");
    let plugs = up["plugs"].as_array().unwrap();
    assert_eq!(plugs.len(), 1);
    assert_eq!(plugs[0]["side"], "top");
    check_pins(&plugs[0], |k| {
        let (side, along) = row(k);
        (
            ["J1", "J2"][side].into(),
            (k % 8 + 1).to_string(),
            Some(format!("M{}", k + 1)),
            [[117.7, 105.0][side], -102.5 - along, 0.91],
        )
    });
}

#[test]
fn an_eagle_carrier_has_the_same_answers() {
    let (data, _) = of("carrier-eagle.brd");
    assert!(near(&data["thickness"], 1.57));
    let sockets = data["sockets"].as_array().unwrap();
    assert_eq!(sockets.len(), 2);
    check_pins(&sockets[0], |k| {
        let (side, along) = row(k);
        (
            ["X1", "X2"][side].into(),
            (k % 8 + 1).to_string(),
            Some(format!("XA{}", k + 1)),
            [10.0 + along, [10.0, 22.7][side], 1.57],
        )
    });
    assert_eq!(sockets[0]["label"], "DRIVER");
    assert_eq!(sockets[1]["side"], "bottom");
    check_pins(&sockets[1], |k| {
        let (side, along) = row(k);
        (
            "X3".into(),
            format!("P${}", k + 1),
            Some(format!("XC{}", k + 1)),
            [[60.0, 47.3][side], 30.0 - along, 0.0],
        )
    });
}

#[test]
fn the_other_face_is_a_mirror_image_and_is_refused() {
    let table = Table::new(
        "side",
        "reference,kind,interface,anchor,side\nJ1,plug,grid.json,16=EN,top\n",
    );
    let input = text("module-down.kicad_pcb");
    let (data, notes) = read("module-down.kicad_pcb", &input, Some(&table.path()));
    assert_eq!(data.unwrap()["plugs"], json!([]));
    assert!(
        notes.contains("no plug is written, since the pads fit the positions of GRID16, but not"),
        "{notes}"
    );
}

#[test]
fn a_grid_without_a_right_anchor_is_no_socket() {
    let input = text("module-down.kicad_pcb");
    for (test, anchor, why) in [
        (
            "none",
            "",
            "in more than one way, and the module map gives no anchor: J1",
        ),
        (
            "wrong",
            "15=EN",
            "but not with the anchor in the module map: J1",
        ),
        (
            "missing",
            "17=EN",
            "the anchor on line 2 of the module map names no pad here: J1",
        ),
    ] {
        let rows = format!("reference,kind,interface,anchor\nJ1,plug,grid.json,{anchor}\n");
        let table = Table::new(test, &rows);
        let (data, notes) = read("module-down.kicad_pcb", &input, Some(&table.path()));
        let data = data.unwrap();
        assert_eq!((&data["plugs"], &data["sockets"]), (&json!([]), &json!([])));
        assert!(notes.contains(why), "{test}: {notes}");
    }
}

#[test]
fn a_group_has_one_side_and_each_anchor_one_pad() {
    let input = text("carrier.kicad_pcb");
    for (test, rows, why) in [
        (
            "sides",
            "J1,socket,grid.json,A,,\nJ2,socket,grid.json,A,,bottom\n",
            "the parts of one group are on different sides: J1 and J2",
        ),
        (
            "pads",
            "J1,socket,grid.json,A,,\nJ*,socket,grid.json,A,1=EN,top\n",
            "the anchor on line 3 of the module map names more than one pad here",
        ),
    ] {
        let rows = format!("reference,kind,interface,group,anchor,side\n{rows}");
        let table = Table::new(test, &rows);
        let (data, notes) = read("carrier.kicad_pcb", &input, Some(&table.path()));
        assert_eq!(data.unwrap()["sockets"], json!([]));
        assert!(notes.contains(why), "{test}: {notes}");
    }
}

#[test]
fn a_missing_pad_is_told_and_an_extra_one_is_refused() {
    let table = board("modules.csv");
    let whole = text("carrier.kicad_pcb");
    let j5 = |data: Option<Value>| {
        let data = data.unwrap();
        let sockets = data["sockets"].as_array().unwrap().clone();
        sockets.into_iter().find(|s| s["ref"] == "J5")
    };
    // Pads that lose their numbers take no part.
    let fewer = whole
        .replace("(pad \"16\"", "(pad \"\"")
        .replace("(pad \"9\"", "(pad \"\"");
    let (data, notes) = read("carrier.kicad_pcb", &fewer, Some(&table));
    assert_eq!(j5(data).unwrap()["pins"].as_array().unwrap().len(), 14);
    assert!(
        notes.contains("2 position(s) of GRID16 have no pad here (GND2 and VM): J5"),
        "{notes}"
    );

    // The pad without a number is on no position.
    let extra = whole.replace("(pad \"\"", "(pad \"17\"");
    let (data, notes) = read("carrier.kicad_pcb", &extra, Some(&table));
    assert_eq!(j5(data), None);
    assert!(
        notes.contains("GRID16 has 16 positions, fewer than the pads here: J5"),
        "{notes}"
    );
    let astray = extra.replace("(pad \"16\"", "(pad \"\"");
    let (data, notes) = read("carrier.kicad_pcb", &astray, Some(&table));
    assert_eq!(j5(data), None);
    assert!(
        notes.contains("do not all lie on positions of GRID16"),
        "{notes}"
    );
}

#[test]
fn pads_that_share_a_number_are_told() {
    let table = board("modules.csv");
    // Pad 16 calls itself 15 too, and a second pad 1 lies on the first.
    let input = text("carrier.kicad_pcb")
        .replace("(pad \"16\"", "(pad \"15\"")
        .replace(
            "(pad \"\" thru_hole circle (at -6.35 20)",
            "(pad \"1\" thru_hole circle (at 0 0)",
        );
    let (data, notes) = read("carrier.kicad_pcb", &input, Some(&table));
    let data = data.unwrap();
    let pins = data["sockets"][2]["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 16);
    let at = |name: &str| pins.iter().find(|p| p["position"] == name).unwrap();
    for (name, net) in [("VDD", "XC15"), ("GND2", "XC16")] {
        assert_eq!(at(name)["pad"]["number"], "15");
        assert_eq!(at(name)["net"], net);
    }
    // One of the two pads 1 has no net, so neither net is taken.
    assert!(at("EN")["net"].is_null());
    for why in [
        "several pads share a number, and each needs a position of its own: J5",
        "pads of one number at the same place count as one pad: J5",
        "such pads are on different nets, so none is given: J5",
    ] {
        assert!(notes.contains(why), "{notes}");
    }
}

#[test]
fn a_thickness_that_the_file_does_not_state_is_null() {
    let table = board("modules.csv");
    let input = text("module-down.kicad_pcb").replace("(general (thickness 1))", "");
    let (data, _) = read("module-down.kicad_pcb", &input, Some(&table));
    let data = data.unwrap();
    assert!(data["thickness"].is_null() && data.get("thickness").is_some());
    let input = text("carrier-eagle.brd").replace("mtIsolate", "other");
    let (data, _) = read("carrier-eagle.brd", &input, Some(&table));
    assert!(data.unwrap()["thickness"].is_null());
}

#[test]
fn without_the_option_nothing_changes() {
    // A board with connectors has a file either way; ours without the option have none.
    let ports = board("../connectors/ports.kicad_pcb");
    let ports = ports.to_str().unwrap();
    for (name, file) in [
        (ports, true),
        ("carrier.kicad_pcb", false),
        ("module-up.kicad_pcb", false),
        ("carrier-eagle.brd", false),
    ] {
        let (mut with, _) = of(name);
        let (without, notes) = read(name, &text(name), None);
        assert!(!notes.contains("module map"), "{notes}");
        assert_eq!(without.is_some(), file, "{name}");
        for field in ["thickness", "sockets", "plugs"] {
            assert!(with.as_object_mut().unwrap().remove(field).is_some());
        }
        if let Some(data) = without {
            assert_eq!(data, with);
        } else {
            assert_eq!(
                (&with["leds"], &with["connectors"]),
                (&json!([]), &json!([]))
            );
        }
    }
}

#[test]
fn a_board_that_no_row_names_has_empty_lists() {
    let table = Table::new("other", "reference,kind,interface\nQ*,socket,grid.json\n");
    let input = text("carrier.kicad_pcb");
    let (data, notes) = read("carrier.kicad_pcb", &input, Some(&table.path()));
    let data = data.unwrap();
    assert_eq!((&data["plugs"], &data["sockets"]), (&json!([]), &json!([])));
    assert_eq!(data["thickness"], 1.6);
    assert!(
        notes.contains("No row of the user's module map matches"),
        "{notes}"
    );
}

#[test]
fn convert_writes_the_same_sections_and_never_over_the_table() {
    let table = Table::new("convert", &text("modules.csv"));
    let request = |target, out: &str| convert::Request {
        input: board("carrier.kicad_pcb"),
        target,
        out: table.0.join(out),
        notes: false,
        strict: false,
        force: true,
        board: None,
        project: None,
        entry: None,
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        heatsink_map: None,
        layer_map: Default::default(),
        module_map: Some(table.path()),
    };
    let done = convert::run(&request(Target::Kicad, "new.kicad_pcb"));
    let path = table.0.join("new.board-data.json");
    assert!(done.written.unwrap().contains(&path));
    let converted: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let (data, _) = of("carrier.kicad_pcb");
    for field in ["thickness", "sockets", "plugs"] {
        assert_eq!(converted[field], data[field], "{field}");
    }
    for name in ["grid.json", "table.csv"] {
        let why = convert::run(&request(Target::Neutral, name)).written;
        let why = why.unwrap_err();
        assert!(why.contains("a file this conversion reads"), "{why}");
    }
}

#[test]
fn the_program_names_the_line_of_a_wrong_table() {
    let run = |table: &Path, out: &Path| {
        Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
            .args(["read", "--bodies", "none", "--module-map"])
            .arg(table)
            .arg("--out")
            .arg(out)
            .arg(board("carrier.kicad_pcb"))
            .output()
            .unwrap()
    };
    let table = Table::new(
        "wrong",
        "reference,kind,interface\nJ5,socket,grid.json\nJ1,hole,grid.json\n",
    );
    let out = table.0.join("package");
    let refused = run(&table.path(), &out);
    assert!(!refused.status.success() && !out.exists());
    let said = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(said.contains("line 3: kind is \"hole\""), "{said}");

    std::fs::write(
        table.path(),
        "reference,kind,interface\nJ5,socket,grid.json\n",
    )
    .unwrap();
    std::fs::write(table.0.join("grid.json"), "{\"interface\": \"X\"}").unwrap();
    let refused = run(&table.path(), &out);
    let said = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(
        said.contains("line 2: interface grid.json: its \"units\" is not \"mm\""),
        "{said}"
    );

    let good = run(&board("modules.csv"), &out);
    assert!(good.status.success());
    let bytes = std::fs::read(out.join("board-data.json")).unwrap();
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(data["sockets"].as_array().unwrap().len(), 3);
}

#[test]
#[cfg(feature = "easyeda")]
fn other_formats_get_a_note_and_no_section() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/board-data/formats/outline.json");
    let input = std::fs::read_to_string(&path).unwrap();
    let (data, notes) = read(path.to_str().unwrap(), &input, Some(&board("modules.csv")));
    assert!(
        notes.contains("The user's module map is not used"),
        "{notes}"
    );
    assert!(data.is_none_or(|data| data.get("sockets").is_none()));
}
