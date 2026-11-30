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
                models_hidden: false,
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
