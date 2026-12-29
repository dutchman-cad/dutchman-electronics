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
use dutchman_board_core::{Budget, Note};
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

/// The message of the note at a path where something was left out.
fn reason(encoded: &Encoded, path: &str) -> String {
    let path = format!("/boards/b1/{path}");
    let mut notes = encoded.notes.iter();
    let note = notes.find(|n| n.code == "target.feature_dropped" && n.field_paths.contains(&path));
    note.unwrap().message.clone()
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
        // The two are on different layers, so their priorities have no meaning.
        assert!(!dropped(&encoded, &format!("zones/{zone}/priority")));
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

    // Holes that cross each other become one, and one inside another is no area of its own.
    for (holes, area) in [
        (
            json!([hole(8.0, 8.0, 12.0, 12.0), hole(10.0, 10.0, 14.0, 14.0)]),
            400.0 - 28.0,
        ),
        (
            json!([hole(8.0, 8.0, 16.0, 16.0), hole(10.0, 10.0, 12.0, 12.0)]),
            400.0 - 64.0,
        ),
    ] {
        value["boards"]["b1"]["zones"]["with_hole"]["boundary"][0]["holes"] = holes;
        let (text, encoded) = write(&value);
        assert_areas(&text, "polygon", &[area]);
        assert!(!dropped(&encoded, "zones/with_hole"));
        assert!(flattened(&encoded, "zones/with_hole/boundary/0"));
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
    zone["priority"] = json!(-3);
    zone["tie"] = json!("source_order");
    zone["island_removal"] = json!({"enabled":true,"min_area":0.5});
    zone["thermal"] = json!({"mode":"solid","gap":0.7});
    let (text, encoded) = write(&value);
    assert!(!text.contains("priority") && !text.contains("0.7"));
    assert!(text.contains("(connect_pads yes (clearance 0.5))"));
    assert!(text.contains("(island_removal_mode 2) (island_area_min 0.5)"));
    for key in ["name", "priority", "tie", "thermal/gap"] {
        assert!(dropped(&encoded, &format!("zones/plain/{key}")), "{key}");
    }
    let zone = &mut value["boards"]["b1"]["zones"]["plain"];
    // Without a saved fill, an unknown spoke width leaves the zone a zone.
    zone.as_object_mut().unwrap().remove("fill");
    zone["thermal"] = json!({"mode":"relief","gap":0.7,"spoke_count":4,"spoke_angle":45});
    let (text, encoded) = write(&value);
    assert!(
        text.contains("(fill yes (thermal_gap 0.7) (island_removal_mode 2) (island_area_min 0.5))")
    );
    for key in ["spoke_width", "spoke_count"] {
        assert!(dropped(&encoded, &format!("zones/plain/thermal/{key}")));
    }
    // KiCad keeps the angle on the pads. No round pad of its net lies in this zone, so none is lost.
    assert!(!dropped(&encoded, "zones/plain/thermal/spoke_angle"));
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
        // The gap in KiCad's grid would be past the largest number.
        json!({"pitch":1e300,"angle":45,"width":0.5}),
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
    // One piece outside the envelope keeps the whole fill of that layer out.
    let mut value = only("zones");
    let fill = &mut value["boards"]["b1"]["zones"]["plain"]["fill"];
    fill["engine"] = json!("example-fill");
    fill["regions"]["bot_cu"].as_array_mut().unwrap().push(
        json!({"outer":[{"curve":{"type":"ellipse","center":{"x":20,"y":15},"rx":2,"ry":1}}]}),
    );
    let (text, encoded) = write(&value);
    assert_areas(&text, "filled_polygon", &[300.0]);
    assert!(dropped(&encoded, "zones/plain/fill/regions/bot_cu"));
    assert!(dropped(&encoded, "zones/plain/fill/engine"));
}

#[test]
fn several_layers_stay_one_zone_and_one_rule_area() {
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["zones"].as_object_mut().unwrap().remove("with_hole");
    board["zones"]["plain"]["layers"] = json!(["bot_cu", "top_cu"]);
    board["keepouts"]["quiet"]["layers"] = json!([]);
    let (text, encoded) = write(&value);
    // The layers are listed from the front to the back.
    let both = "(layers \"F.Cu\" \"B.Cu\")";
    assert_eq!(text.matches("(zone (net \"GND\") ").count(), 1);
    assert!(text.contains(&format!("(zone (net \"GND\") {both} (hatch edge 0.5) ")));
    // Only the layer with a saved fill gets one.
    assert_areas(&text, "filled_polygon", &[800.0]);
    assert!(text.contains("(filled_polygon (layer \"B.Cu\")"));
    assert!(!flattened(&encoded, "zones/plain/layers"));
    let rule_area = format!("(zone {both} (hatch edge 0.5) (keepout ");
    assert_eq!(text.matches(&rule_area).count(), 1, "{text}");
    assert!(!flattened(&encoded, "keepouts/quiet"));
    assert!(dropped(&encoded, "keepouts/quiet/layers"));
}

#[test]
fn a_fill_on_each_layer_goes_into_the_one_zone() {
    let mut value = only("zones");
    let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
    zones.remove("with_hole");
    zones["plain"]["layers"] = json!(["bot_cu", "top_cu"]);
    let fill = zones["plain"]["fill"]["regions"]["bot_cu"].clone();
    zones["plain"]["fill"]["regions"]["top_cu"] = fill;
    let (text, _) = write(&value);
    assert_eq!(text.matches("(zone ").count(), 1, "{text}");
    assert_areas(&text, "filled_polygon", &[800.0, 800.0]);
    let front = text.find("(filled_polygon (layer \"F.Cu\")").unwrap();
    let back = text.find("(filled_polygon (layer \"B.Cu\")").unwrap();
    assert!(front < back);
}

#[test]
fn a_rule_area_for_each_area_of_a_keepout() {
    let mut value = only("keepouts");
    let keepout = &mut value["boards"]["b1"]["keepouts"]["quiet"];
    keepout["layers"] = json!(["bot_cu", "top_cu"]);
    keepout["name"] = json!("a \"b\"");
    keepout["regions"] = json!([
        rectangle(5.0, 5.0, 15.0, 15.0),
        rectangle(25.0, 5.0, 37.0, 15.0)
    ]);
    let (text, encoded) = write(&value);
    let rule_area = "(zone (layers \"F.Cu\" \"B.Cu\") (name \"a \\\"b\\\"\") (hatch edge 0.5) \
                     (keepout ";
    assert_eq!(text.matches(rule_area).count(), 2, "{text}");
    assert!(flattened(&encoded, "keepouts/quiet"));
    assert!(!dropped(&encoded, "keepouts/quiet/name"));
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
    // Copper on an inner layer that the stack leaves out has no place, and the note says so.
    let mut outside = value.clone();
    let board = &mut outside["boards"]["b1"];
    board["layers"]["in_c"] = json!({"kind":"copper","side":"internal"});
    board["zones"]["plain"]["layers"] = json!(["in_c"]);
    board["copper_regions"] = example()["boards"]["b1"]["copper_regions"].clone();
    board["copper_regions"]["ell"]["layer"] = json!("in_c");
    let (text, encoded) = write(&outside);
    assert!(!text.contains("(zone (net \"GND\")") && !text.contains("(gr_poly"));
    for path in ["zones/plain/layers/0", "copper_regions/ell"] {
        // The note on the whole layer lists the region too.
        let listed = format!("/boards/b1/{path}");
        let why = "The layer stack does not list this inner copper layer";
        let found = |n: &Note| n.field_paths.contains(&listed) && n.message.starts_with(why);
        assert!(encoded.notes.iter().any(found), "{path}");
    }
    value["boards"]["b1"]
        .as_object_mut()
        .unwrap()
        .remove("stackup");
    let (text, encoded) = write(&value);
    assert!(!text.contains("(zone (net \"GND\")"));
    let reason = reason(&encoded, "zones/plain/layers/0");
    assert!(reason.starts_with("KiCad needs an even number of copper layers"));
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
    // The half disc is a line and two quarter arcs, so its list has three entries.
    assert_eq!(text.matches(" (arc (start ").count(), 4);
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

/// How many entries each point list of a `gr_poly` has.
fn entries(text: &str) -> Vec<usize> {
    text.split("(gr_poly ")
        .skip(1)
        .map(|part| {
            let shape = part.split("(stroke ").next().unwrap();
            shape.matches("(xy ").count() + shape.matches("(arc ").count()
        })
        .collect()
}

#[test]
fn arcs_that_make_a_circle_are_written_as_one() {
    use std::f64::consts::PI;
    let mut value = only("copper_regions");
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    // A disc of radius 3 as two half circles.
    ell["regions"] = json!([
        {"outer":[arc([36.0, 8.0], 3.0, 0.0, 180.0), arc([36.0, 8.0], 3.0, 180.0, 180.0)]}
    ]);
    let (text, _) = write(&value);
    assert!(text.contains("(gr_circle (center 36 -8) (end 39 -8) "));
    assert!(!text.contains("(gr_poly "));

    // A half disc of radius 3 that starts with its arc, and a lens of two arcs of radius 5 whose
    // centers are 6 apart: each has two edges, and its list needs three entries.
    let half = arc([20.0, 8.0], 3.0, 90.0, 180.0);
    let angle = 0.8_f64.asin().to_degrees();
    let lens = json!([
        arc([7.0, 20.0], 5.0, -angle, 2.0 * angle),
        arc([13.0, 20.0], 5.0, 180.0 - angle, 2.0 * angle)
    ]);
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["regions"] = json!([
        {"outer":[half, line([20.0, 5.0], [20.0, 11.0])]},
        {"outer":lens}
    ]);
    let (text, encoded) = write(&value);
    let counts = entries(&text);
    assert_eq!(counts.len(), 2);
    assert!(counts.iter().all(|n| *n >= 3), "{counts:?}");
    let found = rings(&text, "gr_poly");
    let turn = 2.0 * angle.to_radians();
    for (ring, area) in found.iter().zip([4.5 * PI, 25.0 * (turn - turn.sin())]) {
        let got = ring_area(ring);
        assert!((got - area).abs() < 0.001, "{got} is not {area}");
    }
    for i in 0..2 {
        let path = format!("copper_regions/ell/regions/{i}");
        assert!(!dropped(&encoded, &path));
    }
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
    // An elliptical hole has no exact form, so the region is left out with a note.
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["regions"][0]["holes"] = json!([[
        {"curve":{"type":"ellipse","center":{"x":35,"y":24},"rx":2,"ry":1},"reversed":true}
    ]]);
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

// ----- circular arcs with holes -----

type Xy = (f64, f64);
/// The start, the middle when it is an arc, and the end of one written edge.
type Edge = (Xy, Option<Xy>, Xy);

fn apart(a: Xy, b: Xy) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Every `(token ... (pts ...))` as closed edges, with Y up again.
fn rings(text: &str, token: &str) -> Vec<Vec<Edge>> {
    text.split(&format!("({token} "))
        .skip(1)
        .map(|part| {
            let list = part.split("(pts").nth(1).unwrap();
            let mut depth = 1;
            let end = list
                .find(|c: char| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    depth == 0
                })
                .unwrap();
            let words: Vec<&str> = list[..end]
                .split([' ', '(', ')'])
                .filter(|w| !w.is_empty())
                .collect();
            let xy = |i: usize| -> Xy {
                (
                    words[i].parse().unwrap(),
                    -words[i + 1].parse::<f64>().unwrap(),
                )
            };
            let mut pieces: Vec<Edge> = Vec::new();
            let mut i = 0;
            while i < words.len() {
                if words[i] == "xy" {
                    pieces.push((xy(i + 1), None, xy(i + 1)));
                    i += 3;
                } else {
                    let names = [words[i], words[i + 1], words[i + 4], words[i + 7]];
                    assert_eq!(names, ["arc", "start", "mid", "end"]);
                    pieces.push((xy(i + 2), Some(xy(i + 5)), xy(i + 8)));
                    i += 10;
                }
            }
            let next = pieces.iter().cycle().skip(1);
            let mut edges = Vec::new();
            for (piece, next) in pieces.iter().zip(next) {
                if piece.1.is_some() {
                    edges.push(*piece);
                }
                if piece.2 != next.0 {
                    edges.push((piece.2, None, next.0));
                }
            }
            edges
        })
        .collect()
}

/// The center of the circle through three points.
fn center((a, b, c): (Xy, Xy, Xy)) -> Xy {
    let (bx, by, cx, cy) = (b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1);
    let d = 2.0 * (bx * cy - by * cx);
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    (a.0 + (cy * b2 - by * c2) / d, a.1 + (bx * c2 - cx * b2) / d)
}

/// The exact area inside a ring: the polygon of its corners, and the slice between each arc and
/// its chord.
fn ring_area(ring: &[Edge]) -> f64 {
    ring.iter()
        .map(|(a, mid, b)| {
            let chord = (a.0 * b.1 - b.0 * a.1) / 2.0;
            let slice = mid.map_or(0.0, |m| {
                let c = center((*a, m, *b));
                let r = apart(c, *a);
                let half = 2.0 * (apart(*a, m) / (2.0 * r)).asin();
                let side = (m.0 - a.0) * (b.1 - a.1) - (m.1 - a.1) * (b.0 - a.0);
                (r * r / 2.0 * (2.0 * half - (2.0 * half).sin())).copysign(side)
            });
            chord + slice
        })
        .sum::<f64>()
        .abs()
}

fn arc(center: [f64; 2], radius: f64, start: f64, sweep: f64) -> Value {
    json!({"curve":{"type":"arc","center":{"x":center[0],"y":center[1]},"radius":radius,
        "start_angle":start,"sweep":sweep}})
}

fn round(center: [f64; 2], radius: f64, reversed: bool) -> Value {
    json!([{"curve":{"type":"circle","center":{"x":center[0],"y":center[1]},"radius":radius},
        "reversed":reversed}])
}

/// The 10 by 8 rectangle from (30, 20) to (40, 28), counterclockwise.
fn plate() -> Value {
    contour(&[[30.0, 20.0], [40.0, 20.0], [40.0, 28.0], [30.0, 28.0]])
}

/// The example with one copper region of this shape on top copper, on net GND.
fn region(outer: Value, holes: Value) -> Value {
    let mut value = only("copper_regions");
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["net"] = json!({"state":"net","id":"n_gnd"});
    ell["regions"] = json!([{"outer":outer,"holes":holes}]);
    value
}

/// Writes one region and checks its layer, net, exact area, and notes.
fn one_ring(outer: Value, holes: Value, area: f64) -> Vec<Edge> {
    let (text, encoded) = write(&region(outer, holes));
    assert!(text
        .contains("(stroke (width 0) (type default)) (fill yes) (layer \"F.Cu\") (net \"GND\"))"));
    assert!(!dropped(&encoded, "copper_regions/ell/regions/0"));
    assert!(flattened(&encoded, "copper_regions/ell/regions/0/holes"));
    let mut found = rings(&text, "gr_poly");
    assert_eq!(found.len(), 1);
    let got = ring_area(&found[0]);
    assert!((got - area).abs() < 0.001, "{got} is not {area}");
    found.remove(0)
}

fn has_line(ring: &[Edge], a: Xy, b: Xy) -> bool {
    ring.iter()
        .any(|e| e.1.is_none() && apart(e.0, a) < 1e-6 && apart(e.2, b) < 1e-6)
}

/// The bridge is there in both directions, so it covers no area.
fn assert_bridge(ring: &[Edge], from: Xy, to: Xy) {
    assert!(has_line(ring, from, to), "{from:?} to {to:?}: {ring:?}");
    assert!(has_line(ring, to, from), "{to:?} to {from:?}: {ring:?}");
}

fn arcs(ring: &[Edge]) -> Vec<Edge> {
    ring.iter().filter(|e| e.1.is_some()).copied().collect()
}

#[test]
fn a_hole_level_with_an_almost_level_edge_keeps_its_copper() {
    // 40 by 30 with a notch of 10 by 10 on the left, a 3 by 3 hole, and a triangle of 3.
    // The long sides of the notch are 0.000000002 mm off level, as rounding in a source leaves them.
    let outer = contour(&[
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 30.0],
        [0.0, 30.0],
        [0.0, 20.0],
        [10.0, 20.000_000_002],
        [10.0, 9.999_999_998],
        [0.0, 10.0],
    ]);
    let square = hole(15.0, 20.000_000_002_5, 18.0, 23.000_000_002_5);
    let triangle = contour(&[[15.0, 9.999_999_997_5], [18.0, 9.0], [18.0, 7.0]]);
    let ring = one_ring(outer, json!([square, triangle]), 1200.0 - 100.0 - 9.0 - 3.0);
    // Each bridge starts at the near end of the edge.
    assert_bridge(&ring, (10.0, 20.0), (15.0, 20.0));
    assert_bridge(&ring, (10.0, 10.0), (15.0, 10.0));
}

#[test]
fn a_round_hole_is_two_half_circles() {
    use std::f64::consts::PI;
    // 10 by 8, less a disc of radius 1.
    let ring = one_ring(plate(), json!([round([35.0, 24.0], 1.0, true)]), 80.0 - PI);
    assert_bridge(&ring, (30.0, 24.0), (34.0, 24.0));
    let halves = arcs(&ring);
    assert_eq!(halves.len(), 2);
    assert!(apart(halves[0].0, (34.0, 24.0)) < 1e-9);
    assert!(apart(halves[0].1.unwrap(), (35.0, 25.0)) < 1e-9);
    assert!(apart(halves[0].2, (36.0, 24.0)) < 1e-9);
    assert!(apart(halves[1].1.unwrap(), (35.0, 23.0)) < 1e-9);
    assert!(apart(halves[1].2, (34.0, 24.0)) < 1e-9);
}

#[test]
fn a_small_clearance_circle_is_written_as_chords() {
    use std::f64::consts::PI;
    // 10 by 8 with its right side a half disc, less a disc of radius 0.5, the size of a clearance
    // circle. The convex half disc keeps its arc.
    let outer = json!([
        line([30.0, 20.0], [40.0, 20.0]),
        arc([40.0, 24.0], 4.0, -90.0, 180.0),
        line([40.0, 28.0], [30.0, 28.0]),
        line([30.0, 28.0], [30.0, 20.0]),
    ]);
    let holes = json!([round([35.0, 24.0], 0.5, true)]);
    let area = 80.0 + 8.0 * PI - PI / 4.0;
    let ring = one_ring(outer.clone(), holes.clone(), area);
    assert_eq!(arcs(&ring).len(), 1);
    let center = (35.0, 24.0);
    let on_circle: Vec<&Edge> = ring
        .iter()
        .filter(|e| (apart(e.0, center) - 0.5).abs() < 1e-6)
        .filter(|e| (apart(e.2, center) - 0.5).abs() < 1e-6)
        .collect();
    assert!(on_circle.len() > 50);
    for (a, _, b) in on_circle {
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        assert!(apart(middle, center) > 0.5 - 0.000_201);
    }
    let (_, encoded) = write(&region(outer, holes));
    assert!(noted(
        &encoded,
        "geometry.approximated",
        "copper_regions/ell/regions/0"
    ));
}

#[test]
fn a_rounded_edge_keeps_round_and_straight_holes() {
    use std::f64::consts::PI;
    // The right side is a half disc of radius 4: 10 by 8, plus 8 pi, less pi, less 2 by 2.
    let outer = json!([
        line([30.0, 20.0], [40.0, 20.0]),
        arc([40.0, 24.0], 4.0, -90.0, 180.0),
        line([40.0, 28.0], [30.0, 28.0]),
        line([30.0, 28.0], [30.0, 20.0]),
    ]);
    let holes = json!([round([40.0, 24.0], 1.0, true), hole(32.0, 22.0, 34.0, 24.0)]);
    let ring = one_ring(outer, holes, 76.0 + 7.0 * PI);
    // The round hole joins the corner of the straight one, which joins the left side.
    assert_bridge(&ring, (30.0, 22.0), (32.0, 22.0));
    assert_bridge(&ring, (34.0, 24.0), (39.0, 24.0));
    assert_eq!(arcs(&ring).len(), 3);
}

#[test]
fn a_bridge_splits_the_arc_it_meets() {
    use std::f64::consts::PI;
    // The left side is a half disc of radius 4 about (34, 24): 6 by 8, plus 8 pi, less 2 by 2.
    let outer = json!([
        line([34.0, 20.0], [40.0, 20.0]),
        line([40.0, 20.0], [40.0, 28.0]),
        line([40.0, 28.0], [34.0, 28.0]),
        arc([34.0, 24.0], 4.0, 90.0, 180.0),
    ]);
    let ring = one_ring(
        outer,
        json!([hole(35.0, 25.0, 37.0, 27.0)]),
        44.0 + 8.0 * PI,
    );
    // The bridge at Y 25 is 1 above the center, so it ends at 34 - sqrt(16 - 1).
    let to = (34.0 - 15f64.sqrt(), 25.0);
    assert_bridge(&ring, to, (35.0, 25.0));
    let parts = arcs(&ring);
    assert_eq!(parts.len(), 2);
    assert!(apart(parts[0].0, (34.0, 28.0)) < 1e-9);
    assert!(apart(parts[0].2, to) < 1e-9);
    assert_eq!(parts[1].0, parts[0].2);
    assert!(apart(parts[1].2, (34.0, 20.0)) < 1e-9);
    for (a, mid, b) in parts {
        for p in [a, mid.unwrap(), b] {
            assert!((apart(p, (34.0, 24.0)) - 4.0).abs() < 1e-9);
        }
    }
}

#[test]
fn round_holes_in_a_row_are_bridged_to_each_other() {
    use std::f64::consts::PI;
    let holes = json!([
        round([37.0, 24.0], 1.0, true),
        round([33.0, 24.0], 1.0, true)
    ]);
    let ring = one_ring(plate(), holes, 80.0 - 2.0 * PI);
    assert_bridge(&ring, (30.0, 24.0), (32.0, 24.0));
    assert_bridge(&ring, (34.0, 24.0), (36.0, 24.0));
    assert_eq!(arcs(&ring).len(), 4);
}

#[test]
fn a_bridge_may_graze_a_round_hole() {
    use std::f64::consts::PI;
    // The square's lower left corner is level with the top of the disc, where the bridge ends.
    let holes = json!([round([33.0, 22.0], 1.0, true), hole(36.0, 23.0, 38.0, 25.0)]);
    let ring = one_ring(plate(), holes, 76.0 - PI);
    assert_bridge(&ring, (33.0, 23.0), (36.0, 23.0));
    assert_eq!(arcs(&ring).len(), 3);
}

#[test]
fn a_hole_with_a_long_arc_starts_at_its_leftmost_point() {
    use std::f64::consts::PI;
    // Three quarters of a disc of radius 2, stored as a reversed counterclockwise arc.
    let mut long = arc([35.0, 24.0], 2.0, 0.0, 270.0);
    long["reversed"] = json!(true);
    let holes = json!([[
        line([35.0, 24.0], [35.0, 22.0]),
        long,
        line([37.0, 24.0], [35.0, 24.0]),
    ]]);
    let ring = one_ring(plate(), holes, 80.0 - 3.0 * PI);
    assert_bridge(&ring, (30.0, 24.0), (33.0, 24.0));
    // Two equal parts, one of them split again at the leftmost point.
    assert_eq!(arcs(&ring).len(), 3);
}

/// Writes one region of the 10 by 8 plate and checks the area of each ring, smallest first.
fn pieces(outer: Value, holes: Value, areas: &[f64]) -> Encoded {
    let (text, encoded) = write(&region(outer, holes.clone()));
    assert!(
        !dropped(&encoded, "copper_regions/ell/regions/0"),
        "{holes}"
    );
    let mut got: Vec<f64> = rings(&text, "gr_poly")
        .iter()
        .map(|r| ring_area(r))
        .collect();
    got.sort_by(f64::total_cmp);
    assert_eq!(got.len(), areas.len(), "{holes}: {got:?}");
    for (got, want) in got.iter().zip(areas) {
        // Each contour that is cut into chords may change by 0.001 mm2.
        assert!((got - want).abs() < 0.002, "{holes}: {got} is not {want}");
    }
    encoded
}

#[test]
fn holes_that_overlap_or_touch_are_one_hole() {
    use std::f64::consts::PI;
    let disc = |x: f64, y: f64| round([x, y], 1.0, true);
    // Centers 1 apart: the two discs cover 4 pi / 3 + sqrt(3) / 2.
    let lens = 4.0 * PI / 3.0 + 3f64.sqrt() / 2.0;
    let encoded = pieces(
        plate(),
        json!([disc(33.0, 24.0), disc(34.0, 24.0)]),
        &[80.0 - lens],
    );
    let path = "copper_regions/ell/regions/0";
    assert!(flattened(&encoded, path));
    assert!(noted(&encoded, "geometry.approximated", path));
    // Two that touch in a point, and the same one twice.
    pieces(
        plate(),
        json!([disc(33.0, 24.0), disc(35.0, 24.0)]),
        &[80.0 - 2.0 * PI],
    );
    pieces(
        plate(),
        json!([disc(33.0, 24.0), disc(33.0, 24.0)]),
        &[80.0 - PI],
    );
    // A disc in a disc, and a corner on a disc.
    pieces(
        plate(),
        json!([round([35.0, 24.0], 2.0, true), disc(35.0, 24.0)]),
        &[80.0 - 4.0 * PI],
    );
    pieces(
        plate(),
        json!([disc(33.0, 24.0), hole(34.0, 24.0, 36.0, 26.0)]),
        &[76.0 - PI],
    );
    // Squares that share a whole side, and part of one.
    pieces(
        plate(),
        json!([hole(32.0, 22.0, 34.0, 24.0), hole(34.0, 22.0, 36.0, 24.0)]),
        &[72.0],
    );
    pieces(
        plate(),
        json!([hole(32.0, 22.0, 34.0, 24.0), hole(34.0, 23.0, 36.0, 25.0)]),
        &[72.0],
    );
}

#[test]
fn a_hole_on_or_over_the_edge_becomes_part_of_it() {
    use std::f64::consts::PI;
    let disc = |x: f64, y: f64| json!([round([x, y], 1.0, true)]);
    // Touching the left side and the top, and half of the disc outside.
    pieces(plate(), disc(31.0, 24.0), &[80.0 - PI]);
    pieces(plate(), disc(35.0, 27.0), &[80.0 - PI]);
    pieces(plate(), disc(30.0, 24.0), &[80.0 - PI / 2.0]);
    // Center 0.5 inside the side: 2 pi / 3 + sqrt(3) / 4 of the disc lies on the copper.
    let inside = 2.0 * PI / 3.0 + 3f64.sqrt() / 4.0;
    pieces(plate(), disc(30.5, 24.0), &[80.0 - inside]);
    // A disc that touches its round boundary from inside.
    pieces(
        round([35.0, 24.0], 4.0, false),
        disc(35.0, 27.0),
        &[15.0 * PI],
    );
}

#[test]
fn holes_that_cut_the_copper_leave_each_piece() {
    // Three squares of 2 by 4 that overlap, from below the plate to above it. A valid hole starts
    // inside the outline, so the lowest one starts at its upper left corner.
    let holes = json!([
        contour(&[[34.0, 23.0], [36.0, 23.0], [36.0, 19.0], [34.0, 19.0]]),
        hole(34.0, 22.0, 36.0, 26.0),
        hole(34.0, 25.0, 36.0, 29.0),
    ]);
    pieces(plate(), holes.clone(), &[32.0, 32.0]);
    // As a zone boundary, each piece is a zone of its own.
    let mut value = only("zones");
    let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
    zones.remove("with_hole");
    zones["plain"].as_object_mut().unwrap().remove("fill");
    zones["plain"]["boundary"] = json!([{"outer":plate(),"holes":holes}]);
    let (text, _) = write(&value);
    assert_eq!(text.matches("(zone ").count(), 2);
    assert_areas(&text, "polygon", &[32.0, 32.0]);
}

#[test]
fn a_hole_away_from_the_others_keeps_its_arcs() {
    use std::f64::consts::PI;
    let holes = json!([
        round([33.0, 24.0], 1.0, true),
        round([33.5, 24.0], 1.0, true),
        round([38.0, 24.0], 1.0, true),
    ]);
    let (text, _) = write(&region(plate(), holes));
    let found = rings(&text, "gr_poly");
    assert_eq!(found.len(), 1);
    assert_eq!(arcs(&found[0]).len(), 2);
    // Centers 0.5 apart: two discs less their lens.
    let lens = 2.0 * 0.25f64.acos() - 0.25 * 3.75f64.sqrt();
    let want = 80.0 - PI - (2.0 * PI - lens);
    let got = ring_area(&found[0]);
    assert!((got - want).abs() < 0.002, "{got} is not {want}");
}

#[test]
fn too_many_overlapping_holes_end_in_a_note() {
    let holes: Vec<Value> = (0..100_000)
        .map(|i| round([33.0 + f64::from(i) * 1e-6, 24.0], 1.0, true))
        .collect();
    let (text, encoded) = write(&region(plate(), Value::Array(holes)));
    assert!(!text.contains("(gr_poly "));
    assert!(dropped(&encoded, "copper_regions/ell/regions/0"));
}

/// The largest distance the note at this path states, in millimeters.
fn stated_deviation(encoded: &Encoded, path: &str) -> f64 {
    let path = format!("/boards/b1/{path}");
    let note = encoded
        .notes
        .iter()
        .find(|n| {
            n.code == "target.intent_flattened"
                && n.field_paths.contains(&path)
                && n.message.contains("chords")
        })
        .unwrap();
    let words: Vec<&str> = note.message.split(' ').collect();
    let unit = words.iter().position(|w| *w == "mm").unwrap();
    words[unit - 1].parse().unwrap()
}

/// Every edge near a circle is a chord with both ends on it, as close to it as stated.
fn assert_chords(ring: &[Edge], center: Xy, radius: f64, stated: f64) {
    let chords: Vec<_> = ring
        .iter()
        .filter(|e| {
            [e.0, e.2]
                .iter()
                .all(|p| (apart(*p, center) - radius).abs() < 1e-9)
        })
        .collect();
    assert!(chords.len() >= 8);
    let mut largest = 0f64;
    for (a, mid, b) in chords {
        assert!(mid.is_none());
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        largest = largest.max(radius - apart(middle, center));
    }
    assert!(largest <= stated, "{largest} is more than {stated}");
    assert!(stated - largest < 2e-6, "{largest} is less than {stated}");
    assert!(stated < 0.001);
}

#[test]
fn a_round_clearance_in_a_fill_is_written_as_chords() {
    use std::f64::consts::PI;
    let mut value = only("zones");
    let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
    zones.remove("with_hole");
    zones["plain"]["fill"]["regions"]["bot_cu"][0]["holes"] =
        json!([round([25.0, 15.0], 0.5, true)]);
    let (text, encoded) = write(&value);
    assert!(text.contains("(zone (net \"GND\") (layer \"B.Cu\")"));
    assert!(text.contains("(filled_polygon (layer \"B.Cu\") (pts"));
    assert!(!text.contains("(arc "));
    // 40 by 20, less a disc of radius 0.5.
    let fill = &rings(&text, "filled_polygon")[0];
    let got = ring_area(fill);
    assert!((got - (800.0 - PI / 4.0)).abs() < 0.001, "{got}");
    assert_bridge(fill, (5.0, 15.0), (24.5, 15.0));
    let path = "zones/plain/fill/regions/bot_cu";
    assert!(!dropped(&encoded, path));
    assert_chords(fill, (25.0, 15.0), 0.5, stated_deviation(&encoded, path));
    // The straight boundary is exact and has no such note.
    assert_areas(&text, "polygon", &[800.0]);
    assert!(!flattened(&encoded, "zones/plain/boundary/0"));
}

#[test]
fn round_zone_boundaries_and_keepouts_are_written_as_chords() {
    use std::f64::consts::PI;
    let mut value = example();
    let board = &mut value["boards"]["b1"];
    board["copper_regions"] = json!({});
    board["zones"].as_object_mut().unwrap().remove("with_hole");
    let plain = board["zones"]["plain"].as_object_mut().unwrap();
    plain.remove("fill");
    plain["boundary"] = json!([{"outer":round([15.0, 15.0], 1.0, false)}]);
    // 6 by 6, less a disc of radius 1.
    board["keepouts"]["quiet"]["regions"][0]["holes"] = json!([round([33.0, 21.0], 1.0, true)]);
    let (text, encoded) = write(&value);
    assert!(!text.contains("(arc "));
    let found = rings(&text, "polygon");
    assert_eq!(found.len(), 2);
    for (ring, area, center, path) in [
        (&found[0], PI, (15.0, 15.0), "zones/plain/boundary/0"),
        (
            &found[1],
            36.0 - PI,
            (33.0, 21.0),
            "keepouts/quiet/regions/0",
        ),
    ] {
        let got = ring_area(ring);
        assert!((got - area).abs() < 0.001, "{got} is not {area}");
        assert_chords(ring, center, 1.0, stated_deviation(&encoded, path));
    }
    assert!(flattened(&encoded, "keepouts/quiet/regions/0/holes"));
}

#[test]
fn the_work_budget_bounds_the_chords() {
    let budget = Budget {
        max_work_units: 40_000,
        ..Budget::default()
    };
    // Only the number of chords grows with the radius.
    for (radius, fits) in [(1.0, true), (90_000.0, false)] {
        let mut value = only("zones");
        let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
        zones.remove("with_hole");
        let plain = zones["plain"].as_object_mut().unwrap();
        plain.remove("fill");
        plain["boundary"] = json!([{"outer":round([25.0, 15.0], radius, false)}]);
        let doc: Document = serde_json::from_value(value).unwrap();
        assert!(encode(&doc, &Budget::default(), false).is_ok());
        assert_eq!(encode(&doc, &budget, false).is_ok(), fits, "{radius}");
    }
}

/// A clockwise or counterclockwise rectangle as a region without holes.
fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    json!({"outer": contour(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])})
}

/// The zone `plain` alone, with these boundary regions and saved fills.
fn of_regions(boundary: Value, fill: Value) -> (String, Encoded) {
    let mut value = only("zones");
    let zones = &mut value["boards"]["b1"]["zones"];
    zones.as_object_mut().unwrap().remove("with_hole");
    let zone = &mut zones["plain"];
    zone["boundary"] = boundary;
    zone["priority"] = json!(2);
    zone["fill"]["regions"]["bot_cu"] = fill;
    write(&value)
}

/// The written zones, each as its own piece of text.
fn written_zones(text: &str) -> Vec<String> {
    let parts = text.split("(zone ").skip(1);
    parts.map(|part| format!("(zone {part}")).collect()
}

/// Each written zone has the settings of the zone of the document, and these areas.
fn assert_zones(text: &str, want: &[(f64, &[f64])]) {
    let zones = written_zones(text);
    assert_eq!(zones.len(), want.len(), "{text}");
    for (zone, (outline, fills)) in zones.iter().zip(want) {
        assert!(
            zone.starts_with(
                "(zone (net \"GND\") (layer \"B.Cu\") (hatch edge 0.5) \
                 (priority 2) (connect_pads (clearance 0.5)) (min_thickness 0.25) \
                 (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))\n"
            ),
            "{zone}"
        );
        assert_areas(zone, "polygon", &[*outline]);
        assert_areas(zone, "filled_polygon", fills);
    }
}

fn note_at(encoded: &Encoded, path: &str, part: &str) -> bool {
    let path = format!("/boards/b1/{path}");
    encoded
        .notes
        .iter()
        .any(|n| n.field_paths.contains(&path) && n.message.contains(part))
}

#[test]
fn regions_apart_become_a_zone_each_with_its_own_fill() {
    let (text, encoded) = of_regions(
        json!([
            rectangle(5.0, 5.0, 15.0, 15.0),
            rectangle(25.0, 5.0, 37.0, 15.0)
        ]),
        json!([
            rectangle(26.0, 6.0, 34.0, 14.0),
            rectangle(6.0, 6.0, 13.0, 13.0)
        ]),
    );
    assert_zones(&text, &[(100.0, &[49.0]), (120.0, &[64.0])]);
    assert!(note_at(
        &encoded,
        "zones/plain/boundary",
        "2 separate zones"
    ));
    assert!(flattened(&encoded, "zones/plain/boundary"));
    assert!(!dropped(&encoded, "zones/plain"));
    assert!(!dropped(&encoded, "zones/plain/fill/regions/bot_cu"));
}

#[test]
fn overlapping_regions_are_one_zone() {
    let (text, encoded) = of_regions(
        json!([
            rectangle(5.0, 5.0, 15.0, 15.0),
            rectangle(10.0, 5.0, 20.0, 15.0)
        ]),
        json!([
            rectangle(6.0, 6.0, 9.0, 9.0),
            rectangle(16.0, 6.0, 19.0, 9.0)
        ]),
    );
    assert_zones(&text, &[(150.0, &[9.0, 9.0])]);
    assert!(note_at(&encoded, "zones/plain/boundary", "one zone"));
    assert!(flattened(&encoded, "zones/plain/boundary"));
}

#[test]
fn a_region_in_the_hole_of_another_is_a_zone_of_its_own() {
    let mut ring = rectangle(5.0, 5.0, 25.0, 25.0);
    ring["holes"] = json!([hole(10.0, 10.0, 20.0, 20.0)]);
    let (text, encoded) = of_regions(
        json!([ring, rectangle(12.0, 12.0, 18.0, 18.0)]),
        json!([
            rectangle(13.0, 13.0, 17.0, 17.0),
            rectangle(6.0, 6.0, 9.0, 9.0)
        ]),
    );
    assert_zones(&text, &[(300.0, &[9.0]), (36.0, &[16.0])]);
    assert!(flattened(&encoded, "zones/plain/boundary/0/holes"));
    assert!(note_at(
        &encoded,
        "zones/plain/boundary",
        "2 separate zones"
    ));
}

#[test]
fn regions_that_share_edges_are_joined_and_those_that_share_a_point_are_not() {
    // Four bars around a 10 by 10 hole: 400 - 100.
    let (text, encoded) = of_regions(
        json!([
            rectangle(5.0, 5.0, 25.0, 10.0),
            rectangle(5.0, 20.0, 25.0, 25.0),
            rectangle(5.0, 10.0, 10.0, 20.0),
            rectangle(20.0, 10.0, 25.0, 20.0),
        ]),
        json!([rectangle(6.0, 6.0, 9.0, 9.0)]),
    );
    assert_zones(&text, &[(300.0, &[9.0])]);
    assert!(note_at(
        &encoded,
        "zones/plain/boundary",
        "cuts with no width"
    ));
    let (text, _) = of_regions(
        json!([
            rectangle(5.0, 5.0, 15.0, 15.0),
            rectangle(15.0, 15.0, 25.0, 25.0)
        ]),
        json!([]),
    );
    assert_zones(&text, &[(100.0, &[]), (100.0, &[])]);
}

#[test]
fn a_saved_fill_outside_every_zone_is_left_out() {
    let (text, encoded) = of_regions(
        json!([
            rectangle(5.0, 5.0, 15.0, 15.0),
            rectangle(25.0, 5.0, 35.0, 15.0)
        ]),
        json!([
            // The whole second region: every corner is on its outline.
            rectangle(25.0, 5.0, 35.0, 15.0),
            rectangle(40.0, 20.0, 42.0, 22.0),
        ]),
    );
    assert_zones(&text, &[(100.0, &[]), (100.0, &[100.0])]);
    assert!(dropped(&encoded, "zones/plain/fill/regions/bot_cu"));
}

/// A zone that cannot be written keeps its current fill as plain copper.
#[test]
fn the_current_fill_of_a_zone_left_out_stays_as_copper() {
    let mut value = only("zones");
    value["boards"]["b1"]["zones"]["plain"]["boundary"] = json!([
        {"outer":[{"curve":{"type":"ellipse","center":{"x":20,"y":15},"rx":2,"ry":1}}]}
    ]);
    let (text, encoded) = write(&value);
    assert!(dropped(&encoded, "zones/plain"));
    assert_areas(&text, "gr_poly", &[800.0]);
    // The zone's copper is there, so the note does not call it missing.
    let notes = encoded.notes.iter().map(|n| n.message.as_str());
    let note: Vec<_> = notes
        .filter(|m| m.contains("The outline of this zone"))
        .collect();
    assert_eq!(note.len(), 1, "{note:?}");
    assert!(
        note[0].contains("there is no KiCad zone for it"),
        "{note:?}"
    );
}

/// A refill with KiCad's own values would open connections, so a zone with a saved fill and an
/// unknown setting is written as that copper.
#[test]
fn a_filled_zone_with_an_unknown_setting_is_written_as_its_copper() {
    for key in ["clearance", "min_width", "thermal"] {
        let mut value = only("zones");
        let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
        zones.remove("with_hole");
        zones["plain"].as_object_mut().unwrap().remove(key);
        let (text, encoded) = write(&value);
        assert!(!text.contains("(zone "), "{key}");
        assert_areas(&text, "gr_poly", &[800.0]);
        assert!(text.contains("(net \"GND\"))"), "{key}");
        assert!(flattened(&encoded, "zones/plain"), "{key}");
    }
}

/// The tokens that KiCad 10.0.9 loaded, filled by, and saved back: see the writer page.
#[test]
fn no_connection_and_island_removal_are_written() {
    let mut value = only("zones");
    let zones = value["boards"]["b1"]["zones"].as_object_mut().unwrap();
    zones.remove("with_hole");
    // Without a connection there is no gap or spoke to state, so the zone stays a zone.
    zones["plain"]["thermal"] = json!({"mode":"none"});
    let (text, encoded) = write(&value);
    assert!(text.contains("(connect_pads no (clearance 0.5)) (min_thickness 0.25) (fill yes)"));
    assert!(!dropped(&encoded, "zones/plain/thermal"));
    assert!(!flattened(&encoded, "zones/plain"));

    for (islands, tokens) in [
        (json!({"enabled":false}), "(island_removal_mode 1)"),
        (json!({"enabled":true}), "(island_removal_mode 0)"),
        (
            json!({"enabled":true,"min_area":12.5}),
            "(island_removal_mode 2) (island_area_min 12.5)",
        ),
    ] {
        value["boards"]["b1"]["zones"]["plain"]["island_removal"] = islands;
        let (text, encoded) = write(&value);
        assert!(text.contains(&format!("(fill yes {tokens})")), "{tokens}");
        assert!(!dropped(&encoded, "zones/plain/island_removal"));
    }
    // An area means nothing where every island stays.
    value["boards"]["b1"]["zones"]["plain"]["island_removal"] =
        json!({"enabled":false,"min_area":12.5});
    let (text, encoded) = write(&value);
    assert!(!text.contains("island_area_min"));
    assert!(dropped(&encoded, "zones/plain/island_removal/min_area"));
}

/// An unknown priority is a loss only where a zone overlaps another one on its layer.
#[test]
fn zones_with_no_priority_are_noted_only_where_they_overlap() {
    let mut value = only("zones");
    let zones = &mut value["boards"]["b1"]["zones"];
    // Both on the bottom: (5, 5) to (45, 25) and (5, 5) to (25, 25).
    let layers = zones["plain"]["layers"].clone();
    zones["with_hole"]["layers"] = layers;
    // Its saved fill names the other layer.
    zones["with_hole"].as_object_mut().unwrap().remove("fill");
    let (text, encoded) = write(&value);
    assert!(!text.contains("(priority "));
    let note = encoded
        .notes
        .iter()
        .find(|n| n.message.contains("overlap other zones"))
        .unwrap();
    assert_eq!(note.count, 2);
    assert!(note.message.contains("2 zone(s) on B.Cu"));
    for zone in ["plain", "with_hole"] {
        assert!(dropped(&encoded, &format!("zones/{zone}/priority")));
    }
    // One stated priority leaves only the other unknown.
    value["boards"]["b1"]["zones"]["with_hole"]["priority"] = json!(1);
    let (_, encoded) = write(&value);
    assert!(dropped(&encoded, "zones/plain/priority"));
    assert!(!dropped(&encoded, "zones/with_hole/priority"));

    // Side by side along the edge x = 45, they share no area.
    let zones = &mut value["boards"]["b1"]["zones"];
    let beside = contour(&[[45.0, 5.0], [50.0, 5.0], [50.0, 25.0], [45.0, 25.0]]);
    zones["with_hole"]["boundary"] = json!([{ "outer": beside }]);
    zones["with_hole"]
        .as_object_mut()
        .unwrap()
        .remove("priority");
    let (_, encoded) = write(&value);
    for zone in ["plain", "with_hole"] {
        assert!(!dropped(&encoded, &format!("zones/{zone}/priority")));
    }
}

/// KiCad fills the higher priority first, and no token means 0.
#[test]
fn a_zone_priority_is_written() {
    let mut value = only("zones");
    value["boards"]["b1"]["zones"]["plain"]["priority"] = json!(2);
    value["boards"]["b1"]["zones"]["with_hole"]["priority"] = json!(0);
    let (text, encoded) = write(&value);
    assert_eq!(text.matches("(priority ").count(), 1);
    assert!(text.contains("(hatch edge 0.5) (priority 2) "));
    for zone in ["plain", "with_hole"] {
        assert!(!dropped(&encoded, &format!("zones/{zone}/priority")));
    }
}

/// The copper regions written for a plate of 10 by 8 with one hole.
fn holed_plate(hole: Value) -> (String, Encoded) {
    let mut value = only("copper_regions");
    let plate = contour(&[[30.0, 20.0], [40.0, 20.0], [40.0, 28.0], [30.0, 28.0]]);
    value["boards"]["b1"]["copper_regions"]["ell"]["regions"] =
        json!([{"outer":plate,"holes":[hole]}]);
    write(&value)
}

#[test]
fn a_hole_that_starts_outside_the_copper_is_cut_from_it() {
    // 2 by 2 of the 4 by 2 hole lie on the plate.
    let (text, encoded) = holed_plate(hole(38.0, 22.0, 42.0, 24.0));
    let rings = areas(&text, "gr_poly");
    assert!(rings.iter().any(|a| (a - 76.0).abs() < 1e-6), "{rings:?}");
    assert!(flattened(&encoded, "copper_regions/ell/regions/0"));
}

#[test]
fn a_hole_that_touches_the_copper_from_outside_takes_nothing() {
    let diamond = contour(&[[40.0, 24.0], [41.0, 25.0], [42.0, 24.0], [41.0, 23.0]]);
    let (text, _) = holed_plate(diamond);
    let rings = areas(&text, "gr_poly");
    assert!(rings.iter().any(|a| (a - 80.0).abs() < 1e-6), "{rings:?}");
}

#[test]
fn a_hole_that_is_the_outline_leaves_no_copper() {
    let (_, encoded) = holed_plate(hole(30.0, 20.0, 40.0, 28.0));
    assert!(dropped(&encoded, "copper_regions/ell/regions/0"));
}

/// The corners of two circles all lie on one line, but the copper between them is there.
#[test]
fn a_ring_of_copper_between_two_circles_is_written() {
    let circle =
        |radius: f64| json!({"type":"circle","center":{"x":35.0,"y":24.0},"radius":radius});
    let mut value = only("copper_regions");
    value["boards"]["b1"]["copper_regions"]["ell"]["regions"] = json!([{
        "outer":[{"curve":circle(3.0)}],
        "holes":[[{"curve":circle(1.0),"reversed":true}]]
    }]);
    let (text, encoded) = write(&value);
    assert!(!dropped(&encoded, "copper_regions/ell/regions/0"));
    assert!(text.contains("(gr_poly"));
}

#[test]
fn a_curved_hole_over_the_edge_is_cut_from_the_copper() {
    // A circle of radius 1 whose center is on the edge: half of it, pi / 2, lies on the plate.
    let circle = json!([{"curve":{"type":"arc","center":{"x":40.0,"y":24.0},"radius":1.0,"start_angle":0.0,"sweep":-360.0}}]);
    let (_, encoded) = holed_plate(circle);
    assert!(!dropped(&encoded, "copper_regions/ell/regions/0"));
    assert!(flattened(&encoded, "copper_regions/ell/regions/0"));
    assert!(noted(
        &encoded,
        "geometry.approximated",
        "copper_regions/ell/regions/0"
    ));
}

/// The board with this cut-out in its outline of 50 by 30: the ends of each line written on
/// `Edge.Cuts`, and the result.
fn cut_board(cutout: Value) -> (Vec<[f64; 4]>, Encoded) {
    let mut value = only("copper_regions");
    value["boards"]["b1"]["copper_regions"] = json!({});
    value["boards"]["b1"]["boundary"][0]["holes"] = json!([cutout]);
    let (text, encoded) = write(&value);
    let number = |part: &str, token: &str| -> [f64; 2] {
        let rest = part.split(token).nth(1).unwrap();
        let mut numbers = rest.split(')').next().unwrap().split_whitespace();
        [(); 2].map(|()| numbers.next().unwrap().parse().unwrap())
    };
    let lines = text
        .lines()
        .filter(|l| l.starts_with("(gr_line") && l.contains("Edge.Cuts"))
        .map(|l| {
            let (a, b) = (number(l, "(start "), number(l, "(end "));
            [a[0], a[1], b[0], b[1]]
        })
        .collect();
    (lines, encoded)
}

/// The length of the lines together.
fn length(lines: &[[f64; 4]]) -> f64 {
    lines.iter().map(|l| (l[2] - l[0]).hypot(l[3] - l[1])).sum()
}

#[test]
fn a_cut_out_over_the_board_edge_is_cut_into_the_outline() {
    // A notch of 2 by 4 in the right edge: the outline gets 2 + 2 longer, from 160 to 164.
    let (lines, encoded) = cut_board(hole(48.0, 10.0, 52.0, 14.0));
    assert!((length(&lines) - 164.0).abs() < 1e-3, "{lines:?}");
    assert!(flattened(&encoded, "boundary/0/holes"));

    // A cut-out inside the board stays a contour of its own: 160 and 12.
    let (lines, encoded) = cut_board(hole(10.0, 10.0, 12.0, 14.0));
    assert_eq!(lines.len(), 8);
    assert!((length(&lines) - 172.0).abs() < 1e-3, "{lines:?}");
    assert!(!flattened(&encoded, "boundary/0/holes"));
}

#[test]
fn a_joined_outline_has_no_segment_shorter_than_a_micrometer() {
    // A cut-out of 1 by 2 that reaches 0.0003 mm out of another one of 2 by 4.
    let mut value = only("copper_regions");
    value["boards"]["b1"]["copper_regions"] = json!({});
    value["boards"]["b1"]["boundary"][0]["holes"] = json!([
        hole(10.0, 10.0, 12.0, 14.0),
        hole(11.9997, 11.0, 14.0, 13.0)
    ]);
    let (text, encoded) = write(&value);
    assert!(flattened(&encoded, "boundary/0/holes"));
    let lines = text
        .lines()
        .filter(|l| l.starts_with("(gr_line") && l.contains("Edge.Cuts"));
    for line in lines {
        let numbers: Vec<f64> = line
            .split("(stroke")
            .next()
            .unwrap()
            .split([' ', '(', ')'])
            .filter_map(|part| part.parse().ok())
            .collect();
        let long = (numbers[2] - numbers[0]).hypot(numbers[3] - numbers[1]);
        assert!(long >= 0.001, "{line}");
    }
}

/// A square copper region of `GND` on the top, with its lower left corner at `(x, y)`.
fn pour(x: f64, y: f64) -> Value {
    let corners = [[x, y], [x + 4.0, y], [x + 4.0, y + 4.0], [x, y + 4.0]];
    json!({
        "net": {"state": "net", "id": "n_gnd"},
        "layer": "top_cu",
        "regions": [{"outer": contour(&corners)}]
    })
}

/// The pours, and one `GND` track on the top from `(20, 10)` to `(25, 10)`.
fn with_a_track(pours: Value) -> Value {
    let mut value = only("copper_regions");
    value["boards"]["b1"]["copper_regions"] = pours;
    value["boards"]["b1"]["routes"] = json!({"r1": {
        "net": {"state": "net", "id": "n_gnd"},
        "layer": "top_cu",
        "path": [line([20.0, 10.0], [25.0, 10.0])],
        "width": {"type": "fixed", "width": 0.25},
        "cap": "round",
        "join": "round"
    }});
    value
}

/// The count and the paths of each note about copper that touches no pad, via, or track.
fn lone(value: &Value) -> Vec<(u64, Vec<String>)> {
    let (_, encoded) = write(value);
    encoded
        .notes
        .iter()
        .filter(|n| n.message.contains("touch no pad, via, or track"))
        .map(|n| (n.count, n.field_paths.clone()))
        .collect()
}

fn pour_paths(ids: &[&str]) -> Vec<String> {
    let path = |id: &&str| format!("/boards/b1/copper_regions/{id}");
    ids.iter().map(path).collect()
}

#[test]
fn a_pour_that_touches_nothing_of_its_net_is_named() {
    let value = with_a_track(json!({"a": pour(5.0, 15.0)}));
    assert_eq!(lone(&value), vec![(1, pour_paths(&["a"]))]);
}

#[test]
fn pours_that_touch_each_other_alone_are_one_piece() {
    let value = with_a_track(json!({"a": pour(5.0, 15.0), "b": pour(8.0, 17.0)}));
    assert_eq!(lone(&value), vec![(1, pour_paths(&["a", "b"]))]);
}

#[test]
fn a_pour_that_touches_a_track_is_not_named() {
    // Across the end of the track, around the whole track, and joined through another pour.
    for pours in [
        json!({"a": pour(18.0, 8.0)}),
        json!({"a": {
            "net": {"state": "net", "id": "n_gnd"},
            "layer": "top_cu",
            "regions": [{"outer": contour(&[[15.0, 5.0], [30.0, 5.0], [30.0, 15.0], [15.0, 15.0]])}]
        }}),
        json!({"a": pour(18.0, 8.0), "b": pour(15.0, 8.0)}),
    ] {
        assert!(lone(&with_a_track(pours)).is_empty());
    }
}

#[test]
fn a_pour_that_is_all_its_net_has_needs_no_connection() {
    let mut value = only("copper_regions");
    value["boards"]["b1"]["copper_regions"] = json!({"a": pour(5.0, 15.0)});
    assert!(lone(&value).is_empty());
}

#[test]
fn the_saved_copper_of_a_zone_is_not_named() {
    let mut value = with_a_track(json!({}));
    value["boards"]["b1"]["zones"] = example()["boards"]["b1"]["zones"].clone();
    let (text, _) = write(&value);
    assert!(text.contains("(filled_polygon "));
    assert!(lone(&value).is_empty());
}

#[test]
fn each_of_many_nets_is_counted_by_its_own_pours() {
    let mut value = only("copper_regions");
    let board = &mut value["boards"]["b1"];
    board["copper_regions"] = json!({});
    for i in 0..300 {
        let id = format!("lone{i:03}");
        board["nets"][&id] = json!({"net_name": format!("N \"{i}\"")});
        let x = 5.0 + 10.0 * f64::from(i);
        for (end, layer) in [("a", "top_cu"), ("b", "bot_cu")] {
            let mut region = pour(x, 100.0);
            region["net"] = json!({"state": "net", "id": id});
            region["layer"] = json!(layer);
            board["copper_regions"][format!("{id}{end}")] = region;
        }
    }
    let (_, encoded) = write(&value);
    let found: Vec<_> = encoded
        .notes
        .iter()
        .filter(|n| n.message.contains("touch no pad, via, or track"))
        .collect();
    assert_eq!(found.len(), 300);
    for note in found {
        assert_eq!(note.count, 1);
        assert_eq!(note.field_paths.len(), 2);
        let id = note.field_paths[0].rsplit('/').next().unwrap();
        let number: u32 = id[4..7].parse().unwrap();
        let name = format!("on net N \"{number}\" touch");
        assert!(note.message.contains(&name), "{}", note.message);
    }
}

/// The corners of each `gr_poly`, as written.
fn polygons(text: &str) -> Vec<Vec<[f64; 2]>> {
    text.split("(gr_poly (pts")
        .skip(1)
        .map(|part| {
            let list = part.split("(stroke ").next().unwrap();
            list.split("(xy ")
                .skip(1)
                .map(|entry| {
                    let mut numbers = entry.split([' ', ')']);
                    let mut next = || numbers.next().unwrap().parse().unwrap();
                    [next(), next()]
                })
                .collect()
        })
        .collect()
}

fn area_of(ring: &[[f64; 2]]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let twice: f64 = ring
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    (twice / 2.0).abs()
}

/// A rectangle 30 by 10 mm whose upper edge has `teeth` corners.
fn comb(teeth: u32) -> Value {
    let step = 30.0 / f64::from(teeth - 1);
    let mut corners = vec![[0.0, 0.0], [30.0, 0.0]];
    corners.extend((0..teeth).rev().map(|i| {
        let high = if i % 2 == 0 { 10.0 } else { 9.5 };
        [f64::from(i) * step, high]
    }));
    contour(&corners)
}

#[test]
fn a_large_copper_area_is_written_in_pieces_with_the_same_area() {
    let mut value = only("copper_regions");
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["net"] = json!({"state":"net","id":"n_gnd"});
    ell["regions"] = json!([{"outer":comb(2501)}]);
    let (text, encoded) = write(&value);
    let pieces = polygons(&text);
    assert!(pieces.len() >= 3, "{}", pieces.len());
    assert!(pieces.iter().all(|p| p.len() <= 1000));
    // The rectangle less half a tooth's depth on average.
    let covered: f64 = pieces.iter().map(Vec::as_slice).map(area_of).sum();
    assert!((covered - 30.0 * 9.75).abs() < 1e-6, "{covered}");
    assert_eq!(
        text.matches("(layer \"F.Cu\") (net \"GND\"))").count(),
        pieces.len()
    );
    assert!(!text.contains("(zone "));
    assert!(flattened(&encoded, "copper_regions/ell/regions/0"));
    let message = format!("written as {} pieces that share their edges", pieces.len());
    assert!(encoded.notes.iter().any(|n| n.message.contains(&message)));
}

#[test]
fn a_copper_area_at_the_limit_stays_one_shape() {
    let mut value = only("copper_regions");
    let ell = &mut value["boards"]["b1"]["copper_regions"]["ell"];
    ell["regions"] = json!([{"outer":comb(998)}]);
    let (text, encoded) = write(&value);
    assert_eq!(polygons(&text).len(), 1);
    assert_eq!(polygons(&text)[0].len(), 1000);
    assert!(!encoded
        .notes
        .iter()
        .any(|n| n.message.contains("pieces that share their edges")));
}

#[test]
fn a_zone_on_two_layers_gets_the_fill_rules_of_each() {
    // A board of 10 by 10 whose zone fill stays 1 mm from the edge on the front and 2 mm on the
    // back, with a project that allows copper closer to the edge than KiCad's 0.5 mm.
    let mut edge = String::new();
    for (from, to) in [
        ("0 0", "10 0"),
        ("10 0", "10 10"),
        ("10 10", "0 10"),
        ("0 10", "0 0"),
    ] {
        edge.push_str(&format!(
            "(gr_line (start {from}) (end {to}) (layer \"Edge.Cuts\"))\n"
        ));
    }
    let board = format!(
        "(kicad_pcb\n{edge}(zone (layers \"F.Cu\" \"B.Cu\") (connect_pads (clearance 0.3))\n\
         (filled_polygon (layer \"F.Cu\") (pts (xy 1 1) (xy 9 1) (xy 9 9) (xy 1 9)))\n\
         (filled_polygon (layer \"B.Cu\") (pts (xy 2 2) (xy 8 2) (xy 8 8) (xy 2 8)))\n)\n)\n"
    );
    let project = json!({"board":{"design_settings":{"rules":{"min_copper_edge_clearance":0.1}}}});
    let file = |bytes: String| Encoded {
        bytes: bytes.into_bytes(),
        notes: Vec::new(),
    };
    let doc: Document = serde_json::from_value(example()).unwrap();
    let rules = dutchman_board_format_kicad::encode_zone_rules(
        &doc,
        &file(board),
        &file(project.to_string()),
        &Budget::default(),
    )
    .unwrap()
    .unwrap();
    let rules = String::from_utf8(rules.bytes).unwrap();
    for layer in ["F.Cu", "B.Cu"] {
        let rule = format!("(rule \"zones keep from the edge on {layer}\"");
        assert!(rules.contains(&rule), "{rules}");
    }
}

#[test]
fn a_zone_in_a_group_states_one_id_and_the_group_lists_it() {
    // Numbers: one `uuid` for each of the two zones; the first keeps an ID of our own form with
    // number 1, so the new group ID starts after the block of 256 numbers that holds it.
    let first = "00000000-0000-4000-8000-000000000001";
    let second = "0f8fad5b-d9cb-469f-a165-70867728950e";
    let mut value = only("zones");
    value["boards"]["b1"]["zones"]["plain"]["attributes"] =
        json!({"kicad.zone": "yes", "kicad.uuid": first});
    value["boards"]["b1"]["zones"]["with_hole"]["attributes"] =
        json!({"kicad.zone": "yes", "kicad.uuid": second});
    value["boards"]["b1"]["groups"] = json!({"g": {"name": "pair", "members": [
        {"kind": "zone", "id": "plain"},
        {"kind": "zone", "id": "with_hole"}
    ]}});
    let (text, encoded) = write(&value);
    assert_eq!(text.matches("(uuid ").count(), 3);
    assert_eq!(text.matches(&format!("(uuid \"{first}\")")).count(), 1);
    assert_eq!(text.matches(&format!("(uuid \"{second}\")")).count(), 1);
    assert!(text.contains(&format!(
        "(group \"pair\" (uuid \"00000000-0000-4000-8000-000000000100\") \
         (members \"{first}\" \"{second}\"))"
    )));
    assert!(!dropped(&encoded, "groups/g/members"));
}

#[test]
fn a_hole_in_saved_copper_is_named_by_the_path_of_its_region() {
    let mut value = only("zones");
    let zone = &mut value["boards"]["b1"]["zones"]["plain"];
    // Without what a refill follows, the saved copper is written as fixed shapes.
    zone.as_object_mut().unwrap().remove("clearance");
    let fill = &mut zone["fill"];
    let square = [[10.0, 10.0], [20.0, 10.0], [20.0, 20.0], [10.0, 20.0]];
    fill["validity"] = json!("current");
    fill["regions"] =
        json!({"bot_cu": [{"outer": contour(&square), "holes": [hole(12.0, 12.0, 14.0, 14.0)]}]});
    let (_, encoded) = write(&value);
    assert!(flattened(
        &encoded,
        "zones/plain/fill/regions/bot_cu/0/holes"
    ));
}
