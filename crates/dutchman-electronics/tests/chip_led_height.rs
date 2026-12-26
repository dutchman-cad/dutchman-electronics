#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::Path;

use dutchman_electronics::package::{self, Selection};
use serde_json::Value;

#[test]
fn an_0805_led_light_is_above_the_top_plane_and_mirrored_below_the_bottom_plane() {
    // We change only the package name of the CC0 fixture's 0603 LEDs. Its 1.6 mm pad
    // pitch also fits the 0805 rule; its README gives the part planes and coordinates.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/board-data/leds.kicad_pcb");
    let bytes = std::fs::read_to_string(&path)
        .unwrap()
        .replace("LED_0603_1608Metric", "LED_0805_2012Metric");
    let package =
        package::build_selected(&path, bytes.as_bytes(), &[], &[], &Selection::default()).unwrap();
    let data: Value = serde_json::from_slice(
        &package
            .files
            .iter()
            .find(|(name, _)| name == "board-data.json")
            .unwrap()
            .1,
    )
    .unwrap();
    for (reference, side, plane, sign) in
        [("D1", "top", 1.595, 1.0), ("D8", "bottom", -0.085, -1.0)]
    {
        let led = data["leds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["ref"] == reference)
            .unwrap();
        assert_eq!(led["side"], side);
        assert_eq!(
            data["led_types"][led["type"].as_str().unwrap()]["package"],
            "0805"
        );
        assert!((led["at"][2].as_f64().unwrap() - (plane + sign * 0.75)).abs() < 0.001);
    }
}
