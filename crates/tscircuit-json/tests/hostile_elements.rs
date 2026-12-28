//! Hostile elements: each field of each element left out or of a wrong kind, long lists, IDs that
//! point at each other, and numbers that are not finite. No read may fail in another way than
//! with an error or a note.
// The list of every element is one large `json!`.
#![recursion_limit = "256"]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ReadError, ReadOutcome, Segment};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

/// A readable element of every kind, with the source elements they name.
fn every_element() -> Vec<Value> {
    let ring = json!([{"x":0,"y":0},{"x":2,"y":0},{"x":2,"y":2}]);
    let all = json!([
        {"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":20,"height":20,"thickness":1.6,"num_layers":4},
        {"type":"source_component","source_component_id":"s","ftype":"simple_chip","name":"U1"},
        {"type":"source_port","source_port_id":"sp","source_component_id":"s","name":"1","pin_number":1},
        {"type":"source_net","source_net_id":"n","name":"SIG"},
        {"type":"source_trace","source_trace_id":"t","connected_source_port_ids":["sp"],"connected_source_net_ids":["n"]},
        {"type":"pcb_component","pcb_component_id":"c","source_component_id":"s","center":{"x":0,"y":0},"rotation":0,"layer":"top"},
        {"type":"pcb_port","pcb_port_id":"p","source_port_id":"sp","pcb_component_id":"c","x":0,"y":0,"layers":["top"]},
        {"type":"pcb_plated_hole","pcb_plated_hole_id":"h","pcb_port_id":"p","pcb_component_id":"c","shape":"circle","x":0,"y":0,"outer_diameter":1.2,"hole_diameter":0.8,"layers":["top","bottom"]},
        {"type":"pcb_smtpad","pcb_smtpad_id":"o","pcb_port_id":"p","pcb_component_id":"c","layer":"top","shape":"circle","x":0,"y":0,"radius":1},
        {"type":"pcb_smtpad","pcb_smtpad_id":"q","layer":"top","shape":"polygon","points":ring},
        {"type":"pcb_hole","pcb_hole_id":"i","hole_shape":"pill","x":5,"y":5,"hole_width":3,"hole_height":1},
        {"type":"pcb_cutout","pcb_cutout_id":"u","shape":"rect","center":{"x":-5,"y":5},"width":2,"height":2},
        {"type":"pcb_via","pcb_via_id":"v","x":3,"y":3,"outer_diameter":0.6,"hole_diameter":0.3,"topmost_drill_layer":"top","bottommost_drill_layer":"inner1"},
        {"type":"pcb_trace","pcb_trace_id":"r","source_trace_id":"t","route":[{"route_type":"wire","x":0,"y":0,"width":0.2,"layer":"top"},{"route_type":"via","x":1,"y":0,"from_layer":"top","to_layer":"bottom"},{"route_type":"through_pad","start":{"x":1,"y":0},"end":{"x":2,"y":0},"width":0.2,"start_layer":"bottom","end_layer":"bottom"}]},
        {"type":"pcb_copper_pour","pcb_copper_pour_id":"g","shape":"brep","layer":"top","brep_shape":{"outer_ring":{"vertices":ring},"inner_rings":[]}},
        {"type":"pcb_silkscreen_line","layer":"top","x1":0,"y1":0,"x2":1,"y2":1,"stroke_width":0.1},
        {"type":"pcb_silkscreen_path","layer":"top","route":ring,"stroke_width":0.1},
        {"type":"pcb_silkscreen_rect","layer":"top","center":{"x":0,"y":0},"width":2,"height":1,"stroke_width":0.1},
        {"type":"pcb_silkscreen_circle","layer":"top","center":{"x":0,"y":0},"radius":1,"stroke_width":0.1},
        {"type":"pcb_silkscreen_text","layer":"top","text":"A","anchor_position":{"x":0,"y":0},"anchor_alignment":"center","font_size":1,"ccw_rotation":0,"is_knockout":true,"is_mirrored":false,"pcb_component_id":"c"},
        {"type":"pcb_courtyard_rect","layer":"top","center":{"x":0,"y":0},"width":2,"height":1,"pcb_component_id":"c"},
        {"type":"pcb_courtyard_circle","layer":"top","center":{"x":0,"y":0},"radius":1},
        {"type":"pcb_courtyard_outline","layer":"top","outline":ring},
        {"type":"pcb_courtyard_polygon","layer":"top","points":ring},
        {"type":"pcb_fabrication_note_path","layer":"top","route":ring,"stroke_width":0.1},
        {"type":"pcb_fabrication_note_rect","layer":"top","center":{"x":0,"y":0},"width":2,"height":1},
        {"type":"pcb_fabrication_note_text","layer":"top","text":"A","anchor_position":{"x":0,"y":0},"font_size":1},
        {"type":"pcb_note_line","x1":0,"y1":0,"x2":1,"y2":1},
        {"type":"pcb_note_path","route":ring},
        {"type":"pcb_note_rect","center":{"x":0,"y":0},"width":2,"height":1},
        {"type":"pcb_note_text","text":"A","anchor_position":{"x":0,"y":0}},
        {"type":"pcb_solder_paste","layer":"top","shape":"circle","x":0,"y":0,"radius":1,"pcb_smtpad_id":"q"},
        {"type":"pcb_copper_text","layer":"top","text":"A","anchor_position":{"x":0,"y":0},"font_size":1},
        {"type":"pcb_keepout","pcb_keepout_id":"k","pcb_component_id":"c","shape":"rect","center":{"x":0,"y":0},"width":2,"height":1,"layers":["top"]}
    ]);
    let Value::Array(all) = all else {
        panic!("a list")
    };
    all
}

fn read(elements: &[Value]) -> Result<ReadOutcome, ReadError> {
    let bytes = serde_json::to_vec(elements).unwrap();
    // The plain read sees the same hostile file.
    let _ = CircuitJson.read(&bytes);
    CircuitJson.read_design(&bytes, None)
}

/// Every number of the board that a hostile field could have reached.
fn is_finite(out: &ReadOutcome) -> bool {
    let point = |s: &Segment| match *s {
        Segment::Line { from, to } => [from.x, from.y, to.x, to.y],
        Segment::Arc { center, radius, .. } => [center.x, center.y, radius, radius],
    };
    let board = &out.board;
    let contours = board.keepouts.iter().map(|k| &k.contour);
    let contours = contours.chain(&board.outline.cutouts);
    let texts = board.texts.iter();
    contours
        .flat_map(|c| c.segments.iter().flat_map(point))
        .chain(texts.flat_map(|t| [t.at.x, t.at.y, t.height, t.rotation_deg]))
        .all(f64::is_finite)
}

#[test]
fn the_elements_are_readable_as_they_are() {
    let out = read(&every_element()).unwrap();
    assert_eq!(out.board.keepouts.len(), 1);
    assert_eq!(out.board.texts.len(), 1);
    let bad = |n: &&board_model::Note| n.message.contains("missing or unusable");
    assert_eq!(out.notes.iter().find(bad), None);
}

#[test]
fn a_field_that_is_absent_or_of_a_wrong_kind_never_stops_a_read() {
    let good = every_element();
    let wrong = [
        Value::Null,
        json!(true),
        json!(-1),
        json!(1e308),
        json!(""),
        json!("NaN"),
        json!("infmm"),
        json!([]),
        json!([null]),
        json!({}),
        json!({"x":"1e999mm","y":{}}),
    ];
    for (i, element) in good.iter().enumerate() {
        let keys: Vec<String> = element.as_object().unwrap().keys().cloned().collect();
        for key in keys {
            let mut without = good.clone();
            without[i].as_object_mut().unwrap().remove(&key);
            // Only a file without a usable board is refused.
            if element["type"] != "pcb_board" {
                assert!(is_finite(&read(&without).unwrap()), "{i} without {key}");
            }
            for value in &wrong {
                let mut changed = good.clone();
                changed[i][&key] = value.clone();
                match read(&changed) {
                    Ok(out) => assert!(is_finite(&out), "{i} {key} {value}"),
                    Err(_) => assert_eq!(element["type"], "pcb_board", "{key} {value}"),
                }
            }
        }
    }
}

#[test]
fn a_number_past_the_range_is_an_error() {
    let text = r#"[{"type":"pcb_board","center":{"x":0,"y":0},"width":1e999,"height":10}]"#;
    assert!(CircuitJson.read_design(text.as_bytes(), None).is_err());
}

#[test]
fn ids_that_point_at_each_other_end() {
    let mut all = every_element();
    all.extend(
        json!([
            {"type":"pcb_component","pcb_component_id":"x","source_component_id":"x","pcb_group_id":"x","subcircuit_id":"x"},
            {"type":"source_component","source_component_id":"x","name":"x","subcircuit_id":"x"},
            {"type":"source_group","source_group_id":"a","parent_source_group_id":"b","subcircuit_id":"a","parent_subcircuit_id":"b"},
            {"type":"source_group","source_group_id":"b","parent_source_group_id":"a","subcircuit_id":"b","parent_subcircuit_id":"a"},
            {"type":"source_trace","source_trace_id":"l1","connected_source_port_ids":["m1","m2"],"connected_source_net_ids":[]},
            {"type":"source_trace","source_trace_id":"l2","connected_source_port_ids":["m2","m1"],"connected_source_net_ids":[]},
            {"type":"pcb_port","pcb_port_id":"m1","source_port_id":"m1","pcb_component_id":"m1"},
            {"type":"pcb_trace","pcb_trace_id":"z","source_trace_id":"z","route":[]},
            {"type":"pcb_via","pcb_via_id":"z","pcb_trace_id":"z","x":0,"y":0}
        ])
        .as_array()
        .unwrap()
        .iter()
        .cloned(),
    );
    assert!(read(&all).is_ok());
}

#[test]
fn long_lists_are_read_or_counted() {
    let mut all = every_element();
    let many: Vec<Value> = (0..50_000)
        .map(|i| json!({"x":f64::from(i % 1000) / 100.0,"y":f64::from(i % 7)}))
        .collect();
    let names = vec![json!("top"); 65];
    all.extend([
        json!({"type":"pcb_smtpad","pcb_smtpad_id":"l","layer":"top","shape":"polygon","points":many}),
        json!({"type":"pcb_courtyard_polygon","layer":"top","points":many}),
        json!({"type":"pcb_keepout","shape":"circle","center":{"x":0,"y":0},"radius":1,"layers":names}),
    ]);
    let out = read(&all).unwrap();
    assert_eq!(out.board.keepouts.len(), 1);
    let told = "pcb_keepout element(s) of a shape or layers we cannot read, omitted";
    assert!(out.notes.iter().any(|n| n.message.contains(told)));
}

/// Pads of one port that never fit: the comparisons are limited, and a note says so.
#[test]
fn comparing_surface_pads_with_holes_ends() {
    let mut all = every_element();
    // The first hole would fit under every surface pad.
    for element in all.iter_mut().filter(|e| e["type"] == "pcb_plated_hole") {
        element["pcb_port_id"] = json!("other");
    }
    let ring: Vec<Value> = (0..4000)
        .map(|i| {
            let (sin, cos) = (f64::from(i) * 0.09_f64.to_radians()).sin_cos();
            json!({"x":cos,"y":sin})
        })
        .collect();
    for i in 0..20 {
        all.push(
            json!({"type":"pcb_plated_hole","pcb_plated_hole_id":format!("h{i}"),
            "pcb_port_id":"p","pcb_component_id":"c","shape":"hole_with_polygon_pad",
            "hole_shape":"circle","hole_diameter":0.5,"x":0.01,"y":0,"pad_outline":ring,
            "layers":["top","bottom"]}),
        );
        all.push(
            json!({"type":"pcb_smtpad","pcb_smtpad_id":format!("s{i}"),"pcb_port_id":"p",
            "pcb_component_id":"c","layer":"top","shape":"polygon","points":ring}),
        );
    }
    let out = read(&all).unwrap();
    let told = "comparison(s) of a surface pad with the hole of its port omitted";
    assert!(
        out.notes.iter().any(|n| n.message.contains(told)),
        "{:?}",
        out.notes
    );
}

/// A shape with a side or a diameter of zero or less is no shape: it is counted, and nothing of
/// it is drawn or drilled.
#[test]
fn shapes_without_a_size_are_counted() {
    let shapes = [
        json!({"type":"pcb_hole","hole_shape":"circle","x":1,"y":1,"hole_diameter":1}),
        json!({"type":"pcb_hole","hole_shape":"square","x":1,"y":1,"hole_diameter":1}),
        json!({"type":"pcb_hole","hole_shape":"rect","x":1,"y":1,"hole_width":2,"hole_height":1}),
        json!({"type":"pcb_hole","hole_shape":"pill","x":1,"y":1,"hole_width":2,"hole_height":1}),
        json!({"type":"pcb_cutout","shape":"rect","center":{"x":1,"y":1},"width":2,"height":1}),
        json!({"type":"pcb_cutout","shape":"circle","center":{"x":1,"y":1},"radius":1}),
        json!({"type":"pcb_copper_pour","shape":"rect","layer":"top","center":{"x":1,"y":1},"width":2,"height":1}),
        json!({"type":"pcb_plated_hole","shape":"circular_hole_with_rect_pad","x":1,"y":1,"rect_pad_width":2,"rect_pad_height":2,"hole_diameter":1,"layers":["top","bottom"]}),
        json!({"type":"pcb_plated_hole","shape":"pill","x":1,"y":1,"outer_width":3,"outer_height":2,"hole_width":2,"hole_height":1,"layers":["top","bottom"]}),
    ];
    let board = json!({"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":20,"height":20,"thickness":1.6,"num_layers":2});
    let sizes = [
        "width",
        "height",
        "radius",
        "hole_width",
        "hole_height",
        "rect_pad_width",
        "rect_pad_height",
        "outer_width",
        "outer_height",
    ];
    let drawn = |shape: &Value| {
        let out = read(&[board.clone(), shape.clone()]).unwrap();
        let count = out.board.outline.cutouts.len() + out.board.copper.len();
        let kind = shape["type"].as_str().unwrap();
        (count, out.notes.iter().any(|n| n.message.contains(kind)))
    };
    let mut tried = 0;
    for shape in &shapes {
        assert_eq!(drawn(shape).0, 1, "{shape}");
        let plated = shape["type"] == "pcb_plated_hole";
        for key in sizes.iter().copied().chain(["hole_diameter"]) {
            // Only the pad of a plated hole is checked here, not its drill.
            if shape.get(key).is_none() || (plated && key.starts_with("hole_")) {
                continue;
            }
            for wrong in [0, -1] {
                let mut changed = shape.clone();
                changed[key] = json!(wrong);
                assert_eq!(drawn(&changed), (0, true), "{changed}");
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 30);
}
