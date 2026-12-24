//! Large boards built in code: the work and the output grow with the number of objects, not with
//! its square, and a spent budget refuses with a stable code. No test measures time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_kicad::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

/// A rectangle, counterclockwise for an outer contour and clockwise for a hole.
fn rectangle(x: f64, y: f64, width: f64, height: f64, hole: bool) -> Value {
    let mut corners = [
        [x, y],
        [x + width, y],
        [x + width, y + height],
        [x, y + height],
    ];
    if hole {
        corners.reverse();
    }
    let edges = (0..4).map(|i| line(corners[i], corners[(i + 1) % 4]));
    Value::Array(edges.collect())
}

/// An empty board of 200 mm by 200 mm with two copper layers and two nets.
fn board() -> Value {
    json!({
        "boundary":[{"outer":rectangle(0.0, 0.0, 200.0, 200.0, false)}],
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"}},
        "stackup":{"nominal_thickness":1.6,"strata":[{"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]}
    })
}

fn document(board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":board}
    }))
    .unwrap()
}

/// A place on a grid of 100 columns, 1.5 mm apart.
fn place(i: usize) -> Value {
    json!({"x":(i % 100) as f64 * 1.5 + 2.0,"y":(i / 100) as f64 * 1.5 + 2.0})
}

/// `count` tracks, vias, and parts of two pads each, on `count` nets.
fn crowded(count: usize) -> Document {
    let mut value = board();
    let circle = json!({"state":"shape","shape":{"type":"circle","diameter":0.6}});
    let square = json!({"state":"shape","shape":{"type":"rectangle","width":0.4,"height":0.4}});
    value["footprints"] = json!({"f":{"pads":{
        "p1":{"number":"1","position":{"x":-0.4,"y":0},"padstack":{"layers":{"top":square}}},
        "p2":{"number":"2","position":{"x":0.4,"y":0},"padstack":{"layers":{"top":square}}}
    }}});
    for i in 0..count {
        let net = json!({"state":"net","id":format!("n{i:05}")});
        let at = place(i);
        value["nets"][format!("n{i:05}")] = json!({"net_name":format!("N{i}")});
        value["routes"][format!("r{i:05}")] = json!({
            "net":net,"layer":"bot","width":{"type":"fixed","width":0.2},
            "path":[{"curve":{"type":"line","start":at,"end":{"x":199,"y":199}}}]
        });
        value["vias"][format!("v{i:05}")] = json!({
            "net":net,"position":at,"via_type":"through","span":{"start":"top","end":"bot"},
            "padstack":{"layers":{"top":circle,"bot":circle}},
            "drills":[{"id":format!("d{i:05}"),"profile":{"type":"round","diameter":0.3},
                "plating":"plated","span":{"type":"through"}}]
        });
        value["components"][format!("c{i:05}")] = json!({
            "footprint":"f","designator":format!("R{i}"),"body_mode":"unknown",
            "placement":{"position":at,"side":"top"},"pad_nets":{"p1":net,"p2":net}
        });
    }
    document(value)
}

/// One plane with `count` square holes in rows and columns.
fn plane(count: usize) -> Document {
    let holes: Vec<Value> = (0..count)
        .map(|i| {
            let (x, y) = ((i % 100) as f64 * 1.5 + 2.0, (i / 100) as f64 * 1.5 + 2.0);
            rectangle(x, y, 0.5, 0.5, true)
        })
        .collect();
    let mut value = board();
    value["nets"] = json!({"n":{"net_name":"GND"}});
    value["copper_regions"] = json!({"plane":{
        "net":{"state":"net","id":"n"},"layer":"top",
        "regions":[{"outer":rectangle(1.0, 1.0, 198.0, 198.0, false),"holes":holes}]
    }});
    document(value)
}

/// `parts` parts that share one footprint, whose drawings lie on a layer KiCad has no name for.
fn shared(parts: usize, drawings: usize) -> Document {
    let mut value = board();
    value["layers"]["note"] = json!({"kind":"unclassified","side":"none"});
    let graphics: serde_json::Map<String, Value> = (0..drawings)
        .map(|i| {
            let drawing = json!({"layer":"note","filled":false,"stroke":{"width":0.1},
                "geometry":{"type":"path","path":[line([0.0, 0.0], [1.0, i as f64 + 1.0])]}});
            (format!("g{i:04}"), drawing)
        })
        .collect();
    value["footprints"] = json!({"f":{"pads":{},"graphics":graphics}});
    for i in 0..parts {
        value["components"][format!("c{i:05}")] = json!({
            "footprint":"f","designator":format!("U{i}"),"body_mode":"unknown",
            "placement":{"position":place(i),"side":"top"}
        });
    }
    document(value)
}

fn work(max_work_units: u64) -> Budget {
    Budget {
        max_work_units,
        ..Budget::default()
    }
}

fn output(max_output_bytes: u64) -> Budget {
    Budget {
        max_output_bytes,
        ..Budget::default()
    }
}

fn count(bytes: &[u8], token: &str) -> usize {
    std::str::from_utf8(bytes).unwrap().matches(token).count()
}

#[test]
fn many_tracks_vias_parts_and_pads_are_written_within_a_small_budget() {
    let small = encode(&crowded(1000), &work(300_000), false).unwrap();
    let large = encode(&crowded(2000), &work(600_000), false).unwrap();
    for (encoded, n) in [(&small, 1000), (&large, 2000)] {
        assert_eq!(count(&encoded.bytes, "(segment "), n);
        assert_eq!(count(&encoded.bytes, "(via "), n);
        assert_eq!(count(&encoded.bytes, "(footprint "), n);
        assert_eq!(count(&encoded.bytes, "(pad "), 2 * n);
    }
    // Twice the board is about twice the file and twice the notes.
    assert!(large.bytes.len() < small.bytes.len() * 21 / 10);
    assert!(large.notes.len() <= small.notes.len() * 2 + 10);
}

#[test]
fn a_plane_with_thousands_of_holes_is_exact_in_few_pieces() {
    // Looking through the whole ring for each hole would take more than 50,000,000 units.
    let encoded = encode(&plane(5000), &work(5_000_000), false).unwrap();
    let text = std::str::from_utf8(&encoded.bytes).unwrap();
    let (mut pieces, mut corners, mut area) = (0, 0, 0.0);
    for line in text.lines().filter(|line| line.starts_with("(gr_poly")) {
        let points: Vec<(f64, f64)> = line
            .split("(xy ")
            .skip(1)
            .map(|entry| {
                let mut numbers = entry.split([' ', ')']);
                let mut next = || numbers.next().unwrap().parse().unwrap();
                (next(), next())
            })
            .collect();
        assert!(points.len() <= 1000, "{}", points.len());
        let twice: f64 = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
            .sum();
        area += (twice / 2.0).abs();
        corners += points.len();
        pieces += 1;
    }
    // About 30,000 corners, cut between the rows of holes and not through them.
    assert!((30..=80).contains(&pieces), "{pieces}");
    assert!((5000 * 6..=5000 * 7).contains(&corners), "{corners}");
    let covered = 198.0 * 198.0 - 5000.0 * 0.25;
    assert!((area - covered).abs() < 1e-6, "{area}");
}

#[test]
fn a_spent_work_budget_refuses_and_writes_nothing() {
    for doc in [plane(2000), crowded(1000)] {
        let refusal = encode(&doc, &work(500), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_work_units");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
}

#[test]
fn too_much_output_refuses_and_writes_nothing() {
    for doc in [plane(2000), crowded(1000)] {
        let refusal = encode(&doc, &output(50_000), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_output_bytes");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
}

#[test]
fn the_notes_of_a_shared_footprint_count_as_output() {
    // Each of the 200 drawings is lost once for each of the 100 parts.
    let encoded = encode(&shared(100, 200), &Budget::default(), false).unwrap();
    let lost: u64 = encoded.notes.iter().map(|note| note.count).sum();
    assert!(lost >= 20_000, "{lost}");
    // The file alone is far smaller than this limit; the report is far larger.
    let limit = 200_000;
    assert!(encoded.bytes.len() < limit / 4, "{}", encoded.bytes.len());
    let refusal = encode(&shared(100, 200), &output(limit as u64), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}
