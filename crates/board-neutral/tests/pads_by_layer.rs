//! Drilled pads that a file draws once on each copper layer, as IPC-2581 does: the neutral
//! document has one pad with one hole, and that pad keeps the shape each layer draws.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Hole, Layer, LayerKind, Outline, PadShape, Placement, Point,
    Segment, Side, StackPosition,
};
use dutchman_board_core::Budget;
use dutchman_board_model::{LayerShape, Shape};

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

/// One drawing of a pad with a round hole at (4, 6) or, without an owner, at (15, 5).
fn drawing(
    number: Option<&str>,
    layer: usize,
    (shape, size_x, size_y): (PadShape, f64, f64),
    diameter: f64,
) -> CopperItem {
    let at = match number {
        Some(_) => Point { x: 4.0, y: 6.0 },
        None => Point { x: 15.0, y: 5.0 },
    };
    CopperItem::Pad {
        number: number.map(str::to_string),
        net: None,
        inner: Vec::new(),
        layer,
        at,
        shape,
        size_x,
        size_y,
        bottom: None,
        rotation_deg: 0.0,
        hole: Some(Hole::Round { diameter }),
        plated: number.is_some(),
        owner: number.map(|_| "J1".into()),
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

/// A board of 20 mm by 10 mm with four copper layers and one part on the bottom.
fn board(copper: Vec<CopperItem>) -> Board {
    let corners = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)].map(|(x, y)| Point { x, y });
    let edge = |i: usize| Segment::Line {
        from: corners[i],
        to: corners[(i + 1) % 4],
    };
    Board {
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Some(Side::Top), 0.0),
            layer("Inner 1", None, 0.5),
            layer("Inner 2", None, 1.0),
            layer("Bottom", Some(Side::Bottom), 1.565),
        ],
        outline: Outline {
            outer: Contour {
                segments: (0..4).map(edge).collect(),
            },
            cutouts: Vec::new(),
        },
        components: vec![Placement {
            designator: "J1".into(),
            footprint: "Header".into(),
            at: Point { x: 4.0, y: 6.0 },
            rotation_deg: 0.0,
            side: Side::Bottom,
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

const ROUND: (PadShape, f64, f64) = (PadShape::Round, 1.5, 1.5);
const SMALL: (PadShape, f64, f64) = (PadShape::Round, 1.2, 1.2);
const RECTANGLE: (PadShape, f64, f64) = (PadShape::Rectangle, 1.6, 1.4);

fn joined(document: &dutchman_board_model::Document) -> Vec<&str> {
    document
        .notes
        .iter()
        .filter(|n| n.code == "target.intent_flattened")
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect()
}

#[test]
fn drawings_of_one_drilled_pad_become_one_pad() {
    let shapes = [ROUND, SMALL, SMALL, RECTANGLE];
    let drawn = shapes.into_iter().enumerate();
    let copper = drawn.map(|(l, s)| drawing(Some("1"), l, s, 0.8)).collect();
    let document = board_neutral::convert(&board(copper), &[]).unwrap();
    let pads = &document.boards["board"].footprints["footprint-0"].pads;
    assert_eq!(pads.len(), 1, "{pads:?}");
    let pad = &pads["pad-0"];
    assert_eq!(pad.drills.len(), 1);
    // The part is on the bottom, so its footprint names the layers as seen from there.
    let shape = |layer: &str| match &pad.padstack.layers[layer] {
        LayerShape::Shape { shape, .. } => shape.clone(),
        LayerShape::NoCopper => panic!("{layer}"),
    };
    assert_eq!(shape("layer-3"), Shape::Circle { diameter: 1.5 });
    assert_eq!(shape("layer-2"), Shape::Circle { diameter: 1.2 });
    assert_eq!(shape("layer-1"), Shape::Circle { diameter: 1.2 });
    let back = Shape::Rectangle {
        width: 1.6,
        height: 1.4,
    };
    assert_eq!(shape("layer-0"), back);
    assert_eq!(joined(&document), ["/copper/1", "/copper/2", "/copper/3"]);

    let written =
        dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.matches(" thru_hole ").count(), 1, "{text}");
}

/// The footprint of a bottom part names its inner layers as if the part were on the top, so they
/// change places too, and a writer mirrors them back.
#[test]
fn the_inner_layers_of_a_bottom_part_mirror_there_and_back() {
    let nothing = (PadShape::Round, 0.0, 0.0);
    let shapes = [ROUND, nothing, SMALL, RECTANGLE];
    let drawn = shapes.into_iter().enumerate();
    let copper = drawn.map(|(l, s)| drawing(Some("1"), l, s, 0.8)).collect();
    let document = board_neutral::convert(&board(copper), &[]).unwrap();
    let pad = &document.boards["board"].footprints["footprint-0"].pads["pad-0"];
    // The first inner layer of the board has no ring: the footprint's second one.
    assert_eq!(pad.padstack.layers["layer-2"], LayerShape::NoCopper);
    assert!(matches!(
        pad.padstack.layers["layer-1"],
        LayerShape::Shape {
            shape: Shape::Circle { .. },
            ..
        }
    ));

    let written =
        dutchman_board_format_tscircuit::encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
    let holes: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_plated_hole")
        .collect();
    let [hole] = holes.as_slice() else {
        panic!("{holes:?}")
    };
    assert_eq!(
        hole["layers"],
        serde_json::json!(["top", "bottom", "inner2"])
    );
}

#[test]
fn a_layer_without_a_drawing_stays_unknown() {
    let copper = [0, 3].map(|l| drawing(Some("1"), l, ROUND, 0.8)).to_vec();
    let document = board_neutral::convert(&board(copper), &[]).unwrap();
    let pads = &document.boards["board"].footprints["footprint-0"].pads;
    let layers: Vec<_> = pads["pad-0"].padstack.layers.keys().collect();
    assert_eq!(layers, ["layer-0", "layer-3"]);
}

#[test]
fn different_pads_at_one_place_stay_apart() {
    let copper = vec![
        drawing(Some("1"), 0, ROUND, 0.8),
        drawing(Some("2"), 3, ROUND, 0.8),
        // A second drawing on the layer of the first pad.
        drawing(Some("1"), 0, SMALL, 0.8),
    ];
    let document = board_neutral::convert(&board(copper), &[]).unwrap();
    let pads = &document.boards["board"].footprints["footprint-0"].pads;
    assert_eq!(pads.len(), 3, "{pads:?}");
    assert!(joined(&document).is_empty());
}

/// An unplated pad no wider than its hole has no copper, whatever layer the file draws it on.
#[test]
fn a_pad_inside_its_own_hole_has_no_copper_on_any_layer() {
    let bare = (PadShape::Round, 2.0, 2.0);
    let copper = vec![drawing(None, 0, bare, 2.0)];
    let document = board_neutral::convert(&board(copper), &[]).unwrap();
    let pad = &document.boards["board"].footprints["loose-footprint-0"].pads["pad-0"];
    assert_eq!(pad.padstack.layers.len(), 4);
    let mut shapes = pad.padstack.layers.values();
    assert!(shapes.all(|s| *s == LayerShape::NoCopper));

    let written =
        dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.matches("np_thru_hole").count(), 1, "{text}");

    // Copper that reaches past the hole stays on the layer that draws it.
    let copper = vec![drawing(None, 0, (PadShape::Round, 2.5, 2.5), 2.0)];
    let document = board_neutral::convert(&board(copper), &[]).unwrap();
    let pad = &document.boards["board"].footprints["loose-footprint-0"].pads["pad-0"];
    assert_eq!(pad.padstack.layers.len(), 4);
    for (layer, shape) in &pad.padstack.layers {
        let bare = *shape == LayerShape::NoCopper;
        assert_eq!(bare, layer.as_str() != "layer-0", "{layer}");
    }
}
