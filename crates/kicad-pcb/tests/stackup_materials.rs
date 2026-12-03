//! First-principles checks against the inputs recorded in each CC0 probe's README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{InputFormat, Severity};

#[test]
fn unusual_stacks_preserve_geometry_appearance_and_unused_fabrication_values() {
    for (name, thickness, dielectrics) in [
        ("stackup-4layer-0p8", 0.8, vec![0.1, 0.2, 0.2]),
        ("stackup-6layer-0p8", 0.8, vec![0.04, 0.06, 0.08, 0.1, 0.08]),
        ("stackup-4layer-2p4", 2.4, vec![0.3, 1.3, 0.5]),
        (
            "stackup-6layer-2p4",
            2.4,
            vec![0.12, 0.34, 0.56, 0.66, 0.28],
        ),
    ] {
        let bytes = std::fs::read(format!(
            "{}/tests/boards/{name}.kicad_pcb",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let o = kicad_pcb::KiCad.read(&bytes).unwrap();
        let s = o.board.stack.as_ref().unwrap();
        let body = thickness - 0.16; // Exclude two 0.070 copper faces and two 0.010 mask coats.
        assert!((s.body_top - body).abs() < 0.001);
        assert!((o.board.thickness.unwrap() - thickness).abs() < 0.001);
        assert_eq!(s.copper, [0.07; 2]);
        assert_eq!(s.mask, [0.01; 2]);
        let mut depth = -0.07;
        for i in 0..=dielectrics.len() {
            let layer = if i == 0 {
                "F.Cu".to_string()
            } else if i == dielectrics.len() {
                "B.Cu".to_string()
            } else {
                format!("In{i}.Cu")
            };
            let p = o
                .board
                .layers
                .iter()
                .find(|l| l.name == layer)
                .unwrap()
                .position
                .unwrap();
            assert!((p.depth - depth).abs() < 0.001, "{name}: {layer}");
            assert!((p.thickness - 0.07).abs() < 0.001);
            if let Some(d) = dielectrics.get(i) {
                depth += 0.07 + d;
            }
        }
        let a = &o.board.appearance;
        assert_eq!(a.top_solder_mask.unwrap().r, 0xc6);
        assert_eq!(a.bottom_solder_mask.unwrap().b, 0xbd);
        assert_eq!(a.top_silkscreen.unwrap().r, 0xfb);
        assert_eq!(a.bottom_silkscreen.unwrap().r, 0xe2);
        assert_eq!(a.top_finish.as_ref().unwrap().process, "ENIG");
        assert_eq!(a.bottom_finish, a.top_finish);
        for text in [
            "(material \"FR4\")",
            "(epsilon_r 4.2)",
            "(loss_tangent 0.018)",
            "(type \"core\")",
            "(type \"prepreg\")",
            "(material \"LPI\")",
            "(material \"Epoxy\")",
            "(thickness 0.012)",
            "(dielectric_constraints yes)",
            "(edge_plating yes)",
            "(castellated_pads yes)",
            "(edge_connector bevelled)",
        ] {
            assert!(
                o.notes.iter().any(|n| n.severity == Severity::Info
                    && n.message.contains(text)
                    && n.message.contains("not used")),
                "{name}: {text}"
            );
        }
        assert!(!o
            .notes
            .iter()
            .any(|n| n.message.contains("weights were not read")
                || n.message.contains("assumed")
                || n.severity == Severity::Warning));
    }
}

#[test]
fn invalid_electrical_values_and_unknown_fields_are_reported() {
    let o = kicad_pcb::KiCad
        .read(
            br#"(kicad_pcb (version 20241229) (setup (stackup
      (layer "dielectric 1" (epsilon_r NaN) (loss_tangent -1) (material "Custom"))
      (future_property "retained"))))"#,
        )
        .unwrap();
    for text in ["epsilon_r", "loss_tangent"] {
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.contains(text)));
    }
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("future_property") && n.message.contains("retained")));
}

/// Saving may reorder tracks, but must preserve every neutral-model field.
#[test]
#[ignore = "Requires the four KiCad 10.0.8 re-saves after STEP measurement"]
fn resaved_stacks_match_original_probes() {
    for name in [
        "stackup-4layer-0p8",
        "stackup-6layer-0p8",
        "stackup-4layer-2p4",
        "stackup-6layer-2p4",
    ] {
        let read = |suffix: &str| {
            let path = format!(
                "{}/tests/boards/{name}{suffix}.kicad_pcb",
                env!("CARGO_MANIFEST_DIR")
            );
            let mut board = kicad_pcb::KiCad
                .read(&std::fs::read(path).unwrap())
                .unwrap()
                .board;
            board.copper.sort_by_key(|item| format!("{item:?}"));
            board
        };
        assert_eq!(read("-resaved"), read(""), "{name}");
    }
}
