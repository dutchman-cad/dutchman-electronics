//! A hand-made six-layer document for the copper and hole tests, with its known numbers.
//!
//! The board is 60 by 40 mm, centered on (0, 0), 1.6 mm thick. The IDs of the inner layers sort
//! against their order in the stack, which is `z`, `y`, `x`, `w` from the top down.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_model::Document;
use serde_json::{json, Value};

pub fn line(a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}})
}

pub fn arc(center: (f64, f64), radius: f64, start: f64, sweep: f64) -> Value {
    json!({"curve":{"type":"arc","center":{"x":center.0,"y":center.1},"radius":radius,"start_angle":start,"sweep":sweep}})
}

pub fn circle(center: (f64, f64), radius: f64, reversed: bool) -> Value {
    json!([{"curve":{"type":"circle","center":{"x":center.0,"y":center.1},"radius":radius},"reversed":reversed}])
}

/// A rectangle, counterclockwise, or clockwise for a hole.
pub fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64, hole: bool) -> Value {
    let mut p = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    if hole {
        p.reverse();
    }
    json!([
        line(p[0], p[1]),
        line(p[1], p[2]),
        line(p[2], p[3]),
        line(p[3], p[0])
    ])
}

fn net(id: &str) -> Value {
    json!({"state":"net","id":id})
}

fn disk(diameter: f64) -> Value {
    json!({"state":"shape","shape":{"type":"circle","diameter":diameter}})
}

fn drill(id: &str, plating: &str, profile: Value, x: f64, y: f64) -> Value {
    json!({"id":id,"profile":profile,"offset":{"x":x,"y":y},"plating":plating,"span":{"type":"through"}})
}

/// The document as JSON, so a test can change one thing in it.
pub fn value() -> Value {
    let copper = |side: &str| json!({"kind":"copper","side":side});
    let strata: Vec<Value> = ["top", "z", "y", "x", "w", "bottom"]
        .iter()
        .map(|id| json!({"id":format!("s-{id}"),"layer":id}))
        .collect();
    let slot = |rotation: f64| json!({"type":"slot","width":1,"length":3,"rotation":rotation});
    let square = |rotation: f64| json!({"type":"square","size":1.5,"rotation":rotation});
    // GND at (0, 18), 0.8 with a 0.4 hole, and no copper on inner3.
    let vias = json!({"v": {"net": net("g"), "position": {"x":0,"y":18}, "via_type": "through",
                "padstack": {"layers": {"top": disk(0.8), "z": disk(0.8), "y": disk(0.8),
                    "x": {"state":"no_copper"}, "w": disk(0.8), "bottom": disk(0.8)}},
                "drills": [drill("via", "plated", json!({"type":"round","diameter":0.4}), 0.0, 0.0)]}});
    let footprints = json!({"fp": {"pads": {
        // A plated pad on every layer, at (-24, 16).
        "all": {"number": "1", "position": {"x":1,"y":0},
            "padstack": {"layers": {"top": disk(2.0), "z": disk(2.0), "y": disk(2.0),
                "x": disk(2.0), "w": disk(2.0), "bottom": disk(2.0)}},
            "drills": [drill("all", "plated", json!({"type":"round","diameter":1}), 0.0, 0.0)]},
        // A pad embedded on inner1, at (-22, 16).
        "embedded": {"number": "2", "position": {"x":3,"y":0},
            "padstack": {"layers": {"z": {"state":"shape","shape":{"type":"rectangle","width":1,"height":0.5}}}}},
        // A bare slot at (-20, 16), 3 by 1, turned 30 degrees.
        "slot": {"position": {"x":5,"y":0}, "rotation": 30,
            "padstack": {"layers": {"top": {"state":"no_copper"}, "bottom": {"state":"no_copper"}}},
            "drills": [drill("bare", "unplated", slot(0.0), 0.0, 0.0)]},
    }}});
    let components = json!({"c": {"footprint": "fp", "designator": "J1", "body_mode": "unknown",
                "placement": {"position": {"x":-25,"y":16}, "side": "top"},
                "pad_nets": {"all": net("g"), "embedded": net("s")}}});
    let copper_regions = json!({
        // 10 by 6 with corners of radius 2 and a round hole of radius 1: 44 + 3 pi.
        "rounded": {"net": net("g"), "layer": "top", "regions": [{
            "outer": [
                line((-23.0, 0.0), (-17.0, 0.0)), arc((-17.0, 2.0), 2.0, -90.0, 90.0),
                line((-15.0, 2.0), (-15.0, 4.0)), arc((-17.0, 4.0), 2.0, 0.0, 90.0),
                line((-17.0, 6.0), (-23.0, 6.0)), arc((-23.0, 4.0), 2.0, 90.0, 90.0),
                line((-25.0, 4.0), (-25.0, 2.0)), arc((-23.0, 2.0), 2.0, 180.0, 90.0),
            ],
            "holes": [circle((-20.0, 3.0), 1.0, true)],
        }]},
        // A disk of radius 3: 9 pi.
        "disk": {"net": net("s"), "layer": "z", "regions": [{"outer": circle((-8.0, 3.0), 3.0, false)}]},
        // A half disk of radius 2, one arc and one line: 2 pi.
        "half": {"net": net("g"), "layer": "w", "regions": [{
            "outer": [arc((0.0, 3.0), 2.0, 0.0, 180.0), line((-2.0, 3.0), (2.0, 3.0))]}]},
        // Three quarters of a disk of radius 2: 3 pi. It has no net.
        "pie": {"net": {"state":"unconnected"}, "layer": "bottom", "regions": [{
            "outer": [arc((8.0, 3.0), 2.0, 0.0, 270.0),
                line((8.0, 1.0), (8.0, 3.0)), line((8.0, 3.0), (10.0, 3.0))]}]},
        // An edge no pour can hold.
        "curved": {"net": net("g"), "layer": "top", "regions": [{
            "outer": [
                {"curve":{"type":"quadratic_bezier","p0":{"x":14,"y":0},"p1":{"x":16,"y":-2},"p2":{"x":18,"y":0}}},
                line((18.0, 0.0), (16.0, 4.0)), line((16.0, 4.0), (14.0, 0.0))]}]},
    });
    let zones = json!({
        // Current on two layers: 10 by 6 without a 2 by 2 hole on inner3, 8 by 4 on bottom.
        "filled": {"net": net("g"), "layers": ["x", "bottom"], "clearance": 0.3, "priority": 1,
            "boundary": [{"outer": rectangle(-26.0, -13.0, -14.0, -5.0, false)}],
            "fill": {"validity": "current", "engine": "example", "regions": {
                "x": [{"outer": rectangle(-25.0, -12.0, -15.0, -6.0, false),
                    "holes": [rectangle(-21.0, -10.0, -19.0, -8.0, true)]}],
                "bottom": [{"outer": rectangle(-24.0, -11.0, -16.0, -7.0, false)}]}}},
        "stale": {"net": net("g"), "layers": ["top"],
            "boundary": [{"outer": rectangle(-10.0, -12.0, -4.0, -6.0, false)}],
            "fill": {"validity": "stale", "regions": {
                "top": [{"outer": rectangle(-9.0, -11.0, -5.0, -7.0, false)}]}}},
        "unfilled": {"net": net("g"), "layers": ["top"],
            "boundary": [{"outer": rectangle(0.0, -12.0, 6.0, -6.0, false)}]},
    });
    let drills = json!([
        drill(
            "round",
            "unplated",
            json!({"type":"round","diameter":2}),
            24.0,
            16.0
        ),
        drill("flat", "unplated", slot(180.0), 24.0, 10.0),
        drill("turned", "unplated", slot(30.0), 24.0, 4.0),
        drill("square", "unplated", square(90.0), 24.0, -2.0),
        drill(
            "rect",
            "unplated",
            json!({"type":"custom","region":{"outer":rectangle(-1.0, -0.5, 1.0, 0.5, false)}}),
            24.0,
            -8.0
        ),
        // Its circle is 1 mm right of the drill's own origin.
        drill(
            "circle",
            "unplated",
            json!({"type":"custom","region":{"outer":circle((1.0, 0.0), 0.75, false)}}),
            23.0,
            -13.0
        ),
        drill("diamond", "unplated", square(45.0), 16.0, 16.0),
        drill(
            "plated",
            "plated",
            json!({"type":"round","diameter":1}),
            16.0,
            10.0
        ),
    ]);
    json!({
        "format": "name.pcb",
        "format_version": "1.0",
        "project": {"id": "areas"},
        "boards": {"b": {
            "boundary": [{"outer": rectangle(-30.0, -20.0, 30.0, 20.0, false)}],
            "stackup": {"nominal_thickness": 1.6, "strata": strata},
            "layers": {
                "top": copper("top"),
                "bottom": copper("bottom"),
                "z": copper("internal"),
                "y": copper("internal"),
                "x": copper("internal"),
                "w": copper("internal"),
            },
            "nets": {"g": {"net_name": "GND"}, "s": {"net_name": "SIG"}},
            // SIG on inner2, 0.25 wide, from (-20, -18) to (20, -18).
            "routes": {"r": {"net": net("s"), "layer": "y", "width": {"type":"fixed","width":0.25},
                "path": [line((-20.0, -18.0), (20.0, -18.0))]}},
            "vias": vias,
            "footprints": footprints,
            "components": components,
            "copper_regions": copper_regions,
            "zones": zones,
            "drills": drills,
        }},
    })
}

pub fn document(value: Value) -> Document {
    serde_json::from_value(value).unwrap()
}
