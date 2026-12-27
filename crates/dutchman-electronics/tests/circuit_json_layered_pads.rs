//! Pads whose copper differs from layer to layer: a `pcb_plated_hole` with `pcb_smtpad` elements
//! over it is one pad again, in the design read and in KiCad.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, Contour, CopperItem, Hole, InputFormat, PadShape, Segment};
use dutchman_board_core::Budget;
use serde_json::{json, Value};
use support::{near, through};

#[path = "support/circuit_json.rs"]
mod support;

/// The part `U1` with one port, a plated hole at (3, 1) of 1.2 mm around 0.8 mm, and these
/// elements.
fn with_hole(more: Value) -> Value {
    let mut all = vec![
        json!({"type":"source_component","source_component_id":"s","ftype":"simple_chip",
            "name":"U1"}),
        json!({"type":"pcb_component","pcb_component_id":"c","source_component_id":"s",
            "center":{"x":3,"y":1},"rotation":0,"layer":"top"}),
        json!({"type":"source_port","source_port_id":"sp","source_component_id":"s",
            "name":"1","pin_number":1}),
        json!({"type":"pcb_port","pcb_port_id":"p","source_port_id":"sp",
            "pcb_component_id":"c","x":3,"y":1,"layers":["top","bottom"]}),
        json!({"type":"pcb_plated_hole","pcb_plated_hole_id":"h","pcb_port_id":"p",
            "pcb_component_id":"c","shape":"circle","x":3,"y":1,"outer_diameter":1.2,
            "hole_diameter":0.8,"layers":["top","inner1","inner2","bottom"]}),
    ];
    all.extend(more.as_array().unwrap().iter().cloned());
    Value::Array(all)
}

/// A surface pad of the same port with these fields.
fn over(id: &str, layer: &str, fields: Value) -> Value {
    let mut pad = json!({"type":"pcb_smtpad","pcb_smtpad_id":id,"pcb_port_id":"p",
        "pcb_component_id":"c","layer":layer,"x":3,"y":1});
    for (key, value) in fields.as_object().unwrap() {
        pad[key] = value.clone();
    }
    pad
}

/// The width and height along the board's axes of a shape that is turned by whole quarters.
fn upright((w, h): (f64, f64), turn: f64) -> (f64, f64) {
    if near((turn.rem_euclid(180.0) - 90.0).abs(), 0.0) {
        (h, w)
    } else {
        (w, h)
    }
}

/// The front and the back shape and size of the only pad, and the copper it has on inner layers.
type Shapes = (
    PadShape,
    (f64, f64),
    PadShape,
    (f64, f64),
    Vec<(usize, Vec<Contour>)>,
);

fn only(board: &Board) -> Shapes {
    let pads: Vec<_> = board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }))
        .collect();
    let [CopperItem::Pad {
        shape,
        size_x,
        size_y,
        bottom,
        rotation_deg,
        inner,
        hole: Some(Hole::Round { diameter }),
        plated: true,
        ..
    }] = pads.as_slice()
    else {
        panic!("{pads:?}")
    };
    assert!(near(*diameter, 0.8));
    let (back, x, y) = bottom.unwrap_or((*shape, *size_x, *size_y));
    (
        *shape,
        upright((*size_x, *size_y), *rotation_deg),
        back,
        upright((x, y), *rotation_deg),
        inner.clone(),
    )
}

/// The diameter of a contour that is one circle.
fn across(contour: &Contour) -> f64 {
    let radius = contour.segments.iter().map(|s| match s {
        Segment::Arc { radius, .. } => *radius,
        Segment::Line { .. } => panic!("{contour:?}"),
    });
    2.0 * radius.fold(0.0, f64::max)
}

#[test]
fn a_hole_with_surface_pads_over_it_is_one_pad() {
    let out = through(
        4,
        with_hole(json!([
            over("t", "top", json!({"shape":"circle","radius":1})),
            over(
                "b",
                "bottom",
                json!({"shape":"rotated_rect","width":3,"height":1.5,"ccw_rotation":90})
            ),
        ])),
    );
    assert!(out.noted("1 plated hole(s) with more copper on some layers"));
    for board in [&out.board, &out.back] {
        let (front, size, back, back_size, inner) = only(board);
        assert_eq!((front, back), (PadShape::Round, PadShape::Rectangle));
        assert!(near(size.0, 2.0), "{size:?}");
        assert!(
            near(back_size.0, 1.5) && near(back_size.1, 3.0),
            "{back_size:?}"
        );
        // The inner layers keep the ring of the hole.
        assert_eq!(inner.len(), 2, "{inner:?}");
        for (_, contours) in &inner {
            assert!(near(across(&contours[0]), 1.2), "{contours:?}");
        }
    }
}

#[test]
fn an_inner_layer_can_have_more_copper_than_the_others() {
    let out = through(
        4,
        with_hole(json!([over(
            "i",
            "inner1",
            json!({"shape":"circle","radius":1.25})
        )])),
    );
    let (front, size, _, back_size, inner) = only(&out.board);
    assert_eq!(front, PadShape::Round);
    assert!(near(size.0, 1.2) && near(back_size.0, 1.2));
    let [(1, contours)] = inner.as_slice() else {
        panic!("{inner:?}")
    };
    assert!(near(across(&contours[0]), 2.5));
}

#[test]
fn a_polygon_over_a_hole_is_one_drawn_pad() {
    let points =
        json!([{"x":1.5,"y":0},{"x":4.5,"y":0},{"x":5,"y":1},{"x":4.5,"y":2},{"x":1.5,"y":2}]);
    let out = through(
        2,
        with_hole(json!([over(
            "t",
            "top",
            json!({"shape":"polygon","points":points})
        )])),
    );
    let [CopperItem::PolygonPad {
        shapes,
        bottom: Some(bottom),
        hole: Some(Hole::Round { .. }),
        plated: true,
        at,
        number: Some(number),
        ..
    }] = out.board.copper.as_slice()
    else {
        panic!("{:?}", out.board.copper)
    };
    assert_eq!((shapes[0].segments.len(), number.as_str()), (5, "1"));
    assert!(near(across(&bottom[0]), 1.2));
    assert!(near(at.x, 3.0) && near(at.y, 1.0));
    assert_eq!(out.pads().len(), 1);
}

#[test]
fn surface_pads_that_are_not_the_holes_own_stay_apart() {
    // The board has as many pads as elements after each of these.
    for (fields, note) in [
        // The mask covers the surface pad, and not the hole's pad.
        (
            json!({"shape":"circle","radius":1,"is_covered_with_solder_mask":true}),
            Some("over the hole of U1 pad 1 stays a separate pad"),
        ),
        // It does not hold the copper of the hole.
        (json!({"shape":"rect","width":3,"height":1}), None),
        // Another port.
        (json!({"shape":"circle","radius":1,"pcb_port_id":"q"}), None),
        (json!({"shape":"circle","radius":1,"x":4}), None),
    ] {
        let out = through(2, with_hole(json!([over("t", "top", fields.clone())])));
        assert_eq!(out.board.copper.len(), 2, "{fields}");
        assert!(!out.noted("plated hole(s) with more copper"), "{fields}");
        if let Some(note) = note {
            assert!(out.noted(note), "{:?}", out.notes);
        }
    }
    // A pad with paste of its own keeps it.
    let out = through(
        2,
        with_hole(json!([
            over("t", "top", json!({"shape":"circle","radius":1})),
            {"type":"pcb_solder_paste","pcb_solder_paste_id":"w","pcb_smtpad_id":"t",
                "layer":"top","shape":"circle","x":3,"y":1,"radius":1},
        ])),
    );
    assert_eq!(out.board.copper.len(), 2);
    assert!(out.noted("stays a separate pad"));
}

#[test]
fn a_pad_without_a_port_goes_by_its_number_and_part() {
    let joined = |hole: &str, pad: &str, part: Option<&str>| {
        let mut all = with_hole(json!([over(
            "t",
            "top",
            json!({"shape":"circle","radius":1})
        )]));
        for (at, number) in [(4, hole), (5, pad)] {
            let element = all[at].as_object_mut().unwrap();
            element.remove("pcb_port_id").unwrap();
            element.insert("port_hints".into(), json!([number]));
            match part {
                Some(part) => element.insert("pcb_component_id".into(), json!(part)),
                None => element.remove("pcb_component_id"),
            };
        }
        through(2, all).board.copper.len() == 1
    };
    assert!(joined("1", "1", Some("c")));
    assert!(!joined("1", "2", Some("c")));
    assert!(!joined("", "", Some("c")));
    assert!(!joined("1", "1", None));
}

#[test]
fn the_mask_opens_past_the_larger_copper() {
    let fields = json!({"shape":"circle","radius":1,"is_covered_with_solder_mask":true,
        "soldermask_margin":0.1});
    let out = through(2, with_hole(json!([over("t", "top", fields)])));
    let [CopperItem::Pad {
        tented,
        mask_expansion,
        ..
    }] = out.board.copper.as_slice()
    else {
        panic!("{:?}", out.board.copper)
    };
    assert_eq!(*tented, [Some(false); 2]);
    assert_eq!(*mask_expansion, [Some(0.1), Some(0.0)]);
}

/// Pads 1 to 4 of U1 and the pad of U2 of `k10-padstack` (see its README.txt).
#[test]
fn a_kicad_pad_stack_comes_back_or_is_named() {
    let bytes = include_bytes!("../../kicad-pcb/tests/boards/k10-padstack.kicad_pcb");
    let source = kicad_pcb::KiCad.read(bytes).unwrap();
    let doc = board_neutral::convert_read(&source).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&written.bytes).unwrap();
    let out = support::through_all(&elements);
    // Pad 1 at page (10, 12): 2 mm on the front, 1.2 mm inside, and 3 by 1.5 mm on the back.
    let pad = |board: &Board, x: f64, y: f64| {
        let found: Vec<_> = board
            .copper
            .iter()
            .filter(|c| match c {
                CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => {
                    near(at.x, 100.0 + x) && near(at.y, -(100.0 + y))
                }
                _ => false,
            })
            .cloned()
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        Board {
            copper: found,
            ..Board::default()
        }
    };
    for board in [&source.board, &out.board, &out.back] {
        let (front, size, back, back_size, inner) = only(&pad(board, 10.0, 12.0));
        assert_eq!((front, back), (PadShape::Round, PadShape::Rectangle));
        assert!(near(size.0, 2.0), "{size:?}");
        assert!(
            near(back_size.0, 3.0) && near(back_size.1, 1.5),
            "{back_size:?}"
        );
        assert_eq!(inner.len(), 2);
        assert!(inner.iter().all(|(_, c)| near(across(&c[0]), 1.2)));
    }
    // No shape of these lies inside the others, so one layer changes, and a note says from what
    // to what.
    for (x, y, sizes) in [
        (
            20.0,
            12.0,
            ["an oval of 3 by 1.6 mm", "a rectangle of 2 by 2 mm"],
        ),
        (
            30.0,
            12.0,
            [
                "a rounded rectangle of 2.4 by 1.6 mm",
                "a circle 1.8 mm across",
            ],
        ),
        (
            25.0,
            22.0,
            ["a rectangle of 3 by 1.5 mm", "a circle 2 mm across"],
        ),
    ] {
        pad(&out.board, x, y);
        let told = |n: &&dutchman_board_core::Note| sizes.iter().all(|s| n.message.contains(s));
        assert!(written.notes.iter().any(|n| told(&n)), "{sizes:?}");
    }
}
