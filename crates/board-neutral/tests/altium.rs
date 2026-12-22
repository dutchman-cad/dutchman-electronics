//! Adapter checks against the original CC0 Altium boards and their README.txt numbers.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
use dutchman_board_core::Budget;
use std::path::Path;

fn read(name: &str) -> board_model::ReadOutcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(root.join(name)).unwrap())
        .unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 0.001, "{a} != {b}");
}
#[test]
fn known_outline_and_track_numbers_and_deterministic_bytes() {
    let source = read("one-track.PcbDoc");
    let a = board_neutral::convert(&source.board, &source.notes).unwrap();
    let b = board_neutral::convert(&source.board, &source.notes).unwrap();
    assert_eq!(
        dutchman_board_format_neutral::encode(&a, &Budget::default())
            .unwrap()
            .bytes,
        dutchman_board_format_neutral::encode(&b, &Budget::default())
            .unwrap()
            .bytes
    );
    let board = &a.boards["board"];
    near(
        board.stackup.as_ref().unwrap().nominal_thickness.unwrap(),
        1.6,
    );
    let points = dutchman_board_model::sample_path(&board.boundary[0].outer, 32);
    near(
        points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max),
        50.0,
    );
    near(
        points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max),
        30.0,
    );
    assert_eq!(board.routes.len(), 1);
    let route = board.routes.values().next().unwrap();
    let (start, end) = route.path[0].endpoints().unwrap();
    near(start.x, 10.0);
    near(start.y, 15.0);
    near(end.x, 20.0);
    near(end.y, 15.0);
    let dutchman_board_model::Width::Fixed { width } = route.width else {
        panic!("{:?}", route.width)
    };
    near(width, 0.5);
}
/// all-features, pad TMB at (12, 21): top round 1.4, middle round 1.0 on both inner layers, bottom
/// rectangle 2.0 x 1.2.
#[test]
fn a_pads_middle_is_its_shape_on_the_inner_layers() {
    let source = read("all-features.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let pad = doc.boards["board"]
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .find(|p| (p.position.x - 12.0).abs() <= 0.001 && (p.position.y - 21.0).abs() <= 0.001)
        .unwrap();
    assert_eq!(pad.padstack.layers.len(), 4);
    let on = |name: &str| {
        let i = source
            .board
            .layers
            .iter()
            .position(|l| l.name == name)
            .unwrap();
        let dutchman_board_model::LayerShape::Shape { shape, .. } =
            &pad.padstack.layers[&format!("layer-{i}")]
        else {
            panic!("no copper on {name}")
        };
        shape
    };
    let dutchman_board_model::Shape::Circle { diameter } = on("Top Layer") else {
        panic!("circle expected on top")
    };
    near(*diameter, 1.4);
    for name in ["Layer 1", "Layer 2"] {
        let dutchman_board_model::Shape::Custom { operations } = on(name) else {
            panic!("custom shape expected on {name}")
        };
        assert_eq!(operations.len(), 1);
        for p in dutchman_board_model::sample_path(&operations[0].region.outer, 32) {
            near(p.x.hypot(p.y), 0.5);
        }
    }
    let dutchman_board_model::Shape::Rectangle { width, height } = on("Bottom Layer") else {
        panic!("rectangle expected on the bottom")
    };
    near(*width, 2.0);
    near(*height, 1.2);
}
fn visit(dir: &Path) {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            visit(&p);
        } else if p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("PcbDoc"))
        {
            let source = altium_pcbdoc::Altium
                .read(&std::fs::read(&p).unwrap())
                .unwrap();
            let doc = board_neutral::convert(&source.board, &source.notes)
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert!(dutchman_board_model::validate(&doc, &Budget::default())
                .unwrap()
                .is_empty());
            let out = &doc.boards["board"];
            assert_eq!(
                out.footprints.values().map(|f| f.pads.len()).sum::<usize>(),
                source
                    .board
                    .copper
                    .iter()
                    .filter(|c| matches!(
                        c,
                        board_model::CopperItem::Pad { .. }
                            | board_model::CopperItem::PolygonPad { .. }
                    ))
                    .count()
            );
            assert_eq!(out.texts.len(), source.board.texts.len());
            for (i, text) in source.board.texts.iter().enumerate() {
                let converted = &out.texts[&format!("text-{i}")];
                assert_eq!(converted.text, text.content);
                near(converted.position.x, text.at.x);
                near(converted.position.y, text.at.y);
                near(converted.rotation, text.rotation_deg);
                near(converted.size, text.height);
            }
            assert_eq!(
                out.routes.len(),
                source
                    .board
                    .copper
                    .iter()
                    .filter(|c| matches!(
                        c,
                        board_model::CopperItem::Track { .. }
                            | board_model::CopperItem::TrackArc { .. }
                    ))
                    .count()
            );
            assert_eq!(
                out.vias.len(),
                source
                    .board
                    .copper
                    .iter()
                    .filter(|c| matches!(c, board_model::CopperItem::Via { .. }))
                    .count()
            );
        }
    }
}
#[test]
fn every_altium_board_converts_and_validates() {
    visit(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards"));
}
#[test]
fn invalid_references_return_an_error() {
    let mut source = read("one-track.PcbDoc");
    source.board.layers.clear();
    assert!(board_neutral::convert(&source.board, &source.notes).is_err());
}
#[test]
fn decode_notes_remain_separate_from_encode_losses() {
    let source = read("one-track.PcbDoc");
    let notes = vec![board_model::Note {
        severity: board_model::Severity::Warning,
        message: "Source diagnostic".into(),
    }];
    let doc = board_neutral::convert(&source.board, &notes).unwrap();
    assert!(
        doc.notes
            .iter()
            .any(|n| n.stage == dutchman_board_core::Stage::Decode
                && n.message == "Source diagnostic")
    );
}

#[test]
fn known_via_numbers() {
    let source = read("one-via.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    assert_eq!(board.vias.len(), 1);
    let via = board.vias.values().next().unwrap();
    near(via.position.x, 25.0);
    near(via.position.y, 15.0);
    let dutchman_board_model::DrillProfile::Round { diameter } = via.drills[0].profile else {
        panic!("{:?}", via.drills[0].profile)
    };
    near(diameter, 0.5);
    assert!(via.span.is_some());
    for shape in via.padstack.layers.values() {
        let dutchman_board_model::LayerShape::Shape {
            shape: dutchman_board_model::Shape::Circle { diameter },
            ..
        } = shape
        else {
            panic!("expected circular copper");
        };
        near(*diameter, 1.0);
    }
}

#[test]
fn pad_geometry_and_component_ownership_keep_readme_measurements() {
    for name in [
        "one-resistor.PcbDoc",
        "one-rotated-resistor.PcbDoc",
        "one-bottom-resistor.PcbDoc",
    ] {
        let source = read(name);
        let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
        let board = &doc.boards["board"];
        let c = board
            .components
            .values()
            .find(|c| c.designator == "R1")
            .unwrap();
        let fp = &board.footprints[&c.footprint];
        assert_eq!(fp.pads.len(), 2);
        for p in fp.pads.values() {
            near(p.position.x.abs(), 0.8);
            near(p.position.y, 0.0);
            assert!(p.number.is_none());
            for l in p.padstack.layers.values() {
                let dutchman_board_model::LayerShape::Shape {
                    shape: dutchman_board_model::Shape::Rectangle { width, height },
                    ..
                } = l
                else {
                    panic!("rectangle expected")
                };
                near(*width, 0.8);
                near(*height, 1.0);
            }
        }
    }
    let source = read("one-plated-pad.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    let p = board
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .next()
        .unwrap();
    near(p.position.x, 25.0);
    near(p.position.y, 15.0);
    assert_eq!(p.drills.len(), 1);
    let dutchman_board_model::DrillProfile::Round { diameter } = p.drills[0].profile else {
        panic!("round hole expected")
    };
    near(diameter, 1.0);
    for l in p.padstack.layers.values() {
        let dutchman_board_model::LayerShape::Shape {
            shape: dutchman_board_model::Shape::Circle { diameter },
            ..
        } = l
        else {
            panic!("circle expected")
        };
        near(*diameter, 2.0);
    }
}
