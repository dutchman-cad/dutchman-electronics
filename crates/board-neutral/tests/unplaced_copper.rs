//! A copper layer whose place in the stack is not known, in a board built in code: what is drawn
//! on it stays on it, and only the layer that stands for all copper is taken for every layer.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Hole, Layer, LayerKind, Outline, PadShape, Point, Segment, Side,
    StackPosition, Stratum, StratumKind, ViaProtection,
};
use board_neutral::convert;
use dutchman_board_core::Budget;
use dutchman_board_model::{validate, Document, Side as NeutralSide};

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    let corners = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
    let next = corners.iter().cycle().skip(1);
    Contour {
        segments: corners
            .iter()
            .zip(next)
            .map(|(a, b)| Segment::Line { from: *a, to: *b })
            .collect(),
    }
}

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

fn pad(layer: usize, x: f64, hole: bool) -> CopperItem {
    CopperItem::Pad {
        number: Some("1".into()),
        net: None,
        inner: Vec::new(),
        layer,
        at: p(x, 4.0),
        shape: PadShape::Round,
        size_x: 1.5,
        size_y: 1.5,
        bottom: None,
        rotation_deg: 0.0,
        hole: hole.then_some(Hole::Round { diameter: 0.8 }),
        plated: hole,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

fn via(x: f64, layers: Option<(usize, usize)>) -> CopperItem {
    CopperItem::Via {
        protection: ViaProtection::default(),
        net: None,
        at: p(x, 7.0),
        diameter: 0.6,
        drill: 0.3,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers,
    }
}

/// Layers: 0 top, 1 bottom, 2 all copper, 3 copper with no place in the stack.
fn board() -> Board {
    Board {
        name: "unplaced".into(),
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Some(Side::Top), Some(0.0)),
            layer("Bottom", Some(Side::Bottom), Some(1.565)),
            layer("All", None, None),
            layer("Flex Signal", None, None),
        ],
        outline: Outline {
            outer: rectangle(0.0, 0.0, 20.0, 10.0),
            cutouts: Vec::new(),
        },
        copper: vec![
            CopperItem::Track {
                layer: 3,
                from: p(1.0, 1.0),
                to: p(5.0, 1.0),
                width: 0.2,
                net: None,
            },
            CopperItem::Region {
                layer: 3,
                contour: rectangle(6.0, 1.0, 8.0, 2.0),
                holes: Vec::new(),
                net: None,
            },
            pad(3, 2.0, false),
            pad(3, 5.0, true),
            pad(2, 8.0, true),
            via(2.0, None),
            via(5.0, Some((0, 3))),
        ],
        unplaced_copper: vec![3],
        ..Board::default()
    }
}

fn converted(board: &Board) -> Document {
    let doc = convert(board, &[]).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

/// The layer IDs of the pad of copper item `i`.
fn pad_layers(doc: &Document, i: usize) -> Vec<String> {
    let board = &doc.boards["board"];
    let footprint = &board.footprints[&format!("loose-footprint-{i}")];
    let holder = &board.components[&format!("loose-component-{i}")];
    assert!(
        holder.holds_only_pads_of_no_part(Some(footprint)),
        "{holder:?}"
    );
    let pad = &footprint.pads[&format!("pad-{i}")];
    pad.padstack.layers.keys().cloned().collect()
}

fn noted(doc: &Document, path: &str, words: &str) -> bool {
    doc.notes
        .iter()
        .any(|n| n.message.contains(words) && n.field_paths.iter().any(|f| f == path))
}

#[test]
fn copper_on_an_unplaced_layer_stays_on_it() {
    let doc = converted(&board());
    let out = &doc.boards["board"];
    assert_eq!(out.layers["layer-3"].side, NeutralSide::None);
    assert_eq!(out.routes["copper-0"].layer, "layer-3");
    assert_eq!(out.copper_regions["copper-1"].layer, "layer-3");
    assert_eq!(pad_layers(&doc, 2), ["layer-3"]);
    assert_eq!(pad_layers(&doc, 3), ["layer-3"]);
    // The pad on all copper is on each layer of the stack, and on no other.
    assert_eq!(pad_layers(&doc, 4), ["layer-0", "layer-1"]);
    let layers: Vec<_> = out.vias["copper-5"].padstack.layers.keys().collect();
    assert_eq!(layers, ["layer-0", "layer-1"]);
    assert!(!out.vias.contains_key("copper-6"));
    assert!(noted(&doc, "/copper/6", "not copper layers of the board"));
    assert!(noted(&doc, "/layers/3", "lies between the other layers"));
}

#[test]
fn a_stack_that_lists_a_layer_twice_copies_no_copper() {
    let mut board = board();
    let sheet = |kind, thickness, layer| Stratum {
        kind,
        name: "sheet".into(),
        thickness,
        layer,
        material: None,
        dielectric_type: None,
        dielectric_constant: None,
        loss_tangent: None,
        finish: None,
        color: None,
        locked: false,
    };
    board.strata = vec![
        sheet(StratumKind::Copper, 0.035, Some(0)),
        sheet(StratumKind::Dielectric, 0.765, None),
        sheet(StratumKind::Copper, 0.035, Some(0)),
        sheet(StratumKind::Dielectric, 0.73, None),
        sheet(StratumKind::Copper, 0.035, Some(1)),
    ];
    let doc = converted(&board);
    assert_eq!(pad_layers(&doc, 4), ["layer-0", "layer-1"]);
    assert_eq!(pad_layers(&doc, 3), ["layer-3"]);
}
