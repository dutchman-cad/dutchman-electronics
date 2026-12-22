//! Exact CC0 neutral outline examples and refusal contracts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::encode;
use dutchman_board_model::Document;
#[test]
fn exact_outline_and_budget() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/outline-arcs.json")).unwrap();
    let a = encode(&doc, &Budget::default(), false).unwrap();
    assert_eq!(
        a.bytes,
        encode(&doc, &Budget::default(), false).unwrap().bytes
    );
    let s = std::str::from_utf8(&a.bytes).unwrap();
    assert!(s.contains("(start 2 0) (end 38 0)"));
    assert!(s.contains("(center 20 -15) (end 23 -15)"));
    assert_eq!(s.matches("gr_arc").count(), 4);
    let budget = Budget {
        max_output_bytes: 10,
        ..Budget::default()
    };
    assert!(encode(&doc, &budget, false).is_err());
    assert!(encode(&doc, &Budget::default(), true).is_err());
}
#[test]
fn excluded_fields_are_reported() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/unknown-values.json")).unwrap();
    let output = encode(&doc, &Budget::default(), false).unwrap();
    assert!(output
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.contains("/vias/"))));
    assert!(!std::str::from_utf8(&output.bytes).unwrap().contains("(via"));
}

#[test]
fn unknown_stratum_thickness_does_not_invent_a_stack() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.values_mut().next().unwrap();
    let stratum = board.stackup.as_mut().unwrap().strata.first_mut().unwrap();
    stratum.thickness = None;
    let output = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&output.bytes).unwrap();
    assert!(text.contains("(general (thickness 1.6))"));
    assert!(!text.contains("(stackup"));
    assert!(output
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/stackup"))));
}

#[test]
fn net_names_stand_only_on_the_objects_that_carry_them() {
    // KiCad 10.0.9 refuses a file with a `net` line of its own.
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    assert!(doc.boards.values().any(|b| !b.nets.is_empty()));
    let output = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&output.bytes).unwrap();
    assert!(text.contains(" (net \""));
    assert!(!text.lines().any(|l| l.trim_start().starts_with("(net ")));
}

#[test]
fn route_envelope_and_exact_major_arcs() {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    value["boards"]["b1"]["groups"] = serde_json::json!({});
    value["boards"]["b1"]["routes"] = serde_json::json!({
        "major": {"net":{"state":"net","id":"n_gnd"},"layer":"top_cu","width":{"type":"fixed","width":0.3},"path":[{"curve":{"type":"arc","center":{"x":20,"y":15},"radius":5,"start_angle":0,"sweep":270}}]},
        "unknown": {"layer":"top_cu","width":{"type":"fixed","width":0.3},"path":[{"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":1,"y":0}}}]}
    });
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert_eq!(text.matches("(arc ").count(), 2);
    assert!(!text.contains("(segment"));
    assert!(result
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/routes/unknown"))));
    assert!(!result
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/routes/major"))));
    assert_eq!(
        result.bytes,
        encode(&doc, &Budget::default(), false).unwrap().bytes
    );
}

#[test]
fn through_via_requires_known_geometry_and_connectivity() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    for case in 0..5 {
        let mut doc = doc.clone();
        let board = doc.boards.values_mut().next().unwrap();
        board.vias.remove("via2");
        let via = board.vias.get_mut("via1").unwrap();
        match case {
            1 => via.span = None,
            2 => via.net = dutchman_board_model::NetRef::Unknown,
            3 => via.drills.clear(),
            4 => via.padstack.layers.clear(),
            _ => {}
        }
        // A via without drills or padstack layers is refused by the validator before the
        // writer sees it; that also keeps it out of the board.
        let encoded = match encode(&doc, &Budget::default(), false) {
            Ok(encoded) => encoded,
            Err(refusal) => {
                assert_ne!(case, 0, "{refusal:?}");
                assert_eq!(refusal.code, "check.invalid");
                continue;
            }
        };
        let text = std::str::from_utf8(&encoded.bytes).unwrap();
        assert_eq!(text.contains("(via "), case == 0);
        assert!(encoded.notes.iter().any(|n| n
            .field_paths
            .iter()
            .any(|p| p.starts_with("/boards/b1/vias/via1"))));
    }
}

#[test]
fn absent_pad_number_is_written_empty_with_a_note() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let empty_pads = |doc: &Document| {
        let encoded = encode(doc, &Budget::default(), false).unwrap();
        let noted = encoded
            .notes
            .iter()
            .any(|n| n.field_paths.iter().any(|p| p.ends_with("/pads/p1/number")));
        let text = String::from_utf8(encoded.bytes).unwrap();
        (text.matches("(pad \"\" ").count(), noted)
    };
    assert_eq!(empty_pads(&doc), (0, false));
    let board = doc.boards.get_mut("b1").unwrap();
    let users = board
        .components
        .values()
        .filter(|c| c.footprint == "fp_r0603")
        .count();
    assert!(users > 0);
    board
        .footprints
        .get_mut("fp_r0603")
        .unwrap()
        .pads
        .get_mut("p1")
        .unwrap()
        .number = None;
    // Each component that uses the footprint writes the pad once, without a made-up number.
    assert_eq!(empty_pads(&doc), (users, true));
}

#[test]
fn unknown_pad_shape_is_not_written() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.get_mut("b1").unwrap();
    board
        .footprints
        .get_mut("fp_r0603")
        .unwrap()
        .pads
        .get_mut("p1")
        .unwrap()
        .padstack
        .layers
        .clear();
    // Empty stacks are invalid and are refused before any artifact is returned.
    assert!(encode(&doc, &Budget::default(), false).is_err());
}

#[test]
fn partial_vias_require_a_written_stack() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/four-layer-vias.json")).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert_eq!(text.matches("(via blind ").count(), 2);
    assert_eq!(text.matches("(via micro ").count(), 1);
    assert!(text.contains("(layers \"In1.Cu\" \"In2.Cu\")"));
    assert_eq!(
        result.bytes,
        encode(&doc, &Budget::default(), false).unwrap().bytes
    );
    let mut missing = doc.clone();
    missing.boards.get_mut("b1").unwrap().stackup = None;
    let result = encode(&missing, &Budget::default(), false).unwrap();
    assert!(!std::str::from_utf8(&result.bytes)
        .unwrap()
        .contains("(via "));
    for id in ["blind", "buried", "micro"] {
        assert!(result
            .notes
            .iter()
            .any(|n| n.field_paths.contains(&format!("/boards/b1/vias/{id}"))));
    }
}
