#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![allow(clippy::panic)]
//! Original in-memory CC0 pads; exact dimensions are in circuit_pad_sides.README.txt.
use board_model::{
    connectivity, Board, Contour, CopperItem, Hole, InputFormat, Layer, LayerKind, Outline,
    PadShape, Placement, Point, Segment, Side, StackPosition,
};
use dutchman_board_core::Budget;
use serde_json::Value;
use tscircuit_json::CircuitJson;

type Form = (PadShape, f64, f64);
const SMALL: Form = (PadShape::Round, 1.5, 1.5);
const TOP: Form = (PadShape::Round, 2.0, 2.0);
const BOTTOM: Form = (PadShape::Round, 3.0, 3.0);

fn layer(name: &str, side: Option<Side>, depth: f64) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: Some(StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

fn board(forms: [Form; 4], side: Side, rotation: f64, covered: bool) -> Board {
    let at = Point { x: 4.0, y: 6.0 };
    // One drilled pad on all copper, with its own copper on the inner layers and the back.
    let outline = |(shape, x, y): Form| board_model::pad_outline(shape, x, y, at, rotation);
    let mut copper = vec![CopperItem::Pad {
        number: Some("1".into()),
        net: Some("SIG".into()),
        layer: 4,
        at,
        shape: forms[0].0,
        size_x: forms[0].1,
        size_y: forms[0].2,
        rotation_deg: rotation,
        hole: Some(Hole::Round { diameter: 0.9 }),
        bottom: (forms[3] != forms[0]).then_some(forms[3]),
        inner: vec![(1, vec![outline(forms[1])]), (2, vec![outline(forms[2])])],
        tented: [Some(covered); 2],
        mask_expansion: [Some(0.0); 2],
        plated: true,
        owner: Some("J1".into()),
    }];
    // Traces touch each layer at its source edge, beyond the common ring on larger sides.
    // Losing that side's copper would split SIG even though the drill survives.
    let (sn, cs) = rotation.to_radians().sin_cos();
    for (layer, (_, width, _)) in forms.into_iter().enumerate() {
        let edge = width / 2.0;
        copper.push(CopperItem::Track {
            layer,
            from: Point {
                x: at.x + edge * cs,
                y: at.y + edge * sn,
            },
            to: Point {
                x: at.x + (edge + 1.0) * cs,
                y: at.y + (edge + 1.0) * sn,
            },
            width: 0.1,
            net: Some("SIG".into()),
        });
    }
    let corners = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)].map(|(x, y)| Point { x, y });
    Board {
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Some(Side::Top), 0.0),
            layer("Inner 1", None, 0.5),
            layer("Inner 2", None, 1.0),
            layer("Bottom", Some(Side::Bottom), 1.565),
            Layer {
                name: "All".into(),
                kind: LayerKind::Copper,
                side: None,
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            },
        ],
        outline: Outline {
            outer: Contour {
                segments: (0..4)
                    .map(|i| Segment::Line {
                        from: corners[i],
                        to: corners[(i + 1) % 4],
                    })
                    .collect(),
            },
            cutouts: Vec::new(),
        },
        components: vec![Placement {
            designator: "J1".into(),
            footprint: "Header".into(),
            at,
            rotation_deg: 0.0,
            side,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }],
        copper,
        ..Board::default()
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 0.001, "{a} != {b}");
}

fn check_back(source: &Board, bytes: &[u8], forms: [Form; 4], rotation: f64, covered: bool) {
    for back in [
        CircuitJson.read(bytes).unwrap(),
        CircuitJson.read_design(bytes, None).unwrap(),
    ] {
        let pads: Vec<_> = back
            .board
            .copper
            .iter()
            .filter(|item| matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }))
            .collect();
        assert_eq!(pads.len(), 1, "{:?}", back.board.copper);
        let pad = pads[0];
        if let CopperItem::Pad {
            shape,
            size_x,
            size_y,
            bottom,
            inner,
            rotation_deg,
            hole: Some(Hole::Round { diameter }),
            number,
            net,
            tented,
            ..
        } = pad
        {
            assert_eq!(
                (number.as_deref(), net.as_deref()),
                (Some("1"), Some("SIG"))
            );
            assert_eq!(*tented, [Some(covered); 2]);
            near(*diameter, 0.9);
            assert_eq!(*shape, forms[0].0);
            near(*size_x, forms[0].1);
            near(*size_y, forms[0].2);
            let back = bottom.unwrap_or((*shape, *size_x, *size_y));
            assert_eq!(back.0, forms[3].0);
            near(back.1, forms[3].1);
            near(back.2, forms[3].2);
            if forms.iter().any(|f| f.0 != PadShape::Round) {
                near(*rotation_deg, rotation);
            }
            assert_eq!(inner.len(), 2);
            for (i, contours) in inner {
                assert_eq!(contours.len(), 1);
                for segment in &contours[0].segments {
                    assert!(
                        matches!(segment, Segment::Arc { radius, .. } if (radius * 2.0 - forms[*i].1).abs() <= 0.001)
                    );
                }
            }
        } else {
            panic!("{pad:?}");
        }
        let (before, notes) = connectivity::check(source);
        assert!(before.complete, "{notes:?}");
        assert_eq!(before.nets.get("SIG"), Some(&1));
        let (after, notes) = connectivity::check(&back.board);
        assert!(after.complete, "{notes:?}");
        assert_eq!(before, after);
        // A second write must also read as one pad with the same copper and net.
        let doc = board_neutral::convert_read(&back).unwrap();
        let second =
            dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
        let read = CircuitJson.read(&second.bytes).unwrap();
        assert_eq!(
            read.board
                .copper
                .iter()
                .filter(|item| matches!(
                    item,
                    CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }
                ))
                .count(),
            1
        );
        assert_eq!(connectivity::check(&read.board).0, after);
    }
}

fn trip(forms: [Form; 4], side: Side, rotation: f64, covered: bool, diameter: f64) {
    let source = board(forms, side, rotation, covered);
    let doc = board_neutral::convert(&source, &[]).unwrap();
    let encoded = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let holes: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_plated_hole")
        .collect();
    assert_eq!(holes.len(), 1);
    near(holes[0]["outer_diameter"].as_f64().unwrap(), diameter);
    let over: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_smtpad")
        .collect();
    assert!(over.len() >= 2);
    for pad in over {
        assert_eq!(pad["pcb_port_id"], holes[0]["pcb_port_id"]);
        assert_eq!(pad["port_hints"], holes[0]["port_hints"]);
        assert_eq!(pad["pcb_component_id"], holes[0]["pcb_component_id"]);
    }
    assert!(
        !encoded
            .notes
            .iter()
            .any(|n| n.code == "target.feature_dropped"
                && n.field_paths
                    .iter()
                    .any(|p| p.contains("/padstack/layers/"))),
        "{:?}",
        encoded.notes
    );
    assert!(!elements.iter().any(|e| e["type"] == "pcb_solder_paste"));
    check_back(&source, &encoded.bytes, forms, rotation, covered);
}

#[test]
fn round_top_middle_bottom_copper_survives() {
    trip([TOP, SMALL, SMALL, BOTTOM], Side::Top, 0.0, false, 1.5);
}

#[test]
fn crossing_rectangle_and_circle_get_a_common_ring() {
    trip(
        [(PadShape::Rectangle, 3.0, 1.5), TOP, TOP, TOP],
        Side::Top,
        0.0,
        false,
        1.5,
    );
}

#[test]
fn turned_bottom_pad_keeps_its_sides() {
    trip(
        [TOP, SMALL, SMALL, (PadShape::Rectangle, 3.0, 1.5)],
        Side::Bottom,
        30.0,
        false,
        1.5,
    );
}
