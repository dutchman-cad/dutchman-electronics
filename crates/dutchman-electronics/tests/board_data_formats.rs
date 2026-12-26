#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use dutchman_electronics::package::{self, Selection};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/board-data/formats")
        .join(name)
}

fn original(reader: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(reader)
        .join("tests/boards")
        .join(name)
}

fn data(path: &Path, bytes: &[u8]) -> Option<Value> {
    let package = package::build_selected(
        path,
        bytes,
        &[],
        &[],
        &Selection {
            altium_board_data: true,
            ..Selection::default()
        },
    )
    .unwrap();
    let file = package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json");
    assert_eq!(package.manifest.get("board_data").is_some(), file.is_some());
    file.map(|(_, bytes)| serde_json::from_slice(bytes).unwrap())
}

fn check(board: &Value, format: &str, color: &str, source: Value) {
    assert_eq!(board["source"]["format"], format);
    let leds = board["leds"].as_array().unwrap();
    assert_eq!(leds.len(), 1, "{board}");
    assert_eq!(leds[0]["ref"], "D1");
    let channel = &leds[0]["channels"][0];
    assert_eq!(channel["color"], color, "{board}");
    assert_eq!(channel["from"]["color"], source);
    if channel["rail"].is_null() {
        assert_eq!(channel["lit_when"], "unknown");
        assert_eq!(channel["from"]["circuit"], Value::Null);
    } else {
        assert_eq!(channel["from"]["circuit"], "layout");
    }
}

#[test]
fn values_and_packages() {
    for (file, format, color, source) in [
        ("blue.dipxml", "diptrace", "blue", json!("layout")),
        ("amber.xml", "ipc2581", "amber", json!("parts list")),
        ("rail.cad", "gencad", "unknown", Value::Null),
    ] {
        let path = fixture(file);
        let board = data(&path, &fs::read(&path).unwrap()).unwrap();
        check(&board, format, color, source);
        let led = &board["leds"][0];
        if format == "gencad" {
            assert_eq!(led["channels"][0]["rail"], "VCC");
            assert_eq!(led["channels"][0]["lit_when"], "always");
        } else {
            assert!(led["channels"][0]["rail"].is_null());
        }
        if format == "diptrace" {
            assert_eq!(led["side"], "bottom");
        }
    }
}

#[test]
fn source_kind_proves_an_led_but_no_color() {
    let path = original("tscircuit-json", "components.circuit.json");
    let board = data(&path, &fs::read(&path).unwrap()).unwrap();
    check(&board, "tscircuit_circuit_json", "unknown", Value::Null);
    assert!(board["leds"][0]["channels"][0]["rail"].is_null());
}

#[test]
fn no_led_file_for_an_outline_or_an_ordinary_diode() {
    let path = fixture("outline.json");
    assert!(data(&path, &fs::read(&path).unwrap()).is_none());
    let path = fixture("blue.dipxml");
    let diode = fs::read_to_string(&path)
        .unwrap()
        .replace("LED blue", "Diode");
    assert!(data(&path, diode.as_bytes()).is_none());
}

// We change only the part records in a private copy of each CC0 project.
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
fn projects_keep_led_values() {
    for (format, base, record, color) in [
        (
            "odbpp",
            "k10-one-resistor",
            "steps/pcb/layers/comp_+_top/components",
            "green",
        ),
        ("librepcb", "version-2", "circuit/circuit.lp", "yellow"),
    ] {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("led-{format}-{}", std::process::id()));
        copy_tree(&original(format, base), &dir);
        let path = dir.join(record);
        fs::copy(fixture(path.file_name().unwrap().to_str().unwrap()), path).unwrap();
        let board = data(&dir, &[]).unwrap();
        check(&board, format, color, json!("layout"));
        assert!(board["leds"][0]["channels"][0]["rail"].is_null());
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn altium_read_and_convert_follow_the_resistor_to_the_supply() {
    let input = original("altium-pcbdoc", "dense-board.PcbDoc");
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("altium-led-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (command, out, file) in [
        ("read", "package", "package/board-data.json"),
        ("convert", "out.json", "out.board-data.json"),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"));
        cmd.env("DUTCHMAN_NO_DOWNLOADS", "1")
            .arg(command)
            .arg(&input)
            .arg("--out")
            .arg(dir.join(out));
        if command == "convert" {
            cmd.args(["--to", "neutral"]);
        }
        let result = cmd.output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let board: Value = serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap();
        check(&board, "altium_pcbdoc", "green", json!("layout"));
        let led = &board["leds"][0];
        assert_eq!(led["body"], "D1");
        let channel = &led["channels"][0];
        assert_eq!(channel["rail"], "+3V3");
        assert_eq!(channel["series_ohm"], 330.0);
        assert_eq!(channel["lit_when"], "unknown");
    }
    fs::remove_dir_all(dir).unwrap();
}
