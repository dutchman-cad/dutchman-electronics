//! Small documents that ask for far too much, or for a number that does not exist. Where two
//! limits are set, the refusal tells which one was reached first. No test measures time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_kicad::{encode, encode_project};
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

/// A closed contour through these corners.
fn contour(corners: &[[f64; 2]]) -> Value {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| line(*a, *b))
        .collect()
}

fn board() -> Value {
    json!({
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"},
            "silk":{"kind":"silkscreen","side":"top"}},
        "stackup":{"nominal_thickness":1.6,"strata":[{"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]}
    })
}

fn named(id: &str, board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{id:board}
    }))
    .unwrap()
}

/// One part at the origin that uses this footprint.
fn part(footprint: Value, rotation: f64) -> Document {
    let mut value = board();
    value["footprints"] = json!({"f": footprint});
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":0,"y":0},"rotation":rotation,"side":"top"}}});
    named("b", value)
}

fn limits(max_work_units: u64, max_output_bytes: u64) -> Budget {
    Budget {
        max_work_units,
        max_output_bytes,
        ..Budget::default()
    }
}

/// The file, after a check that every number in it is one.
fn write(doc: &Document) -> String {
    let encoded = encode(doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert!(!text.contains("inf") && !text.contains("NaN"), "{text}");
    text
}

fn shape(shape: Value) -> Value {
    json!({"state":"shape","shape":shape})
}

fn surface(copper: Value, rotation: f64) -> Value {
    json!({"pads":{"p":{"number":"1","position":{"x":0,"y":0},"rotation":rotation,
        "padstack":{"layers":{"top":copper}}}}})
}

#[test]
fn pad_angles_are_summed_within_one_turn() {
    let rectangle = shape(json!({"type":"rectangle","width":2,"height":1}));
    let huge = 2.0 * (1e308 % 360.0) % 360.0;
    for (part_turn, pad_turn, expected) in [
        (270.0, 180.0, 90.0),
        (-45.0, -45.0, -90.0),
        (30.0, 40.0, 70.0),
        (1e308, 1e308, huge),
    ] {
        let text = write(&part(surface(rectangle.clone(), pad_turn), part_turn));
        let pad = format!("(pad \"1\" smd rect (size 2 1) (layers \"F.Cu\") (at 0 0 {expected})");
        assert!(text.contains(&pad), "{pad} is not in\n{text}");
    }
}

#[test]
fn a_slot_turned_far_from_its_copper_is_still_written() {
    let mut copper = shape(json!({"type":"rectangle","width":3,"height":2}));
    copper["rotation"] = json!(-1e308);
    let pad = json!({"number":"1","position":{"x":0,"y":0},"rotation":1e308,
        "padstack":{"layers":{"top":copper,"bot":copper}},
        "drills":[{"id":"d","plating":"plated","span":{"type":"through"},
            "profile":{"type":"slot","width":0.5,"length":1,"rotation":1e308}}]});
    let text = write(&part(json!({"pads":{"p":pad}}), 1e308));
    assert!(text.contains("(pad \"1\" thru_hole "), "{text}");
    assert!(text.contains("(drill oval 1 0.5)"), "{text}");
}

#[test]
fn a_footprint_text_turned_very_far_has_an_angle() {
    let text = |rotation: f64| {
        json!({"pads":{},"texts":{"t":{"text":"A","size":1,"pen_width":0.1,"layer":"silk",
            "anchor":"center","position":{"x":0,"y":0},"rotation":rotation}}})
    };
    // KiCad keeps a footprint text upright unless it is unlocked, so an angle between 90 and 270
    // comes with that word.
    let huge = 2.0 * (1e308 % 360.0) % 360.0;
    assert!(huge > 90.0 && huge <= 270.0);
    for (part_turn, own, expected) in [
        (30.0, 40.0, "70)".to_string()),
        (1e308, 1e308, format!("{huge}) (unlocked yes)")),
    ] {
        let written = write(&part(text(own), part_turn));
        let wanted = format!("(fp_text user \"A\" (at 0 0 {expected} (layer");
        assert!(written.contains(&wanted), "{wanted} is not in\n{written}");
    }
}

#[test]
fn the_mean_width_of_a_trapezoid_is_a_number() {
    let trapezoid = |width: f64| {
        let copper = json!({"type":"trapezoid","width":width,"top_width":width,"height":1});
        write(&part(surface(shape(copper), 0.0), 0.0))
    };
    assert!(trapezoid(3.0).contains("smd trapezoid (size 3 1)"));
    // The sum of both widths is past the largest number.
    assert!(trapezoid(1.2e308).contains(&format!("smd trapezoid (size {} 1)", 1.2e308)));
}

#[test]
fn the_paths_of_lost_objects_count_while_they_are_collected() {
    // 100 tracks of varying width are left out; each path repeats the long ID of the board.
    let mut value = board();
    for i in 0..100 {
        value["routes"][format!("r{i:03}")] = json!({"net":{"state":"unconnected"},"layer":"top",
            "width":{"type":"profile","stations":[{"position":0,"width":0.2}]},
            "path":[line([1.0, 1.0], [2.0, 2.0])]});
    }
    // Each of 40 pads looks at 102 layers, which is more work than the budget has.
    for i in 0..100 {
        value["layers"][format!("paste{i:03}")] = json!({"kind":"paste","side":"top"});
    }
    let circle = shape(json!({"type":"circle","diameter":1}));
    for i in 0..40 {
        value["footprints"]["f"]["pads"][format!("p{i}")] = json!({"number":"1",
            "position":{"x":i,"y":0},"padstack":{"layers":{"top":circle}}});
    }
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":0,"y":0},"side":"top"}}});
    let doc = named(&"b".repeat(2000), value);
    let refusal = encode(&doc, &limits(1500, 100_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
    assert_eq!(refusal.kind, RefusalKind::Budget);
    let refusal = encode(&doc, &limits(1500, 100_000_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

#[test]
fn the_notes_of_a_project_file_have_a_limit() {
    // Only the first of these net classes keeps the name they share; the others get new ones.
    let mut value = board();
    for i in 0..200 {
        value["netclasses"][format!("c{i:03}")] = json!({"name":"same","clearance":0.2});
    }
    let doc = named(&"b".repeat(2000), value);
    let written = encode_project(&doc, "a.kicad_pro", &Budget::default(), false).unwrap();
    assert!(written.bytes.len() < 20_000, "{}", written.bytes.len());
    let lost: u64 = written.notes.iter().map(|note| note.count).sum();
    assert!(lost >= 199, "{lost}");
    let refusal = encode_project(&doc, "a.kicad_pro", &limits(1500, 100_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn a_shared_pad_costs_the_holes_that_are_compared() {
    // The two layers are equal, so every corner of the hole is compared for every part. A custom
    // shape with a hole is outside the envelope, so the pads add no output.
    let ring: Vec<[f64; 2]> = (0..300)
        .map(|i| {
            let angle = -f64::from(i) * std::f64::consts::TAU / 300.0;
            [angle.cos(), angle.sin()]
        })
        .collect();
    let copper = shape(
        json!({"type":"custom","operations":[{"op":"union","region":{
        "outer":contour(&[[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-2.0, 2.0]]),
        "holes":[contour(&ring)]}}]}),
    );
    let mut value = board();
    value["footprints"] = json!({"f":{"pads":{"p":{"number":"1","position":{"x":0,"y":0},
        "padstack":{"layers":{"top":copper,"bot":copper}},
        "drills":[{"id":"d","profile":{"type":"round","diameter":0.3},"plating":"plated",
            "span":{"type":"through"}}]}}}});
    for i in 0..600 {
        value["components"][format!("c{i:03}")] = json!({
            "footprint":"f","designator":format!("U{i}"),"body_mode":"unknown",
            "placement":{"position":{"x":10,"y":10},"side":"top"}
        });
    }
    let doc = named("b", value);
    encode(&doc, &Budget::default(), false).unwrap();
    let refusal = encode(&doc, &limits(250_000, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}
