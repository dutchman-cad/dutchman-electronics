//! We test physical planes through the complete package writer using our own inline CC0 board.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[cfg(feature = "kicad")]
#[test]
fn explicit_stack_moves_copper_mask_and_both_parts() {
    use board_model::InputFormat;
    use dutchman_electronics::{overlay, package};
    let text = r#"(kicad_pcb (version 20241229) (general (thickness 1.625))
    (layers (0 F.Cu signal) (2 B.Cu signal) (1 F.Mask user) (3 B.Mask user) (25 Edge.Cuts user))
    (setup (stackup (layer F.Mask (thickness 0.01)) (layer F.Cu (thickness 0.07))
    (layer "dielectric 1" (thickness 1.5)) (layer B.Cu (thickness 0.035)) (layer B.Mask (thickness 0.01))))
    (gr_rect (start 0 0) (end 10 5) (stroke (width 0.1)) (fill no) (layer Edge.Cuts))
    (segment (start 1 1) (end 4 1) (width 0.5) (layer F.Cu))
    (segment (start 1 2) (end 4 2) (width 0.5) (layer B.Cu)))"#;
    for mask in [overlay::Mask::Conformal, overlay::Mask::Flat] {
        let mut outcome = kicad_pcb::KiCad.read(text.as_bytes()).unwrap();
        for (name, side) in [
            ("R1", board_model::Side::Top),
            ("R2", board_model::Side::Bottom),
        ] {
            outcome.board.components.push(board_model::Placement {
                designator: name.into(),
                footprint: String::new(),
                source_kind: String::new(),
                at: board_model::Point::default(),
                rotation_deg: 0.0,
                side,
                comment: String::new(),
                fitted: true,
                height: None,
                models_hidden: false,
                footprint_library: None,
                hidden_models: Vec::new(),
                models: vec![board_model::ModelRef {
                    name: String::new(),
                    source: board_model::ModelSource::Sphere {
                        center: board_model::Point::default(),
                        z: 0.0,
                        radius: 0.1,
                    },
                    offset: [0.0; 3],
                    rotation_deg: [0.0; 3],
                    color: None,
                    scale: [1.0; 3],
                    opacity: None,
                }],
                properties: Default::default(),
            });
        }
        // We check component planes through packaging, and both mask modes directly below.
        let p = package::build_outcome(
            outcome,
            &kicad_pcb::KiCad,
            "stack",
            overlay::Copper::All,
            package::Bodies::default(),
            package::Accept { laminate: true },
        )
        .unwrap();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.001, "{a} != {b}");
        let overlays = p.manifest["overlays"].as_array().unwrap();
        for (name, z, t) in [("Copper top", 1.5, 0.07), ("Copper bottom", 0.0, 0.035)] {
            let o = overlays.iter().find(|o| o["name"] == name).unwrap();
            near(o["z"].as_f64().unwrap(), z);
            near(o["thickness"].as_f64().unwrap(), t);
        }
        for (name, z) in [("Solder mask top", 1.585), ("Solder mask bottom", -0.05)] {
            let o = overlays.iter().find(|o| o["name"] == name).unwrap();
            near(o["z"].as_f64().unwrap(), z);
            assert!(o.get("thickness").is_none());
        }
        for (name, z) in [("R1", 1.62), ("R2", -0.085)] {
            let part = p.manifest["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == name)
                .unwrap();
            near(part["transform"][2][3].as_f64().unwrap(), z);
        }
        let b = kicad_pcb::KiCad.read(text.as_bytes()).unwrap().board;
        let (os, _) =
            overlay::overlays_with_mask(&b, &[], 1.5, "Board", overlay::Copper::All, mask);
        for o in os.iter().filter(|o| o["kind"] == "mask") {
            let thickness = o["thickness"].as_f64().unwrap();
            assert!(thickness >= 0.01);
            if mask == overlay::Mask::Flat {
                near(thickness, 0.01);
            }
        }
    }
}

/// KiCad 10.0.8 STEP measurements of our CC0 probes, recorded in their READMEs.
#[cfg(feature = "kicad")]
#[test]
fn measured_stackup_body_and_copper_bands_match_step_output() {
    use board_model::{InputFormat, LayerKind};
    use dutchman_electronics::{overlay, package};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    let measurements: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("stackup-measurements.json")).unwrap())
            .unwrap();
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 0.001, "{a} != {b}");
    // Our rectangular track solids use straight edges: every extreme is a Cartesian vertex.
    let band = |bytes: &[u8]| {
        let text = std::str::from_utf8(bytes).unwrap();
        let zs: Vec<f64> = text
            .lines()
            .filter_map(|line| {
                let (_, p) = line.split_once("CARTESIAN_POINT(")?;
                let (_, xyz) = p.split_once(",(")?;
                xyz.split(')')
                    .next()?
                    .split(',')
                    .nth(2)?
                    .trim()
                    .parse()
                    .ok()
            })
            .collect();
        assert!(!zs.is_empty(), "no STEP vertices");
        (
            zs.iter().copied().fold(f64::INFINITY, f64::min),
            zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    for row in measurements.as_array().unwrap() {
        let name = row["board"].as_str().unwrap();
        for suffix in ["", "-resaved"] {
            let bytes = std::fs::read(root.join(format!("{name}{suffix}.kicad_pcb"))).unwrap();
            let o = kicad_pcb::KiCad.read(&bytes).unwrap();
            let expected: Vec<(f64, f64)> = row["copper"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| (b[0].as_f64().unwrap(), b[1].as_f64().unwrap()))
                .collect();
            let mut reader_bands: Vec<_> = o
                .board
                .layers
                .iter()
                .filter(|l| l.kind == LayerKind::Copper)
                .map(|l| {
                    let p = l.position.unwrap();
                    let z = o.board.stack.as_ref().unwrap().body_top - p.depth - p.thickness;
                    (z, z + p.thickness)
                })
                .collect();
            reader_bands.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(reader_bands.len(), expected.len());
            for (a, b) in reader_bands.iter().zip(&expected) {
                near(a.0, b.0);
                near(a.1, b.1);
            }
            let pkg = package::build_outcome(
                o,
                &kicad_pcb::KiCad,
                name,
                overlay::Copper::All,
                package::Bodies::default(),
                package::Accept { laminate: true },
            )
            .unwrap();
            let body = pkg.files.iter().find(|(n, _)| n == "board.step").unwrap();
            let actual = band(&body.1);
            near(actual.0, row["body"][2].as_f64().unwrap());
            near(actual.1, row["body"][5].as_f64().unwrap());
            let mut written = Vec::new();
            for overlay in pkg.manifest["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| {
                    o["name"].as_str().unwrap().starts_with("Copper ")
                        && !o["name"].as_str().unwrap().starts_with("Copper pads ")
                })
            {
                // Copper is packaged as planar areas with Z and extrusion thickness.
                // The loader extrudes these areas; only the substrate is a STEP file.
                let z = overlay["z"].as_f64().unwrap();
                let t = overlay["thickness"].as_f64().unwrap();
                written.push(if overlay["side"] == "bottom" {
                    (z - t, z)
                } else {
                    (z, z + t)
                });
            }
            written.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(written.len(), expected.len(), "{name}{suffix}");
            for (a, b) in written.iter().zip(expected) {
                near(a.0, b.0);
                near(a.1, b.1);
            }
        }
    }
}
