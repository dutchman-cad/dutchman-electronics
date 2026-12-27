#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use super::super::{part_frame, standard_parts, Bodies, Placed, Recognizer, Standard};
use super::*;
use board_model::{Board, CopperItem, PadShape, Placement, Point, Side};
use std::collections::{BTreeMap, BTreeSet};

fn placement(name: &str, side: Side, angle: f64) -> Placement {
    Placement {
        designator: "SW1".into(),
        footprint: name.into(),
        at: Point { x: 10., y: 20. },
        rotation_deg: angle,
        side,
        models: vec![],
        models_hidden: false,
        footprint_library: None,
        hidden_models: vec![],
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    }
}
fn board(p: Placement, pads: &[(f64, f64, f64)]) -> Board {
    let frame = part_frame(&p, 1.6);
    let copper = pads
        .iter()
        .map(|&(x, y, drill)| {
            let [[a, b, _, tx], [c, d, _, ty], _] = frame;
            CopperItem::Pad {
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
                size_x: drill + 0.8,
                size_y: drill + 0.8,
                rotation_deg: p.rotation_deg,
                hole: if drill > 0. {
                    Some(board_model::Hole::Round { diameter: drill })
                } else {
                    None
                },
                plated: drill > 0.,
                owner: Some(p.designator.clone()),
                tented: [None, None],
                mask_expansion: [None, None],
            }
        })
        .collect();
    Board {
        components: vec![p],
        copper,
        ..Board::default()
    }
}
fn parts(p: &Placement, found: &Standard) -> Placed {
    let mut placed = Placed::default();
    standard_parts(
        "SW1",
        (p, 1.6),
        (found, "test", None),
        &mut BTreeMap::new(),
        &mut placed,
        &mut BTreeSet::from(["SW1".into()]),
    )
    .unwrap();
    placed
}
fn near(actual: &Value, expected: [f64; 3]) {
    for (value, want) in actual.as_array().unwrap().iter().zip(expected) {
        assert!(
            (value.as_f64().unwrap() - want).abs() < 1e-9,
            "{actual} {expected:?}"
        );
    }
}

#[test]
fn moving_entries_follow_design_rotation_and_bottom_flip() {
    let slide = [(-2.5, 0., 0.8), (0., 0., 0.8), (2.5, 0., 0.8)];
    let dip = [
        (-1.27, -3.81, 0.8),
        (1.27, -3.81, 0.8),
        (-1.27, 3.81, 0.8),
        (1.27, 3.81, 0.8),
    ];
    let encoder = [
        (-6., 0., 1.8),
        (6., 0., 1.8),
        (-2.5, -7.5, 0.9),
        (0., -7.5, 0.9),
        (2.5, -7.5, 0.9),
    ];
    let button = [
        (-4., -2.2, 0.),
        (4., -2.2, 0.),
        (-4., 2.2, 0.),
        (4., 2.2, 0.),
    ];
    for (name, pads, moving) in [
        ("SW_Slide", slide.as_slice(), "lever"),
        ("SW_DIP", dip.as_slice(), "lever 1"),
        ("SW_Toggle", slide.as_slice(), "lever"),
        ("Rotary_Encoder_Vertical", encoder.as_slice(), "shaft"),
        ("SW_Tactile", button.as_slice(), "cap"),
    ] {
        // Toggle needs a wider pitch than this slide fixture.
        let pads: Vec<_> = pads
            .iter()
            .map(|&(x, y, d)| {
                if name == "SW_Toggle" {
                    (x * 1.88, y, d)
                } else {
                    (x, y, d)
                }
            })
            .collect();
        let reference = board(placement(name, Side::Top, 0.), &pads);
        let local = Recognizer::new(&reference)
            .recognize(&reference.components[0])
            .unwrap();
        let motion = local
            .extras
            .iter()
            .find(|e| e.name == moving)
            .unwrap()
            .motion
            .unwrap();
        for side in [Side::Top, Side::Bottom] {
            for angle in [0., 37., 90., 180.] {
                let board = board(placement(name, side, angle), &pads);
                let p = &board.components[0];
                let r = Recognizer::new(&board);
                let found = r.recognize(p).unwrap();
                if name != "SW_Tactile" {
                    assert!(r.recognize_over_body(p).is_none());
                }
                let placed = parts(p, &found);
                let entry = placed
                    .parts
                    .iter()
                    .find(|v| v["name"] == format!("SW1 {moving}"))
                    .unwrap();
                let frame = part_frame(p, 1.6);
                let [x, y, z] = motion.through;
                let expected = frame.map(|[a, b, c, d]| a * x + b * y + c * z + d);
                near(&entry["motion"]["through"], expected);
                let [x, y, z] = motion.axis;
                let axis = frame.map(|[a, b, c, _]| a * x + b * y + c * z);
                near(&entry["motion"]["axis"], axis);
                let length = axis.iter().map(|v| v * v).sum::<f64>().sqrt();
                assert!((length - 1.).abs() < 1e-9);
                assert_eq!(entry["motion"]["typical"], true);
                assert_eq!(entry["motion"]["kind"], motion.kind);
                assert_eq!(entry["motion"]["travel"], json!(motion.travel));
                for fixed in placed.parts.iter().filter(|v| {
                    !v["name"].as_str().unwrap().contains(moving)
                        && !v["name"].as_str().unwrap().contains("lever")
                }) {
                    assert!(fixed.get("motion").is_none());
                }
            }
        }
    }
}

#[test]
fn button_compatibility_keeps_altium_key_name_and_geometry() {
    let board = board(
        placement("SW_Tactile", Side::Top, 0.),
        &[
            (-4., -2.2, 0.),
            (4., -2.2, 0.),
            (-4., 2.2, 0.),
            (4., 2.2, 0.),
        ],
    );
    let p = &board.components[0];
    let old = Recognizer::new(&board)
        .with_legacy_buttons(true)
        .recognize(p)
        .unwrap();
    let new = Recognizer::new(&board).recognize(p).unwrap();
    assert_eq!(old.body, new.body);
    assert_eq!(old.leads, new.leads);
    assert_eq!(old.notes, new.notes);
    assert_eq!(old.extras[0].solids, new.extras[0].solids);
    assert_eq!(old.extras[0].name, "key");
    assert_eq!(new.extras[0].name, "cap");
    assert!(old.extras[0].motion.is_none());
    assert_eq!(new.extras[0].motion.unwrap().travel, Some(0.25));
    assert!(parts(p, &old)
        .parts
        .iter()
        .all(|v| v.get("motion").is_none()));
}

#[test]
fn controls_reach_the_normal_package_path_and_other_parts_stay_identical() {
    let board = board(
        placement("SW_Slide", Side::Top, 0.),
        &[(-2.5, 0., 0.8), (0., 0., 0.8), (2.5, 0., 0.8)],
    );
    let r = Recognizer::new(&board);
    let placed = super::super::components_with(
        &board.components,
        &[],
        1.6,
        &[],
        Some((&r, Bodies::Standard)),
    );
    assert!(placed
        .parts
        .iter()
        .any(|v| v["name"] == "SW1 lever" && v.get("motion").is_some()));
    let mut board = board;
    board.components[0].designator = "R1".into();
    board.components[0].footprint = "0603".into();
    board.copper.clear();
    let p = &board.components[0];
    let found = crate::standard::recognize(
        "R1",
        "0603",
        &[
            crate::standard::StdPad {
                x: -0.8,
                y: 0.,
                w: 0.9,
                h: 1.,
                through: false,
                drill: 0.,
            },
            crate::standard::StdPad {
                x: 0.8,
                y: 0.,
                w: 0.9,
                h: 1.,
                through: false,
                drill: 0.,
            },
        ],
    )
    .unwrap();
    let before = parts(p, &found);
    let after = parts(p, &crate::standard::moving::buttons(found.clone(), &[]));
    assert_eq!(before.parts, after.parts);
    assert_eq!(before.models, after.models);
}

#[test]
fn right_angle_caps_remain_separate_and_keep_the_press_axis_in_the_board_plane() {
    let pads = [
        (-2.25, 0., 0.9),
        (2.25, 0., 0.9),
        (-3.5, 2.5, 1.4),
        (3.5, 2.5, 1.4),
    ];
    for side in [Side::Top, Side::Bottom] {
        let board = board(placement("SW_Side", side, 90.), &pads);
        let p = &board.components[0];
        let found = Recognizer::new(&board).recognize(p).unwrap();
        let cap = found.extras.iter().find(|e| e.name == "cap").unwrap();
        board_step::solids(&cap.solids, "cap", "cap").unwrap();
        assert_eq!(cap.motion.unwrap().axis, [0., 1., 0.]);
        let placed = parts(p, &found);
        let entry = placed
            .parts
            .iter()
            .find(|v| v["name"] == "SW1 cap")
            .unwrap();
        near(
            &entry["motion"]["axis"],
            if side == Side::Top {
                [-1., 0., 0.]
            } else {
                [1., 0., 0.]
            },
        );
        let legacy = Recognizer::new(&board)
            .with_legacy_buttons(true)
            .recognize(p)
            .unwrap();
        assert!(legacy.extras.is_empty());
        assert_eq!(legacy.body, found.body);
    }
}
