#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use dutchman_electronics::package::{self, Bodies, Selection};
use serde_json::{json, Value};
use std::path::Path;

fn read(file: &str, input: &str, bodies: Bodies) -> (Value, Value) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/controls")
        .join(file);
    let package = package::build_selected(
        &path,
        input.as_bytes(),
        &[],
        &[],
        &Selection {
            bodies,
            ..Selection::default()
        },
    )
    .unwrap();
    assert_eq!(package.manifest["board_data"]["file"], "board-data.json");
    let bytes = &package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json")
        .unwrap()
        .1;
    (serde_json::from_slice(bytes).unwrap(), package.manifest)
}

const KICAD: &str = include_str!("boards/controls/controls.kicad_pcb");
const EAGLE: &str = include_str!("boards/controls/controls.brd");

#[test]
fn kicad_controls_use_the_pad_center_and_pin_functions() {
    let (data, _) = read("controls.kicad_pcb", KICAD, Bodies::None);
    assert_eq!(data["leds"], json!([]));
    assert_eq!(
        data["test_points"],
        json!([{
            "ref":"TP1","body":null,"copper":"1","net":"RESET","at":[106.0,-107.0,-0.04],"side":"bottom",
            "from":{"part":"layout","net":"layout","at":"layout"}
        }])
    );
    let buttons = &data["buttons"];
    assert_eq!(
        buttons[0]["pins"],
        json!([{"pin":"1","net":"RESET"},{"pin":"2","net":"GND"}])
    );
    assert_eq!(buttons[0]["closes"], json!(["2", "1"]));
    assert_eq!(buttons[0]["from"]["closes"], "layout");
    assert_eq!(buttons[1]["closes"], "unknown");
    assert!(buttons[1]["from"]["closes"].is_null());
    let jumpers = data["jumpers"].as_array().unwrap();
    assert_eq!(jumpers.len(), 2);
    assert_eq!(jumpers[0]["kind"], "solder");
    assert_eq!(jumpers[0]["state"], "closed");
    assert_eq!(jumpers[0]["from"]["state"], "layout");
    assert_eq!(jumpers[1]["kind"], "header");
    assert_eq!(jumpers[1]["positions"], json!([["1", "2"], ["2", "3"]]));
    assert_eq!(jumpers[1]["state"], "unknown");
}

#[test]
fn eagle_uses_the_schematic_for_the_button_and_layout_for_the_nets() {
    let (data, _) = read("controls.brd", EAGLE, Bodies::default());
    let tp = &data["test_points"][0];
    assert_eq!(tp["at"][0], 6.0);
    assert_eq!(tp["at"][1], 5.0);
    assert_eq!(tp["copper"], "P");
    assert_eq!(tp["net"], "START");
    let sw = &data["buttons"][0];
    assert_eq!(sw["ref"], "SW1");
    assert_eq!(sw["body"], "SW1");
    assert_eq!(sw["pins"][0]["net"], "START");
    assert_eq!(sw["closes"], json!(["2", "1"]));
    assert_eq!(
        sw["from"],
        json!({"part":"schematic","pins":"layout","closes":"schematic"})
    );
    assert_eq!(data["jumpers"][0]["positions"], json!([["1", "2"]]));
    assert_eq!(data["jumpers"][0]["state"], "open");
    // Both pads are on START. That says nothing about the shunt.
    assert_eq!(data["jumpers"][1]["state"], "unknown");
    assert_eq!(data["jumpers"][1]["kind"], "unknown");
    let (alone, _) = read("alone.brd", EAGLE, Bodies::None);
    assert_eq!(alone["buttons"], json!([]));
}

#[test]
fn conflicting_evidence_stays_unknown_and_gets_a_note() {
    let input = KICAD.replace("LINK", "Open").replace("\"COM\"", "\"NO\"");
    let (data, manifest) = read("other.kicad_pcb", &input, Bodies::None);
    assert_eq!(data["buttons"][0]["closes"], "unknown");
    assert_eq!(data["jumpers"][0]["state"], "unknown");
    assert!(data["jumpers"][0]["from"]["state"].is_null());
    assert!(manifest["notes"].to_string().contains("which pins close"));
}

#[test]
fn led_only_files_keep_their_original_sections() {
    let (data, _) = read(
        "alone.kicad_pcb",
        include_str!("boards/board-data/leds.kicad_pcb"),
        Bodies::None,
    );
    for field in ["test_points", "buttons", "jumpers"] {
        assert!(data.get(field).is_none());
    }
}

#[test]
fn repeated_references_never_borrow_each_others_pins() {
    let input = KICAD.replace("SW2", "SW1");
    let (data, notes) = read("repeated.kicad_pcb", &input, Bodies::None);
    for button in data["buttons"].as_array().unwrap() {
        assert_eq!(button["pins"], json!([]));
        assert_eq!(button["closes"], "unknown");
    }
    assert!(notes["notes"].to_string().contains("missing or ambiguous"));
}

#[test]
fn a_named_normally_open_button_can_share_a_file_with_leds() {
    let input = KICAD
        .replace("PushButton", "PushButton_Normally_Open")
        .replace("PinHeader_1x02", "LED_0603")
        .replace("\"J1\"", "\"D1\"");
    let (data, _) = read("mixed.kicad_pcb", &input, Bodies::None);
    assert_eq!(data["leds"][0]["ref"], "D1");
    assert_eq!(data["buttons"][1]["closes"], json!(["1", "2"]));
    assert_eq!(data["buttons"][1]["from"]["closes"], "layout");
}

#[test]
fn unrelated_labels_do_not_prove_a_button_or_jumper_state() {
    let input = EAGLE
        .replace("value=\"Jumper\"", "value=\"OPEN_DRAIN\"")
        .replace("value=\"START\"", "value=\"Button_Cell\"");
    let (data, _) = read("alone.brd", &input, Bodies::None);
    assert_eq!(data["buttons"], json!([]));
    assert_eq!(data["jumpers"][1]["state"], "unknown");
}

#[cfg(all(feature = "eagle", feature = "tscircuit"))]
#[test]
fn a_button_of_the_schematic_stays_one_through_circuit_json() {
    use dutchman_electronics::convert::{self, Target};
    let folder = std::env::temp_dir().join(format!("de-controls-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let out = folder.join("new.circuit.json");
    let mut notes = Vec::new();
    let outcome = convert::run_seen(
        &convert::Request {
            input: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/controls/controls.brd"),
            target: Target::Tscircuit,
            out: out.clone(),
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
        },
        &mut |seen| notes = seen.notes.iter().map(|n| n.message.clone()).collect(),
    );
    outcome.written.unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    // The full path of the new file takes the place of the test boards' folder.
    let (data, _) = read(out.to_str().unwrap(), &text, Bodies::None);
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(data["buttons"][0]["ref"], "SW1");
    assert_eq!(data["buttons"].as_array().unwrap().len(), 1);
    // The schematic's pin names are not in the new file, and a note names the part.
    assert_eq!(data["buttons"][0]["closes"], "unknown");
    let said = |note: &String| note.contains("which pins close: \"SW1\"");
    assert!(notes.iter().any(said), "{notes:?}");
}
