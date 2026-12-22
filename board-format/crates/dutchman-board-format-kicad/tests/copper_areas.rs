//! Copper regions, zones, and keepouts: exact forms, exact areas, and a note for every loss.
//! The numbers come from `copper-areas.json` (listed in the examples README) and from the
//! changes each test makes to it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::{encode, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../examples/valid/copper-areas.json")).unwrap()
}

/// The example with one kind of area only, so that a count is of that kind.
fn only(kind: &str) -> Value {
    let mut value = example();
    for other in ["zones", "copper_regions", "keepouts"] {
        if other != kind {
            value["boards"]["b1"][other] = json!({});
        }
    }
    value
}

fn write(value: &Value) -> (String, Encoded) {
    let doc: Document = serde_json::from_value(value.clone()).unwrap();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let again = encode(&doc, &Budget::default(), false).unwrap();
    assert_eq!(encoded.bytes, again.bytes);
    (String::from_utf8(encoded.bytes.clone()).unwrap(), encoded)
}

fn noted(encoded: &Encoded, code: &str, path: &str) -> bool {
    let path = format!("/boards/b1/{path}");
    encoded
        .notes
        .iter()
        .any(|n| n.code == code && n.field_paths.contains(&path))
}

fn dropped(encoded: &Encoded, path: &str) -> bool {
    noted(encoded, "target.feature_dropped", path)
}

fn flattened(encoded: &Encoded, path: &str) -> bool {
    noted(encoded, "target.intent_flattened", path)
}

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

fn contour(corners: &[[f64; 2]]) -> Value {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| line(*a, *b))
        .collect()
}

/// A clockwise rectangle, for a hole.
fn hole(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    contour(&[[x0, y0], [x0, y1], [x1, y1], [x1, y0]])
}

/// The area of every `(token ... (pts (xy ..)))` in the text, by the shoelace formula.
fn areas(text: &str, token: &str) -> Vec<f64> {
    text.split(&format!("({token} "))
        .skip(1)
        .map(|part| {
            let points: Vec<(f64, f64)> = part
                .split("(pts")
                .nth(1)
                .unwrap()
                .split("))")
                .next()
                .unwrap()
                .split("(xy ")
                .skip(1)
                .map(|p| {
                    let mut numbers = p
                        .trim_end_matches([' ', ')'])
                        .split(' ')
                        .map(|n| n.parse().unwrap());
                    (numbers.next().unwrap(), numbers.next().unwrap())
                })
                .collect();
            let next = points.iter().cycle().skip(1);
            let twice: f64 = points
                .iter()
                .zip(next)
                .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                .sum();
            twice.abs() / 2.0
        })
        .collect()
}

fn assert_areas(text: &str, token: &str, want: &[f64]) {
    let got = areas(text, token);
    assert_eq!(got.len(), want.len(), "{token}: {got:?}");
    for (got, want) in got.iter().zip(want) {
        assert!((got - want).abs() < 0.001, "{token}: {got} is not {want}");
    }
}

#[test]
fn the_example_uses_the_forms_of_our_boards() {
    let (text, encoded) = write(&example());
    assert!(text.contains(
        "(gr_poly (pts (xy 30 -5) (xy 40 -5) (xy 40 -8) (xy 33 -8) (xy 33 -12) (xy 30 -12)) \
         (stroke (width 0) (type default)) (fill yes) (layer \"F.Cu\"))"
    ));
    assert!(text.contains(
        "(zone (net \"GND\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.5)) \
         (min_thickness 0.25) (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))\n\
         (polygon (pts (xy 5 -5) (xy 45 -5) (xy 45 -25) (xy 5 -25)))\n\
         (filled_polygon (layer \"B.Cu\") (pts (xy 5 -5) (xy 45 -5) (xy 45 -25) (xy 5 -25)))\n)"
    ));
    assert!(text.contains(
        "(zone (layer \"F.Cu\") (hatch edge 0.5) (keepout (tracks not_allowed) \
         (vias not_allowed) (pads allowed) (copperpour not_allowed) (footprints allowed))\n\
         (polygon (pts (xy 30 -18) (xy 36 -18) (xy 36 -24) (xy 30 -24))))"
    ));
    // Zones in ID order, then the keepout: 800, 400 - 100, and 36 mm2.
    assert_areas(&text, "polygon", &[800.0, 300.0, 36.0]);
    assert_areas(&text, "filled_polygon", &[800.0, 300.0]);
    assert_areas(&text, "gr_poly", &[42.0]);
    // What is written loses its old aggregate note, and what is unknown gets its own.
    for path in ["zones", "copper_regions", "keepouts", "keepouts/quiet"] {
        assert!(!dropped(&encoded, path), "{path}");
    }
    for zone in ["plain", "with_hole"] {
        assert!(!dropped(&encoded, &format!("zones/{zone}")));
        assert!(dropped(&encoded, &format!("zones/{zone}/priority")));
        assert!(dropped(&encoded, &format!("zones/{zone}/island_removal")));
    }
    assert!(flattened(&encoded, "zones/with_hole/boundary/0/holes"));
    assert!(!flattened(&encoded, "zones/plain/boundary/0/holes"));
}

#[test]
fn several_holes_are_bridged_with_the_exact_area() {
    let mut value = only("zones");
    let zones = &mut value["boards"]["b1"]["zones"];
    zones.as_object_mut().unwrap().remove("plain");
    let region = &mut zones["with_hole"]["boundary"][0];
    // Two holes in a row, one whose bridge meets a corner of another hole, and a slanted one.
    region["holes"] = json!([
        hole(16.0, 8.0, 18.0, 10.0),
        hole(8.0, 8.0, 10.0, 10.0),
        hole(12.0, 10.0, 14.0, 14.0),
        contour(&[[8.0, 18.0], [10.0, 20.0], [12.0, 18.0], [10.0, 16.0]]),
    ]);
    let (text, _) = write(&value);
    // 400 - 4 - 4 - 8 - 8 (a square of diagonal 4).
    assert_areas(&text, "polygon", &[376.0]);

    // Holes that cross each other, and one inside another, have no exact single ring.
    for holes in [
        json!([hole(8.0, 8.0, 12.0, 12.0), hole(10.0, 10.0, 14.0, 14.0)]),
        json!([hole(8.0, 8.0, 16.0, 16.0), hole(10.0, 10.0, 12.0, 12.0)]),
    ] {
        value["boards"]["b1"]["zones"]["with_hole"]["boundary"][0]["holes"] = holes;
        let (text, encoded) = write(&value);
        assert!(!text.contains("(zone "));
        assert!(dropped(&encoded, "zones/with_hole"));
    }
}

#[test]
fn unknown_zone_values_are_left_out_with_notes() {
    let mut value = only("zones");
    let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
    zones.remove("with_hole");
    let zone = zones["plain"].as_object_mut().unwrap();
    for key in [
        "net",
        "clearance",
        "min_width",
        "thermal",
        "fill_style",
        "fill",
    ] {
        zone.remove(key);
    }
    let (text, encoded) = write(&value);
    assert!(text.contains("(zone (layer \"B.Cu\") (hatch edge 0.5) (fill yes)\n(polygon "));
    for key in [
        "net",
        "clearance",
        "min_width",
        "thermal",
        "fill_style",
        "priority",
        "island_removal",
    ] {
        assert!(dropped(&encoded, &format!("zones/plain/{key}")), "{key}");
    }
    // A deliberate "no net" is known: it has no token and no note.
    value["boards"]["b1"]["zones"]["plain"]["net"] = json!({"state":"unconnected"});
    let (text, encoded) = write(&value);
    assert!(text.contains("(zone (layer \"B.Cu\")"));
    assert!(!dropped(&encoded, "zones/plain/net"));
}

#[test]
fn unsupported_zone_settings_are_named() {
    let mut value = only("zones");
    let zone = &mut value["boards"]["b1"]["zones"]["plain"];
    zone["name"] = json!("Ground");
    zone["priority"] = json!(3);
    zone["tie"] = json!("source_order");
    zone["island_removal"] = json!({"enabled":true,"min_area":0.5});
    zone["thermal"] = json!({"mode":"solid","gap":0.7});
    let (text, encoded) = write(&value);
    assert!(!text.contains("priority") && !text.contains("0.7"));
    for key in ["name", "priority", "tie", "island_removal", "thermal"] {
        assert!(dropped(&encoded, &format!("zones/plain/{key}")), "{key}");
    }
    value["boards"]["b1"]["zones"]["plain"]["thermal"] =
        json!({"mode":"relief","gap":0.7,"spoke_count":4,"spoke_angle":45});
    let (text, encoded) = write(&value);
    assert!(text.contains("(fill yes (thermal_gap 0.7))"));
    for key in ["spoke_width", "spoke_count", "spoke_angle"] {
        assert!(dropped(&encoded, &format!("zones/plain/thermal/{key}")));
    }
}

#[test]
fn a_hatch_keeps_its_pitch_and_width() {
    // The numbers of k10-feature-sweep.README.txt: lines 0.5, gaps 1, 45 degrees.
    let mut value = only("zones");
    let zone = &mut value["boards"]["b1"]["zones"]["plain"];
    zone["fill_style"] = json!("hatched");
    zone["hatch"] = json!({"pitch":1.5,"angle":45,"width":0.5});
    zone["thermal"] = json!({"mode":"relief","gap":0.4,"spoke_width":0.3});
    let (text, encoded) = write(&value);
    assert!(text.contains(
        "(fill yes (mode hatch) (thermal_gap 0.4) (thermal_bridge_width 0.3) \
         (hatch_thickness 0.5) (hatch_gap 1) (hatch_orientation 45))"
    ));
    assert!(!dropped(&encoded, "zones/plain/hatch"));
    for hatch in [
        json!({"pitch":1.5,"angle":30,"width":0.5}),
        json!({"pitch":0.5,"angle":45,"width":0.5}),
    ] {
        value["boards"]["b1"]["zones"]["plain"]["hatch"] = hatch;
        let (text, encoded) = write(&value);
        assert!(!text.contains("(mode hatch)"));
        assert!(dropped(&encoded, "zones/plain/hatch"));
        assert!(dropped(&encoded, "zones/plain/fill_style"));
    }
}

#[test]
fn only_a_current_fill_is_saved() {
    for validity in ["stale", "unknown"] {
        let mut value = only("zones");
        value["boards"]["b1"]["zones"]["plain"]["fill"]["validity"] = json!(validity);
        let (text, encoded) = write(&value);
        assert_areas(&text, "polygon", &[800.0, 300.0]);
        assert_areas(&text, "filled_polygon", &[300.0]);
        assert!(dropped(&encoded, "zones/plain/fill"));
    }
    // One curved piece keeps the whole fill of that layer out.
    let mut value = only("zones");
    let fill = &mut value["boards"]["b1"]["zones"]["plain"]["fill"];
    fill["engine"] = json!("example-fill");
    fill["regions"]["bot_cu"]
        .as_array_mut()
        .unwrap()
        .push(json!({"outer":[{"curve":{"type":"circle","center":{"x":20,"y":15},"radius":2}}]}));
    let (text, encoded) = write(&value);
    assert_areas(&text, "filled_polygon", &[300.0]);
    assert!(dropped(&encoded, "zones/plain/fill/regions/bot_cu"));
    assert!(dropped(&encoded, "zones/plain/fill/engine"));
}

#[test]
fn several_layers_become_one_area_each() {
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["zones"].as_object_mut().unwrap().remove("with_hole");
    board["zones"]["plain"]["layers"] = json!(["bot_cu", "top_cu"]);
    board["keepouts"]["quiet"]["layers"] = json!([]);
    let (text, encoded) = write(&value);
    assert_eq!(text.matches("(zone (net \"GND\") (layer ").count(), 2);
    // Only the layer with a saved fill gets one.
    assert_areas(&text, "filled_polygon", &[800.0]);
    assert!(flattened(&encoded, "zones/plain/layers"));
    for layer in ["F.Cu", "B.Cu"] {
        let rule_area = format!("(zone (layer \"{layer}\") (hatch edge 0.5) (keepout ");
        assert_eq!(text.matches(&rule_area).count(), 1);
    }
    assert!(flattened(&encoded, "keepouts/quiet"));
    assert!(dropped(&encoded, "keepouts/quiet/layers"));
}

#[test]
fn an_internal_layer_needs_a_written_stack() {
    let mut value = only("zones");
    let board = &mut value["boards"]["b1"];
    for id in ["in_a", "in_b"] {
        board["layers"][id] = json!({"kind":"copper","side":"internal"});
    }
    board["stackup"]["strata"] = json!([
        {"id":"s1","layer":"top_cu","thickness":0.035},
        {"id":"d1","thickness":0.2},
        {"id":"s2","layer":"in_b","thickness":0.0175},
        {"id":"d2","thickness":1.095},
        {"id":"s3","layer":"in_a","thickness":0.0175},
        {"id":"d3","thickness":0.2},
        {"id":"s4","layer":"bot_cu","thickness":0.035}
    ]);
    let zone = &mut board["zones"]["plain"];
    zone["layers"] = json!(["in_a"]);
    zone.as_object_mut().unwrap().remove("fill");
    // The stack order gives the name, not the ID order.
    let (text, _) = write(&value);
    assert!(text.contains("(zone (net \"GND\") (layer \"In2.Cu\")"));
    // The order is enough: an unknown thickness does not lose the zone.
    value["boards"]["b1"]["stackup"]["strata"][1]
        .as_object_mut()
        .unwrap()
        .remove("thickness");
    let (text, _) = write(&value);
    assert!(text.contains("(zone (net \"GND\") (layer \"In2.Cu\")"));
    assert!(!text.contains("(stackup"));
    value["boards"]["b1"]
        .as_object_mut()
        .unwrap()
        .remove("stackup");
    let (text, encoded) = write(&value);
    assert!(!text.contains("(zone (net \"GND\")"));
    assert!(dropped(&encoded, "zones/plain/layers/0"));
}

#[test]
fn copper_regions_keep_arcs_and_circles_exact() {
    let mut value = only("copper_regions");
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["net"] = json!({"state":"net","id":"n_gnd"});
    // A circle, a half disc, and three quarters of a disc, all of radius 3.
    ell["regions"] = json!([
        {"outer":[{"curve":{"type":"circle","center":{"x":36,"y":8},"radius":3}}]},
        {"outer":[
            line([20.0, 5.0], [20.0, 11.0]),
            {"curve":{"type":"arc","center":{"x":20,"y":8},"radius":3,"start_angle":90,"sweep":180}}
        ]},
        {"outer":[
            line([10.0, 20.0], [13.0, 20.0]),
            {"curve":{"type":"arc","center":{"x":10,"y":20},"radius":3,"start_angle":0,"sweep":270}},
            line([10.0, 17.0], [10.0, 20.0])
        ]},
        {"outer":contour(&[[30.0, 20.0], [40.0, 20.0], [40.0, 28.0], [30.0, 28.0]]),
         "holes":[hole(32.0, 22.0, 34.0, 24.0)]}
    ]);
    let (text, encoded) = write(&value);
    assert!(text.contains(
        "(gr_circle (center 36 -8) (end 39 -8) (stroke (width 0) (type default)) (fill yes) \
         (layer \"F.Cu\") (net \"GND\"))"
    ));
    assert_eq!(text.matches("(gr_poly ").count(), 3);
    assert_eq!(text.matches("(layer \"F.Cu\") (net \"GND\"))").count(), 4);
    assert_eq!(text.matches(" (arc (start ").count(), 3);
    assert!(!text.contains("(zone "));
    // The square with a square hole is one bridged ring.
    assert!(flattened(&encoded, "copper_regions/ell/regions/3/holes"));
    for i in 0..4 {
        assert!(!dropped(
            &encoded,
            &format!("copper_regions/ell/regions/{i}")
        ));
    }
    assert!(!dropped(&encoded, "copper_regions/ell/net"));
}

#[test]
fn a_copper_region_with_holes_keeps_its_exact_area() {
    let mut value = only("copper_regions");
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["regions"] = json!([
        {"outer":contour(&[[30.0, 20.0], [40.0, 20.0], [40.0, 28.0], [30.0, 28.0]]),
         "holes":[hole(32.0, 22.0, 34.0, 24.0), hole(36.0, 22.0, 37.0, 25.0)]}
    ]);
    ell["net"] = json!({"state":"unknown"});
    let (text, encoded) = write(&value);
    // 10 by 8, less 2 by 2, less 1 by 3.
    assert_areas(&text, "gr_poly", &[73.0]);
    assert!(!text.contains("(layer \"F.Cu\") (net"));
    assert!(dropped(&encoded, "copper_regions/ell/net"));
    // A round hole has no exact straight form, so the region is left out with a note.
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["regions"][0]["holes"] =
        json!([[{"curve":{"type":"circle","center":{"x":35,"y":24},"radius":1},"reversed":true}]]);
    let (text, encoded) = write(&value);
    assert!(!text.contains("(gr_poly "));
    assert!(dropped(&encoded, "copper_regions/ell/regions/0"));
}

#[test]
fn keepouts_outside_the_rule_area_form_are_named() {
    let mut value = only("keepouts");
    value["boards"]["b1"]["keepouts"]["quiet"]["restriction"] = json!("allow");
    let (text, encoded) = write(&value);
    assert!(!text.contains("(zone "));
    assert!(dropped(&encoded, "keepouts/quiet"));

    let mut value = only("keepouts");
    let quiet = &mut value["boards"]["b1"]["keepouts"]["quiet"];
    quiet["affects"] = json!(["pad", "component"]);
    quiet["regions"][0]["holes"] = json!([hole(32.0, 20.0, 34.0, 22.0)]);
    let (text, encoded) = write(&value);
    assert!(text.contains(
        "(keepout (tracks allowed) (vias allowed) (pads not_allowed) (copperpour allowed) \
         (footprints not_allowed))"
    ));
    assert_areas(&text, "polygon", &[32.0]);
    assert!(flattened(&encoded, "keepouts/quiet/regions/0/holes"));
}

#[test]
fn the_budgets_bound_the_areas() {
    let doc: Document = serde_json::from_value(example()).unwrap();
    let full = encode(&doc, &Budget::default(), false).unwrap().bytes.len() as u64;
    let budget = Budget {
        max_output_bytes: full - 1,
        ..Budget::default()
    };
    assert!(encode(&doc, &budget, false).is_err());
}
