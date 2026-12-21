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
    // Only the routes are compared here; vias have their own readback test.
    value["boards"]["b1"]["vias"] = serde_json::json!({});
    value["boards"]["b1"]["routes"] = serde_json::json!({
        "front": {"net":{"state":"net","id":"sig"},"layer":"top_cu","width":{"type":"fixed","width":0.5},"path":[{"curve":{"type":"line","start":{"x":110,"y":-110},"end":{"x":120,"y":-110}}}]},
        "back": {"net":{"state":"net","id":"n_gnd"},"layer":"bot_cu","width":{"type":"fixed","width":0.4},"path":[{"curve":{"type":"line","start":{"x":110,"y":-120},"end":{"x":130,"y":-120}}}]},
        "arc": {"net":{"state":"net","id":"sig"},"layer":"top_cu","width":{"type":"fixed","width":0.3},"path":[{"curve":{"type":"arc","center":{"x":130,"y":-115},"radius":5,"start_angle":90,"sweep":-90}}]}
    });
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&result.bytes, &Default::default()).unwrap();
    assert_eq!(
        read.board
            .copper
            .iter()
            .filter(|c| matches!(
                c,
                board_model::CopperItem::Track { .. } | board_model::CopperItem::TrackArc { .. }
            ))
            .count(),
        3
    );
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
            _ => {}
        }
    }
}

#[test]
fn through_via_survives_readback() {
    // Known dimensions from k10-one-track-arc-via.README.txt.
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/two-layer-board.json"
    ))
    .unwrap();
    value["boards"]["b1"]["vias"] = serde_json::json!({
        "through": {
            "net":{"state":"net","id":"n_gnd"},
            "position":{"x":140,"y":-120}, "via_type":"through",
            "span":{"start":"top_cu","end":"bot_cu"},
            "padstack":{"layers":{
                "top_cu":{"state":"shape","shape":{"type":"circle","diameter":0.8}},
                "bot_cu":{"state":"shape","shape":{"type":"circle","diameter":0.8}}
            }},
            "drills":[{"id":"via_bore","profile":{"type":"round","diameter":0.4},"plating":"plated","span":{"type":"through"}}]
        }
    });
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&result.bytes, &Default::default()).unwrap();
    let vias: Vec<_> = read
        .board
        .copper
        .iter()
        .filter_map(|item| {
            if let board_model::CopperItem::Via {
                at,
                diameter,
                drill,
                net,
                layers,
                ..
            } = item
            {
                Some((at, diameter, drill, net, layers))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(vias.len(), 1);
    let (at, size, drill, net, layers) = vias[0];
    assert!((at.x - 140.0).abs() < 0.001);
    assert!((at.y + 120.0).abs() < 0.001);
    assert!((size - 0.8).abs() < 0.001);
    assert!((drill - 0.4).abs() < 0.001);
    assert_eq!(net.as_deref(), Some("GND"));
    assert!(layers.is_none()); // The reader uses None for a through span.
    assert!(std::str::from_utf8(&result.bytes)
        .unwrap()
        .contains("(layers \"F.Cu\" \"B.Cu\")"));
    assert_eq!(
        result.bytes,
        dutchman_board_format_kicad::encode(&doc, &Budget::default(), false)
            .unwrap()
            .bytes
    );
}

#[test]
fn footprint_pads_survive_readback() {
    // CC0 one-resistor: local pads +/-0.8, rectangle 0.9 x 0.95.
    // CC0 k10-oval-drills: oval 3 x 1.6, slot 2 x 0.8.
    for side in ["top", "bottom"] {
        for shape in ["rectangle", "rounded_rectangle", "circle", "oval"] {
            for drilled in [false, true] {
                let mut value: serde_json::Value = serde_json::from_str(include_str!(
                    "../../../board-format/examples/valid/two-layer-board.json"
                ))
                .unwrap();
                let b = &mut value["boards"]["b1"];
                b.as_object_mut().unwrap().retain(|k, _| {
                    matches!(
                        k.as_str(),
                        "boundary" | "layers" | "stackup" | "nets" | "netclasses"
                    )
                });
                b["groups"] = serde_json::json!({});
                b["variants"] = serde_json::json!({});
                b["components"] = serde_json::json!({"r": {
                    "footprint":"f", "designator":"R1", "value":"10k", "body_mode":"unknown",
                    "placement":{"position":{"x":120,"y":-110},"rotation":30,"side":side},
                    "pad_nets":{"p":{"state":"net","id":"n_gnd"}}
                }});
                for net in b["nets"].as_object_mut().unwrap().values_mut() {
                    net["pins"] = serde_json::json!([]);
                }
                let geometry = match shape {
                    "circle" => serde_json::json!({"type":shape,"diameter":1.6}),
                    "rounded_rectangle" => {
                        serde_json::json!({"type":shape,"width":0.9,"height":0.95,"corner_radius_ratio":0.25})
                    }
                    "oval" => serde_json::json!({"type":shape,"width":3,"height":1.6}),
                    _ => serde_json::json!({"type":shape,"width":0.9,"height":0.95}),
                };
                let mut pad = serde_json::json!({"number":"1","position":{"x":0.8,"y":0.3},
                    "padstack":{"layers":{"top_cu":{"state":"shape","shape":geometry}}}});
                if drilled {
                    pad["padstack"]["layers"]["bot_cu"] =
                        pad["padstack"]["layers"]["top_cu"].clone();
                    pad["drills"] = serde_json::json!([{"id":"hole", "profile": if shape == "oval" {
                        serde_json::json!({"type":"slot","width":0.8,"length":2})
                    } else { serde_json::json!({"type":"round","diameter":0.4}) },
                        "plating":"plated","span":{"type":"through"}}]);
                }
                b["footprints"] = serde_json::json!({"f":{"pads":{"p":pad}}});
                let doc: Document = serde_json::from_value(value).unwrap();
                let encoded =
                    dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
                let read = kicad_pcb::read_with(&encoded.bytes, &Default::default()).unwrap();
                let part = read
                    .board
                    .components
                    .iter()
                    .find(|c| c.designator == "R1")
                    .unwrap();
                assert!((part.rotation_deg - 30.0).abs() < 0.001);
                assert!((part.at.x - 120.0).abs() < 0.001 && (part.at.y + 110.0).abs() < 0.001);
                assert_eq!(part.comment, "10k");
                assert_eq!(
                    part.side,
                    if side == "top" {
                        board_model::Side::Top
                    } else {
                        board_model::Side::Bottom
                    }
                );
                let placement = &doc.boards["b1"].components["r"].placement;
                let expected = placement.apply_point(dutchman_board_model::Point::new(0.8, 0.3));
                let pads: Vec<_> = read
                    .board
                    .copper
                    .iter()
                    .filter_map(|c| match c {
                        board_model::CopperItem::Pad {
                            at,
                            size_x,
                            size_y,
                            hole,
                            net,
                            owner,
                            ..
                        } if owner.as_deref() == Some("R1") => {
                            Some((at, size_x, size_y, hole, net))
                        }
                        _ => None,
                    })
                    .collect();
                assert!(!pads.is_empty());
                for (at, x, y, hole, net) in pads {
                    assert!((at.x - expected.x).abs() < 0.001);
                    assert!((at.y - expected.y).abs() < 0.001);
                    let (w, h) = match shape {
                        "circle" => (1.6, 1.6),
                        "oval" => (3.0, 1.6),
                        _ => (0.9, 0.95),
                    };
                    assert!((x - w).abs() < 0.001 && (y - h).abs() < 0.001);
                    assert_eq!(net.as_deref(), Some("GND"));
                    assert_eq!(hole.is_some(), drilled);
                    match hole {
                        Some(board_model::Hole::Round { diameter }) => {
                            assert!((diameter - 0.4).abs() < 0.001)
                        }
                        Some(board_model::Hole::Slot { width, length, .. }) => {
                            assert!((width - 0.8).abs() < 0.001 && (length - 2.0).abs() < 0.001)
                        }
                        None => {}
                        _ => panic!("unexpected drill"),
                    }
                }
            }
        }
    }
}

#[test]
fn through_via_survives_readback() {
    // Known dimensions from k10-one-track-arc-via.README.txt.
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/two-layer-board.json"
    ))
    .unwrap();
    value["boards"]["b1"]["vias"] = serde_json::json!({
        "through": {
            "net":{"state":"net","id":"n_gnd"},
            "position":{"x":140,"y":-120}, "via_type":"through",
            "span":{"start":"top_cu","end":"bot_cu"},
            "padstack":{"layers":{
                "top_cu":{"state":"shape","shape":{"type":"circle","diameter":0.8}},
                "bot_cu":{"state":"shape","shape":{"type":"circle","diameter":0.8}}
            }},
            "drills":[{"id":"via_bore","profile":{"type":"round","diameter":0.4},"plating":"plated","span":{"type":"through"}}]
        }
    });
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&result.bytes, &Default::default()).unwrap();
    let vias: Vec<_> = read
        .board
        .copper
        .iter()
        .filter_map(|item| {
            if let board_model::CopperItem::Via {
                at,
                diameter,
                drill,
                net,
                layers,
                ..
            } = item
            {
                Some((at, diameter, drill, net, layers))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(vias.len(), 1);
    let (at, size, drill, net, layers) = vias[0];
    assert!((at.x - 140.0).abs() < 0.001);
    assert!((at.y + 120.0).abs() < 0.001);
    assert!((size - 0.8).abs() < 0.001);
    assert!((drill - 0.4).abs() < 0.001);
    assert_eq!(net.as_deref(), Some("GND"));
    assert!(layers.is_none()); // The reader uses None for a through span.
    assert!(std::str::from_utf8(&result.bytes)
        .unwrap()
        .contains("(layers \"F.Cu\" \"B.Cu\")"));
    assert_eq!(
        result.bytes,
        dutchman_board_format_kicad::encode(&doc, &Budget::default(), false)
            .unwrap()
            .bytes
    );
}
