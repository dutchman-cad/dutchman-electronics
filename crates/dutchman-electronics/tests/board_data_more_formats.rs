//! Connectors, controls, sockets, plugs, the thickness, and heat sink surfaces in the board data
//! of the formats besides KiCad and Eagle. The numbers are those of
//! `tests/boards/board-data/parts/README.txt`, and for Altium those of the README.txt in
//! `crates/altium-pcbdoc/tests/boards`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::fs;
use std::path::{Path, PathBuf};

use dutchman_electronics::heatsink_map::HeatsinkMap;
use dutchman_electronics::module_map::ModuleMap;
use dutchman_electronics::package::{self, Selection};
use serde_json::{json, Value};

fn part_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/board-data/parts")
        .join(name)
}

/// A board's file or folder, with the bytes that a file has.
type Input = (PathBuf, Vec<u8>);

fn single(name: &str) -> Input {
    let path = part_file(name);
    let bytes = fs::read(&path).unwrap();
    (path, bytes)
}

/// The board data, and the notes of the package. `modules` and `heat` are tables of ours.
fn read(input: &Input, modules: Option<&str>, heat: Option<&str>) -> (Option<Value>, String) {
    let modules = modules.map(|name| ModuleMap::read(&part_file(name)).unwrap());
    let heat = heat.map(|name| HeatsinkMap::read(&part_file(name)).unwrap());
    let package = package::build_selected(
        &input.0,
        &input.1,
        &[],
        &[],
        &Selection {
            altium_board_data: true,
            module_map: modules.as_ref(),
            heatsink_map: heat.as_ref(),
            ..Selection::default()
        },
    )
    .unwrap();
    let file = package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json");
    let data = file.map(|(_, bytes)| serde_json::from_slice(bytes).unwrap());
    (data, package.manifest["notes"].to_string())
}

fn near(got: &Value, want: &[f64], by: f64) {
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

/// The entry of a part, which has to be the only one of its list with that reference.
fn only<'a>(data: &'a Value, list: &str, reference: &str) -> &'a Value {
    let mut found = data[list]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["ref"] == reference);
    let first = found.next().unwrap();
    assert!(found.next().is_none());
    first
}

fn count(data: &Value, list: &str) -> usize {
    data[list].as_array().unwrap().len()
}

/// What a file of the shared board says apart from what all of them say.
struct Format {
    id: &'static str,
    load: fn() -> Input,
    /// The heights of the board's top and of the pads on it.
    top: f64,
    pad: f64,
    thickness: Option<f64>,
    /// Where the jumper's drawn state comes from.
    state_from: &'static str,
}

const FORMAT: Format = Format {
    id: "",
    load: || (PathBuf::new(), Vec::new()),
    top: 1.6,
    pad: 1.635,
    thickness: Some(1.6),
    state_from: "layout",
};
const IPC2581: Format = Format {
    id: "ipc2581",
    load: || single("parts.xml"),
    top: 1.51,
    pad: 1.545,
    state_from: "parts list",
    ..FORMAT
};
const ODBPP: Format = Format {
    id: "odbpp",
    load: || (part_file("odbpp"), Vec::new()),
    top: 1.51,
    pad: 1.545,
    ..FORMAT
};
const GENCAD: Format = Format {
    id: "gencad",
    load: || single("parts.cad"),
    top: 1.51,
    pad: 1.545,
    thickness: None,
    ..FORMAT
};
const LIBREPCB: Format = Format {
    id: "librepcb",
    load: || (part_file("librepcb"), Vec::new()),
    ..FORMAT
};
const FRITZING: Format = Format {
    id: "fritzing",
    load: sketch,
    thickness: None,
    ..FORMAT
};
const TSCIRCUIT: Format = Format {
    id: "tscircuit_circuit_json",
    load: || single("parts.circuit.json"),
    ..FORMAT
};

impl Format {
    fn data(&self) -> Value {
        let data = read(&(self.load)(), None, None).0.unwrap();
        assert_eq!(data["source"]["format"], self.id);
        data
    }

    fn connector(&self) {
        let data = self.data();
        assert_eq!(count(&data, "connectors"), 1);
        let j1 = only(&data, "connectors", "J1");
        near(&j1["at"], &[5.0, 15.0, self.top], 0.001);
        assert_eq!(j1["side"], "top");
        let pins = j1["pins"].as_array().unwrap();
        assert_eq!(pins.len(), 3);
        for (pin, (number, net, y)) in
            pins.iter()
                .zip([("1", "VIN", 17.54), ("2", "SIG", 15.0), ("3", "GND", 12.46)])
        {
            assert_eq!(pin["number"], number);
            assert_eq!(pin["net"], net);
            assert!(pin["name"].is_null(), "{pin}");
            near(&pin["at"], &[5.0, y, self.top], 0.001);
        }
    }

    fn test_points(&self) {
        let data = self.data();
        assert_eq!(count(&data, "test_points"), 2);
        let from = json!({"part": "layout", "net": "layout", "at": "layout"});
        for (reference, net, side, at) in [
            ("TP1", "SIG", "top", [15.0, 25.0, self.pad]),
            ("TP2", "GND", "bottom", [45.0, 5.0, -0.035]),
        ] {
            let point = only(&data, "test_points", reference);
            assert_eq!(point["copper"], "1");
            assert_eq!(point["net"], net);
            assert_eq!(point["side"], side);
            assert_eq!(point["from"], from);
            near(&point["at"], &at, 0.001);
        }
    }

    fn button(&self) {
        let data = self.data();
        assert_eq!(count(&data, "buttons"), 1);
        let button = only(&data, "buttons", "BTN1");
        assert_eq!(
            button["pins"],
            json!([{"pin": "1", "net": "SIG"}, {"pin": "2", "net": "GND"}])
        );
        assert_eq!(button["closes"], json!(["1", "2"]));
        assert_eq!(
            button["from"],
            json!({"part": "layout", "pins": "layout", "closes": "layout"})
        );
    }

    fn jumper(&self) {
        let data = self.data();
        assert_eq!(count(&data, "jumpers"), 1);
        let jumper = only(&data, "jumpers", "JP1");
        assert_eq!(
            jumper["pins"],
            json!([{"pin": "1", "net": "VIN"}, {"pin": "2", "net": "SIG"},
                   {"pin": "3", "net": "GND"}])
        );
        assert_eq!(jumper["kind"], "solder");
        assert_eq!(jumper["positions"], json!([["1", "2"], ["2", "3"]]));
        assert_eq!(jumper["state"], "open");
        assert_eq!(
            jumper["from"],
            json!({"part": "layout", "pins": "layout", "kind": "layout", "positions": "layout",
                   "state": self.state_from})
        );
    }

    fn check_thickness(&self, data: &Value) {
        assert!(data.get("thickness").is_some());
        match self.thickness {
            Some(wanted) => near(&json!([data["thickness"]]), &[wanted], 0.001),
            None => assert!(data["thickness"].is_null(), "{}", data["thickness"]),
        }
    }

    fn check_pins(entry: &Value, z: f64) {
        assert_eq!(entry["interface"], "PINS3");
        let pins = entry["pins"].as_array().unwrap();
        assert_eq!(pins.len(), 3);
        for (position, number, net, y) in [
            ("A", "1", "VIN", 17.54),
            ("B", "2", "SIG", 15.0),
            ("C", "3", "GND", 12.46),
        ] {
            let pin = pins.iter().find(|p| p["position"] == position).unwrap();
            assert_eq!(pin["pad"], json!({"ref": "J1", "number": number}));
            assert_eq!(pin["net"], net);
            near(&pin["at"], &[5.0, y, z], 0.001);
        }
    }

    fn socket(&self) {
        let data = read(&(self.load)(), Some("socket.csv"), None).0.unwrap();
        self.check_thickness(&data);
        assert_eq!(data["plugs"], json!([]));
        assert_eq!(count(&data, "sockets"), 1);
        let socket = only(&data, "sockets", "J1");
        assert_eq!(socket["side"], "top");
        Self::check_pins(socket, self.top);
    }

    fn plug(&self) {
        let data = read(&(self.load)(), Some("plug.csv"), None).0.unwrap();
        self.check_thickness(&data);
        assert_eq!(data["sockets"], json!([]));
        assert_eq!(count(&data, "plugs"), 1);
        // The pins of a header on top stick out below the board.
        assert_eq!(data["plugs"][0]["side"], "bottom");
        Self::check_pins(&data["plugs"][0], 0.0);
    }

    /// A connector's reference or a connector's footprint alone proves nothing, and nothing is
    /// written about sockets or surfaces without a table.
    fn near_misses(&self) {
        let data = self.data();
        let text = data.to_string();
        assert!(
            !text.contains("\"J9\"") && !text.contains("\"R9\""),
            "{text}"
        );
        for section in ["thickness", "sockets", "plugs", "surfaces"] {
            assert!(data.get(section).is_none(), "{section}");
        }
    }

    /// The copper of the file's own pour behind U1.
    fn poured_surface(&self) {
        let (data, _) = read(&(self.load)(), None, Some("heat.csv"));
        let data = data.unwrap();
        assert_eq!(count(&data, "surfaces"), 1);
        let surface = only(&data, "surfaces", "U1");
        assert_eq!(surface["kind"], "copper");
        assert_eq!(surface["chip"], "U1");
        assert_eq!(surface["net"], "HEAT");
        near(&surface["at"], &[25.0, 12.0, -0.035], 0.001);
        near(&surface["size"], &[12.0, 8.0], 0.001);
        near(&surface["normal"], &[0.0, 0.0, -1.0], 0.0);
        assert_eq!(surface["bare"], false);
        assert_eq!(surface["beside"], json!(["GND"]));
        assert_eq!(surface["from"]["beside"], "layout");
    }

    /// Without pours that name their nets the list is left out, and a note says so.
    fn no_surfaces(&self) {
        let (data, notes) = read(&(self.load)(), None, Some("heat.csv"));
        assert!(data.unwrap().get("surfaces").is_none());
        assert!(
            notes.contains("The user's heat sink map is not used"),
            "{notes}"
        );
    }
}

/// The tests that a format has, each under the format's own name.
macro_rules! tests {
    ($($name:ident: $format:ident: $($test:ident)+;)+) => {
        $(mod $name {
            $(#[test]
            fn $test() {
                super::$format.$test();
            })+
        })+
    };
}

tests! {
    ipc2581: IPC2581: connector test_points button jumper socket plug near_misses poured_surface;
    odbpp: ODBPP: connector test_points button jumper socket plug near_misses poured_surface;
    gencad: GENCAD: connector test_points button jumper socket plug near_misses no_surfaces;
    librepcb: LIBREPCB: connector test_points button jumper socket plug near_misses;
    fritzing: FRITZING: connector test_points button jumper socket plug near_misses no_surfaces;
    tscircuit: TSCIRCUIT: connector test_points button jumper socket plug near_misses poured_surface;
}

// LibrePCB: the copper of a plane is never in the file.

/// The rectangle in a trace 4 wide with round ends at (24, 12) and (26, 12).
#[test]
fn librepcb_heat_goes_to_a_trace_and_the_plane_around_it_stays_open() {
    let (data, notes) = read(&(LIBREPCB.load)(), None, Some("heat.csv"));
    let data = data.unwrap();
    let surface = only(&data, "surfaces", "U1");
    assert_eq!(surface["net"], "HEAT");
    near(&surface["at"], &[25.0, 12.0, -0.035], 0.05);
    near(&surface["size"], &[4.372, 3.22], 0.15);
    let area = surface["size"][0].as_f64().unwrap() * surface["size"][1].as_f64().unwrap();
    // The largest one has 14.08.
    assert!((13.8..14.1).contains(&area), "{area}");
    assert_eq!(surface["bare"], false);
    assert_eq!(surface["beside"], json!([]));
    assert!(surface["from"]["beside"].is_null());
    let said = "a pour whose fill is not in the file may lie beside the heat sink surface";
    assert!(notes.contains(said), "{notes}");
}

fn copy_tree(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).unwrap();
    for file in fs::read_dir(source).unwrap() {
        let file = file.unwrap();
        let to = dest.join(file.file_name());
        if file.file_type().unwrap().is_dir() {
            copy_tree(&file.path(), &to);
        } else {
            fs::copy(file.path(), to).unwrap();
        }
    }
}

#[test]
fn librepcb_plane_of_the_chips_own_net_leaves_the_surface_unknown() {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("heat-plane-{}", std::process::id()));
    copy_tree(&part_file("librepcb"), &dir);
    let path = dir.join("boards/main/board.lp");
    let board = fs::read_to_string(&path).unwrap();
    // The nets are GND and HEAT, in this order.
    let own = board.replace(
        "(net 00000000-0000-4000-8000-000900030000) (priority 0)",
        "(net 00000000-0000-4000-8000-000900040000) (priority 0)",
    );
    assert_ne!(own, board);
    fs::write(path, own).unwrap();
    let (data, notes) = read(&(dir.clone(), Vec::new()), None, Some("heat.csv"));
    fs::remove_dir_all(dir).unwrap();
    let data = data.unwrap();
    let surface = only(&data, "surfaces", "U1");
    assert_eq!(surface["net"], "HEAT");
    assert!(surface["at"].is_null() && surface["size"].is_null());
    assert!(surface["bare"].is_null());
    let said = "a pour of its net has no fill in the file";
    assert!(notes.contains(said), "{notes}");
}

// Fritzing: the sketch, its parts, and their drawings are packed in memory.

fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let low = crc & 1;
            crc >>= 1;
            if low == 1 {
                crc ^= 0xEDB8_8320;
            }
        }
    }
    !crc
}

/// A ZIP archive of files that are not compressed (APPNOTE 4.3.6).
fn stored_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::<u8>::new(), Vec::<u8>::new());
    let long = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    for (name, data) in files {
        let at = out.len();
        // The length of the name takes two bytes, and the two zeros after it are the length of
        // the extra field.
        let mut same = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        same.extend(crc32(data).to_le_bytes());
        same.extend(long(data.len()));
        same.extend(long(data.len()));
        same.extend(long(name.len()));
        out.extend(b"PK\x03\x04");
        out.extend(&same);
        out.extend(name.as_bytes());
        out.extend(data);
        list.extend(b"PK\x01\x02\x14\0");
        list.extend(&same);
        list.extend([0; 10]);
        list.extend(long(at));
        list.extend(name.as_bytes());
    }
    let start = out.len();
    let count = u8::try_from(files.len()).unwrap();
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([count, 0, count, 0]);
    out.extend(long(list.len()));
    out.extend(long(start));
    out.extend([0, 0]);
    out
}

fn sketch() -> Input {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(part_file("fritzing"))
        .unwrap()
        .map(|file| {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            (name, fs::read(file.path()).unwrap())
        })
        .collect();
    files.sort();
    (PathBuf::from("parts.fzz"), stored_zip(&files))
}

// Altium: our boards have no controls, so we give their footprints other names of the same length.

fn altium(name: &str, edits: &[(&str, &str, usize)]) -> Input {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards")
        .join(name);
    let mut bytes = fs::read(&path).unwrap();
    for (from, to, times) in edits {
        assert_eq!(from.len(), to.len());
        let places: Vec<usize> = bytes
            .windows(from.len())
            .enumerate()
            .filter(|(_, window)| *window == from.as_bytes())
            .map(|(at, _)| at)
            .collect();
        assert_eq!(places.len(), *times, "{from}");
        for at in places {
            bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
        }
    }
    (path, bytes)
}

fn dense(from: &str, to: &str, times: usize) -> Input {
    altium("dense-board.PcbDoc", &[(from, to, times)])
}

#[test]
fn altium_connectors() {
    let (data, _) = read(&dense("HDR1X4-DN", "HEADER-DN", 2), None, None);
    let data = data.unwrap();
    assert_eq!(data["source"]["format"], "altium_pcbdoc");
    assert_eq!(count(&data, "connectors"), 2);
    let j1 = only(&data, "connectors", "J1");
    near(&j1["at"], &[3.5, 15.0, 1.6], 0.001);
    assert_eq!(j1["side"], "top");
    let pins = j1["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 4);
    for (pin, (number, net, y)) in pins.iter().zip([
        ("1", "VIN", 18.81),
        ("2", "SDA", 16.27),
        ("3", "SCL", 13.73),
        ("4", "GND", 11.19),
    ]) {
        assert_eq!(pin["number"], number);
        assert_eq!(pin["net"], net);
        // The reader does not have the names of the pins.
        assert!(pin["name"].is_null());
        near(&pin["at"], &[3.5, y, 1.6], 0.001);
    }
    let j2 = only(&data, "connectors", "J2");
    near(&j2["at"], &[46.5, 15.0, 1.6], 0.001);
    let nets: Vec<&Value> = j2["pins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["net"])
        .collect();
    assert_eq!(nets, ["IN3", "IN2", "IN1", "GND"]);
}

#[test]
fn altium_buttons() {
    let (data, notes) = read(&dense("R0402-DN", "BUTTON-2", 2), None, None);
    let data = data.unwrap();
    assert_eq!(count(&data, "buttons"), 2);
    for (reference, nets) in [("R11", ["+3V3", "WP"]), ("R12", ["AIN2", "GND"])] {
        let button = only(&data, "buttons", reference);
        assert_eq!(
            button["pins"],
            json!([{"pin": "1", "net": nets[0]}, {"pin": "2", "net": nets[1]}])
        );
        // Nothing says that its contact is open until it is pressed.
        assert_eq!(button["closes"], "unknown");
        assert!(button["from"]["closes"].is_null());
    }
    assert!(notes.contains("which pins close when pressed is unknown"));
}

#[test]
fn altium_jumpers() {
    let (data, _) = read(&dense("C0402-DN", "JUMPER-2", 8), None, None);
    let data = data.unwrap();
    assert_eq!(count(&data, "jumpers"), 8);
    for number in 8..=15 {
        let jumper = only(&data, "jumpers", &format!("C{number}"));
        assert_eq!(jumper["kind"], "unknown");
        // The order of the two pads in the file is not the same on all of these parts.
        let positions = &jumper["positions"];
        assert!(
            *positions == json!([["1", "2"]]) || *positions == json!([["2", "1"]]),
            "{positions}"
        );
        assert_eq!(jumper["state"], "unknown");
        assert_eq!(jumper["pins"].as_array().unwrap().len(), 2);
    }
}

/// We take pad 2 of D1 away from its part, so that one pad is left.
#[test]
fn altium_test_points() {
    let (path, mut bytes) = dense("LED0603-DN", "TESTPOINT1", 1);
    // The part of the pad at (33.8, 25.5), by its number in the file; all ones is no part.
    assert_eq!(bytes[16018..16020], [0x1b, 0]);
    assert_eq!(bytes[16024..16028], 13_307_087_i32.to_le_bytes());
    bytes[16018..16020].copy_from_slice(&[0xff, 0xff]);
    let data = read(&(path, bytes), None, None).0.unwrap();
    assert_eq!(count(&data, "test_points"), 1);
    let point = only(&data, "test_points", "D1");
    assert_eq!(point["copper"], "1");
    assert_eq!(point["net"], "LED_K");
    assert_eq!(point["side"], "top");
    near(&point["at"], &[32.2, 25.5, 1.635], 0.001);
}

/// A test point has one place, so of two pads neither is taken.
#[test]
fn altium_test_point_with_two_pads_has_no_place() {
    let (data, notes) = read(&dense("LED0603-DN", "TESTPOINT1", 1), None, None);
    let data = data.unwrap();
    assert_eq!(count(&data, "test_points"), 1);
    let point = only(&data, "test_points", "D1");
    assert_eq!(point["side"], "top");
    assert!(point["copper"].is_null() && point["net"].is_null() && point["at"].is_null());
    assert!(notes.contains("the test point's net or position is unknown"));
}

#[test]
fn altium_socket_and_thickness() {
    let input = altium("dense-board.PcbDoc", &[]);
    let data = read(&input, Some("socket4.csv"), None).0.unwrap();
    near(&json!([data["thickness"]]), &[1.6], 0.001);
    assert_eq!(data["plugs"], json!([]));
    let socket = only(&data, "sockets", "J1");
    assert_eq!(socket["interface"], "PINS4");
    assert_eq!(socket["side"], "top");
    let pins = socket["pins"].as_array().unwrap();
    assert_eq!(pins.len(), 4);
    for (position, number, net, y) in [
        ("A", "1", "VIN", 18.81),
        ("B", "2", "SDA", 16.27),
        ("C", "3", "SCL", 13.73),
        ("D", "4", "GND", 11.19),
    ] {
        let pin = pins.iter().find(|p| p["position"] == position).unwrap();
        assert_eq!(pin["pad"], json!({"ref": "J1", "number": number}));
        assert_eq!(pin["net"], net);
        near(&pin["at"], &[3.5, y, 1.6], 0.001);
    }
}

#[test]
fn altium_chip_surface() {
    let input = altium("dense-board.PcbDoc", &[]);
    let (data, _) = read(&input, None, Some("heat-altium.csv"));
    let data = data.unwrap();
    assert_eq!(count(&data, "surfaces"), 1);
    let lid = only(&data, "surfaces", "U2");
    assert_eq!(lid["kind"], "chip");
    // The standard body that we draw is 1.55 high; the file's plain block, which it replaces, 1.75.
    near(&lid["at"], &[13.5, 7.0, 3.15], 0.001);
    near(&lid["size"], &[3.9, 4.9], 0.001);
    near(&lid["normal"], &[0.0, 0.0, 1.0], 0.0);
}

/// We move the GND via of the small board under pad 1 of R2, into the pour on the bottom.
#[test]
fn altium_copper_surface() {
    let (path, mut bytes) = altium("small-board.PcbDoc", &[]);
    let at = 7250..7254;
    assert_eq!(bytes[at.clone()], 3_149_606_i32.to_le_bytes());
    // 12.2 in steps of a ten thousandth of a mil.
    bytes[at].copy_from_slice(&4_803_150_i32.to_le_bytes());
    let (data, notes) = read(&(path, bytes), None, Some("heat-altium.csv"));
    let data = data.unwrap();
    let copper = only(&data, "surfaces", "R2");
    assert_eq!(copper["kind"], "copper");
    assert_eq!(copper["net"], "GND");
    near(&copper["at"], &[13.07, 22.0, -0.035], 0.03);
    near(&copper["size"], &[9.05, 11.0], 0.03);
    near(&copper["normal"], &[0.0, 0.0, -1.0], 0.0);
    assert_eq!(copper["beside"], json!([]));
    assert_eq!(copper["from"]["beside"], "layout");
    assert!(copper["bare"].is_null());
    // The via is open in the mask, and the pour around it is covered.
    let said = "the solder mask is open over a part of the heat sink surface only";
    assert!(notes.contains(said), "{notes}");
}

/// `HDR` is not one of our words for a connector, and the board has no controls.
#[test]
fn altium_near_misses() {
    let data = read(&altium("dense-board.PcbDoc", &[]), None, None)
        .0
        .unwrap();
    for section in [
        "connectors",
        "test_points",
        "buttons",
        "jumpers",
        "thickness",
        "sockets",
        "plugs",
        "surfaces",
    ] {
        assert!(data.get(section).is_none(), "{section}");
    }
}
