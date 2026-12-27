//! Drilled pads as an ODB++ job gives them: one pad for each copper layer, and a pad of the hole's
//! own size for a hole that no copper surrounds. The document has one pad for each hole.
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
use dutchman_board_model::{Document, LayerShape, Pad, Shape};

fn layer(name: &str, side: Side, depth: f64) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side: Some(side),
        position: Some(StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

/// A 1 mm hole at (4, 6) with round copper of this diameter on one layer.
fn pad(layer: usize, diameter: f64, plated: bool, owner: Option<&str>) -> CopperItem {
    CopperItem::Pad {
        number: owner.map(|_| "1".into()),
        net: owner.map(|_| "SIG".into()),
        inner: Vec::new(),
        layer,
        at: Point { x: 4.0, y: 6.0 },
        shape: PadShape::Round,
        size_x: diameter,
        size_y: diameter,
        bottom: None,
        rotation_deg: 0.0,
        hole: Some(Hole::Round { diameter: 1.0 }),
        plated,
        owner: owner.map(str::to_string),
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

/// A board of 20 mm by 10 mm with two copper layers and the part J1 at (5, 5) on this side.
fn board(side: Side, copper: Vec<CopperItem>) -> Board {
    let corners = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)].map(|(x, y)| Point { x, y });
    let edge = |i: usize| Segment::Line {
        from: corners[i],
        to: corners[(i + 1) % 4],
    };
    Board {
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Side::Top, 0.0),
            layer("Bottom", Side::Bottom, 1.565),
        ],
        outline: Outline {
            outer: Contour {
                segments: (0..4).map(edge).collect(),
            },
            cutouts: Vec::new(),
        },
        components: vec![Placement {
            designator: "J1".into(),
            footprint: "Pin".into(),
            at: Point { x: 5.0, y: 5.0 },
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

fn part_pads(doc: &Document) -> Vec<(&String, &Pad)> {
    let pads = &doc.boards["board"].footprints["footprint-0"].pads;
    pads.iter().collect()
}

/// The diameter of the round copper on a layer.
fn ring(pad: &Pad, layer: &str) -> f64 {
    match &pad.padstack.layers[layer] {
        LayerShape::Shape {
            shape: Shape::Circle { diameter },
            ..
        } => *diameter,
        other => panic!("{layer}: {other:?}"),
    }
}

/// The paths of the notes with this code.
fn paths(doc: &Document, code: &str) -> Vec<String> {
    let notes = doc.notes.iter().filter(|n| n.code == code);
    notes.flat_map(|n| n.field_paths.clone()).collect()
}

#[test]
fn one_pad_has_the_copper_of_each_layer() {
    // On the bottom, a footprint's layers are described as if it were on the top.
    for (side, front, back) in [
        (Side::Top, "layer-0", "layer-1"),
        (Side::Bottom, "layer-1", "layer-0"),
    ] {
        let copper = vec![pad(0, 1.8, true, Some("J1")), pad(1, 2.2, true, Some("J1"))];
        let doc = board_neutral::convert(&board(side, copper), &[]).unwrap();
        let pads = part_pads(&doc);
        let [(id, pad)] = pads.as_slice() else {
            panic!("{side:?}: {pads:?}")
        };
        assert_eq!(*id, "pad-0");
        assert_eq!(pad.drills.len(), 1);
        assert!((ring(pad, front) - 1.8).abs() < 0.001, "{side:?}");
        assert!((ring(pad, back) - 2.2).abs() < 0.001, "{side:?}");
        assert_eq!(paths(&doc, "target.intent_flattened"), ["/copper/1"]);

        let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        assert_eq!(text.matches(" thru_hole ").count(), 1, "{side:?}: {text}");
    }
}

/// An outer size with rounding noise and an inner ring of the same size are one size.
#[test]
fn an_inner_ring_as_wide_as_the_outer_one_is_exactly_as_wide() {
    let noisy = 0.7 + 2.0 * (0.7 * 0.25);
    let at = Point { x: 4.0, y: 6.0 };
    let half = |start_deg: f64| Segment::Arc {
        center: at,
        radius: 1.05 / 2.0,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    let ring_inside = Contour {
        segments: vec![half(0.0), half(180.0)],
    };
    for size in [noisy, 1.049_999_999_999_999_8] {
        let mut drilled = pad(3, size, true, Some("J1"));
        if let CopperItem::Pad { inner, .. } = &mut drilled {
            *inner = vec![(1, vec![ring_inside.clone()])];
        }
        let mut source = board(Side::Top, vec![drilled]);
        let mut middle = layer("Inner", Side::Top, 0.5);
        middle.side = None;
        source.layers.insert(1, middle);
        // No side and no place in the stack: the layer that stands for all copper.
        let mut all = layer("All", Side::Top, 0.0);
        (all.side, all.position) = (None, None);
        source.layers.push(all);
        let doc = board_neutral::convert(&source, &[]).unwrap();
        let pads = part_pads(&doc);
        let [(_, pad)] = pads.as_slice() else {
            panic!("{pads:?}")
        };
        let (outer, inside) = (ring(pad, "layer-0"), ring(pad, "layer-1"));
        assert_eq!(outer.to_bits(), inside.to_bits(), "{outer} {inside}");
    }
}

#[test]
fn pads_that_differ_in_more_than_their_copper_stay_apart() {
    let first = || pad(0, 1.8, true, Some("J1"));
    let mut moved = pad(1, 1.8, true, Some("J1"));
    if let CopperItem::Pad { at, .. } = &mut moved {
        at.x = 4.1;
    }
    let mut other_net = pad(1, 1.8, true, Some("J1"));
    if let CopperItem::Pad { net, .. } = &mut other_net {
        *net = Some("GND".into());
    }
    let mut undrilled = pad(1, 1.8, true, Some("J1"));
    if let CopperItem::Pad { hole, .. } = &mut undrilled {
        *hole = None;
    }
    let same_layer = first();
    for second in [moved, other_net, undrilled, same_layer] {
        let source = board(Side::Top, vec![first(), second]);
        let doc = board_neutral::convert(&source, &[]).unwrap();
        assert_eq!(part_pads(&doc).len(), 2, "{:?}", source.copper);
        assert!(paths(&doc, "target.intent_flattened").is_empty());
    }
}

#[test]
fn an_unplated_pad_no_wider_than_its_hole_has_no_copper() {
    for (diameter, plated, bare) in [(1.0, false, true), (1.8, false, false), (1.0, true, false)] {
        let source = board(Side::Top, vec![pad(0, diameter, plated, None)]);
        let doc = board_neutral::convert(&source, &[]).unwrap();
        let pad = &doc.boards["board"].footprints["loose-footprint-0"].pads["pad-0"];
        let copperless = ["layer-0", "layer-1"]
            .iter()
            .all(|l| pad.padstack.layers.get(*l) == Some(&LayerShape::NoCopper));
        assert_eq!(copperless, bare, "{diameter} {plated}");

        let budget = Budget::default();
        let written = dutchman_board_format_kicad::encode(&doc, &budget, false).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        assert_eq!(
            text.contains("np_thru_hole"),
            !plated,
            "{diameter} {plated}"
        );
        // The ring of 1.8 mm stays in the file.
        let ring = text.contains("(size 1.8 1.8)");
        assert_eq!(ring, diameter > 1.5, "{text}");
        let written = dutchman_board_format_tscircuit::encode(&doc, &budget, false).unwrap();
        let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
        let holes: Vec<_> = elements
            .iter()
            .filter(|e| e["type"] == "pcb_hole")
            .collect();
        // An unplated hole stays a hole when its pad leaves copper around it.
        assert_eq!(holes.len(), usize::from(!plated), "{diameter} {plated}");
        let rings = elements.iter().filter(|e| e["type"] == "pcb_smtpad");
        let around = usize::from(!plated && !bare);
        assert_eq!(rings.count(), around, "{diameter} {plated}");
        for hole in holes {
            for (key, value) in [("x", 4.0), ("y", 6.0), ("hole_diameter", 1.0)] {
                assert!((hole[key].as_f64().unwrap() - value).abs() < 0.001, "{key}");
            }
        }
    }
}
