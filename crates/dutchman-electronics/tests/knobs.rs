//! Encoders, switches, relays, and buzzers in the board data file, against the numbers in
//! tests/boards/knobs/README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use dutchman_electronics::package::{self, Bodies, Selection};
use serde_json::{json, Value};
use std::path::Path;

const KICAD: &str = include_str!("boards/knobs/knobs.kicad_pcb");
const EAGLE: &str = include_str!("boards/knobs/knobs-eagle.brd");
const LISTS: [&str; 4] = ["encoders", "switches", "relays", "buzzers"];

/// The board data, `null` when there is none, and the notes as one text. Only `knobs.kicad_pcb`
/// and `knobs-eagle.brd` have a schematic beside them.
fn read(file: &str, input: &str, bodies: Bodies) -> (Value, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/knobs")
        .join(file);
    let selection = Selection {
        bodies,
        ..Selection::default()
    };
    let package = package::build_selected(&path, input.as_bytes(), &[], &[], &selection).unwrap();
    let data = package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json")
        .map_or(Value::Null, |(_, bytes)| {
            serde_json::from_slice(bytes).unwrap()
        });
    (data, package.manifest["notes"].to_string())
}

fn part<'a>(data: &'a Value, list: &str, reference: &str) -> &'a Value {
    let found = data[list].as_array().unwrap();
    found.iter().find(|p| p["ref"] == reference).unwrap()
}

fn refs(data: &Value, list: &str) -> Vec<String> {
    let found = data[list].as_array().unwrap();
    found
        .iter()
        .map(|p| p["ref"].as_str().unwrap().to_string())
        .collect()
}

fn replaced(input: &str, from: &str, to: &str) -> String {
    assert!(input.contains(from), "{from}");
    input.replace(from, to)
}

#[test]
fn kicad_lists_each_part_once_and_no_near_miss() {
    let (data, _) = read("knobs.kicad_pcb", KICAD, Bodies::None);
    assert_eq!(refs(&data, "encoders"), ["ENC1", "ENC2"]);
    assert_eq!(refs(&data, "switches"), ["SW1", "SW2", "SW3", "SW4"]);
    assert_eq!(refs(&data, "relays"), ["K1"]);
    assert_eq!(refs(&data, "buzzers"), ["BZ1", "LS1", "BZ2"]);
    // The library is called Button_Switch_SMD, and only SW6 is a button in it.
    assert_eq!(refs(&data, "buttons"), ["SW6"]);
    assert_eq!(refs(&data, "connectors"), ["J1"]);
    // Without the schematic, nothing says what ENC2 and K1 are.
    let (alone, _) = read("alone.kicad_pcb", KICAD, Bodies::None);
    assert_eq!(refs(&alone, "encoders"), ["ENC1"]);
    assert_eq!(alone["relays"], json!([]));
}

#[test]
fn kicad_encoders() {
    let (data, _) = read("knobs.kicad_pcb", KICAD, Bodies::None);
    let top = part(&data, "connectors", "J1")["at"][2].clone();
    assert_eq!(
        *part(&data, "encoders", "ENC1"),
        json!({
            "ref": "ENC1", "body": null, "at": [112.0, -111.0, top], "side": "top",
            "rotation_deg": 90.0,
            "pins": [
                {"pin": "A", "net": "ENC_A"}, {"pin": "B", "net": "ENC_B"},
                {"pin": "C", "net": "GND"}, {"pin": "S1", "net": "KNOB"},
                {"pin": "S2", "net": "GND"}
            ],
            "nets": {"a": "ENC_A", "b": "ENC_B", "common": "GND"},
            "switch": ["S1", "S2"], "detents_per_turn": 24, "pulses_per_turn": 12,
            "from": {
                "part": "layout", "at": "layout", "pins": "layout", "nets": "layout",
                "switch": "layout", "detents_per_turn": "layout", "pulses_per_turn": "layout"
            }
        })
    );
    // On the bottom, with everything but the nets from the schematic, and without a button.
    let plain = part(&data, "encoders", "ENC2");
    assert_eq!(plain["at"], json!([112.0, -130.0, 0.0]));
    assert_eq!(plain["side"], "bottom");
    assert_eq!(
        plain["nets"],
        json!({"a": "ENC2_A", "b": "ENC2_B", "common": "GND"})
    );
    assert!(plain["switch"].is_null());
    assert_eq!(plain["detents_per_turn"], 30);
    assert_eq!(plain["pulses_per_turn"], 15);
    assert_eq!(
        plain["from"],
        json!({
            "part": "schematic", "at": "layout", "pins": "layout", "nets": "schematic",
            "switch": "schematic", "detents_per_turn": "schematic",
            "pulses_per_turn": "schematic"
        })
    );
}

#[test]
fn kicad_switches_and_relay() {
    let (data, notes) = read("knobs.kicad_pcb", KICAD, Bodies::None);
    let dip = part(&data, "switches", "SW1");
    assert_eq!(dip["kind"], "dip");
    assert_eq!(dip["ways"], 4);
    assert_eq!(
        dip["positions"],
        json!([[["1", "8"]], [["2", "7"]], [["3", "6"]], [["4", "5"]]])
    );
    assert_eq!(dip["at"][0], 130.0);
    assert_eq!(dip["at"][1], -112.0);
    assert_eq!(dip["rotation_deg"], 30.0);
    let slide = part(&data, "switches", "SW2");
    assert_eq!(slide["kind"], "slide");
    assert_eq!(slide["ways"], 1);
    assert_eq!(slide["positions"], json!([[["2", "1"]], [["2", "3"]]]));
    assert_eq!(
        slide["from"],
        json!({"part": "layout", "at": "layout", "pins": "layout", "kind": "layout",
               "ways": "layout", "positions": "layout"})
    );
    let toggle = part(&data, "switches", "SW3");
    assert_eq!(toggle["kind"], "toggle");
    assert_eq!(toggle["positions"], json!([[], [["1", "2"]]]));
    // Three throws with numbers for names.
    let rotary = part(&data, "switches", "SW4");
    assert_eq!(rotary["kind"], "rotary");
    assert!(rotary["ways"].is_null());
    assert_eq!(rotary["positions"], "unknown");
    assert!(notes.contains("which pins the switch joins is unknown: SW4"));

    let relay = part(&data, "relays", "K1");
    assert_eq!(relay["coil"], json!(["1", "2"]));
    assert_eq!(
        relay["contacts"],
        json!([{"common": "3", "open": "4", "closed": "5"}])
    );
    assert_eq!(relay["pins"][4], json!({"pin": "5", "net": null}));
    assert_eq!(
        relay["from"],
        json!({"part": "schematic", "at": "layout", "pins": "layout", "coil": "schematic",
               "contacts": "schematic"})
    );
}

#[test]
fn kicad_buzzers_name_the_net_that_drives_them() {
    let (data, notes) = read("knobs.kicad_pcb", KICAD, Bodies::None);
    let active = part(&data, "buzzers", "BZ1");
    assert_eq!(active["kind"], "active");
    assert_eq!(active["plus"], "1");
    assert_eq!(active["minus"], "2");
    assert_eq!(active["on_when"], "high");
    assert_eq!(active["net"], "BEEP");
    assert_eq!(
        active["from"],
        json!({"part": "layout", "at": "layout", "pins": "layout", "kind": "layout",
               "plus": "layout", "minus": "layout", "on_when": "layout"})
    );
    let speaker = part(&data, "buzzers", "LS1");
    assert_eq!(speaker["kind"], "speaker");
    assert_eq!(speaker["side"], "bottom");
    assert!(speaker["plus"].is_null() && speaker["minus"].is_null());
    assert_eq!(speaker["on_when"], "high");
    assert_eq!(speaker["net"], "SPK");
    let sounder = part(&data, "buzzers", "BZ2");
    assert_eq!(sounder["kind"], "unknown");
    assert_eq!(sounder["on_when"], "low");
    assert_eq!(sounder["net"], "BZ2_N");
    assert!(notes.contains("whether the buzzer is active or passive is not stated: BZ2"));
}

#[test]
fn eagle_parts_and_near_misses() {
    let (data, _) = read("knobs-eagle.brd", EAGLE, Bodies::default());
    assert_eq!(refs(&data, "encoders"), ["ENC1"]);
    assert_eq!(refs(&data, "switches"), ["S1", "S2"]);
    assert_eq!(refs(&data, "relays"), ["K1"]);
    assert_eq!(refs(&data, "buzzers"), ["SG1"]);

    let encoder = part(&data, "encoders", "ENC1");
    assert_eq!(encoder["body"], "ENC1");
    assert_eq!(encoder["side"], "bottom");
    assert_eq!(encoder["at"], json!([10.0, 11.0, 0.0]));
    assert_eq!(
        encoder["nets"],
        json!({"a": "TURN_A", "b": "TURN_B", "common": "GND"})
    );
    assert_eq!(encoder["switch"], json!(["S1", "S2"]));
    assert_eq!(encoder["detents_per_turn"], 20);
    assert!(encoder["pulses_per_turn"].is_null());

    let dip = part(&data, "switches", "S1");
    assert_eq!(dip["ways"], 4);
    assert_eq!(dip["positions"][0], json!([["1", "8"]]));
    assert_eq!(dip["positions"][3], json!([["4", "5"]]));
    assert_eq!(dip["from"]["kind"], "schematic");
    assert_eq!(dip["from"]["positions"], "layout");
    let toggle = part(&data, "switches", "S2");
    assert_eq!(toggle["kind"], "toggle");
    assert_eq!(
        toggle["positions"],
        json!([[["COM", "NC"]], [["COM", "NO"]]])
    );

    let relay = part(&data, "relays", "K1");
    assert_eq!(relay["coil"], json!(["1", "2"]));
    assert_eq!(
        relay["contacts"],
        json!([
            {"common": "3", "open": "4", "closed": "5"},
            {"common": "6", "open": "7", "closed": "8"}
        ])
    );
    let buzzer = part(&data, "buzzers", "SG1");
    assert_eq!(buzzer["kind"], "passive");
    assert_eq!(buzzer["plus"], "+");
    assert_eq!(buzzer["on_when"], "high");
    assert_eq!(buzzer["net"], "TONE");

    let (alone, _) = read("alone.brd", EAGLE, Bodies::None);
    assert_eq!(refs(&alone, "switches"), ["S2"]);
    assert_eq!(alone["relays"], json!([]));
}

#[test]
fn contradictions_stay_unknown_and_get_a_note() {
    let read = |input: &str| read("alone.kicad_pcb", input, Bodies::None);

    let (data, notes) = read(&replaced(KICAD, "\"POWER\"", "\"Toggle\""));
    let switch = part(&data, "switches", "SW2");
    assert_eq!(switch["kind"], "unknown");
    assert_eq!(switch["positions"], "unknown");
    assert!(notes.contains("different kinds of switch: SW2"));

    let (data, notes) = read(&replaced(KICAD, "\"Active buzzer\"", "\"Relay\""));
    assert_eq!(refs(&data, "buzzers"), ["LS1", "BZ2"]);
    assert_eq!(data["relays"], json!([]));
    assert!(notes.contains("so it is left out: BZ1"));

    // The pad says A, and its pin says B.
    let pin = "(net \"ENC_A\")";
    let input = KICAD.replacen(pin, &format!("{pin} (pinfunction \"B\")"), 1);
    let (data, notes) = read(&input);
    let encoder = part(&data, "encoders", "ENC1");
    assert_eq!(
        encoder["nets"],
        json!({"a": null, "b": null, "common": null})
    );
    assert_eq!(encoder["switch"], "unknown");
    assert!(notes.contains("its pin names contradict each other: ENC1"));

    let (data, notes) = read(&replaced(KICAD, "\"EC11\"", "\"EC11 30 detents\""));
    let encoder = part(&data, "encoders", "ENC1");
    assert!(encoder["detents_per_turn"].is_null());
    assert_eq!(encoder["pulses_per_turn"], 12);
    assert!(notes.contains("different numbers of detents or pulses: ENC1"));

    // Two throws on each way of the DIP switch.
    let (data, _) = read(&replaced(KICAD, "SPSTx04", "SPDTx04"));
    assert_eq!(part(&data, "switches", "SW1")["positions"], "unknown");

    // A diode from the buzzer to some other net may feed it.
    let (data, notes) = read(&KICAD.replacen(
        "(net \"+5V\") (pinfunction \"K\")",
        "(net \"BEEP\") (pinfunction \"K\")",
        1,
    ));
    assert_eq!(part(&data, "buzzers", "BZ1")["on_when"], "unknown");
    assert!(part(&data, "buzzers", "BZ1")["net"].is_null());
    assert!(notes.contains("what switches the buzzer on is unknown: BZ1"));
}

#[test]
fn a_dip_switch_with_another_numbering_stays_unknown() {
    let input = replaced(
        EAGLE,
        "<smd name=\"5\" x=\"3.5\"",
        "<smd name=\"9\" x=\"3.5\"",
    );
    let (data, notes) = read("knobs-eagle.brd", &input, Bodies::None);
    let dip = part(&data, "switches", "S1");
    assert_eq!(dip["kind"], "dip");
    assert!(dip["ways"].is_null());
    assert_eq!(dip["positions"], "unknown");
    assert!(notes.contains("which pins the switch joins is unknown: S1"));
}

#[test]
fn an_encoder_with_a_push_button_is_no_button() {
    let input = replaced(KICAD, "\"EC11\"", "\"Rotary encoder with push button\"");
    let (data, _) = read("alone.kicad_pcb", &input, Bodies::None);
    assert_eq!(refs(&data, "encoders"), ["ENC1"]);
    assert_eq!(refs(&data, "buttons"), ["SW6"]);
    // A push button that toggles stays a button.
    let input = replaced(KICAD, "\"RESET\"", "\"Toggle\"");
    let (data, _) = read("alone.kicad_pcb", &input, Bodies::None);
    assert_eq!(refs(&data, "buttons"), ["SW6"]);
    assert_eq!(refs(&data, "switches"), ["SW1", "SW2", "SW3", "SW4"]);
}

#[test]
fn repeated_references_have_no_pins() {
    let input = replaced(KICAD, "\"LS1\"", "\"BZ1\"");
    let (data, notes) = read("knobs.kicad_pcb", &input, Bodies::None);
    assert_eq!(refs(&data, "buzzers"), ["BZ1", "BZ1", "BZ2"]);
    for buzzer in &data["buzzers"].as_array().unwrap()[..2] {
        assert_eq!(buzzer["pins"], json!([]));
        assert!(buzzer["at"].is_null() && buzzer["from"]["at"].is_null());
        assert_eq!(buzzer["on_when"], "unknown");
    }
    assert!(notes.contains("so its pads are not told apart: BZ1"));
}

#[test]
fn boards_without_these_parts_have_no_such_lists() {
    for (file, input) in [
        (
            "other.kicad_pcb",
            include_str!("boards/controls/controls.kicad_pcb"),
        ),
        ("other.brd", include_str!("boards/controls/controls.brd")),
        (
            "leds.kicad_pcb",
            include_str!("boards/board-data/leds.kicad_pcb"),
        ),
    ] {
        let (data, _) = read(file, input, Bodies::None);
        assert_eq!(data["schema"], "dutchman.board-data/1");
        assert!(LISTS.iter().all(|list| data.get(list).is_none()), "{file}");
    }
}

/// A board of these footprints and nothing else.
fn board(footprints: &str) -> String {
    let start = KICAD.find("\t(footprint").unwrap();
    let end = KICAD.find("\t(gr_rect").unwrap();
    format!("{}{footprints}{}", &KICAD[..start], &KICAD[end..])
}

fn footprint(reference: &str, pads: &str) -> String {
    format!(
        "(footprint \"Relay\" (layer \"F.Cu\") (at 110 110) (property \"Reference\" \
         \"{reference}\") (property \"Value\" \"\") {pads})\n"
    )
}

fn pad(number: &str, net: &str) -> String {
    format!("(pad \"{number}\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"{net}\"))")
}

#[test]
fn counts_and_sizes_have_limits() {
    let many: String = (0..=10_000)
        .map(|i| footprint(&format!("K{i}"), ""))
        .collect();
    let (data, notes) = read("many.kicad_pcb", &board(&many), Bodies::None);
    assert_eq!(data["relays"].as_array().unwrap().len(), 10_000);
    assert!(notes.contains("after the first 10000 are left out: K10000"));

    let pads: String = (0..=512).map(|i| pad(&i.to_string(), "A")).collect();
    let long = "N".repeat(257);
    let wide = format!(
        "{}{}",
        footprint("K1", &pads),
        footprint("K2", &pad("COM", &long))
    );
    let (data, notes) = read("wide.kicad_pcb", &board(&wide), Bodies::None);
    assert_eq!(
        part(&data, "relays", "K1")["pins"]
            .as_array()
            .unwrap()
            .len(),
        512
    );
    assert!(notes.contains("control pins beyond the size or count limit are left out: K1"));
    assert_eq!(
        part(&data, "relays", "K2")["pins"],
        json!([{"pin": "COM", "net": null}])
    );
    assert!(notes.contains("long control net names are left out: K2"));

    let nameless = footprint(&"K".repeat(257), "") + &footprint("", "");
    let (data, notes) = read("nameless.kicad_pcb", &board(&nameless), Bodies::None);
    assert!(LISTS.iter().all(|list| data[list] == json!([])));
    assert!(notes.contains("a control without a reference, or with a very long one, is left out"));
}
