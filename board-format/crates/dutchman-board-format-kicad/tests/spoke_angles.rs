#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use dutchman_board_core::Budget;
use dutchman_board_format_kicad::{encode, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn outline(low: f64, high: f64) -> Value {
    let points = [[low, low], [high, low], [high, high], [low, high]];
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| {
        json!({"curve": {"type": "line", "start": {"x": a[0], "y": a[1]}, "end": {"x": b[0], "y": b[1]}}})
    }).collect()
}

fn pad(number: &str) -> Value {
    json!({"number": number, "position": {"x": 5, "y": 5}, "padstack": {"layers": {
        "top": {"state": "shape", "shape": {"type": "circle", "diameter": 1.6}}
    }}})
}

fn example() -> Value {
    json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "spokes"},
        "boards": {"b": {
            "layers": {"top": {"kind": "copper", "side": "top"}, "bottom": {"kind": "copper", "side": "bottom"}},
            "nets": {"gnd": {"net_name": "GND"}, "sig": {"net_name": "SIG"}},
            "footprints": {"f": {"pads": {"round": pad("round")}}},
            "components": {"c": {
                "footprint": "f", "designator": "J1", "body_mode": "unknown",
                "placement": {"position": {"x": 0, "y": 0}, "side": "top"},
                "pad_nets": {"round": {"state": "net", "id": "gnd"}}
            }},
            "zones": {"z": {
                "net": {"state": "net", "id": "gnd"}, "layers": ["top"],
                "boundary": [{"outer": outline(0.0, 10.0)}], "clearance": 0.254, "min_width": 0.127,
                "fill_style": "solid", "island_removal": {"enabled": false},
                "thermal": {"mode": "relief", "gap": 0.254, "spoke_width": 0.254, "spoke_angle": 90}
            }}
        }}
    })
}

fn write(value: &Value) -> (String, Encoded) {
    let doc: Document = serde_json::from_value(value.clone()).unwrap();
    let out = encode(&doc, &Budget::default(), false).unwrap();
    (String::from_utf8(out.bytes.clone()).unwrap(), out)
}

fn angle_note(out: &Encoded, zone: &str) -> bool {
    out.notes.iter().any(|n| {
        n.field_paths
            .contains(&format!("/boards/b/zones/{zone}/thermal/spoke_angle"))
    })
}

fn pad_line<'a>(text: &'a str, number: &str) -> &'a str {
    text.lines()
        .find(|line| line.starts_with(&format!("(pad \"{number}\" ")))
        .unwrap()
}

#[test]
fn only_round_pads_inside_their_own_net_zone_take_its_angle() {
    let mut value = example();
    for name in [
        "rectangle",
        "own",
        "own_relief",
        "turned",
        "outside",
        "other_net",
        "other_layer",
    ] {
        value["boards"]["b"]["footprints"]["f"]["pads"][name] = pad(name);
        value["boards"]["b"]["components"]["c"]["pad_nets"][name] =
            json!({"state": "net", "id": "gnd"});
    }
    let pads = &mut value["boards"]["b"]["footprints"]["f"]["pads"];
    pads["rectangle"]["padstack"]["layers"]["top"]["shape"] =
        json!({"type": "rectangle", "width": 1.6, "height": 1.6});
    pads["own"]["padstack"]["thermal"] =
        json!({"top": {"mode": "relief", "spoke_angle": 45, "gap": 0.3, "spoke_width": 0.2}});
    pads["own_relief"]["padstack"]["thermal"] =
        json!({"top": {"mode": "relief", "gap": 0.3, "spoke_width": 0.2}});
    pads["turned"]["rotation"] = json!(30);
    pads["outside"]["position"] = json!({"x": 20, "y": 20});
    pads["other_layer"]["padstack"]["layers"] =
        json!({"bottom": {"state": "shape", "shape": {"type": "circle", "diameter": 1.6}}});
    value["boards"]["b"]["components"]["c"]["pad_nets"]["other_net"]["id"] = json!("sig");
    let (text, out) = write(&value);
    assert!(pad_line(&text, "round").contains("(thermal_bridge_angle 90)"));
    assert!(pad_line(&text, "own").contains("(thermal_bridge_angle 45)"));
    assert!(pad_line(&text, "own").contains("(thermal_gap 0.3)"));
    assert!(pad_line(&text, "own_relief").contains("(thermal_bridge_width 0.2)"));
    for name in [
        "rectangle",
        "own_relief",
        "turned",
        "outside",
        "other_net",
        "other_layer",
    ] {
        assert!(
            !pad_line(&text, name).contains("thermal_bridge_angle"),
            "{name}"
        );
    }
    assert!(angle_note(&out, "z"));
}

#[test]
fn overlapping_relief_zones_must_all_state_the_same_angle() {
    for angle in [json!(90), json!(45), Value::Null] {
        let mut value = example();
        value["boards"]["b"]["zones"]["second"] = value["boards"]["b"]["zones"]["z"].clone();
        value["boards"]["b"]["zones"]["second"]["thermal"]["spoke_angle"] = angle.clone();
        let (text, out) = write(&value);
        assert_eq!(
            text.contains("(thermal_bridge_angle 90)"),
            angle == json!(90)
        );
        assert_eq!(angle_note(&out, "z"), angle != json!(90));
        if angle == json!(45) {
            assert!(angle_note(&out, "second"));
        }
    }
}

#[test]
fn only_measured_written_turns_take_the_angle() {
    for (part_turn, pad_turn, shape_turn, yes) in [
        (0.0, 0.0, 0.0, true),
        (90.0, 0.0, 0.0, true),
        (0.0, 180.0, 0.0, true),
        (0.0, 270.0, 0.0, true),
        (30.0, 0.0, 0.0, false),
        (30.0, 60.0, 0.0, true),
        (0.0, 0.0, 30.0, false),
        (0.0, 0.0000005, 0.0, true),
        (0.0, 0.000002, 0.0, false),
    ] {
        let mut value = example();
        // Rotation about the origin leaves this pad inside a square centered on the origin.
        value["boards"]["b"]["zones"]["z"]["boundary"][0]["outer"] = outline(-10.0, 10.0);
        value["boards"]["b"]["components"]["c"]["placement"]["rotation"] = json!(part_turn);
        value["boards"]["b"]["footprints"]["f"]["pads"]["round"]["rotation"] = json!(pad_turn);
        value["boards"]["b"]["footprints"]["f"]["pads"]["round"]["padstack"]["layers"]["top"]
            ["rotation"] = json!(shape_turn);
        let (text, out) = write(&value);
        assert_eq!(
            text.contains("(thermal_bridge_angle 90)"),
            yes,
            "{part_turn} {pad_turn} {shape_turn}"
        );
        assert_eq!(angle_note(&out, "z"), !yes);
    }
}

#[test]
fn the_angle_note_goes_only_when_every_round_pad_keeps_it() {
    for (own, yes) in [(None, true), (Some(90), true), (Some(45), false)] {
        let mut value = example();
        if let Some(angle) = own {
            value["boards"]["b"]["footprints"]["f"]["pads"]["round"]["padstack"]["thermal"] =
                json!({"top": {"mode": "relief", "spoke_angle": angle}});
        }
        let (_, out) = write(&value);
        assert_eq!(angle_note(&out, "z"), !yes);
    }
    let mut value = example();
    value["boards"]["b"]["footprints"]["f"]["pads"]["round"]["position"] =
        json!({"x": 20, "y": 20});
    let (text, out) = write(&value);
    assert!(!text.contains("thermal_bridge_angle"));
    assert!(!angle_note(&out, "z"));
}

#[test]
fn a_pad_in_a_zone_hole_takes_no_angle() {
    let mut value = example();
    // A hole goes around the other way than the outline.
    let corners = [[4, 4], [4, 6], [6, 6], [6, 4]];
    let ends = corners.iter().cycle().skip(1);
    let hole: Value = corners.iter().zip(ends).map(|(a, b)| {
        json!({"curve": {"type": "line", "start": {"x": a[0], "y": a[1]}, "end": {"x": b[0], "y": b[1]}}})
    }).collect();
    value["boards"]["b"]["zones"]["z"]["boundary"][0]["holes"] = json!([hole]);
    let (text, out) = write(&value);
    assert!(!text.contains("thermal_bridge_angle"));
    assert!(!angle_note(&out, "z"));
}

#[test]
fn one_unmeasured_pad_turn_keeps_the_zone_note() {
    let mut value = example();
    value["boards"]["b"]["footprints"]["f"]["pads"]["second"] = pad("second");
    value["boards"]["b"]["components"]["c"]["pad_nets"]["second"] =
        json!({"state": "net", "id": "gnd"});
    value["boards"]["b"]["footprints"]["f"]["pads"]["second"]["rotation"] = json!(30);
    let (text, out) = write(&value);
    assert_eq!(text.matches("(thermal_bridge_angle 90)").count(), 1);
    assert!(angle_note(&out, "z"));
    value["boards"]["b"]["footprints"]["f"]["pads"]["second"]["rotation"] = json!(90);
    let (text, out) = write(&value);
    assert_eq!(text.matches("(thermal_bridge_angle 90)").count(), 2);
    assert!(!angle_note(&out, "z"));
}

#[test]
fn bottom_parts_use_the_physical_layer_and_placement() {
    for stacked in [false, true] {
        let mut value = example();
        value["boards"]["b"]["zones"]["z"]["boundary"][0]["outer"] = outline(-10.0, 10.0);
        value["boards"]["b"]["zones"]["z"]["layers"] = json!(["bottom"]);
        value["boards"]["b"]["components"]["c"]["placement"]["side"] = json!("bottom");
        value["boards"]["b"]["components"]["c"]["placement"]["mirror"] = json!(true);
        value["boards"]["b"]["components"]["c"]["placement"]["rotation"] = json!(90);
        if stacked {
            value["boards"]["b"]["stackup"] = json!({"strata": [
                {"id": "s-top", "layer": "top"}, {"id": "s-bottom", "layer": "bottom"}
            ]});
        }
        let (text, out) = write(&value);
        assert!(pad_line(&text, "round").contains("(layers \"B.Cu\")"));
        assert!(pad_line(&text, "round").contains("(thermal_bridge_angle 90)"));
        assert!(!angle_note(&out, "z"));
    }
}

#[test]
fn an_unknown_zone_angle_keeps_the_ordinary_pad_line() {
    let mut value = example();
    value["boards"]["b"]["zones"]["z"]["thermal"]["spoke_angle"] = Value::Null;
    let (text, out) = write(&value);
    assert_eq!(
        pad_line(&text, "round"),
        "(pad \"round\" smd circle (size 1.6 1.6) (layers \"F.Cu\") (at 5 -5 0) (net \"GND\"))"
    );
    assert!(!angle_note(&out, "z"));
}
