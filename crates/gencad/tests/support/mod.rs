//! What the comparisons with the boards share: each pad of a board as plain numbers.
#![allow(dead_code)]
use board_model::{
    pad_outline, Board, Contour, CopperItem, Hole, InputFormat, LayerKind, Point, ReadOutcome,
    Segment, Side,
};

/// The exports in `tests/boards` that come from a board of the KiCad reader's tests, without
/// options, with that board.
macro_rules! pairs {
    ($($name:literal),* $(,)?) => {
        &[$((
            $name,
            include_str!(concat!("../boards/", $name, ".cad")),
            include_str!(concat!("../../../kicad-pcb/tests/boards/", $name, ".kicad_pcb")),
        )),*]
    };
}

pub const PAIRS: &[(&str, &str, &str)] = pairs![
    "k10-all-features",
    "k10-bare-openings",
    "k10-buried-via",
    "k10-copper-nets",
    "k10-empty-outline",
    "k10-four-layer",
    "k10-mask-faces",
    "k10-one-bottom-resistor",
    "k10-one-resistor",
    "k10-one-thru-hole-pads",
    "k10-one-track-arc-via",
    "k10-one-zone",
    "k10-outline-shapes",
    "k10-oval-drills",
    "k10-pad-shapes",
    "k10-pad-shapes-turned",
    "k10-padstack",
    "k10-round-drill-offset",
];

pub fn read(text: &str) -> ReadOutcome {
    gencad::Gencad.read(text.as_bytes()).unwrap()
}

pub fn read_kicad(text: &str) -> ReadOutcome {
    kicad_pcb::KiCad.read(text.as_bytes()).unwrap()
}

/// One pad, as numbers that do not depend on how a reader names its shape.
#[derive(Clone, Debug)]
pub struct Pad {
    pub owner: String,
    pub number: String,
    pub net: Option<String>,
    /// Whether it is on the top and on the bottom.
    pub faces: [bool; 2],
    /// The hole's place and diameter, and whether it is plated.
    pub hole: Option<(Point, f64, bool)>,
    /// The copper's least and greatest x and y.
    pub bounds: [f64; 4],
    /// Whether more pieces draw it than a plain shape has.
    pub curved: bool,
}

pub fn bounds(contours: &[Contour]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut add = |p: Point| {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    };
    for s in contours.iter().flat_map(|c| &c.segments) {
        match *s {
            Segment::Line { from, to } => {
                add(from);
                add(to);
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap();
                for i in 0..=720 {
                    let a = (start_deg + sweep * f64::from(i) / 720.0).to_radians();
                    add(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    b
}

/// Every pad of a board.
pub fn pads(board: &Board) -> Vec<Pad> {
    let faces = |layer: usize| {
        let l = &board.layers[layer];
        assert_eq!(l.kind, LayerKind::Copper);
        match l.side {
            Some(side) => [side == Side::Top, side == Side::Bottom],
            None => [board.is_all_copper(layer); 2],
        }
    };
    let mut all = Vec::new();
    for item in &board.copper {
        let (number, net, layer, owner, plated, hole, at, contours) = match item {
            CopperItem::Pad {
                number,
                net,
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                owner,
                ..
            } => (
                number,
                net,
                *layer,
                owner,
                *plated,
                hole,
                *at,
                vec![pad_outline(*shape, *size_x, *size_y, *at, *rotation_deg)],
            ),
            CopperItem::PolygonPad {
                number,
                net,
                layer,
                at,
                shapes,
                hole,
                plated,
                owner,
                ..
            } => (
                number,
                net,
                *layer,
                owner,
                *plated,
                hole,
                *at,
                shapes.clone(),
            ),
            _ => continue,
        };
        all.push(Pad {
            owner: owner.clone().unwrap_or_default(),
            number: number.clone().unwrap(),
            net: net.clone(),
            faces: faces(layer),
            hole: hole.as_ref().map(|h: &Hole| (at, h.width(), plated)),
            bounds: bounds(&contours),
            curved: contours.iter().map(|c| c.segments.len()).sum::<usize>() > 8,
        });
    }
    all
}

pub fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < 0.001
}

/// Whether the copper of two pads has one box, within 0.001 mm. KiCad draws a curve of a polygon
/// with short straight lines, for which we allow 0.006 mm.
pub fn same_box(a: &Pad, b: &Pad) -> bool {
    let within = if a.curved { 0.006 } else { 0.001 };
    a.bounds
        .iter()
        .zip(&b.bounds)
        .all(|(a, b)| (a - b).abs() < within)
}
