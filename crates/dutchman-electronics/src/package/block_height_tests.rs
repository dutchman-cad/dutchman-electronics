#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use crate::package::{part_frame, standard_body};
use crate::standard::Recognizer;
use board_model::{Board, Contour, CopperItem, Hole, ModelRef, PadShape, Point, Segment, Side};

fn rectangle(x: f64, y: f64) -> Contour {
    let points = [(-x, -y), (x, -y), (x, y), (-x, y)];
    Contour {
        segments: points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(&(x, y), &(u, v))| Segment::Line {
                from: Point { x, y },
                to: Point { x: u, y: v },
            })
            .collect(),
    }
}

/// Original neutral-model fixtures: a chip on 1.6 mm pitch, SOIC-8 on 1.27 mm
/// pitch with rows 5.4 mm apart, and a four-pin header on 2.54 mm pitch.
fn board(name: &str, side: Side, height: f64) -> Board {
    let p = Placement {
        designator: match name {
            "R_0603" => "R1",
            "C_0603" => "C1",
            "SOIC-8" => "U1",
            _ => "P1",
        }
        .into(),
        footprint: name.into(),
        at: Point { x: 12.0, y: 9.0 },
        rotation_deg: 90.0,
        side,
        models: vec![ModelRef {
            name: String::new(),
            source: ModelSource::Extruded {
                outline: rectangle(0.8, 0.4),
                standoff: 0.0,
                height,
            },
            offset: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: [1.0; 3],
            opacity: None,
            color: None,
        }],
        models_hidden: false,
        footprint_library: None,
        hidden_models: vec![],
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    };
    let pads = if name == "SOIC-8" {
        (0..4)
            .flat_map(|i| [-2.7, 2.7].map(|x| (x, (f64::from(i) - 1.5) * 1.27, 1.5, 0.6)))
            .collect::<Vec<_>>()
    } else if name == "PinHeader_1x04_P2.54mm" {
        (0..4)
            .map(|i| (0.0, (f64::from(i) - 1.5) * 2.54, 1.8, 1.8))
            .collect()
    } else {
        vec![(-0.8, 0.0, 0.8, 0.8), (0.8, 0.0, 0.8, 0.8)]
    };
    let [[a, b, _, tx], [c, d, _, ty], _] = part_frame(&p, 1.6);
    let copper = pads
        .into_iter()
        .map(|(x, y, size_x, size_y)| CopperItem::Pad {
            number: None,
            net: None,
            inner: vec![],
            bottom: None,
            layer: 0,
            at: Point {
                x: a * x + b * y + tx,
                y: c * x + d * y + ty,
            },
            shape: PadShape::Rectangle,
            size_x,
            size_y,
            rotation_deg: 90.0,
            hole: name
                .starts_with("PinHeader")
                .then_some(Hole::Round { diameter: 1.0 }),
            plated: name.starts_with("PinHeader"),
            owner: Some(p.designator.clone()),
            tented: [None, None],
            mask_expansion: [None, None],
        })
        .collect();
    Board {
        components: vec![p],
        copper,
        ..Board::default()
    }
}

fn chosen(board: &Board) -> (Standard, Option<Value>) {
    let (found, note, _) =
        standard_body(&Recognizer::new(board), &board.components[0], true).unwrap();
    (found, note)
}

#[test]
fn chips_passives_and_a_through_hole_part_take_the_block_top_on_either_side() {
    for side in [Side::Top, Side::Bottom] {
        for (name, height) in [
            ("SOIC-8", 1.75),
            ("R_0603", 0.6),
            ("C_0603", 0.9),
            ("PinHeader_1x04_P2.54mm", 3.0),
        ] {
            let board = board(name, side, height);
            let (found, note) = chosen(&board);
            assert!((found.height() - height).abs() < 0.001, "{name}");
            let note = note.unwrap();
            assert_eq!(note["severity"], "Info");
            assert!(note["message"]
                .as_str()
                .unwrap()
                .contains("file's own body"));
            let frame = part_frame(&board.components[0], 1.6);
            let [[_, _, _, _], [_, _, _, _], [_, _, sign, plane]] = frame;
            let want = if side == Side::Top {
                1.6 + height
            } else {
                -height
            };
            assert!((plane + sign * found.height() - want).abs() < 0.001);
        }
    }
}

#[test]
fn no_height_and_an_equal_height_keep_geometry_and_notes_unchanged() {
    let mut board = board("R_0603", Side::Top, 0.45);
    let original = Recognizer::new(&board)
        .recognize(&board.components[0])
        .unwrap();
    let (found, note) = chosen(&board);
    assert_eq!(found, original);
    assert!(note.is_none());
    // The rounding of a file in mils is no other height.
    let (found, note) = chosen(&self::board("R_0603", Side::Top, 0.449_99));
    assert_eq!(found, original);
    assert!(note.is_none());
    board.components[0].models.clear();
    let (found, note, _) =
        standard_body(&Recognizer::new(&board), &board.components[0], false).unwrap();
    assert_eq!(found, original);
    assert!(note.is_none());
}

#[test]
fn a_small_standoff_is_included_in_the_top_height_once() {
    let mut board = board("SOIC-8", Side::Bottom, 1.65);
    if let ModelSource::Extruded { standoff, .. } = &mut board.components[0].models[0].source {
        *standoff = 0.1;
    }
    board.components[0].models[0].offset[2] = 0.1;
    let (found, note) = chosen(&board);
    assert!((found.height() - 1.75).abs() < 0.001);
    assert!(note.unwrap()["message"]
        .as_str()
        .unwrap()
        .contains("standoff"));
}

#[test]
fn ambiguous_absurd_and_unusable_heights_keep_the_standard_with_a_reason() {
    for side in [Side::Top, Side::Bottom] {
        for case in [
            "two blocks",
            "absurd",
            "below leads",
            "wrong side",
            "floating",
            "beside",
            "tilted",
            "not rectangle",
        ] {
            let mut board = board("SOIC-8", side, 1.75);
            let p = &mut board.components[0];
            match case {
                "two blocks" => p.models.push(p.models[0].clone()),
                "absurd" | "below leads" => {
                    if let ModelSource::Extruded { height, .. } = &mut p.models[0].source {
                        *height = if case == "absurd" { 10000.0 } else { 0.01 };
                    }
                }
                "wrong side" => p.models[0].offset[2] = -2.0,
                "floating" => p.models[0].offset[2] = 0.501,
                "beside" => p.models[0].offset[0] = 20.0,
                "tilted" => p.models[0].rotation_deg[0] = 45.0,
                _ => p.models[0].rotation_deg[2] = 45.0,
            }
            let original = Recognizer::new(&board)
                .recognize(&board.components[0])
                .unwrap();
            let (found, note) = chosen(&board);
            assert_eq!(found, original, "{case}");
            let note = note.unwrap();
            assert_eq!(note["severity"], "Degraded", "{case}");
            assert!(
                note["message"].as_str().unwrap().contains("was not used"),
                "{case}"
            );
        }
    }
}

#[test]
fn an_explicit_placement_height_keeps_its_existing_note_and_precedence() {
    let mut board = board("SOIC-8", Side::Top, 1.75);
    board.components[0].height = Some(2.0);
    let (found, note) = chosen(&board);
    assert!((found.height() - 2.0).abs() < 0.001);
    assert!(note.unwrap()["message"].as_str().unwrap().contains(".CHgt"));
}

#[test]
fn an_embedded_or_resolved_linked_model_wins_over_a_stated_height() {
    for (id, source) in [("body", "embedded"), ("linked:user:body", "user")] {
        let mut board = board("SOIC-8", Side::Top, 1.75);
        let p = &mut board.components[0];
        p.height = Some(2.0);
        // Resolved links use embedded bytes and keep their source in the id.
        p.models[0].source = ModelSource::Embedded { id: id.into() };
        let embedded = vec![board_model::EmbeddedModel {
            id: id.into(),
            name: "body.step".into(),
            step: board_step::prism(&rectangle(2.0, 2.0), 0.0, 2.2, "body")
                .unwrap()
                .text
                .into_bytes(),
        }];
        let recognizer = Recognizer::new(&board);
        let placed = crate::package::components_with(
            &board.components,
            &embedded,
            1.6,
            &[],
            Some((&recognizer, crate::package::Bodies::Standard)),
        );
        assert_eq!(placed.parts.len(), 1);
        assert_eq!(placed.parts[0]["model_source"], source);
    }
}

#[test]
fn a_standard_with_separate_pieces_keeps_them_when_resizing_is_refused() {
    let board = board("R_0603", Side::Top, 0.6);
    let mut found = Recognizer::new(&board)
        .recognize(&board.components[0])
        .unwrap();
    found.extras.push(crate::standard::Extra {
        name: "cap",
        solids: found.body.clone(),
        look: found.body_look,
        motion: Some(crate::standard::moving::Motion {
            kind: "linear",
            axis: [0.0, 0.0, 1.0],
            through: [0.0, 0.0, 0.45],
            travel: None,
            typical: true,
        }),
    });
    let (kept, note) = sized(&board.components[0], found.clone());
    assert_eq!(kept, found);
    assert!(note.unwrap()["message"]
        .as_str()
        .unwrap()
        .contains("several pieces"));
}
