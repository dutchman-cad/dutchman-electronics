//! Boards made in code from the board model, for the tests that need a board no file here has.
#![allow(dead_code)]

use board_model::{
    Board, Contour, CopperItem, Hole, Layer, LayerKind, Outline, PadShape, Placement, Point,
    Segment, Side, Stack, StackPosition,
};

/// Millimeters: the thickness of every board made here, and of its copper.
const THICKNESS: f64 = 1.6;
const COPPER: f64 = 0.035;

/// A square from the origin to `size` in both directions.
pub fn square(size: f64) -> Contour {
    let corners = [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)];
    let corners = corners.map(|(x, y)| Point { x, y });
    Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: corners[i],
                to: corners[(i + 1) % 4],
            })
            .collect(),
    }
}

/// An empty square board with copper layers at even distances. `rows` is the order of the layers
/// in the table, where 0 is the top and the highest number is the bottom. `assumed` says that
/// the source states no stack.
pub fn layered(size: f64, rows: &[usize], assumed: bool) -> Board {
    let last = rows.len() - 1;
    let layers = rows.iter().map(|&number| Layer {
        name: format!("Copper {number}"),
        kind: LayerKind::Copper,
        side: match number {
            0 => Some(Side::Top),
            _ if number == last => Some(Side::Bottom),
            _ => None,
        },
        position: Some(StackPosition {
            depth: (THICKNESS - COPPER) * number as f64 / last as f64,
            thickness: COPPER,
        }),
        purpose: None,
        pair: None,
        counts: None,
    });
    Board {
        name: "made".into(),
        thickness: Some(THICKNESS),
        stack: Some(Stack {
            body_top: THICKNESS,
            copper: [COPPER; 2],
            mask: [0.0; 2],
            part_plane: [THICKNESS, 0.0],
            assumed,
        }),
        layers: layers.collect(),
        outline: Outline {
            outer: square(size),
            cutouts: Vec::new(),
        },
        nets_stated: true,
        ..Board::default()
    }
}

/// [`layered`] with the layers in the order of the stack. The index of a layer is its place from
/// the top.
pub fn board(size: f64, layers: usize) -> Board {
    let rows: Vec<usize> = (0..layers).collect();
    layered(size, &rows, false)
}

/// Adds the layer that stands for all copper, and gives its index.
pub fn add_all_copper(board: &mut Board) -> usize {
    board.layers.push(drawn_layer("All copper"));
    let all = board.layers.len() - 1;
    board.layers[all].kind = LayerKind::Copper;
    all
}

/// A layer of drawings that has no side.
pub fn drawn_layer(name: &str) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Other,
        side: None,
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    }
}

pub fn track(layer: usize, [from, to]: [Point; 2], width: f64, net: &str) -> CopperItem {
    CopperItem::Track {
        layer,
        from,
        to,
        width,
        net: Some(net.into()),
    }
}

pub fn via(at: Point, diameter: f64, drill: f64, layers: Option<(usize, usize)>) -> CopperItem {
    CopperItem::Via {
        protection: Default::default(),
        net: Some("VIA".into()),
        at,
        diameter,
        drill,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers,
    }
}

/// A square pad `size` across that belongs to no part, with a plated round hole when `drill` is
/// given.
pub fn pad(layer: usize, at: Point, size: f64, drill: Option<f64>, net: &str) -> CopperItem {
    CopperItem::Pad {
        number: Some("1".into()),
        net: Some(net.into()),
        inner: Vec::new(),
        layer,
        at,
        shape: PadShape::Rectangle,
        size_x: size,
        size_y: size,
        bottom: None,
        rotation_deg: 0.0,
        hole: drill.map(|diameter| Hole::Round { diameter }),
        plated: drill.is_some(),
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

/// The pad as one of a part.
pub fn owned(mut pad: CopperItem, part: &str) -> CopperItem {
    if let CopperItem::Pad { owner, .. } = &mut pad {
        *owner = Some(part.into());
    }
    pad
}

pub fn part(designator: &str, footprint: &str, at: Point) -> Placement {
    Placement {
        designator: designator.into(),
        footprint: footprint.into(),
        at,
        rotation_deg: 0.0,
        side: Side::Top,
        models: Vec::new(),
        models_hidden: false,
        footprint_library: None,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    }
}
