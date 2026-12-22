//! A plated pad whose inner copper the reader gives as contours keeps its hole and those shapes
//! through the neutral document, the KiCad file, and our KiCad reader. The pad is at (10, 10):
//! a 2 mm circle outside, and inside two half circles of radius 0.9 or an octagon with corners
//! 1.2 mm from the middle, around a 1 mm hole.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{
    Board, Contour, CopperItem, Hole, Layer, LayerKind, Outline, PadShape, Point, Segment, Side,
    StackPosition,
};
use dutchman_board_core::Budget;
use dutchman_board_model::{LayerShape, Shape};

const AT: Point = Point { x: 10.0, y: 10.0 };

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

/// Two half circles about the pad.
fn halves() -> Contour {
    let half = |start_deg: f64| Segment::Arc {
        center: AT,
        radius: 0.9,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    Contour {
        segments: vec![half(0.0), half(180.0)],
    }
}

fn octagon() -> Contour {
    let corner = |i: u32| {
        let (sin, cos) = (22.5 + 45.0 * f64::from(i % 8)).to_radians().sin_cos();
        Point {
            x: AT.x + 1.2 * cos,
            y: AT.y + 1.2 * sin,
        }
    };
    let edge = |i: u32| Segment::Line {
        from: corner(i),
        to: corner(i + 1),
    };
    Contour {
        segments: (0..8).map(edge).collect(),
    }
}

/// A board of 20 mm by 20 mm with four copper layers and the pad.
fn board(inner: Contour) -> Board {
    let corners = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)].map(|(x, y)| Point { x, y });
    let edge = |i: usize| Segment::Line {
        from: corners[i],
        to: corners[(i + 1) % 4],
    };
    let drawing = |layer: usize| CopperItem::Pad {
        number: Some("1".into()),
        net: None,
        inner: vec![(1, vec![inner.clone()]), (2, vec![inner.clone()])],
        layer,
        at: AT,
        shape: PadShape::Round,
        size_x: 2.0,
        size_y: 2.0,
        bottom: None,
        rotation_deg: 0.0,
        hole: Some(Hole::Round { diameter: 1.0 }),
        plated: true,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    };
    Board {
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Some(Side::Top), 0.0),
            layer("Inner 1", None, 0.5),
            layer("Inner 2", None, 1.0),
            layer("Bottom", Some(Side::Bottom), 1.565),
            Layer {
                name: "Multi-Layer".into(),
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
                segments: (0..4).map(edge).collect(),
            },
            cutouts: Vec::new(),
        },
        copper: vec![drawing(4)],
        ..Board::default()
    }
}

/// The neutral shapes of the inner layers, and the KiCad file with our reading of it.
fn round_trip(inner: Contour) -> (Vec<Shape>, String, Board) {
    let document = board_neutral::convert(&board(inner), &[]).unwrap();
    let neutral = &document.boards["board"];
    let pad = neutral
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .next()
        .unwrap();
    let shapes = ["layer-1", "layer-2"]
        .iter()
        .map(|id| match &pad.padstack.layers[*id] {
            LayerShape::Shape { shape, .. } => shape.clone(),
            LayerShape::NoCopper => panic!("no copper on {id}"),
        })
        .collect();
    let written =
        dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    (
        shapes,
        String::from_utf8(written.bytes).unwrap(),
        read.board,
    )
}

/// The contours of each inner layer of the one pad with a hole.
fn inner_of(board: &Board) -> Vec<Vec<Contour>> {
    let found = board.copper.iter().find_map(|item| match item {
        CopperItem::Pad {
            inner,
            hole: Some(_),
            plated: true,
            ..
        }
        | CopperItem::PolygonPad {
            inner,
            hole: Some(_),
            plated: true,
            ..
        } => Some(inner.iter().map(|(_, c)| c.clone()).collect()),
        _ => None,
    });
    found.expect("a plated pad with a hole")
}

/// The distances from the pad center to the ends of the lines and arcs of a contour.
fn reaches(contour: &Contour) -> Vec<f64> {
    let from_pad = |p: Point| (p.x - AT.x).hypot(p.y - AT.y);
    contour
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, .. } => from_pad(from),
            Segment::Arc { radius, .. } => radius,
        })
        .collect()
}

#[test]
fn half_circles_become_a_circle_and_come_back() {
    let (shapes, text, read) = round_trip(halves());
    assert_eq!(shapes, vec![Shape::Circle { diameter: 1.8 }; 2]);
    assert!(
        text.contains("(layer \"Inner\" (shape circle) (size 1.8 1.8))"),
        "{text}"
    );
    for contours in inner_of(&read) {
        assert!(reaches(&contours[0])
            .iter()
            .all(|r| (r - 0.9).abs() < 0.001));
    }
}

#[test]
fn an_inner_octagon_comes_back() {
    let (shapes, text, read) = round_trip(octagon());
    assert!(matches!(shapes[0], Shape::Custom { .. }));
    assert!(text.contains("(layer \"Inner\" (shape custom)"), "{text}");
    let inner = inner_of(&read);
    assert_eq!(inner.len(), 2);
    for contours in inner {
        // The anchor of the custom pad lies inside the octagon.
        let octagon = contours.iter().find(|c| c.segments.len() == 8).unwrap();
        assert!(reaches(octagon).iter().all(|r| (r - 1.2).abs() < 0.001));
    }
}
