//! Every unplated hole is a `pcb_hole`, or a note says that the board would lack it. The
//! document's numbers are in `support/areas_board.rs`: the pad `slot` of part `c` is a slot 3 by
//! 1, turned 30 degrees, at (-20, 16).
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

#[path = "support/areas_board.rs"]
mod areas_board;
use areas_board::{document, value};

const PAD: &str = "/boards/b/footprints/fp/pads/slot";
/// The ID of its hole, which belongs to one part.
const HOLE: &str = "/boards/b/components/c/pads/slot/drills/0";

fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut v = value();
    change(&mut v["boards"]["b"]);
    let encoded = encode(&document(v), &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn pad(board: &mut Value) -> &mut Value {
    &mut board["footprints"]["fp"]["pads"]["slot"]
}

fn hole(elements: &[Value]) -> Option<&Value> {
    elements.iter().find(|e| e["pcb_hole_id"] == HOLE)
}

fn assert_slot(elements: &[Value]) {
    let hole = hole(elements).expect("the pad's hole is written");
    assert_eq!(hole["hole_shape"], "rotated_pill");
    for (key, expected) in [
        ("x", -20.0),
        ("y", 16.0),
        ("hole_width", 3.0),
        ("hole_height", 1.0),
        ("ccw_rotation", 30.0),
    ] {
        let value = hole[key].as_f64().unwrap();
        assert!((value - expected).abs() < 0.001, "{key}: {value}");
    }
}

fn paths(notes: &[Note]) -> impl Iterator<Item = &str> {
    notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .map(String::as_str)
}

/// The holes that a note says the board would lack.
fn lacking(notes: &[Note]) -> Vec<&str> {
    notes
        .iter()
        .filter(|n| n.message.ends_with("lacks this hole"))
        .flat_map(|n| &n.field_paths)
        .map(String::as_str)
        .collect()
}

#[test]
fn a_pad_with_only_a_mask_shape_keeps_its_hole() {
    let (elements, notes) = written(|board| {
        board["layers"]["m"] = json!({"kind":"solder_mask","side":"top"});
        pad(board)["padstack"]["layers"] =
            json!({"m": {"state":"shape","shape":{"type":"circle","diameter":4}}});
        pad(board)["number"] = json!("7");
    });
    assert_slot(&elements);
    // A hole has no number.
    let number = format!("{PAD}/number");
    assert!(paths(&notes).any(|p| p == number));
    assert!(lacking(&notes).iter().all(|p| !p.starts_with(PAD)));
}

#[test]
fn a_pad_whose_copper_has_no_known_side_keeps_its_hole() {
    let (elements, notes) = written(|board| {
        board["layers"]["u"] = json!({"kind":"copper","side":"none"});
        pad(board)["padstack"]["layers"] =
            json!({"u": {"state":"shape","shape":{"type":"circle","diameter":4}}});
    });
    assert_slot(&elements);
    let ring = format!("{PAD}/padstack/layers/u");
    assert!(paths(&notes).any(|p| p == ring));
    assert!(lacking(&notes).iter().all(|p| !p.starts_with(PAD)));
}

#[test]
fn a_ring_on_the_outer_layers_only_is_pads_around_a_hole() {
    let disk = json!({"state":"shape","shape":{"type":"circle","diameter":4}});
    let (elements, _) = written(|board| {
        let layers = &mut pad(board)["padstack"]["layers"];
        layers["top"] = disk.clone();
        layers["bottom"] = disk.clone();
    });
    assert_slot(&elements);
    let mut rings: Vec<&str> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_smtpad")
        .filter(|e| e["pcb_smtpad_id"].as_str().unwrap().contains("slot"))
        .filter_map(|e| e["layer"].as_str())
        .collect();
    rings.sort_unstable();
    assert_eq!(rings, ["bottom", "top"]);
}

#[test]
fn an_oval_inside_a_round_hole_is_only_the_hole() {
    // The hole takes away all copper of the first oval, and leaves both ends of the second one.
    for (width, pads) in [(2.4, 0), (3.0, 2)] {
        let oval = json!({"state":"shape","shape":{"type":"oval","width":width,"height":1}});
        let (elements, _) = written(|board| {
            let pad = pad(board);
            pad["drills"][0]["profile"] = json!({"type":"round","diameter":2.4});
            pad["padstack"]["layers"]["top"] = oval.clone();
            pad["padstack"]["layers"]["bottom"] = oval.clone();
        });
        let hole = hole(&elements).expect("the pad's hole is written");
        assert_eq!(hole["hole_shape"], "circle");
        let copper = elements
            .iter()
            .filter_map(|e| e["pcb_smtpad_id"].as_str())
            .filter(|id| id.contains("slot"));
        assert_eq!(copper.count(), pads, "{width}");
    }
}

#[test]
fn an_opening_beside_the_copper_of_an_unplated_pad_is_named() {
    let disk = json!({"state":"shape","shape":{"type":"circle","diameter":4}});
    let margin = json!({"absolute":0.1,"inherited_from":"board_rule"});
    let named = |sides: &[&str]| {
        let (elements, notes) = written(|board| {
            board["layers"]["top_mask"] = json!({"kind":"solder_mask","side":"top"});
            board["layers"]["bottom_mask"] = json!({"kind":"solder_mask","side":"bottom"});
            for side in sides {
                pad(board)["padstack"]["layers"][*side] = disk.clone();
            }
            pad(board)["padstack"]["margins"] = json!({"top_mask": margin, "bottom_mask": margin});
        });
        assert_slot(&elements);
        let margins = format!("{PAD}/padstack/margins");
        notes
            .iter()
            .any(|n| n.message.contains("omitted") && n.field_paths.contains(&margins))
    };
    assert!(named(&["bottom"]));
    assert!(named(&["top"]));
    // With copper on both outer faces the pads over the hole open both.
    assert!(!named(&["top", "bottom"]));
}

#[test]
fn a_hole_that_cannot_be_written_is_named() {
    // A square turned 30 degrees: `pcb_hole` has no turn for a rectangle.
    let (elements, notes) = written(|board| {
        pad(board)["drills"][0]["profile"] = json!({"type":"square","size":1,"rotation":0});
    });
    assert!(hole(&elements).is_none());
    let drill = format!("{PAD}/drills/0");
    assert!(lacking(&notes).contains(&drill.as_str()));
    // The board's own diamond, the same way.
    assert!(lacking(&notes).contains(&"/boards/b/drills/6"));
    // A hole that is written is not named.
    assert!(!lacking(&notes).contains(&"/boards/b/drills/0"));
}

#[test]
fn the_holes_of_a_part_that_is_left_out_are_named() {
    let (elements, notes) = written(|board| {
        board["components"]["c"]["placement"]["side"] = json!("none");
    });
    assert!(hole(&elements).is_none());
    let drill = format!("{PAD}/drills/0");
    assert!(lacking(&notes).contains(&drill.as_str()));
}
