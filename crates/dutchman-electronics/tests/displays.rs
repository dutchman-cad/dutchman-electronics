#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Display and motion answers from our CC0 fixtures and their README.txt.
#![cfg(all(feature = "kicad", feature = "eagle"))]
use dutchman_electronics::package::{self, Bodies, Selection};
use serde_json::{json, Value};
use std::path::Path;

const KICAD: &str = include_str!("boards/displays/displays.kicad_pcb");
const EAGLE: &str = include_str!("boards/displays/displays-eagle.brd");
fn read(file: &str, input: &str) -> (Value, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/displays")
        .join(file);
    let selection = Selection {
        bodies: Bodies::None,
        ..Selection::default()
    };
    let package = package::build_selected(&path, input.as_bytes(), &[], &[], &selection).unwrap();
    let data = package
        .files
        .iter()
        .find(|(n, _)| n == "board-data.json")
        .map_or(Value::Null, |(_, b)| serde_json::from_slice(b).unwrap());
    (data, package.manifest["notes"].to_string())
}
fn part<'a>(data: &'a Value, list: &str, reference: &str) -> &'a Value {
    data[list]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["ref"] == reference)
        .unwrap()
}
fn refs<'a>(data: &'a Value, list: &str) -> Vec<&'a str> {
    data[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["ref"].as_str().unwrap())
        .collect()
}

#[test]
fn both_formats_list_only_proven_parts() {
    for (file, input) in [("displays.kicad_pcb", KICAD), ("displays-eagle.brd", EAGLE)] {
        let (data, notes) = read(file, input);
        assert_eq!(refs(&data, "displays"), ["DS1", "DS2", "DS3", "DS4", "DS5"]);
        assert_eq!(refs(&data, "motors"), ["M1", "M2", "M3"]);
        assert_eq!(refs(&data, "haptics"), ["HAP1", "HAP2", "HAP3"]);
        assert_eq!(refs(&data, "connectors"), ["J1"]);
        let oled = part(&data, "displays", "DS1");
        assert_eq!(oled["kind"], "graphic");
        assert_eq!(oled["tech"], "oled");
        assert_eq!(oled["pixels"], json!([128, 64]));
        assert_eq!(oled["controller"], "SSD1306");
        assert_eq!(oled["bus"]["type"], "i2c");
        assert_eq!(
            oled["bus"]["nets"],
            json!({"clock":"CLOCK","data":"DATA","select":null,"reset":null,"dc":null})
        );
        assert!(oled["backlight"].is_null() && oled["touch"].is_null());
        assert_eq!(oled["rotation_deg"], 90.0);
        assert_eq!(oled["side"], "top");
        assert_eq!(oled["from"]["pixels"], "layout");
        let character = part(&data, "displays", "DS2");
        assert_eq!(character["kind"], "character");
        assert_eq!(character["character"], json!({"cols":20,"rows":4}));
        assert!(character["pixels"].is_null());
        assert_eq!(character["side"], "bottom");
        let tft = part(&data, "displays", "DS3");
        assert_eq!(tft["tech"], "tft");
        assert_eq!(tft["pixels"], json!([240, 320]));
        assert_eq!(tft["controller"], "ST7789");
        assert_eq!(tft["touch"]["kind"], "capacitive");
        assert_eq!(tft["touch"]["controller"], "FT6206");
        assert_eq!(tft["touch"]["nets"]["clock"], "TCLK");
        assert_eq!(tft["backlight"][0]["lit_when"], "always");
        assert_eq!(tft["backlight"][0]["rail"], "+5V");
        let schematic = part(&data, "displays", "DS4");
        assert_eq!(schematic["tech"], "epaper");
        assert_eq!(schematic["pixels"], json!([200, 100]));
        assert_eq!(schematic["from"]["part"], "schematic");
        if file.ends_with(".kicad_pcb") {
            assert_eq!(schematic["controller"], "EP42");
            assert_eq!(schematic["from"]["controller"], "schematic");
        }
        assert_eq!(part(&data, "displays", "DS5")["digits"], 4);
        for screen in data["displays"].as_array().unwrap() {
            assert!(
                screen["body"].is_null()
                    && screen["window"].is_null()
                    && screen["active"].is_null()
            );
        }
        assert!(notes.contains("display window and active area are not stated"));
        assert_eq!(part(&data, "motors", "M1")["nets"]["a_plus"], "A_P");
        assert_eq!(
            part(&data, "motors", "M1")["rotation_deg"],
            if file.ends_with(".brd") { 150.0 } else { 30.0 }
        );
        assert_eq!(part(&data, "motors", "M2")["kind"], "dc");
        assert_eq!(part(&data, "motors", "M3")["nets"]["signal"], "SERVO");
        let haptic = part(&data, "haptics", "HAP1");
        assert_eq!(haptic["kind"], "erm");
        assert_eq!(haptic["on_when"], "high");
        assert_eq!(haptic["net"], "HAPTIC");
        assert_eq!(part(&data, "haptics", "HAP2")["kind"], "lra");
        assert_eq!(part(&data, "haptics", "HAP2")["net"], "SHAKE");
        assert_eq!(part(&data, "haptics", "HAP3")["kind"], "unknown");
        assert_eq!(part(&data, "haptics", "HAP3")["on_when"], "unknown");
    }
}

#[test]
fn pad_centers_side_and_provenance_follow_the_files() {
    let (data, _) = read("displays.kicad_pcb", KICAD);
    let oled = part(&data, "displays", "DS1");
    assert_eq!(oled["at"][0], 112.0);
    assert_eq!(oled["at"][1], -112.0);
    assert_eq!(oled["pins"].as_array().unwrap().len(), 4);
    assert_eq!(oled["from"]["bus"]["nets"]["clock"], "layout");
    assert_eq!(
        part(&data, "motors", "M1")["at"],
        json!([125.0, -125.0, 0.0])
    );
    let (data, _) = read("displays-eagle.brd", EAGLE);
    assert_eq!(part(&data, "displays", "DS1")["at"][0], 12.0);
    assert_eq!(part(&data, "displays", "DS1")["at"][1], 38.0);
    assert_eq!(
        part(&data, "displays", "DS1")["from"]["bus"]["nets"]["clock"],
        "schematic"
    );
}

#[test]
fn conflicts_are_unknown_with_grouped_notes() {
    let input = KICAD.replace(
        "OLED 128x64 SSD1306 I2C",
        "OLED LCD 128x64 96x32 SSD1306 I2C SPI",
    );
    let (data, notes) = read("displays.kicad_pcb", &input);
    let screen = part(&data, "displays", "DS1");
    assert_eq!(screen["tech"], "unknown");
    assert!(screen["pixels"].is_null());
    assert_eq!(screen["bus"]["type"], "unknown");
    assert!(notes.contains("claims contradict each other"));
    let input = KICAD.replacen("(pinfunction \"SCL\")", "(pinfunction \"SDA\")", 1);
    let (data, _) = read("displays.kicad_pcb", &input);
    assert!(part(&data, "displays", "DS1")["bus"]["nets"]["clock"].is_null());
    let input = KICAD.replacen("(pad \"3\"", "(pad \"SDA\"", 1);
    let (data, notes) = read("displays.kicad_pcb", &input);
    assert!(part(&data, "displays", "DS1")["bus"]["nets"]["data"].is_null());
    assert!(notes.contains("pin names contradict each other"));
    let input = KICAD.replace("Stepper motor", "Stepper DC motor");
    let (data, notes) = read("displays.kicad_pcb", &input);
    assert_eq!(part(&data, "motors", "M1")["kind"], "unknown");
    assert!(notes.contains("claims contradict each other"));
}

#[test]
fn duplicate_references_and_unknown_names_prove_no_pins() {
    let input = KICAD.replace("\"DS2\"", "\"DS1\"");
    let (data, notes) = read("displays.kicad_pcb", &input);
    for screen in data["displays"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["ref"] == "DS1")
    {
        assert_eq!(screen["pins"], json!([]));
        assert!(screen["at"].is_null());
    }
    assert!(notes.contains("so its pads are not told apart"));
    let (data, _) = read("alone.brd", EAGLE);
    assert_eq!(refs(&data, "displays"), ["DS1", "DS2", "DS3", "DS5"]);
    assert!(part(&data, "displays", "DS1")["bus"]["nets"]["clock"].is_null());
}

#[test]
fn existing_boards_keep_their_sections() {
    for (file, input) in [
        (
            "alone.kicad_pcb",
            include_str!("boards/knobs/knobs.kicad_pcb"),
        ),
        ("alone.brd", include_str!("boards/knobs/knobs-eagle.brd")),
    ] {
        let (data, _) = read(file, input);
        for list in ["displays", "motors", "haptics"] {
            assert!(data.get(list).is_none());
        }
    }
}

fn board(footprints: &str) -> String {
    let start = KICAD.find("\t(footprint").unwrap();
    let end = KICAD.find("\t(gr_rect").unwrap();
    format!("{}{footprints}{}", &KICAD[..start], &KICAD[end..])
}
fn footprint(reference: &str, pads: &str) -> String {
    format!("(footprint \"Motor\" (layer \"F.Cu\") (at 110 110) (property \"Reference\" \"{reference}\") (property \"Value\" \"DC motor\") {pads})\n")
}
fn pad(number: &str, net: &str) -> String {
    format!("(pad \"{number}\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"{net}\"))")
}
#[test]
fn part_pin_text_and_net_limits_are_not_silent() {
    let many: String = (0..=10_000)
        .map(|i| footprint(&format!("M{i}"), ""))
        .collect();
    let (data, notes) = read("many.kicad_pcb", &board(&many));
    assert_eq!(data["motors"].as_array().unwrap().len(), 10_000);
    assert!(notes.contains("after the first 10000 are left out"));
    let pads: String = (0..=512).map(|i| pad(&i.to_string(), "A")).collect();
    let long = "N".repeat(257);
    let wide = format!(
        "{}{}",
        footprint("M1", &pads),
        footprint("M2", &pad("+", &long))
    );
    let (data, notes) = read("wide.kicad_pcb", &board(&wide));
    assert_eq!(
        part(&data, "motors", "M1")["pins"]
            .as_array()
            .unwrap()
            .len(),
        512
    );
    assert!(notes.contains("control pins beyond the size or count limit"));
    assert!(part(&data, "motors", "M2")["nets"]["plus"].is_null());
    assert!(notes.contains("long control net names"));
    let input = KICAD.replace("128x64", "999999999999999999999999x64");
    let (data, _) = read("alone.kicad_pcb", &input);
    assert!(part(&data, "displays", "DS1")["pixels"].is_null());
}

#[test]
fn new_entries_match_the_schema_fields() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../schemas/dutchman.board-data-1.schema.json"
    ))
    .unwrap();
    let (data, _) = read("displays.kicad_pcb", KICAD);
    for (list, definition) in [
        ("displays", "display"),
        ("motors", "motor"),
        ("haptics", "haptic"),
    ] {
        let shape = &schema["$defs"][definition];
        let keys: Vec<_> = shape["properties"].as_object().unwrap().keys().collect();
        let from: Vec<_> = shape["properties"]["from"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        for entry in data[list].as_array().unwrap() {
            assert_eq!(entry.as_object().unwrap().keys().collect::<Vec<_>>(), keys);
            assert_eq!(
                entry["from"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .collect::<Vec<_>>(),
                from
            );
        }
    }
}

#[test]
fn a_reference_alone_lists_nothing() {
    let parts = ["LCD", "Y-STEPPER0", "SERVO1"].map(|name| {
        footprint(name, &pad("1", "A"))
            .replace("\"Motor\"", "\"KK-156-4\"")
            .replace("DC motor", "")
    });
    let (data, _) = read("names.kicad_pcb", &board(&parts.concat()));
    for list in ["displays", "motors"] {
        assert!(data[list].as_array().is_none_or(Vec::is_empty), "{list}");
    }
}
