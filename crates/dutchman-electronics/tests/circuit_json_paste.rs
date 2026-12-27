//! `pcb_solder_paste` of Circuit JSON to KiCad: a margin of the pad, or a drawn opening.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::PadPaste;
use kicad_pcb::sexpr::Node;
use serde_json::{json, Value};
use support::{all_near, bounds, corners, near, numbers, through};

#[path = "support/circuit_json.rs"]
mod support;

fn pad(id: &str, x: f64) -> Value {
    json!({"type":"pcb_smtpad","pcb_smtpad_id":id,"layer":"top","shape":"rect","x":x,"y":0,
        "width":1,"height":1})
}

fn has_paste(pad: &Node) -> bool {
    let layers = pad.child("layers").unwrap().args();
    layers.iter().filter_map(Node::text).any(|l| l == "F.Paste")
}

#[test]
fn an_opening_is_a_margin_of_its_pad_or_a_drawing() {
    let out = through(
        2,
        json!([
            pad("a", -4.0),
            pad("b", 0.0),
            pad("c", 4.0),
            {"type":"pcb_solder_paste","pcb_solder_paste_id":"1","layer":"top","shape":"rect","pcb_smtpad_id":"a","x":-4,"y":0,"width":0.8,"height":0.8},
            {"type":"pcb_solder_paste","pcb_solder_paste_id":"2","layer":"top","shape":"rect","pcb_smtpad_id":"b","x":0.2,"y":0,"width":0.4,"height":0.6}
        ]),
    );
    // Pad b's opening is off its center, and a file that lists openings gives pad c none.
    assert_eq!(out.board.pad_paste.get(&1), Some(&PadPaste::Off));
    assert_eq!(out.board.pad_paste.get(&2), Some(&PadPaste::Off));
    let pads = out.pads();
    let pasted: Vec<_> = pads.iter().filter(|p| has_paste(p)).collect();
    let [own] = pasted.as_slice() else {
        panic!("{pasted:?}")
    };
    assert!(near(numbers(own, "solder_paste_margin")[0], -0.1));
    let drawn = out.drawn("poly", "F.Paste");
    assert_eq!(drawn.len(), 1);
    assert!(all_near(
        &bounds(&corners(drawn[0])),
        &[0.0, -0.3, 0.4, 0.3]
    ));
}

#[test]
fn a_polygon_opening_is_drawn_and_an_oval_is_told() {
    let out = through(
        2,
        json!([
            {"type":"pcb_solder_paste","pcb_solder_paste_id":"1","layer":"bottom","shape":"polygon","points":[{"x":0,"y":0},{"x":4,"y":0},{"x":4,"y":3}]},
            {"type":"pcb_solder_paste","pcb_solder_paste_id":"2","layer":"top","shape":"oval","x":-4,"y":0,"width":2,"height":1},
            {"type":"pcb_solder_paste","pcb_solder_paste_id":"3","layer":"inner1","shape":"circle","x":0,"y":0,"radius":1}
        ]),
    );
    let drawn = out.drawn("poly", "B.Paste");
    assert_eq!(drawn.len(), 1);
    assert!(all_near(&bounds(&corners(drawn[0])), &[0.0, 0.0, 4.0, 3.0]));
    assert!(out.noted("oval solder paste opening(s)"));
    assert!(out.noted("on neither the top nor the bottom, omitted"));
}
