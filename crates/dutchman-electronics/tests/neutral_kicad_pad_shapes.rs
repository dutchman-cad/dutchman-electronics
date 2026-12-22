//! Pads, holes, and mask openings written to KiCad and read back: size, position, rotation, drill,
//! and opening within 0.001 mm, on both sides and at several turns. The last tests compare what
//! we write with the boards KiCad itself saved, using the numbers of their README.txt files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{Board, Contour, CopperItem, Hole, PadShape, Point, Segment, Side};
use dutchman_board_core::Budget;
use dutchman_board_model as n;
use serde_json::{json, Value};
use std::f64::consts::PI;

const TOLERANCE: f64 = 0.001;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn turned(p: (f64, f64), degrees: f64) -> (f64, f64) {
    let (s, c) = degrees.to_radians().sin_cos();
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

fn sum(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 + b.0, a.1 + b.1)
}

// ----- documents -----

fn document(inner: usize, components: Value, footprints: Value, drills: Value) -> n::Document {
    let mut layers = json!({
        "top": {"kind": "copper", "side": "top"},
        "bottom": {"kind": "copper", "side": "bottom"},
        "top_mask": {"kind": "solder_mask", "side": "top"},
        "bottom_mask": {"kind": "solder_mask", "side": "bottom"},
    });
    let mut strata = vec![json!({"id": "s-top", "layer": "top"})];
    for i in 1..=inner {
        layers[format!("in{i}")] = json!({"kind": "copper", "side": "internal"});
        strata.push(json!({"id": format!("s{i}"), "layer": format!("in{i}")}));
    }
    strata.push(json!({"id": "s-bottom", "layer": "bottom"}));
    let edge = |a: (f64, f64), b: (f64, f64)| {
        json!({"curve": {"type": "line", "start": {"x": a.0, "y": a.1},
            "end": {"x": b.0, "y": b.1}}})
    };
    let corners = [
        (100.0, -130.0),
        (150.0, -130.0),
        (150.0, -100.0),
        (100.0, -100.0),
    ];
    let outer: Vec<Value> = (0..4)
        .map(|i| edge(corners[i], corners[(i + 1) % 4]))
        .collect();
    let doc: n::Document = serde_json::from_value(json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "pads"},
        "boards": {"b": {
            "layers": layers, "stackup": {"strata": strata}, "boundary": [{"outer": outer}],
            "components": components, "footprints": footprints, "drills": drills
        }}
    }))
    .unwrap();
    let findings = n::validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

fn component(name: &str, at: (f64, f64), rotation: f64, side: &str) -> Value {
    json!({"footprint": name, "designator": name, "body_mode": "unknown",
        "placement": {"position": {"x": at.0, "y": at.1}, "rotation": rotation, "side": side}})
}

fn write(doc: &n::Document) -> (Board, String) {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    let read = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    (read.board, String::from_utf8(written.bytes).unwrap())
}

fn copper(shape: &Value) -> Value {
    json!({"state": "shape", "shape": shape})
}

// ----- measuring what was read -----

/// A plain pad's outline on the board.
fn plain(at: Point, shape: PadShape, w: f64, h: f64, turn: f64) -> Contour {
    let r = match shape {
        PadShape::Rectangle => 0.0,
        PadShape::Round | PadShape::Oval => w.min(h) / 2.0,
        PadShape::RoundedRectangle { radius_ratio } => radius_ratio * w.min(h),
    };
    let on = |x: f64, y: f64| {
        let (x, y) = turned((x, y), turn);
        Point {
            x: at.x + x,
            y: at.y + y,
        }
    };
    let (x, y) = (w / 2.0, h / 2.0);
    let mut segments = Vec::new();
    for (from, to) in [
        ((r - x, -y), (x - r, -y)),
        ((x, r - y), (x, y - r)),
        ((x - r, y), (r - x, y)),
        ((-x, y - r), (-x, r - y)),
    ] {
        segments.push(Segment::Line {
            from: on(from.0, from.1),
            to: on(to.0, to.1),
        });
    }
    if r > 0.0 {
        for (sx, sy, start) in [
            (-1.0, -1.0, 180.0),
            (1.0, -1.0, 270.0),
            (1.0, 1.0, 0.0),
            (-1.0, 1.0, 90.0),
        ] {
            segments.push(Segment::Arc {
                center: on(sx * (x - r), sy * (y - r)),
                radius: r,
                start_deg: start + turn,
                end_deg: start + 90.0 + turn,
                clockwise: false,
            });
        }
    }
    Contour { segments }
}

fn samples(c: &Contour) -> Vec<Point> {
    let mut out = Vec::new();
    for s in &c.segments {
        for i in 0..=32 {
            let t = f64::from(i) / 32.0;
            out.push(match s {
                Segment::Line { from, to } => Point {
                    x: from.x + (to.x - from.x) * t,
                    y: from.y + (to.y - from.y) * t,
                },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let angle = start_deg + s.sweep_deg().unwrap() * t;
                    let (x, y) = turned((*radius, 0.0), angle);
                    Point {
                        x: center.x + x,
                        y: center.y + y,
                    }
                }
            });
        }
    }
    out
}

fn to_edge(p: Point, c: &Contour) -> f64 {
    c.segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, to } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let square = dx * dx + dy * dy;
                let t = if square > 0.0 {
                    (((p.x - from.x) * dx + (p.y - from.y) * dy) / square).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                distance(
                    p,
                    Point {
                        x: from.x + dx * t,
                        y: from.y + dy * t,
                    },
                )
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap();
                let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
                let along = ((angle - start_deg) * sweep.signum()).rem_euclid(360.0);
                let end = |a: f64| {
                    let (x, y) = turned((*radius, 0.0), a);
                    distance(
                        p,
                        Point {
                            x: center.x + x,
                            y: center.y + y,
                        },
                    )
                };
                if along <= sweep.abs() {
                    (distance(p, *center) - radius).abs()
                } else {
                    end(*start_deg).min(end(start_deg + sweep))
                }
            }
        })
        .fold(f64::INFINITY, f64::min)
}

fn same_contour(a: &Contour, b: &Contour) -> bool {
    let covers =
        |a: &Contour, b: &Contour| samples(a).into_iter().all(|p| to_edge(p, b) <= TOLERANCE);
    covers(a, b) && covers(b, a)
}

/// The area by Green's theorem, exact for arcs.
fn area(c: &Contour) -> f64 {
    let ends = |s: &Segment| match s {
        Segment::Line { from, to } => (*from, *to, 0.0),
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => {
            let sweep = s.sweep_deg().unwrap();
            let on = |a: f64| {
                let (x, y) = turned((*radius, 0.0), a);
                Point {
                    x: center.x + x,
                    y: center.y + y,
                }
            };
            let turn = sweep.to_radians();
            let bulge = radius * radius * (turn - turn.sin());
            (on(*start_deg), on(start_deg + sweep), bulge)
        }
    };
    let twice: f64 = c
        .segments
        .iter()
        .map(|s| {
            let (a, b, bulge) = ends(s);
            a.x * b.y - b.x * a.y + bulge
        })
        .sum();
    (twice / 2.0).abs()
}

/// The copper contours of a pad, without the anchor that a custom pad hides inside them, and the
/// pad's position, hole, and the turn of that hole on the board.
fn pad(item: &CopperItem) -> (Vec<Contour>, Point, Option<Hole>, f64) {
    match item {
        CopperItem::Pad {
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole,
            ..
        } => (
            vec![plain(*at, *shape, *size_x, *size_y, *rotation_deg)],
            *at,
            *hole,
            *rotation_deg,
        ),
        CopperItem::PolygonPad {
            at, shapes, hole, ..
        } => {
            let mut shapes = shapes.clone();
            let is_circle = |c: &Contour| matches!(c.segments.as_slice(), [Segment::Arc { .. }]);
            if shapes.len() > 1 && is_circle(&shapes[0]) {
                let anchor = shapes.remove(0);
                let Segment::Arc { center, radius, .. } = &anchor.segments[0] else {
                    unreachable!()
                };
                assert!(
                    shapes.iter().any(|c| to_edge(*center, c) >= *radius),
                    "the anchor reaches past the copper"
                );
            }
            (shapes, *at, *hole, 0.0)
        }
        other => panic!("not a pad: {other:?}"),
    }
}

// ----- one pad at every turn -----

struct Case {
    name: &'static str,
    shape: Value,
    offset: (f64, f64),
    rotation: f64,
    /// Slot or round hole: across, along, its own turn, and its offset from the pad center.
    drill: Option<(f64, f64, f64, (f64, f64))>,
    /// Points on the edge of the shape, in its own frame, and its area.
    edge: Vec<(f64, f64)>,
    area: f64,
}

fn cases() -> Vec<Case> {
    let case = |name, shape: Value, edge: &[(f64, f64)], area| Case {
        name,
        shape,
        offset: (0.0, 0.0),
        rotation: 0.0,
        drill: None,
        edge: edge.to_vec(),
        area,
    };
    let rectangle = json!({"type": "rectangle", "width": 3, "height": 2});
    let square_corners = [(-1.5, -1.0), (1.5, -1.0), (1.5, 1.0), (-1.5, 1.0)];
    let cut = [
        (1.5, 1.0),
        (-1.5, -1.0),
        (-1.0, 1.0),
        (-1.5, 0.5),
        (1.0, -1.0),
        (1.5, -0.5),
    ];
    let bend = 0.5 * std::f64::consts::FRAC_1_SQRT_2;
    let mut rounded = cut.to_vec();
    rounded.extend([(-1.0 - bend, 0.5 + bend), (1.0 + bend, -0.5 - bend)]);
    let line = |a: (f64, f64), b: (f64, f64)| {
        json!({"curve": {"type": "line", "start": {"x": a.0, "y": a.1},
            "end": {"x": b.0, "y": b.1}}})
    };
    // Three quarters of a disc of radius 1.5: its arc is longer than half a turn.
    let pie = json!({"type": "custom", "operations": [{"op": "union", "region": {"outer": [
        line((0.0, 0.0), (1.5, 0.0)),
        {"curve": {"type": "arc", "center": {"x": 0, "y": 0}, "radius": 1.5,
            "start_angle": 0, "sweep": 270}},
        line((0.0, -1.5), (0.0, 0.0)),
    ]}}]});
    let ell = [
        (0.0, 0.0),
        (0.0, -2.0),
        (1.0, -2.0),
        (1.0, -1.0),
        (2.0, -1.0),
        (2.0, 0.0),
    ];
    let points: Vec<Value> = ell.iter().map(|(x, y)| json!({"x": x, "y": y})).collect();
    vec![
        // k10-oval-drills pad 4.
        Case {
            offset: (0.4, 0.0),
            drill: Some((0.8, 1.6, 0.0, (0.0, 0.0))),
            ..case("offset copper", rectangle.clone(), &square_corners, 6.0)
        },
        Case {
            drill: Some((0.5, 0.5, 0.0, (0.3, 0.2))),
            ..case(
                "drill off center",
                json!({"type": "circle", "diameter": 2.7}),
                &[(1.35, 0.0), (0.0, 1.35), (-1.35, 0.0), (0.0, -1.35)],
                PI * 1.35 * 1.35,
            )
        },
        Case {
            drill: Some((0.8, 1.6, 35.0, (0.1, -0.2))),
            ..case("turned slot", rectangle.clone(), &square_corners, 6.0)
        },
        Case {
            drill: Some((0.8, 1.6, 90.0, (0.0, 0.0))),
            ..case("upright slot", rectangle.clone(), &square_corners, 6.0)
        },
        Case {
            offset: (0.3, 0.2),
            rotation: 40.0,
            ..case(
                "turned, offset surface copper",
                rectangle,
                &square_corners,
                6.0,
            )
        },
        // k10-pad-shapes pad 5, without the rounding of its other corners.
        case(
            "chamfered",
            json!({"type": "chamfered_rectangle", "width": 3, "height": 2, "chamfer": 0.5,
                "corners": ["top_left", "bottom_right"]}),
            &cut,
            5.75,
        ),
        case(
            "two rounded corners",
            json!({"type": "rounded_rectangle", "width": 3, "height": 2, "corner_radius": 0.5,
                "corners": ["top_left", "bottom_right"]}),
            &rounded,
            6.0 - 0.5 * (1.0 - PI / 4.0),
        ),
        // k10-pad-shapes pad 2.
        Case {
            rotation: 90.0,
            ..case(
                "trapezoid",
                json!({"type": "trapezoid", "width": 4, "top_width": 2, "height": 2}),
                &[(-2.0, -1.0), (2.0, -1.0), (1.0, 1.0), (-1.0, 1.0)],
                6.0,
            )
        },
        // The L of k10-pad-shapes pad 6.
        case(
            "polygon",
            json!({"type": "polygon", "points": points}),
            &ell,
            3.0,
        ),
        Case {
            drill: Some((0.5, 0.5, 0.0, (-0.6, 0.4))),
            ..case(
                "long arc",
                pie,
                &[(0.0, 0.0), (1.5, 0.0), (0.0, 1.5), (-1.5, 0.0), (0.0, -1.5)],
                PI * 1.5 * 1.5 * 0.75,
            )
        },
    ]
}

#[test]
fn every_pad_shape_survives_both_sides_and_every_turn() {
    for case in cases() {
        for side in ["top", "bottom"] {
            for rotation in [0.0, 90.0, 30.0] {
                for (own, mirror) in [(0.0, false), (20.0, false), (20.0, true)] {
                    check(&case, side, rotation, own, mirror);
                }
            }
        }
    }
}

fn check(case: &Case, side: &str, rotation: f64, own: f64, mirror: bool) {
    let label = format!("{}, {side}, {rotation}, {own}, {mirror}", case.name);
    let mut layer = copper(&case.shape);
    layer["offset"] = json!({"x": case.offset.0, "y": case.offset.1});
    layer["rotation"] = json!(case.rotation);
    let mut pad_value = json!({"number": "1", "position": {"x": 2.5, "y": 1.25}, "rotation": own,
        "padstack": {"layers": {"top": layer.clone()}}});
    if let Some((wide, long, turn, at)) = case.drill {
        pad_value["padstack"]["layers"]["bottom"] = layer;
        let profile = if wide == long {
            json!({"type": "round", "diameter": wide})
        } else {
            json!({"type": "slot", "width": wide, "length": long, "rotation": turn})
        };
        pad_value["drills"] = json!([{"id": "d", "profile": profile, "plating": "plated",
            "offset": {"x": at.0, "y": at.1}, "span": {"type": "through"}}]);
    }
    let mut part = component("U1", (120.0, -110.0), rotation, side);
    part["placement"]["mirror"] = json!(mirror);
    let doc = document(
        0,
        json!({"c": part}),
        json!({"U1": {"pads": {"p": pad_value}}}),
        json!([]),
    );
    let placement = &doc.boards["b"].components["c"].placement;
    // From the pad's own frame to the board, by the model's own transform.
    let on_board = |p: (f64, f64)| {
        let p = sum(turned(p, own), (2.5, 1.25));
        let p = placement.apply_point(n::Point::new(p.0, p.1));
        Point { x: p.x, y: p.y }
    };
    let (board, _) = write(&doc);
    assert_eq!(board.copper.len(), 1, "{label}");
    let (contours, at, hole, turn) = pad(&board.copper[0]);
    assert_eq!(contours.len(), 1, "{label}");
    let contour = &contours[0];
    for p in &case.edge {
        let p = on_board(sum(turned(*p, case.rotation), case.offset));
        assert!(to_edge(p, contour) <= TOLERANCE, "{label}: {p:?}");
    }
    assert!(near(area(contour), case.area), "{label}: {}", area(contour));
    let Some((wide, long, own_turn, place)) = case.drill else {
        assert!(hole.is_none(), "{label}");
        let (CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. }) =
            &board.copper[0]
        else {
            unreachable!()
        };
        let face = if side == "top" { "F.Cu" } else { "B.Cu" };
        assert_eq!(board.layers[*layer].name, face, "{label}");
        return;
    };
    assert!(
        distance(at, on_board(place)) <= TOLERANCE,
        "{label}: {at:?}"
    );
    match hole {
        Some(Hole::Round { diameter }) => assert!(wide == long && near(diameter, wide), "{label}"),
        Some(Hole::Slot {
            width,
            length,
            rotation_deg,
        }) => {
            assert!(near(width, wide) && near(length, long), "{label}");
            // The end of the slot, half its length along its axis, on either side.
            let end = on_board(sum(turned((long / 2.0, 0.0), own_turn), place));
            let (x, y) = turned((length / 2.0, 0.0), turn + rotation_deg);
            let ends = [1.0, -1.0].map(|s| {
                distance(
                    end,
                    Point {
                        x: at.x + s * x,
                        y: at.y + s * y,
                    },
                )
            });
            assert!(ends[0].min(ends[1]) <= TOLERANCE, "{label}: {ends:?}");
        }
        other => panic!("{label}: {other:?}"),
    }
}

/// A pad without a hole on the face its part is not on, and one with copper on both faces, which
/// is one KiCad pad for each. Each face has a mask margin of its own.
#[test]
fn surface_pads_survive_on_the_far_face_and_on_both() {
    for case in cases().iter().filter(|c| c.drill.is_none()) {
        for side in ["top", "bottom"] {
            for (rotation, own) in [(0.0, 0.0), (90.0, 20.0), (30.0, 20.0)] {
                for faces in [&["bottom"][..], &["top", "bottom"]] {
                    check_faces(case, side, rotation, own, faces);
                }
            }
        }
    }
}

fn check_faces(case: &Case, side: &str, rotation: f64, own: f64, faces: &[&str]) {
    let label = format!("{}, {side}, {rotation}, {own}, {faces:?}", case.name);
    let mut layer = copper(&case.shape);
    layer["offset"] = json!({"x": case.offset.0, "y": case.offset.1});
    layer["rotation"] = json!(case.rotation);
    let mut stack = json!({"layers": {}, "margins": {
        "top_mask": {"absolute": 0.07}, "bottom_mask": {"absolute": 0.03}}});
    for face in faces {
        stack["layers"][*face] = layer.clone();
    }
    let pad_value = json!({"number": "1", "position": {"x": 2.5, "y": 1.25}, "rotation": own,
        "padstack": stack});
    let doc = document(
        0,
        json!({"c": component("U1", (120.0, -110.0), rotation, side)}),
        json!({"U1": {"pads": {"p": pad_value}}}),
        json!([]),
    );
    let placement = &doc.boards["b"].components["c"].placement;
    let on_board = |p: (f64, f64)| {
        let p = sum(turned(p, own), (2.5, 1.25));
        let p = placement.apply_point(n::Point::new(p.0, p.1));
        Point { x: p.x, y: p.y }
    };
    let (board, _) = write(&doc);
    assert_eq!(board.copper.len(), faces.len(), "{label}");
    for face in faces {
        // A part on the bottom exchanges its two sides.
        let name = if *face == side { "F.Cu" } else { "B.Cu" };
        let margin = if *face == "top" { 0.07 } else { 0.03 };
        let (contours, mask) = board
            .copper
            .iter()
            .find_map(|item| {
                let (CopperItem::Pad {
                    layer,
                    mask_expansion,
                    ..
                }
                | CopperItem::PolygonPad {
                    layer,
                    mask_expansion,
                    ..
                }) = item
                else {
                    return None;
                };
                (board.layers[*layer].name == name).then(|| (pad(item).0, *mask_expansion))
            })
            .unwrap_or_else(|| panic!("{label}: nothing on {name}"));
        assert_eq!(contours.len(), 1, "{label}");
        for p in &case.edge {
            let p = on_board(sum(turned(*p, case.rotation), case.offset));
            assert!(to_edge(p, &contours[0]) <= TOLERANCE, "{label}: {p:?}");
        }
        let size = area(&contours[0]);
        assert!(near(size, case.area), "{label}: {size}");
        assert!(near(mask[0].unwrap(), margin), "{label}: {mask:?}");
    }
}

// ----- mask and holes -----

#[test]
fn mask_margins_and_drawn_openings_survive_both_sides_and_every_turn() {
    for side in ["top", "bottom"] {
        for rotation in [0.0, 90.0, 30.0] {
            let label = format!("{side}, {rotation}");
            let rectangle = json!({"type": "rectangle", "width": 3, "height": 2});
            let pad_with = |mask: Option<Value>, margin: Option<f64>| {
                let mut p = json!({"number": "1", "position": {"x": 2.5, "y": 1.25},
                    "rotation": 20, "padstack": {"layers": {"top": copper(&rectangle)}}});
                if let Some(mask) = mask {
                    p["padstack"]["layers"]["top_mask"] = mask;
                }
                if let Some(margin) = margin {
                    p["padstack"]["margins"] = json!({"top_mask": {"absolute": margin}});
                }
                let part = component("U1", (120.0, -110.0), rotation, side);
                document(
                    0,
                    json!({"c": part}),
                    json!({"U1": {"pads": {"p": p}}}),
                    json!([]),
                )
            };
            let (board, _) = write(&pad_with(None, Some(0.07)));
            let CopperItem::Pad { mask_expansion, .. } = &board.copper[0] else {
                panic!("{label}")
            };
            assert!(near(mask_expansion[0].unwrap(), 0.07), "{label}");
            assert!(board.mask_openings.is_empty(), "{label}");

            // A 4 x 3 opening with chamfered corners, turned 10 degrees and moved, and a disc.
            let mut chamfered = copper(&json!({"type": "chamfered_rectangle", "width": 4,
                "height": 3, "chamfer": 0.5, "corners": ["top_left"]}));
            let mut disc = copper(&json!({"type": "circle", "diameter": 2.5}));
            for mask in [&mut chamfered, &mut disc] {
                mask["offset"] = json!({"x": 0.2, "y": -0.1});
                mask["rotation"] = json!(10);
            }
            for (mask, edge, size) in [
                (
                    chamfered,
                    vec![
                        (-2.0, -1.5),
                        (2.0, -1.5),
                        (2.0, 1.5),
                        (-1.5, 1.5),
                        (-2.0, 1.0),
                    ],
                    11.875,
                ),
                (
                    disc,
                    vec![(1.25, 0.0), (0.0, 1.25), (-1.25, 0.0)],
                    PI * 1.25 * 1.25,
                ),
            ] {
                let doc = pad_with(Some(mask), None);
                let placement = &doc.boards["b"].components["c"].placement;
                let (board, _) = write(&doc);
                assert_eq!(board.mask_openings.len(), 1, "{label}");
                let opening = &board.mask_openings[0];
                assert_eq!(opening.side == Side::Top, side == "top", "{label}");
                assert!(opening.holes.is_empty());
                for p in edge {
                    let p = sum(turned(p, 10.0), (0.2, -0.1));
                    let p = sum(turned(p, 20.0), (2.5, 1.25));
                    let p = placement.apply_point(n::Point::new(p.0, p.1));
                    let p = Point { x: p.x, y: p.y };
                    assert!(to_edge(p, &opening.contour) <= TOLERANCE, "{label}: {p:?}");
                }
                assert!(near(area(&opening.contour), size), "{label}");
            }
        }
    }
}

#[test]
fn standalone_holes_come_back_as_unplated_holes_and_not_as_cutouts() {
    for turn in [0.0, 90.0, 30.0] {
        let doc = document(
            0,
            json!({}),
            json!({}),
            json!([
                {"id": "round", "profile": {"type": "round", "diameter": 3.2},
                    "offset": {"x": 104, "y": -126}, "plating": "unplated",
                    "span": {"type": "through"}},
                {"id": "slot", "profile": {"type": "slot", "width": 1, "length": 2.4,
                    "rotation": turn}, "offset": {"x": 141, "y": -110}, "plating": "unplated",
                    "span": {"type": "through"}},
            ]),
        );
        let (board, _) = write(&doc);
        assert!(board.outline.cutouts.is_empty());
        assert_eq!(board.copper.len(), 2);
        let mut found = (0, 0);
        for item in &board.copper {
            let CopperItem::Pad {
                at,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                owner,
                ..
            } = item
            else {
                panic!("{item:?}")
            };
            assert!(!plated && owner.is_none());
            match hole {
                Some(Hole::Round { diameter }) => {
                    found.0 += 1;
                    assert!(near(*diameter, 3.2) && near(*size_x, 3.2) && near(*size_y, 3.2));
                    assert!(near(at.x, 104.0) && near(at.y, -126.0));
                }
                Some(Hole::Slot {
                    width,
                    length,
                    rotation_deg: own,
                }) => {
                    found.1 += 1;
                    assert!(near(*width, 1.0) && near(*length, 2.4));
                    assert!(near(at.x, 141.0) && near(at.y, -110.0));
                    assert!(near((rotation_deg + own).rem_euclid(180.0), turn));
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(found, (1, 1));
    }
}

// ----- the same pads as KiCad's own files -----

fn pads_of<'a>(board: &'a Board, name: &'a str) -> impl Iterator<Item = &'a CopperItem> {
    board.copper.iter().filter(move |c| {
        matches!(c, CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. }
            if owner.as_deref() == Some(name))
    })
}

/// The back copper and the inner copper of a pad on every layer, when they differ from the front.
fn other_layers(item: &CopperItem) -> (Option<Vec<Contour>>, Vec<Contour>) {
    match item {
        CopperItem::Pad {
            at,
            bottom,
            rotation_deg,
            inner,
            ..
        } => (
            bottom.map(|(s, w, h)| vec![plain(*at, s, w, h, *rotation_deg)]),
            inner.iter().flat_map(|(_, c)| c.clone()).collect(),
        ),
        CopperItem::PolygonPad { bottom, inner, .. } => (
            bottom.clone(),
            inner.iter().flat_map(|(_, c)| c.clone()).collect(),
        ),
        _ => (None, Vec::new()),
    }
}

/// Every pad KiCad saved for these parts has one pad of ours with the same copper and hole.
fn assert_same_pads(ours: &Board, kicad: &Board, parts: &[&str], count: usize) {
    let same = |a: &[Contour], b: &[Contour]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_contour(a, b))
    };
    let mut compared = 0;
    for name in parts {
        assert_eq!(pads_of(ours, name).count(), pads_of(kicad, name).count());
        for theirs in pads_of(kicad, name) {
            let (shapes, at, hole, turn) = pad(theirs);
            let (back, inner) = other_layers(theirs);
            let matched = pads_of(ours, name)
                .filter(|item| {
                    let (s, p, h, t) = pad(item);
                    let (b, i) = other_layers(item);
                    let holes = match (hole, h) {
                        (None, None) => true,
                        (Some(a), Some(b)) => {
                            let turn_of = |h: Hole, t: f64| match h {
                                Hole::Slot {
                                    width,
                                    length,
                                    rotation_deg,
                                } => (width, length, (rotation_deg + t).rem_euclid(180.0)),
                                _ => (h.width(), h.width(), 0.0),
                            };
                            let (a, b) = (turn_of(a, turn), turn_of(b, t));
                            let apart = (a.2 - b.2).abs();
                            distance(at, p) <= TOLERANCE
                                && near(a.0, b.0)
                                && near(a.1, b.1)
                                && apart.min(180.0 - apart) <= TOLERANCE
                        }
                        _ => false,
                    };
                    let backs = match (&back, &b) {
                        (None, None) => true,
                        (Some(a), Some(b)) => same(a, b),
                        _ => false,
                    };
                    holes && backs && same(&shapes, &s) && same(&inner, &i)
                })
                .count();
            assert_eq!(matched, 1, "{name}: {theirs:?}");
            compared += 1;
        }
    }
    assert_eq!(compared, count);
}

macro_rules! kicad_board {
    ($name:literal) => {
        kicad_pcb::read_with(
            include_bytes!(concat!("../../kicad-pcb/tests/boards/", $name)),
            &Default::default(),
        )
        .unwrap()
        .board
    };
}

fn round(diameter: f64) -> Value {
    json!({"type": "circle", "diameter": diameter})
}

fn rounded(width: f64, height: f64) -> Value {
    json!({"type": "rounded_rectangle", "width": width, "height": height,
        "corner_radius_ratio": 0.25})
}

fn rect(width: f64, height: f64) -> Value {
    json!({"type": "rectangle", "width": width, "height": height})
}

fn oval(width: f64, height: f64) -> Value {
    json!({"type": "oval", "width": width, "height": height})
}

#[test]
fn padstacks_match_the_board_kicad_saved() {
    // k10-padstack.README.txt; pad positions are relative to the footprint.
    let pad = |id: &str, x: f64, turn: f64, shapes: [Value; 3]| {
        let [front, inner, back] = shapes.each_ref().map(copper);
        json!({"number": id, "position": {"x": x, "y": 0}, "rotation": turn,
            "padstack": {"layers": {"top": front, "in1": inner.clone(), "in2": inner,
                "bottom": back}},
            "drills": [{"id": format!("d{id}{x}"), "profile": {"type": "round", "diameter": 0.8},
                "plating": "plated", "span": {"type": "through"}}]})
    };
    // KiCad's delta (0.4, 0) on a 2 x 1.6 trapezoid: 2 high on the left, 1.2 on the right.
    let mut last = pad(
        "4",
        15.0,
        30.0,
        [rounded(2.0, 1.6), rounded(2.0, 1.6), round(1.0)],
    );
    last["padstack"]["layers"]["bottom"] = json!({"state": "shape", "rotation": -90,
        "shape": {"type": "trapezoid", "width": 2, "top_width": 1.2, "height": 2}});
    let doc = document(
        2,
        json!({
            "u1": component("U1", (125.0, -112.0), 0.0, "top"),
            "u2": component("U2", (125.0, -122.0), 180.0, "bottom"),
        }),
        json!({
            "U1": {"pads": {
                "1": pad("1", -15.0, 0.0, [round(2.0), round(1.2), rect(3.0, 1.5)]),
                "2": pad("2", -5.0, 0.0, [rect(2.0, 2.0), rect(2.0, 2.0), oval(3.0, 1.6)]),
                "3": pad("3", 5.0, 0.0, [round(1.8), round(1.8), rounded(2.4, 1.6)]),
                "4": last,
            }},
            "U2": {"pads": {
                "1": pad("1", 0.0, 0.0, [round(2.0), round(2.0), rect(3.0, 1.5)]),
            }},
        }),
        json!([]),
    );
    let (ours, _) = write(&doc);
    let kicad = kicad_board!("k10-padstack.kicad_pcb");
    assert_same_pads(&ours, &kicad, &["U1", "U2"], 5);
}

#[test]
fn slots_and_offsets_match_the_board_kicad_saved() {
    // k10-oval-drills.README.txt. Neutral Y points up, so U1's lower row is at y = -8. A part
    // on the bottom is reflected before it turns, so U2's pad 3 is at y = -5 as in the file.
    let pad = |id: &str, at: (f64, f64), turn: f64, shape: Value, off: f64, slot: (f64, f64)| {
        let mut layer = copper(&shape);
        layer["offset"] = json!({"x": off, "y": 0});
        let (long, wide) = (slot.0.max(slot.1), slot.0.min(slot.1));
        let own = if slot.0 < slot.1 { 90 } else { 0 };
        json!({"number": id, "position": {"x": at.0, "y": at.1}, "rotation": turn,
            "padstack": {"layers": {"top": layer.clone(), "bottom": layer}},
            "drills": [{"id": format!("d{}{}", at.0, at.1), "plating": "plated",
                "profile": {"type": "slot", "width": wide, "length": long, "rotation": own},
                "span": {"type": "through"}}]})
    };
    let mut unplated = pad("5", (16.0, 0.0), 0.0, oval(2.4, 1.0), 0.0, (2.4, 1.0));
    unplated["drills"][0]["plating"] = json!("unplated");
    unplated["padstack"]["layers"] =
        json!({"top": {"state": "no_copper"}, "bottom": {"state": "no_copper"}});
    let doc = document(
        0,
        json!({
            "u1": component("U1", (125.0, -110.0), 0.0, "top"),
            "u2": component("U2", (125.0, -122.0), 150.0, "bottom"),
        }),
        json!({
            "U1": {"pads": {
                "1": pad("1", (-15.0, 0.0), 0.0, oval(3.0, 1.6), 0.0, (2.0, 0.8)),
                "2": pad("2", (-7.0, 0.0), 0.0, oval(1.6, 3.0), 0.0, (0.8, 2.0)),
                "3": pad("3", (1.0, 0.0), 30.0, oval(3.0, 1.6), 0.0, (2.0, 0.8)),
                "4": pad("4", (9.0, 0.0), 0.0, rect(3.0, 2.0), 0.4, (1.6, 0.8)),
                "5": unplated,
                "6": pad("6", (-15.0, -8.0), 90.0, rect(3.0, 2.0), 0.4, (1.6, 0.8)),
            }},
            "U2": {"pads": {
                "1": pad("1", (-4.0, 0.0), 0.0, oval(3.0, 1.6), 0.0, (2.0, 0.8)),
                "2": pad("2", (4.0, 0.0), 0.0, oval(1.6, 3.0), 0.0, (0.8, 2.0)),
                "3": pad("3", (0.0, -5.0), 0.0, rect(3.0, 2.0), 0.4, (1.6, 0.8)),
            }},
        }),
        json!([]),
    );
    let (ours, _) = write(&doc);
    let kicad = kicad_board!("k10-oval-drills.kicad_pcb");
    assert_same_pads(&ours, &kicad, &["U1", "U2"], 9);
}

#[test]
fn turned_and_flipped_shapes_match_the_board_kicad_saved() {
    // pad-shapes-turned.README.txt: the L is a 1 x 1 square and a filled L, and the trapezoid is
    // 4 wide at the bottom and 2 at the top. U3's third pad also has rounded corners, which the
    // neutral chamfered rectangle does not hold, so U4 stands for the bottom side.
    let edge = |points: &[(f64, f64)]| {
        let outer: Vec<Value> = (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                json!({"curve": {"type": "line", "start": {"x": a.0, "y": a.1},
                    "end": {"x": b.0, "y": b.1}}})
            })
            .collect();
        json!({"op": "union", "region": {"outer": outer}})
    };
    let ell = json!({"type": "custom", "operations": [
        edge(&[(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]),
        edge(&[(0.0, 0.0), (0.0, -2.0), (1.0, -2.0), (1.0, -1.0), (2.0, -1.0), (2.0, 0.0)]),
    ]});
    let trapezoid = json!({"type": "trapezoid", "width": 4, "top_width": 2, "height": 2});
    let pad = |id: &str, x: f64, shape: &Value| {
        json!({"number": id, "position": {"x": x, "y": 0},
            "padstack": {"layers": {"top": copper(shape)}}})
    };
    let doc = document(
        0,
        json!({"u4": component("U4", (138.0, -120.0), 90.0, "bottom")}),
        json!({"U4": {"pads": {"1": pad("1", -6.0, &ell), "2": pad("2", 0.0, &trapezoid)}}}),
        json!([]),
    );
    let (ours, _) = write(&doc);
    let kicad = kicad_board!("k10-pad-shapes-turned.kicad_pcb");
    assert_same_pads(&ours, &kicad, &["U4"], 2);
}
