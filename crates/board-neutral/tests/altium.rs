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
            // Text on copper has rules of its own: see `copper_text.rs`.
            let on_copper = |t: &board_model::Text| {
                source.board.layers[t.layer].kind == board_model::LayerKind::Copper
            };
            let texts = source.board.texts.iter().enumerate();
            let kept: Vec<_> = texts.filter(|(_, t)| !on_copper(t)).collect();
            assert_eq!(out.texts.len(), kept.len());
            for (i, text) in kept {
                let converted = &out.texts[&format!("text-{i}")];
                assert_eq!(converted.text, text.content);
                near(converted.rotation, text.rotation_deg);
                // A TrueType font's size is its em, estimated here, where no font file is given.
                // A one-line text placed by its baseline gets its bottom edge 0.17 KiCad sizes
                // under it.
                let truetype = matches!(&text.font, board_model::TextFont::TrueType { name, .. }
                    if !name.trim().is_empty());
                let size = text.height * if truetype { 0.819 } else { 1.0 };
                near(converted.size, size);
                let baseline = text.anchor.vertical == board_model::VerticalAnchor::Baseline
                    && !text.content.contains('\n');
                let down = if truetype && baseline {
                    0.17 * size / (1.4 * 358.0 / 358.25)
                } else {
                    0.0
                };
                let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
                near(converted.position.x, text.at.x + down * sin);
                near(converted.position.y, text.at.y - down * cos);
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
fn a_track_on_a_layer_that_does_not_exist_is_left_out_with_a_note() {
    let mut source = read("one-track.PcbDoc");
    source.board.layers.clear();
    // The sheets of the stack point at layers too.
    source.board.strata.clear();
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    assert!(doc.boards["board"].routes.is_empty());
    let note = doc
        .notes
        .iter()
        .find(|n| {
            let on_a_route = |p: &String| p.starts_with("/boards/board/routes/copper-");
            n.field_paths.iter().any(on_a_route)
        })
        .unwrap();
    assert_eq!(note.code, "target.feature_dropped");
    assert!(note.message.contains("ref.missing"), "{}", note.message);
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
        // README.txt, R0603-TEST: pad 1 is centered at (-0.8, 0) and pad 2 at (0.8, 0).
        for (number, x) in [("1", -0.8), ("2", 0.8)] {
            let named: Vec<_> = fp
                .pads
                .values()
                .filter(|p| p.number.as_deref() == Some(number))
                .collect();
            assert_eq!(named.len(), 1, "{name}: pad {number}");
            near(named[0].position.x, x);
        }
        for p in fp.pads.values() {
            near(p.position.x.abs(), 0.8);
            near(p.position.y, 0.0);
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

/// The source layer names a via joins, top to bottom.
fn span_names(board: &dutchman_board_model::Board, via: &dutchman_board_model::Via) -> [String; 2] {
    let span = via.span.as_ref().unwrap();
    [&span.start, &span.end].map(|id| board.layers[id].name.clone().unwrap())
}

#[test]
fn via_spans_and_types_follow_the_stack() {
    use dutchman_board_model::{DrillSpan, Side, ViaType};
    // README.txt, vias-blind-buried: x, the two layers of the span, and how many it passes.
    let source = read("vias-blind-buried.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    let names: Vec<_> = {
        let stack = board.stackup.as_ref().unwrap();
        let copper = (stack.strata.iter())
            .filter_map(|s| s.layer.as_ref())
            .filter(|id| board.layers[*id].kind == dutchman_board_model::LayerKind::Copper);
        copper
            .map(|id| board.layers[id].name.clone().unwrap())
            .collect()
    };
    assert_eq!(names.len(), 4);
    for (x, y, from, to, kind) in [
        (10.0, 25.0, 0, 1, ViaType::Blind),
        (20.0, 25.0, 2, 3, ViaType::Blind),
        (30.0, 25.0, 1, 2, ViaType::Buried),
        (40.0, 25.0, 0, 2, ViaType::Blind),
        (30.0, 15.0, 0, 3, ViaType::Through),
    ] {
        let via = board
            .vias
            .values()
            .find(|v| (v.position.x - x).abs() <= 0.001 && (v.position.y - y).abs() <= 0.001)
            .unwrap();
        assert_eq!(via.via_type, kind, "via at {x}");
        assert_eq!(
            span_names(board, via),
            [names[from].clone(), names[to].clone()]
        );
        assert_eq!(via.padstack.layers.len(), to - from + 1, "via at {x}");
        assert_eq!(
            via.drills[0].span == DrillSpan::Through,
            kind == ViaType::Through
        );
    }
    // Planes count as inner copper, and the layer that stands for all copper is not a stratum.
    let source = read("four-layer-planes.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    let on = |side: Side| {
        board
            .layers
            .values()
            .filter(|l| l.kind == dutchman_board_model::LayerKind::Copper && l.side == side)
            .count()
    };
    assert_eq!(on(Side::Internal), 2);
    assert_eq!(on(Side::None), 1);
    for via in board.vias.values() {
        assert_eq!(via.via_type, ViaType::Through);
        assert_eq!(via.padstack.layers.len(), 4);
    }
}

#[test]
fn a_pad_carries_its_own_turn() {
    // README.txt, one-rotated-pad: (25, 15), 2 by 1, turned 30 degrees.
    let source = read("one-rotated-pad.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    let pad = board
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .next()
        .unwrap();
    near(pad.rotation, 30.0);
    for shape in pad.padstack.layers.values() {
        let dutchman_board_model::LayerShape::Shape {
            shape: dutchman_board_model::Shape::Rectangle { width, height },
            rotation,
            ..
        } = shape
        else {
            panic!("rectangle expected")
        };
        near(*rotation, 0.0);
        near(*width, 2.0);
        near(*height, 1.0);
    }
}

#[test]
fn bottom_side_footprints_are_described_from_the_top() {
    use dutchman_board_model::Side;
    let source = read("one-bottom-resistor.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    let part = board.components.values().next().unwrap();
    assert_eq!(part.placement.side, Side::Bottom);
    for pad in board.footprints[&part.footprint].pads.values() {
        for id in pad.padstack.layers.keys() {
            assert_eq!(board.layers[id].side, Side::Top);
        }
    }
    // A free pad on the bottom face gets a carrier on that face, so its place still holds.
    let mut source = read("one-rotated-pad.PcbDoc");
    let bottom = source
        .board
        .layers
        .iter()
        .position(|l| {
            l.kind == board_model::LayerKind::Copper && l.side == Some(board_model::Side::Bottom)
        })
        .unwrap();
    let board_model::CopperItem::Pad { layer, .. } = &mut source.board.copper[0] else {
        panic!("pad expected")
    };
    *layer = bottom;
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    let carrier = board.components.values().next().unwrap();
    assert_eq!(carrier.placement.side, Side::Bottom);
    let pad = board.footprints[&carrier.footprint]
        .pads
        .values()
        .next()
        .unwrap();
    near(pad.position.x, 25.0);
    near(pad.position.y, -15.0);
    near(pad.rotation, -30.0);
    for id in pad.padstack.layers.keys() {
        assert_eq!(board.layers[id].side, Side::Top);
    }
}

/// `all-features` clears vias that lie close together, such as (10.9, 17) and (10.6, 18), 1.316
/// across each. In the neutral document those holes are one, and each plane is one region.
#[test]
fn touching_plane_clearances_arrive_as_one_hole() {
    let source = read("all-features.PcbDoc");
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let board = &doc.boards["board"];
    for (name, net) in [("Layer 1", "net-GND"), ("Layer 2", "net-+3V3")] {
        let (id, layer) = board
            .layers
            .iter()
            .find(|(_, l)| l.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(layer.side, dutchman_board_model::Side::Internal);
        let planes: Vec<_> = board
            .copper_regions
            .values()
            .filter(|r| &r.layer == id)
            .collect();
        let [plane] = planes.as_slice() else {
            panic!("{name}: {} regions", planes.len())
        };
        assert_eq!(
            plane.net,
            dutchman_board_model::NetRef::Net { id: net.into() }
        );
        assert_eq!(plane.regions.len(), 1, "{name}");
        let near_center = |c: &dutchman_board_model::CurveUse, x: f64, y: f64| match c.curve {
            dutchman_board_model::Curve::Arc { center, radius, .. } => {
                (center.x - x).abs() <= 0.001
                    && (center.y - y).abs() <= 0.001
                    && (radius - 0.658).abs() <= 0.001
            }
            _ => false,
        };
        let joined = plane.regions[0].holes.iter().filter(|hole| {
            hole.iter().any(|c| near_center(c, 10.9, 17.0))
                && hole.iter().any(|c| near_center(c, 10.6, 18.0))
        });
        assert_eq!(joined.count(), 1, "{name}");
    }
}

#[test]
fn pads_may_share_a_number_and_only_an_unknown_one_is_noted() {
    let mut source = read("one-resistor.PcbDoc");
    let numbers = |source: &board_model::ReadOutcome| {
        let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
        let mut found: Vec<_> = doc.boards["board"]
            .footprints
            .values()
            .flat_map(|f| f.pads.values())
            .map(|p| p.number.clone())
            .collect();
        found.sort();
        let noted = doc
            .notes
            .iter()
            .flat_map(|n| &n.field_paths)
            .filter(|p| p.ends_with("/number"))
            .count();
        (found, noted)
    };
    let text = |s: &str| Some(s.to_string());
    assert_eq!(numbers(&source), (vec![text("1"), text("2")], 0));
    for (value, expected) in [
        (text("5"), (vec![text("5"), text("5")], 0)),
        (None, (vec![None, None], 2)),
        (text(""), (vec![text(""), text("")], 0)),
    ] {
        for item in &mut source.board.copper {
            if let board_model::CopperItem::Pad { number, .. } = item {
                number.clone_from(&value);
            }
        }
        assert_eq!(numbers(&source), expected);
    }
}
