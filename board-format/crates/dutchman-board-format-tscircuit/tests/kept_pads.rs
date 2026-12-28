//! A pad keeps its copper, hole, number, and net when something that is not copper cannot be said.
//! Each test changes `examples/valid/tscircuit-connectivity.json`, whose numbers are in
//! `examples/README.md`: part `c` is at (-12, 0), with surface pad `p` 1 to its right, 1 by 0.8,
//! and plated pad `plated` 3 to its right, 0.6 across with a 0.3 hole.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

const PAD: &str = "/boards/b/footprints/fp/pads/p";
const PLATED: &str = "/boards/b/footprints/fp/pads/plated";

/// The elements and notes of the example with a mask layer on each side, after `change`.
fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    board["layers"]["mask_top"] = json!({"kind":"solder_mask","side":"top"});
    board["layers"]["mask_bottom"] = json!({"kind":"solder_mask","side":"bottom"});
    change(board);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn pad<'a>(board: &'a mut Value, id: &str) -> &'a mut Value {
    &mut board["footprints"]["fp"]["pads"][id]
}

/// The paths at or below `path` that have a note, relative to it and in order.
fn noted(notes: &[Note], path: &str) -> Vec<String> {
    let mut found: Vec<String> = notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .filter_map(|p| p.strip_prefix(path))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
        .map(str::to_string)
        .collect();
    found.sort();
    found
}

fn only<'a>(elements: &'a [Value], kind: &str) -> &'a Value {
    let mut found = elements.iter().filter(|e| e["type"] == kind);
    let first = found.next().unwrap_or_else(|| panic!("no {kind}"));
    assert!(found.next().is_none(), "more than one {kind}");
    first
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

/// The element keeps its number and has a port.
fn connected(element: &Value, number: &str) {
    assert_eq!(element["port_hints"], json!([number]));
    assert!(element["pcb_port_id"].is_string(), "{element}");
}

fn rectangle(width: f64, height: f64, x: f64, rotation: f64) -> Value {
    json!({"state":"shape","shape":{"type":"rectangle","width":width,"height":height},
        "offset":{"x":x,"y":0},"rotation":rotation})
}

#[test]
fn a_mask_opening_that_cannot_be_said_leaves_the_pad_uncovered() {
    // Off the middle, turned, and of another shape.
    for opening in [
        rectangle(1.2, 1.0, 0.1, 0.0),
        rectangle(1.2, 1.0, 0.0, 30.0),
        rectangle(1.4, 1.0, 0.0, 0.0),
    ] {
        let (elements, notes) = written(|board| {
            let stack = &mut pad(board, "p")["padstack"];
            stack["layers"]["mask_top"] = opening.clone();
            stack["tenting"] = json!({"mask_top": false});
        });
        let surface = only(&elements, "pcb_smtpad");
        near(&surface["width"], 1.0);
        near(&surface["height"], 0.8);
        near(&surface["x"], -11.0);
        connected(surface, "1");
        assert_eq!(surface["is_covered_with_solder_mask"], false);
        assert!(surface.get("soldermask_margin").is_none());
        assert_eq!(noted(&notes, PAD), ["/padstack/layers/mask_top"]);
    }
}

#[test]
fn an_opening_around_the_copper_by_one_margin_is_that_margin() {
    // Centered copper, then copper and opening off the middle alike.
    for x in [0.0, 0.25] {
        let (elements, notes) = written(|board| {
            let layers = &mut pad(board, "p")["padstack"]["layers"];
            layers["top"] = rectangle(1.0, 0.8, x, 0.0);
            layers["mask_top"] = rectangle(1.2, 1.0, x, 0.0);
        });
        let surface = only(&elements, "pcb_smtpad");
        connected(surface, "1");
        assert_eq!(surface["is_covered_with_solder_mask"], true);
        near(&surface["soldermask_margin"], 0.1);
        assert_eq!(noted(&notes, PAD), [""; 0]);
    }
}

#[test]
fn a_plated_pad_takes_a_margin_only_when_both_faces_open_alike() {
    let circle = |diameter: f64, x: f64| {
        json!({"state":"shape","shape":{"type":"circle","diameter":diameter},
            "offset":{"x":x,"y":0}})
    };
    let (elements, notes) = written(|board| {
        let layers = &mut pad(board, "plated")["padstack"]["layers"];
        layers["mask_top"] = circle(0.8, 0.0);
        layers["mask_bottom"] = circle(0.8, 0.0);
    });
    let plated = only(&elements, "pcb_plated_hole");
    near(&plated["soldermask_margin"], 0.1);
    assert_eq!(noted(&notes, PLATED), [""; 0]);

    let (elements, notes) = written(|board| {
        let layers = &mut pad(board, "plated")["padstack"]["layers"];
        layers["mask_top"] = circle(0.8, 0.1);
    });
    let plated = only(&elements, "pcb_plated_hole");
    near(&plated["outer_diameter"], 0.6);
    near(&plated["hole_diameter"], 0.3);
    connected(plated, "2");
    assert_eq!(plated["is_covered_with_solder_mask"], false);
    assert_eq!(noted(&notes, PLATED), ["/padstack/layers/mask_top"]);
}

#[test]
fn a_plated_hole_off_the_middle_of_its_pad_keeps_the_pad_and_the_hole() {
    // 1 by 0.6 copper about (-9, 0), with its hole 0.2 to the right.
    let (elements, notes) = written(|board| {
        let pad = pad(board, "plated");
        for side in ["top", "bottom"] {
            pad["padstack"]["layers"][side] = rectangle(1.0, 0.6, 0.0, 0.0);
        }
        pad["drills"][0]["offset"] = json!({"x":0.2,"y":0});
    });
    let plated = only(&elements, "pcb_plated_hole");
    assert_eq!(plated["shape"], "hole_with_polygon_pad");
    near(&plated["x"], -8.8);
    near(&plated["y"], 0.0);
    near(&plated["hole_diameter"], 0.3);
    connected(plated, "2");
    let outline = plated["pad_outline"].as_array().unwrap();
    assert_eq!(outline.len(), 4);
    for corner in [(-0.7, -0.3), (0.3, -0.3), (0.3, 0.3), (-0.7, 0.3)] {
        let found = outline.iter().any(|p| {
            (p["x"].as_f64().unwrap() - corner.0).abs() < 0.001
                && (p["y"].as_f64().unwrap() - corner.1).abs() < 0.001
        });
        assert!(found, "{corner:?} in {outline:?}");
    }
    assert_eq!(noted(&notes, PLATED), [""; 0]);
}

#[test]
fn a_turned_round_ring_is_the_same_via() {
    let (elements, notes) = written(|board| {
        for side in ["top", "bottom"] {
            board["vias"]["v"]["padstack"]["layers"][side]["rotation"] = json!(45);
        }
    });
    near(&only(&elements, "pcb_via")["outer_diameter"], 0.6);
    assert_eq!(noted(&notes, "/boards/b/vias/v"), [""; 0]);
}

/// Each pad is a plated hole with a larger surface pad over it on the bottom, whose tenting and
/// margin are lost. A note of one pad is compared with the notes of that pad only, so the work does
/// not grow with the square of the number of parts.
#[test]
fn many_pads_with_a_surface_pad_over_the_hole_have_each_mask_note_once() {
    const PARTS: usize = 5000;
    let (elements, notes) = written(|board| {
        let stack = &mut pad(board, "plated")["padstack"];
        stack["layers"]["bottom"] = rectangle(1.0, 1.0, 0.0, 0.0);
        stack["tenting"] = json!({"mask_bottom": true});
        stack["margins"] = json!({"mask_bottom": {"absolute": 0.1}});
        let mut part = board["components"]["c"].clone();
        part.as_object_mut().unwrap().remove("pad_nets");
        for i in 1..PARTS {
            part["designator"] = json!(format!("X{i}"));
            part["placement"]["position"] =
                json!({"x":(i % 100) as f64 * 5.0,"y":(i / 100) as f64 * 5.0});
            board["components"][format!("x{i}")] = part.clone();
        }
    });
    let over = elements.iter().filter(|e| {
        e["pcb_smtpad_id"]
            .as_str()
            .is_some_and(|id| id.ends_with("/plated/bottom"))
    });
    assert_eq!(over.count(), PARTS);
    let mut said: Vec<(&str, &str)> = Vec::new();
    for note in &notes {
        let paths = note
            .field_paths
            .iter()
            .filter(|p| p.contains("/pads/plated/"));
        said.extend(paths.map(|p| (note.message.as_str(), p.as_str())));
    }
    // The pad is in its footprint: each note names it once and counts it for every part.
    for field in ["/padstack/tenting", "/padstack/margins"] {
        let of_field = |path: &String| path.contains("/pads/plated/") && path.ends_with(field);
        let about = notes.iter().filter(|n| n.field_paths.iter().any(of_field));
        let count: u64 = about.map(|n| n.count).sum();
        let parts = PARTS as u64;
        let each = count >= parts && count.is_multiple_of(parts);
        assert!(each, "{field}: {count}");
    }
    let all = said.len();
    said.sort_unstable();
    said.dedup();
    assert_eq!(said.len(), all);
}

#[test]
fn a_margin_beside_an_opening_of_one_face_is_right_or_has_a_note() {
    // Both faces of the plated pad, 0.6 across, open by the board's rule of 0.1, but for the one
    // that draws its own opening on the top.
    let opened = |diameter: f64| {
        written(|board| {
            let stack = &mut pad(board, "plated")["padstack"];
            let rule = json!({"absolute":0.1,"inherited_from":"board_rule"});
            stack["margins"] = json!({"mask_top": rule, "mask_bottom": rule});
            stack["layers"]["mask_top"] =
                json!({"state":"shape","shape":{"type":"circle","diameter":diameter}});
        })
    };
    // Exactly at the copper: the file opens the top by 0.1 too.
    let (elements, notes) = opened(0.6);
    near(
        &only(&elements, "pcb_plated_hole")["soldermask_margin"],
        0.1,
    );
    assert_eq!(noted(&notes, PLATED), ["/padstack/layers/mask_top"]);
    // Wider than the rule: the file opens both faces at the copper.
    let (elements, notes) = opened(1.0);
    let plated = only(&elements, "pcb_plated_hole");
    assert!(plated.get("soldermask_margin").is_none());
    assert_eq!(plated["is_covered_with_solder_mask"], false);
    assert_eq!(
        noted(&notes, PLATED),
        ["/padstack/layers/mask_top", "/padstack/margins"]
    );
}
