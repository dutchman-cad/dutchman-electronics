//! Pads that are only a hole, as a Gerber set's drill files give them: the neutral document says
//! that they have no copper. Each writer keeps the hole, plated or not.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Hole, Layer, LayerKind, Outline, Point, Segment, Side,
    StackPosition,
};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::{DrillProfile, LayerShape, Plating};

fn layer(name: &str, side: Option<Side>, depth: Option<f64>) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: depth.map(|depth| StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

/// A board of 20 mm by 10 mm with one 1 mm hole at (4, 6) that no copper surrounds.
fn board(plated: bool) -> Board {
    let corners = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)].map(|(x, y)| Point { x, y });
    let edge = |i: usize| Segment::Line {
        from: corners[i],
        to: corners[(i + 1) % 4],
    };
    Board {
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Some(Side::Top), Some(0.0)),
            layer("Bottom", Some(Side::Bottom), Some(1.565)),
            layer("Drills", None, None),
        ],
        outline: Outline {
            outer: Contour {
                segments: (0..4).map(edge).collect(),
            },
            cutouts: Vec::new(),
        },
        copper: vec![CopperItem::PolygonPad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer: 2,
            at: Point { x: 4.0, y: 6.0 },
            shapes: Vec::new(),
            bottom: None,
            hole: Some(Hole::Round { diameter: 1.0 }),
            plated,
            owner: None,
            tented: [Some(true); 2],
            mask_expansion: [None; 2],
        }],
        ..Board::default()
    }
}

/// Whether a note says that the pad itself was left out.
fn left_out(notes: &[Note]) -> bool {
    let path = "/boards/board/components/loose-component-0/pads/pad-0";
    notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped")
        .any(|n| n.field_paths.iter().any(|p| p == path))
}

#[test]
fn a_hole_without_copper_has_none_on_any_layer() {
    for plated in [false, true] {
        let doc = board_neutral::convert(&board(plated), &[]).unwrap();
        let pad = &doc.boards["board"].footprints["loose-footprint-0"].pads["pad-0"];
        assert!((pad.position.x - 4.0).abs() < 0.001 && (pad.position.y - 6.0).abs() < 0.001);
        for layer in ["layer-0", "layer-1"] {
            assert_eq!(pad.padstack.layers[layer], LayerShape::NoCopper);
        }
        let [drill] = pad.drills.as_slice() else {
            panic!("{:?}", pad.drills)
        };
        assert!(
            matches!(drill.profile, DrillProfile::Round { diameter } if (diameter - 1.0).abs() < 0.001)
        );
        let plating = if plated {
            Plating::Plated
        } else {
            Plating::Unplated
        };
        assert_eq!(drill.plating, plating);
    }
}

#[test]
fn both_writers_keep_a_hole_without_copper() {
    let budget = Budget::default();
    for plated in [false, true] {
        let doc = board_neutral::convert(&board(plated), &[]).unwrap();
        let kicad = dutchman_board_format_kicad::encode(&doc, &budget, false).unwrap();
        let text = String::from_utf8(kicad.bytes).unwrap();
        assert_eq!(text.contains("np_thru_hole"), !plated);
        // A plated hole is a pad as wide as the hole, with no ring on any layer.
        assert_eq!(text.contains(" thru_hole circle "), plated, "{text}");
        assert_eq!(
            text.contains("(remove_unused_layers yes)"),
            plated,
            "{text}"
        );
        assert!(text.contains("(size 1 1)"), "{text}");
        assert!(!left_out(&kicad.notes));
        let circuit = dutchman_board_format_tscircuit::encode(&doc, &budget, false).unwrap();
        let elements: Vec<serde_json::Value> = serde_json::from_slice(&circuit.bytes).unwrap();
        let holes: Vec<_> = elements
            .iter()
            .filter(|e| e["type"] == "pcb_hole")
            .collect();
        assert_eq!(holes.len(), usize::from(!plated));
        for hole in holes {
            for (key, value) in [("x", 4.0), ("y", 6.0), ("hole_diameter", 1.0)] {
                assert!((hole[key].as_f64().unwrap() - value).abs() < 0.001, "{key}");
            }
        }
        // A plated hole is a pad as wide as the hole: its wall, without a ring.
        let walls: Vec<_> = elements
            .iter()
            .filter(|e| e["type"] == "pcb_plated_hole")
            .collect();
        assert_eq!(walls.len(), usize::from(plated));
        for wall in walls {
            for (key, value) in [
                ("x", 4.0),
                ("y", 6.0),
                ("hole_diameter", 1.0),
                ("outer_diameter", 1.0),
            ] {
                assert!((wall[key].as_f64().unwrap() - value).abs() < 0.001, "{key}");
            }
            assert_eq!(wall["layers"], serde_json::json!(["top", "bottom"]));
        }
        assert!(!left_out(&circuit.notes));
    }
}
