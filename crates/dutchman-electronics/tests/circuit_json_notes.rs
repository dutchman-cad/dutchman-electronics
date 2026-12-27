//! The `pcb_fabrication_note_*` and `pcb_note_*` elements of Circuit JSON to KiCad.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::Graphic;
use kicad_pcb::sexpr::Node;
use serde_json::json;
use support::{all_near, bounds, corners, numbers, through};

#[path = "support/circuit_json.rs"]
mod support;

fn ends(line: &Node) -> [f64; 4] {
    let (a, b) = (numbers(line, "start"), numbers(line, "end"));
    [a[0], -a[1], b[0], -b[1]]
}

#[test]
fn fabrication_notes_are_on_the_fabrication_layers() {
    let out = through(
        2,
        json!([
            {"type":"pcb_fabrication_note_path","pcb_fabrication_note_path_id":"a","layer":"top","stroke_width":0.15,"route":[{"x":0,"y":1},{"x":2,"y":1}],"color":"red"},
            {"type":"pcb_fabrication_note_rect","pcb_fabrication_note_rect_id":"b","layer":"bottom","center":{"x":-4,"y":-4},"width":2,"height":1,"is_filled":true,"has_stroke":false},
            {"type":"pcb_fabrication_note_text","pcb_fabrication_note_text_id":"c","layer":"bottom","text":"I","anchor_position":{"x":5,"y":5},"anchor_alignment":"center","font_size":1}
        ]),
    );
    let top = out.drawn("line", "F.Fab");
    let [line] = top.as_slice() else {
        panic!("{top:?}")
    };
    assert!(all_near(&ends(line), &[0.0, 1.0, 2.0, 1.0]));
    let stroke = line.child("stroke").unwrap();
    assert!(all_near(&numbers(stroke, "width"), &[0.15]));
    let areas = out.drawn("poly", "B.Fab");
    assert_eq!(areas.len(), 1);
    assert!(all_near(
        &bounds(&corners(areas[0])),
        &[-5.0, -4.5, -3.0, -3.5]
    ));
    assert!(!out.drawn("line", "B.Fab").is_empty());
    assert!(out.noted("color(s) of note drawings, omitted"));
}

#[test]
fn plain_notes_are_read_and_the_writer_names_what_kicad_has_no_place_for() {
    let out = through(
        2,
        json!([
            {"type":"pcb_note_line","pcb_note_line_id":"a","x1":0,"y1":0,"x2":3,"y2":4,"stroke_width":0.2,"is_dashed":true},
            {"type":"pcb_note_path","pcb_note_path_id":"b","route":[{"x":-1,"y":0},{"x":-2,"y":0},{"x":-2,"y":2}]},
            {"type":"pcb_note_rect","pcb_note_rect_id":"c","center":{"x":5,"y":5},"width":2,"height":2,"layer":"bottom"},
            {"type":"pcb_note_text","pcb_note_text_id":"d","text":"I","anchor_position":{"x":-5,"y":5}}
        ]),
    );
    let on = |name: &str| {
        let index = out
            .board
            .layers
            .iter()
            .position(|l| l.name == name)
            .unwrap();
        let of = |g: &&Graphic| matches!(g, Graphic::Line { layer, .. } if *layer == index);
        out.board
            .graphics
            .iter()
            .filter(of)
            .cloned()
            .collect::<Vec<_>>()
    };
    let top = on("notes-top");
    let first = top.iter().find_map(|g| match g {
        Graphic::Line {
            from, to, width, ..
        } => Some([from.x, from.y, to.x, to.y, *width]),
        _ => None,
    });
    assert!(all_near(&first.unwrap(), &[0.0, 0.0, 3.0, 4.0, 0.2]));
    // The line, two of the path, and the strokes of the letter.
    assert!(top.len() > 3, "{top:?}");
    assert_eq!(on("notes-bottom").len(), 4);
    assert!(out.noted("dashed note drawing(s): drawn solid"));
    // Either KiCad has the drawings, or a note names their layer.
    let drawn = out.tree.children("gr_line").count();
    let named = out.notes.iter().any(|n| n.to_lowercase().contains("layer"));
    assert!(drawn >= top.len() || named, "{:?}", out.notes);
}
