//! `pcb_component` with its `source_component` to KiCad: place, side, value, name, and fit.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::Side;
use serde_json::json;
use support::{all_near, numbers, through, word};

#[path = "support/circuit_json.rs"]
mod support;

#[test]
fn a_part_keeps_its_place_side_value_name_and_fit() {
    let out = through(
        2,
        json!([
            {"type":"source_component","source_component_id":"s1","ftype":"simple_resistor","name":"R1","display_resistance":"10k","manufacturer_part_number":"X-1","supplier_part_numbers":{"a":["1"]}},
            {"type":"pcb_component","pcb_component_id":"c1","source_component_id":"s1","center":{"x":-4,"y":3},"rotation":"90deg","layer":"top","width":1,"height":1,"do_not_place":true},
            {"type":"pcb_smtpad","pcb_smtpad_id":"p1","pcb_component_id":"c1","layer":"top","shape":"rect","x":-4,"y":3.5,"width":1,"height":0.5},
            {"type":"source_component","source_component_id":"s2","ftype":"simple_chip","name":"U2","display_value":"MCU"},
            {"type":"pcb_component","pcb_component_id":"c2","source_component_id":"s2","center":{"x":5,"y":-2},"rotation":30,"layer":"bottom","width":1,"height":1,"metadata":{"kicad_footprint":{"footprintName":"SOIC-8"}}},
            {"type":"pcb_smtpad","pcb_smtpad_id":"p2","pcb_component_id":"c2","layer":"bottom","shape":"rect","x":5,"y":-2,"width":1,"height":0.5}
        ]),
    );
    for board in [&out.board, &out.back] {
        let part = |name: &str| {
            let mut all = board.components.iter();
            all.find(|c| c.designator == name).unwrap()
        };
        let (r1, u2) = (part("R1"), part("U2"));
        assert!(all_near(&[r1.at.x, r1.at.y], &[-4.0, 3.0]));
        assert!(all_near(&[u2.at.x, u2.at.y], &[5.0, -2.0]));
        assert_eq!((r1.side, u2.side), (Side::Top, Side::Bottom));
        assert_eq!((r1.comment.as_str(), u2.comment.as_str()), ("10k", "MCU"));
        assert_eq!((r1.fitted, u2.fitted), (false, true));
        assert!(all_near(&[r1.rotation_deg.rem_euclid(360.0)], &[90.0]));
    }
    let r1 = out.footprint("R1");
    assert!(all_near(&numbers(r1, "at"), &[-4.0, -3.0, 90.0]));
    assert!(r1.child("attr").unwrap().has_flag("dnp"));
    let u2 = out.footprint("U2");
    assert_eq!(u2.str_at(0), Some("SOIC-8"));
    assert_eq!(word(u2, "layer"), Some("B.Cu"));
    assert!(out.noted("source_component field(s) supplier_part_numbers"));
}

#[test]
fn a_part_without_a_name_is_named_in_a_note() {
    let out = through(
        2,
        json!([
            {"type":"pcb_component","pcb_component_id":"c","source_component_id":"gone","center":{"x":0,"y":0},"rotation":0,"layer":"top","width":1,"height":1}
        ]),
    );
    assert!(out.board.components.is_empty());
    assert!(out.noted("pcb_component elements without a named source component"));
}
