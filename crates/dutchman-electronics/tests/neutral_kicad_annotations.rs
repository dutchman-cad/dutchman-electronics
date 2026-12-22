//! Text and graphics written as KiCad read back with the same strings, positions, sizes, and
//! stroke widths, on both sides and at 0, 90, and 30 degrees. The board is `copper-areas.json`
//! without its copper; the numbers of each drawing stand in its test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{
    Board, Contour, Graphic, HorizontalAnchor, InputFormat, LayerKind, LayerMap, Segment, Text,
    TextFont, VerticalAnchor,
};
use dutchman_board_core::Budget;
use dutchman_board_model::{Document, Placement, Point};
use serde_json::{json, Value};

const TOLERANCE: f64 = 0.001;
const ANGLES: [f64; 3] = [0.0, 90.0, 30.0];
const ANCHORS: [&str; 9] = [
    "top_left",
    "top_center",
    "top_right",
    "middle_left",
    "center",
    "middle_right",
    "bottom_left",
    "bottom_center",
    "bottom_right",
];

fn document(change: impl FnOnce(&mut Value)) -> Document {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/copper-areas.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b1"];
    for key in ["zones", "copper_regions", "keepouts"] {
        board[key] = json!({});
    }
    for (name, kind) in [
        ("silk", "silkscreen"),
        ("fab", "fabrication"),
        ("yard", "courtyard"),
        ("mask", "solder_mask"),
        ("paste", "paste"),
    ] {
        for side in ["top", "bottom"] {
            board["layers"][format!("{name}_{side}")] = json!({"kind": kind, "side": side});
        }
    }
    board["layers"]["mech"] = json!({"kind": "mechanical", "side": "none"});
    change(board);
    serde_json::from_value(value).unwrap()
}

/// Writes the document and reads it back. The mapping lets the reader draw layers that it only
/// counts otherwise; it changes no number.
fn read(doc: &Document, mapping: &str) -> Board {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    kicad_pcb::KiCad
        .read_mapped(&written.bytes, &LayerMap::parse(mapping).unwrap())
        .unwrap()
        .board
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TOLERANCE
}

fn close(a: board_model::Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

fn line(a: Point, b: Point) -> Value {
    json!({"curve":{"type":"line","start":{"x":a.x,"y":a.y},"end":{"x":b.x,"y":b.y}}})
}

fn path(layer: &str, width: f64, curves: Value) -> Value {
    json!({"layer": layer, "stroke": {"width": width},
        "geometry": {"type": "path", "path": curves}})
}

/// The point halfway along a counterclockwise arc.
fn middle(center: board_model::Point, radius: f64, start: f64, end: f64) -> Point {
    let half = (start + (end - start).rem_euclid(360.0) / 2.0).to_radians();
    Point::new(
        center.x + radius * half.cos(),
        center.y + radius * half.sin(),
    )
}

fn corners(contour: &Contour) -> Vec<board_model::Point> {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

/// Which corner or edge of its box an anchor is on: -1, 0, or 1 across and up.
fn anchor_sides(t: &Text) -> (f64, f64) {
    (
        match t.anchor.horizontal {
            HorizontalAnchor::Left => -1.0,
            HorizontalAnchor::Center => 0.0,
            HorizontalAnchor::Right => 1.0,
        },
        match t.anchor.vertical {
            VerticalAnchor::Top => 1.0,
            VerticalAnchor::Center => 0.0,
            VerticalAnchor::Bottom => -1.0,
            other => panic!("unexpected anchor {other:?}"),
        },
    )
}

fn neutral_sides(index: usize) -> (f64, f64) {
    ((index % 3) as f64 - 1.0, 1.0 - (index / 3) as f64)
}

/// The center of a 4 by 1 mm box, and the point 1 mm up from it, in the text's parent frame.
fn box_marks(at: Point, sides: (f64, f64), angle: f64, mirrored: bool) -> [Point; 2] {
    let (sin, cos) = angle.to_radians().sin_cos();
    [0.0, 1.0].map(|up| {
        let x = -sides.0 * 2.0 * if mirrored { -1.0 } else { 1.0 };
        let y = -sides.1 * 0.5 + up;
        Point::new(at.x + x * cos - y * sin, at.y + x * sin + y * cos)
    })
}

#[test]
fn board_texts_survive_readback() {
    for side in ["top", "bottom"] {
        for angle in ANGLES {
            let doc = document(|board| {
                for (i, anchor) in ANCHORS.iter().enumerate() {
                    board["texts"][format!("t{i}")] = json!({
                        "text": format!("Text {i}"), "layer": format!("silk_{side}"),
                        "anchor": anchor, "position": {"x": 3.25 + 5.0 * i as f64, "y": 7.5},
                        "size": 1.27, "pen_width": 0.15, "rotation": angle,
                        "mirror": side == "bottom", "bold": i % 2 == 0, "italic": i == 2,
                        "knockout": i == 3,
                    });
                }
            });
            let board = read(&doc, "");
            assert_eq!(board.texts.len(), 9);
            for (i, t) in board.texts.iter().enumerate() {
                assert_eq!(t.content, format!("Text {i}"));
                let name = &board.layers[t.layer].name;
                assert_eq!(name, if side == "top" { "F.SilkS" } else { "B.SilkS" });
                assert!(close(t.at, Point::new(3.25 + 5.0 * i as f64, 7.5)));
                assert!(near(t.height, 1.27) && near(t.rotation_deg, angle));
                assert_eq!(t.mirrored, side == "bottom");
                assert_eq!(t.knockout, i == 3);
                assert_eq!(anchor_sides(t), neutral_sides(i), "{i}");
                let TextFont::Stroke { width, font } = &t.font else {
                    panic!("not a stroke font");
                };
                assert!(near(*width, 0.15));
                let style = match (i % 2 == 0, i == 2) {
                    (true, true) => board_model::StrokeFont::KiCadBoldItalic,
                    (true, false) => board_model::StrokeFont::KiCadBold,
                    _ => board_model::StrokeFont::KiCad,
                };
                assert_eq!(*font, style);
            }
        }
    }
}

#[test]
fn board_graphics_survive_readback() {
    let center = Point::new(25.0, 15.0);
    for side in ["top", "bottom"] {
        for angle in ANGLES {
            let (sin, cos) = f64::to_radians(angle).sin_cos();
            // Every drawing is turned about the center of the board.
            let at = |x: f64, y: f64| {
                Point::new(center.x + x * cos - y * sin, center.y + x * sin + y * cos)
            };
            let triangle = [at(2.0, 2.0), at(7.0, 2.0), at(4.0, 6.0)];
            let layer = format!("silk_{side}");
            let doc = document(|board| {
                let (arc, circle) = (at(-5.0, 4.0), at(-5.0, -4.0));
                board["graphics"] = json!({
                    "a_line": path(&layer, 0.15, json!([line(at(-8.0, 0.0), at(8.0, 0.0))])),
                    "b_arc": path(&layer, 0.2, json!([{"curve": {"type": "arc",
                        "center": {"x": arc.x, "y": arc.y}, "radius": 2,
                        "start_angle": angle + 40.0, "sweep": -120}}])),
                    "c_circle": path(&layer, 0.25, json!([{"curve": {"type": "circle",
                        "center": {"x": circle.x, "y": circle.y}, "radius": 1.5}}])),
                    "d_area": {"layer": layer, "filled": true, "geometry": {"type": "area",
                        "region": {"outer": [line(triangle[0], triangle[1]),
                            line(triangle[1], triangle[2]), line(triangle[2], triangle[0])]}}},
                });
            });
            let board = read(&doc, "");
            let name = if side == "top" { "F.SilkS" } else { "B.SilkS" };
            assert_eq!(board.graphics.len(), 4);
            for (i, graphic) in board.graphics.iter().enumerate() {
                let on = match (i, graphic) {
                    (
                        0,
                        Graphic::Line {
                            layer,
                            from,
                            to,
                            width,
                            ..
                        },
                    ) => {
                        assert!(close(*from, at(-8.0, 0.0)) && close(*to, at(8.0, 0.0)));
                        assert!(near(*width, 0.15));
                        layer
                    }
                    (
                        1,
                        Graphic::Arc {
                            layer,
                            center,
                            radius,
                            start_deg,
                            end_deg,
                            width,
                            ..
                        },
                    ) => {
                        assert!(close(*center, at(-5.0, 4.0)));
                        assert!(near(*radius, 2.0) && near(*width, 0.2));
                        assert!(near((end_deg - start_deg).rem_euclid(360.0), 120.0));
                        // Halfway from 40 down to -80 degrees is -20.
                        let (s, c) = f64::to_radians(-20.0).sin_cos();
                        let got = middle(*center, *radius, *start_deg, *end_deg);
                        assert!(got.distance(at(-5.0 + 2.0 * c, 4.0 + 2.0 * s)) < TOLERANCE);
                        layer
                    }
                    (
                        2,
                        Graphic::Arc {
                            layer,
                            center,
                            radius,
                            width,
                            ..
                        },
                    ) => {
                        assert!(close(*center, at(-5.0, -4.0)));
                        assert!(near(*radius, 1.5) && near(*width, 0.25));
                        layer
                    }
                    (
                        3,
                        Graphic::Area {
                            layer,
                            contour,
                            holes,
                            ..
                        },
                    ) => {
                        assert!(holes.is_empty());
                        let got = corners(contour);
                        assert_eq!(got.len(), 3);
                        assert!(triangle.iter().all(|w| got.iter().any(|g| close(*g, *w))));
                        layer
                    }
                    other => panic!("unexpected {other:?}"),
                };
                assert_eq!(board.layers[*on].name, name);
            }
        }
    }
}

#[test]
fn footprint_drawings_survive_readback() {
    let (from, to) = (Point::new(-1.5, 0.5), Point::new(2.0, 1.25));
    let (hub, bulge) = (Point::new(1.0, -2.0), Point::new(1.0, -1.25));
    let area = [
        Point::new(-3.0, -3.0),
        Point::new(-1.0, -3.0),
        Point::new(-2.0, -1.5),
    ];
    let label = Point::new(0.75, 2.5);
    for side in ["top", "bottom"] {
        for mirror in [false, true] {
            for turn in ANGLES {
                for local in ANGLES {
                    let doc = document(|board| {
                        let mut texts = json!({});
                        for (i, anchor) in ANCHORS.iter().enumerate() {
                            texts[format!("t{i}")] = json!({"text": format!("Text {i}"),
                                "layer": "silk_top", "anchor": anchor, "size": 0.8,
                                "pen_width": 0.12, "rotation": local,
                                "position": {"x": label.x, "y": label.y}});
                        }
                        board["footprints"] = json!({"f": {"pads": {}, "texts": texts,
                        "graphics": {
                            "a_line": path("silk_top", 0.12, json!([line(from, to)])),
                            "b_arc": path("silk_top", 0.1, json!([{"curve": {"type": "arc",
                                "center": {"x": hub.x, "y": hub.y}, "radius": 0.75,
                                "start_angle": 0, "sweep": 180}}])),
                            "c_area": {"layer": "silk_top", "filled": true,
                                "geometry": {"type": "area", "region": {"outer": [
                                    line(area[0], area[1]), line(area[1], area[2]),
                                    line(area[2], area[0])]}}},
                        }}});
                        board["components"] = json!({"r": {"footprint": "f",
                            "designator": "R1", "body_mode": "unknown",
                            "placement": {"position": {"x": 20, "y": 12}, "rotation": turn,
                                "side": side, "mirror": mirror}}});
                    });
                    let place: &Placement = &doc.boards["b1"].components["r"].placement;
                    let board = read(&doc, "");
                    let name = if side == "top" { "F.SilkS" } else { "B.SilkS" };
                    let case = format!("{side} {mirror} {turn} {local}");
                    assert_eq!(board.graphics.len(), 3, "{case}");
                    for graphic in &board.graphics {
                        let (layer, owner) = match graphic {
                            Graphic::Line {
                                layer,
                                from: a,
                                to: b,
                                width,
                                owner,
                            } => {
                                let ends = [place.apply_point(from), place.apply_point(to)];
                                assert!(
                                    (close(*a, ends[0]) && close(*b, ends[1]))
                                        || (close(*a, ends[1]) && close(*b, ends[0])),
                                    "{case}"
                                );
                                assert!(near(*width, 0.12));
                                (layer, owner)
                            }
                            Graphic::Arc {
                                layer,
                                center,
                                radius,
                                start_deg,
                                end_deg,
                                width,
                                owner,
                            } => {
                                assert!(close(*center, place.apply_point(hub)), "{case}");
                                assert!(near(*radius, 0.75) && near(*width, 0.1));
                                let got = middle(*center, *radius, *start_deg, *end_deg);
                                assert!(got.distance(place.apply_point(bulge)) < TOLERANCE);
                                (layer, owner)
                            }
                            Graphic::Area {
                                layer,
                                contour,
                                owner,
                                ..
                            } => {
                                let got = corners(contour);
                                assert_eq!(got.len(), 3);
                                assert!(area.iter().all(|w| {
                                    let want = place.apply_point(*w);
                                    got.iter().any(|g| close(*g, want))
                                }));
                                (layer, owner)
                            }
                            other => panic!("unexpected {other:?}"),
                        };
                        assert_eq!(board.layers[*layer].name, name);
                        assert_eq!(owner.as_deref(), Some("R1"));
                    }
                    assert_eq!(board.texts.len(), 9);
                    for (i, t) in board.texts.iter().enumerate() {
                        assert_eq!(t.content, format!("Text {i}"));
                        assert_eq!(board.layers[t.layer].name, name);
                        assert!(close(t.at, place.apply_point(label)), "{case} {i}");
                        assert!(near(t.height, 0.8));
                        assert!(
                            matches!(t.font, TextFont::Stroke { width, .. } if near(width, 0.12))
                        );
                        assert_eq!(t.mirrored, (side == "bottom") != mirror, "{case}");
                        // The text covers the same place, along the same line; KiCad may only
                        // have it a half turn round.
                        let want = box_marks(label, neutral_sides(i), local, false)
                            .map(|p| place.apply_point(p));
                        let got = box_marks(
                            Point::new(t.at.x, t.at.y),
                            anchor_sides(t),
                            t.rotation_deg,
                            t.mirrored,
                        );
                        assert!(got[0].distance(want[0]) < TOLERANCE, "{case} {i}");
                        let apart = got[1].distance(want[1]);
                        assert!(near(apart, 0.0) || near(apart, 2.0), "{case} {i}: {apart}");
                    }
                }
            }
        }
    }
}

#[test]
fn drawings_on_the_other_layers_survive_readback() {
    let layers = [
        ("fab_top", "F.Fab"),
        ("fab_bottom", "B.Fab"),
        ("yard_top", "F.CrtYd"),
        ("yard_bottom", "B.CrtYd"),
        ("paste_top", "F.Paste"),
        ("paste_bottom", "B.Paste"),
        ("mech", "User.1"),
    ];
    let doc = document(|board| {
        for (i, (layer, _)) in layers.iter().enumerate() {
            let y = 2.0 + 3.0 * i as f64;
            board["graphics"][layer] = path(
                layer,
                0.1,
                json!([line(Point::new(5.0, y), Point::new(9.0, y))]),
            );
            board["texts"][layer] = json!({"text": layer, "layer": layer, "anchor": "center",
                "position": {"x": 20, "y": y}, "size": 1, "pen_width": 0.15});
        }
    });
    let mapping: String = layers
        .iter()
        .map(|(_, name)| format!("{name}=silkscreen-top\n"))
        .collect();
    let board = read(&doc, &mapping);
    assert_eq!((board.graphics.len(), board.texts.len()), (7, 7));
    for (i, (id, name)) in layers.iter().enumerate() {
        let y = 2.0 + 3.0 * i as f64;
        assert!(board.graphics.iter().any(|g| matches!(g,
            Graphic::Line { layer, from, to, width, .. }
                if board.layers[*layer].name == *name
                    && close(*from, Point::new(5.0, y))
                    && close(*to, Point::new(9.0, y))
                    && near(*width, 0.1))));
        assert!(board.texts.iter().any(|t| t.content == *id
            && board.layers[t.layer].name == *name
            && close(t.at, Point::new(20.0, y))));
    }
    // Without a mapping, the user layer comes back as the kind that the adapter calls
    // mechanical, with one line and one text on it.
    let plain = read(&doc, "");
    let user = plain.layers.iter().find(|l| l.name == "User.1").unwrap();
    assert_eq!((user.kind, user.side), (LayerKind::Other, None));
    let counts = user.counts.unwrap();
    assert_eq!((counts.lines, counts.texts), (1, 1));
}

#[test]
fn mask_drawings_open_the_mask_on_their_side() {
    let square = [
        Point::new(5.0, 5.0),
        Point::new(9.0, 5.0),
        Point::new(9.0, 8.0),
        Point::new(5.0, 8.0),
    ];
    for side in ["top", "bottom"] {
        let doc = document(|board| {
            let next = square.iter().cycle().skip(1);
            let outer: Vec<Value> = square.iter().zip(next).map(|(a, b)| line(*a, *b)).collect();
            board["graphics"] = json!({"g": {"layer": format!("mask_{side}"), "filled": true,
                "geometry": {"type": "area", "region": {"outer": outer}}}});
        });
        let board = read(&doc, "");
        assert_eq!(board.mask_openings.len(), 1);
        let opening = &board.mask_openings[0];
        assert_eq!(opening.side == board_model::Side::Top, side == "top");
        assert!(opening.holes.is_empty());
        let got = corners(&opening.contour);
        assert_eq!(got.len(), 4);
        assert!(square.iter().all(|w| got.iter().any(|g| close(*g, *w))));
    }
}
