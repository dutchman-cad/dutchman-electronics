//! Written neutral outlines parse as KiCad S-expressions and read back without geometry drift.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use dutchman_board_core::Budget;
use dutchman_board_model::Document;

#[test]
fn neutral_examples_are_deterministic_and_parse() {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../board-format/examples/valid");
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let doc: Document = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if doc.boards.len() != 1 {
            continue;
        }
        let one = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let two = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        assert_eq!(one.bytes, two.bytes, "{}", path.display());
        let text = std::str::from_utf8(&one.bytes).unwrap();
        let tree = kicad_pcb::sexpr::parse(text).unwrap();
        assert_eq!(tree.head(), Some("kicad_pcb"));
    }
}

#[test]
fn outline_coordinates_survive_sexpressions() {
    // outline-arcs.json records its authored dimensions in the example itself.
    let doc: Document = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/outline-arcs.json"
    ))
    .unwrap();
    let result = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert!(text.contains("gr_arc"));
    let read = kicad_pcb::read_with(&result.bytes, &Default::default()).unwrap();
    let lines: Vec<_> = read
        .board
        .outline
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            board_model::Segment::Line { from, to } => Some((from, to)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 4);
    assert!(lines
        .iter()
        .any(|(a, b)| (a.x - b.x).abs() > 35.999 && (a.y - b.y).abs() < 0.001));
    let arcs: Vec<_> = read
        .board
        .outline
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            board_model::Segment::Arc { radius, .. } => Some(*radius),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 4);
    assert!(arcs.iter().all(|r| (r - 2.0).abs() < 0.001));
    assert!(dutchman_board_format_kicad::encode(&doc, &Budget::default(), true).is_err());
    assert!(result
        .notes
        .iter()
        .all(|n| n.stage == dutchman_board_core::Stage::Encode));
}

#[test]
fn physical_stack_survives_readback() {
    // Authored neutral example: 0.035 + 1.53 + 0.035 = 1.6 mm.
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/two-layer-board.json"
    ))
    .unwrap();
    for four in [false, true] {
        if four {
            // k10-four-layer-stackup.README.txt gives these exact strata.
            value["boards"]["b1"]["layers"]["inner1"] =
                serde_json::json!({"kind":"copper","side":"internal"});
            value["boards"]["b1"]["layers"]["inner2"] =
                serde_json::json!({"kind":"copper","side":"internal"});
            value["boards"]["b1"]["layers"]["bottom_mask"] =
                serde_json::json!({"kind":"solder_mask","side":"bottom"});
            value["boards"]["b1"]["stackup"]["strata"] = serde_json::json!([
                {"id":"m1","layer":"top_mask","thickness":0.01},
                {"id":"s1","layer":"top_cu","thickness":0.035},
                {"id":"d1","thickness":0.2},
                {"id":"s2","layer":"inner1","thickness":0.0175},
                {"id":"d2","thickness":1.075},
                {"id":"s3","layer":"inner2","thickness":0.0175},
                {"id":"d3","thickness":0.2},
                {"id":"s4","layer":"bot_cu","thickness":0.035},
                {"id":"m2","layer":"bottom_mask","thickness":0.01}
            ]);
        }
        let doc: Document = serde_json::from_value(value.clone()).unwrap();
        let encoded = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let read = kicad_pcb::read_with(&encoded.bytes, &Default::default()).unwrap();
        assert!((read.board.thickness.unwrap() - 1.6).abs() < 0.001);
        let copper: Vec<_> = read
            .board
            .layers
            .iter()
            .filter(|l| l.kind == board_model::LayerKind::Copper)
            .collect();
        assert_eq!(copper.len(), if four { 4 } else { 2 });
        let expected = if four {
            vec![
                (-0.035, 0.035),
                (0.2, 0.0175),
                (1.2925, 0.0175),
                (1.51, 0.035),
            ]
        } else {
            vec![(-0.035, 0.035), (1.53, 0.035)]
        };
        for (layer, (depth, thickness)) in copper.iter().zip(expected) {
            let position = layer.position.unwrap();
            assert!((position.depth - depth).abs() < 0.001);
            assert!((position.thickness - thickness).abs() < 0.001);
        }
    }
}

#[test]
fn named_routes_survive_readback() {
    // Exact dimensions from k10-one-track-arc-via.README.txt and its referenced README.
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/two-layer-board.json"
    ))
    .unwrap();
    value["boards"]["b1"]["nets"]["sig"] = serde_json::json!({"net_name":"SIG"});
    value["boards"]["b1"]["groups"] = serde_json::json!({});
    value["boards"]["b1"]["routes"] = serde_json::json!({
        "front": {"net":{"state":"net","id":"sig"},"layer":"top_cu","width":{"type":"fixed","width":0.5},"path":[{"curve":{"type":"line","start":{"x":110,"y":-110},"end":{"x":120,"y":-110}}}]},
        "back": {"net":{"state":"net","id":"n_gnd"},"layer":"bot_cu","width":{"type":"fixed","width":0.4},"path":[{"curve":{"type":"line","start":{"x":110,"y":-120},"end":{"x":130,"y":-120}}}]},
        "arc": {"net":{"state":"net","id":"sig"},"layer":"top_cu","width":{"type":"fixed","width":0.3},"path":[{"curve":{"type":"arc","center":{"x":130,"y":-115},"radius":5,"start_angle":90,"sweep":-90}}]}
    });
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&result.bytes, &Default::default()).unwrap();
    assert_eq!(read.board.copper.len(), 3);
    for item in &read.board.copper {
        match item {
            board_model::CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => {
                let front = net.as_deref() == Some("SIG");
                assert_eq!(net.as_deref(), Some(if front { "SIG" } else { "GND" }));
                assert_eq!(
                    read.board.layers[*layer].name,
                    if front { "F.Cu" } else { "B.Cu" }
                );
                assert!((from.x - 110.0).abs() < 0.001);
                assert!((from.y - if front { -110.0 } else { -120.0 }).abs() < 0.001);
                assert!((to.x - if front { 120.0 } else { 130.0 }).abs() < 0.001);
                assert!((to.y - from.y).abs() < 0.001);
                assert!((width - if front { 0.5 } else { 0.4 }).abs() < 0.001);
            }
            board_model::CopperItem::TrackArc {
                center,
                radius,
                width,
                net,
                ..
            } => {
                assert!((center.x - 130.0).abs() < 0.001);
                assert!((center.y + 115.0).abs() < 0.001);
                assert!((radius - 5.0).abs() < 0.001);
                assert!((width - 0.3).abs() < 0.001);
                assert_eq!(net.as_deref(), Some("SIG"));
            }
            _ => panic!("unexpected copper"),
        }
    }
}
