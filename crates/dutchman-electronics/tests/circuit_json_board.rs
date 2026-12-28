//! `pcb_board` of Circuit JSON to KiCad: outline, thickness, layers, and the via defaults.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, Contour, CopperItem, LayerKind, RuleConstraint, Segment};
use serde_json::{json, Value};
use support::{all_near, bounds, near, numbers, through_all};

#[path = "support/circuit_json.rs"]
mod support;

fn starts(contour: &Contour) -> Vec<(f64, f64)> {
    let from = |s: &Segment| match *s {
        Segment::Line { from, .. } => (from.x, from.y),
        Segment::Arc { .. } => panic!("{s:?}"),
    };
    contour.segments.iter().map(from).collect()
}

#[test]
fn outline_thickness_layers_and_via_defaults() {
    let out = through_all(&[
        json!({"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":99,"height":99,
            "outline":[{"x":-10,"y":-5},{"x":10,"y":-5},{"x":10,"y":5},{"x":0,"y":8},{"x":-10,"y":5}],
            "thickness":1.2,"num_layers":4,"default_via_tented_on_top":true,
            "default_via_tented_on_bottom":false,"min_via_hole_diameter":0.2,
            "default_nominal_trace_width":0.15,"allow_blind_and_buried_vias":true,"material":"fr4"}),
        json!({"type":"pcb_via","pcb_via_id":"v","x":1,"y":1,"outer_diameter":0.8,
            "hole_diameter":0.4,"layers":["top","bottom"]}),
    ]);
    for board in [&out.board, &out.back] {
        let outline = starts(&board.outline.outer);
        assert_eq!(outline.len(), 5, "{outline:?}");
        assert!(all_near(&bounds(&outline), &[-10.0, -5.0, 10.0, 8.0]));
        let copper = board.layers.iter().filter(|l| l.kind == LayerKind::Copper);
        let names: Vec<_> = copper.map(|l| l.name.as_str()).collect();
        assert!(names.len() >= 4, "{names:?}");
    }
    assert!(near(out.board.thickness.unwrap(), 1.2));
    let general = out.tree.child("general").unwrap();
    assert!(near(numbers(general, "thickness")[0], 1.2));
    let tented = |c: &CopperItem| match c {
        CopperItem::Via { tented, .. } => Some(*tented),
        _ => None,
    };
    let of = |board: &board_model::Board| board.copper.iter().find_map(tented);
    assert_eq!(of(&out.board), Some([Some(true), Some(false)]));
    assert_eq!(of(&out.back), Some([Some(true), Some(false)]));
    // What the board model does not hold is counted by field.
    for field in ["min_via_hole_diameter", "allow_blind_and_buried_vias"] {
        assert!(
            out.noted(&format!("1 pcb_board field(s) {field}")),
            "{field}"
        );
    }
    assert!(out.noted("board material: fr4"));
    assert!(out.noted("the name is not kept"));
    // The preferred width is a design rule; KiCad's board settings have no place for it.
    let preferred = |board: &Board| match board.design_rules.as_slice() {
        [rule] => match rule.constraint {
            Some(RuleConstraint::TrackWidth { preferred, .. }) => preferred,
            _ => None,
        },
        _ => None,
    };
    assert!(near(preferred(&out.board).unwrap(), 0.15));
    assert!(!out.noted("field(s) default_nominal_trace_width"));
    // The command writes the project file too, and its note names the loss.
    let (_, project) = dutchman_board_format_kicad::encode_with_project(
        &out.doc,
        "board.kicad_pro",
        &Default::default(),
        false,
    )
    .unwrap();
    let named = |m: &str| m.contains("hold only the smallest track width");
    assert!(
        project.notes.iter().any(|n| named(&n.message)),
        "{:?}",
        project.notes
    );
    assert!(!out.noted("different values on different layers"));
}

#[test]
fn another_material_than_fr4_is_named_as_lost() {
    let out = through_all(&[
        json!({"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":20,
        "height":10,"thickness":1.6,"num_layers":2,"material":"fr1"}),
    ]);
    assert!(out.noted("board material: fr1"));
    assert!(out.noted("the material is not kept"));
}

#[test]
fn a_board_without_an_outline_is_its_rectangle_and_the_layers_are_told() {
    let bare = json!({"type":"pcb_board","pcb_board_id":"b","center":{"x":1,"y":2},
        "width":"2cm","height":10});
    let out = through_all(std::slice::from_ref(&bare));
    let outline = starts(&out.board.outline.outer);
    assert!(all_near(&bounds(&outline), &[-9.0, -3.0, 11.0, 7.0]));
    assert!(out.noted("read with 2 copper layers"));
    let inner: Value = json!({"type":"pcb_smtpad","pcb_smtpad_id":"p","layer":"inner1",
        "shape":"circle","x":0,"y":0,"radius":1});
    let out = through_all(&[bare, inner]);
    assert!(out.noted("read with 4 copper layers"));
}
