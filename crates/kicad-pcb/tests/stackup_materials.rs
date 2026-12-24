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
            .any(|n| n.message.contains("weights were omitted")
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
        let original = read("");
        let mut saved = read("-resaved");
        // KiCad states the mask constants on save; the originals leave them out.
        for sheet in &mut saved.strata {
            if sheet.kind == board_model::StratumKind::SolderMask {
                assert_eq!(sheet.dielectric_constant.take(), Some(3.3), "{name}");
                assert_eq!(sheet.loss_tangent.take(), Some(0.0), "{name}");
            }
        }
        assert_eq!(saved.strata.len(), original.strata.len(), "{name}");
        // KiCad populates unused editor layers on save. Every original layer and all
        // geometry must remain; additional entries must be non-copper and unpositioned.
        saved.layers.retain(|layer| {
            if original.layers.iter().any(|l| l.name == layer.name) {
                true
            } else {
                assert_ne!(layer.kind, board_model::LayerKind::Copper);
                assert!(layer.position.is_none());
                false
            }
        });
        // The saved file says of each track that it has no net; the original version gives a net
        // number whose meaning no board of ours shows.
        assert!(saved.nets_stated && !original.nets_stated, "{name}");
        saved.nets_stated = false;
        // The originals mark castellated pads; the files KiCad 10 saved from them do not.
        assert!(
            original.fabrication.castellated_pads && !saved.fabrication.castellated_pads,
            "{name}"
        );
        saved.fabrication.castellated_pads = true;
        assert_eq!(saved, original, "{name}");
    }
}

fn inline(stack: &str) -> board_model::ReadOutcome {
    kicad_pcb::KiCad
        .read(format!("(kicad_pcb (version 20260206) (setup (stackup {stack})))").as_bytes())
        .unwrap()
}

#[test]
fn sublayer_uses_thickness_and_validates_electrical_values() {
    let o = inline(
        r#"(layer "dielectric 1" (thickness 0.2) addsublayer (thickness 0.1) (material "FR4") (epsilon_r NaN) (loss_tangent 2))"#,
    );
    assert!((o.board.stack.unwrap().body_top - 0.3).abs() < 0.001);
    for field in ["epsilon_r", "loss_tangent"] {
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.contains(field)));
    }
    assert!(!o
        .notes
        .iter()
        .any(|n| n.message.contains("addsublayer") || n.message.contains("(thickness 0.1)")));
}

#[test]
fn a_sublayer_written_as_a_list_is_left_out_as_kicad_does() {
    let o = inline(
        r#"(layer "dielectric 1" (thickness 0.2) (addsublayer (thickness 0.1) (material "FR4")))"#,
    );
    assert!((o.board.stack.unwrap().body_top - 0.2).abs() < 0.001);
    assert!(o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains("written as a list")));
}

#[test]
fn thickness_lock_drops_only_the_lock() {
    let o = inline(r#"(layer "dielectric 1" (thickness 0.2 locked))"#);
    assert!((o.board.stack.unwrap().body_top - 0.2).abs() < 0.001);
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("lock") && n.message.contains("locked")));
    assert!(!o.notes.iter().any(|n| n.message.contains("(thickness")));
}

#[test]
fn nameless_layer_retains_its_first_field() {
    let o = inline(r#"(layer (type "core") (material "FR4"))"#);
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("(type \"core\")")));
    assert!(o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains("without a name")));
}

#[test]
fn malformed_and_repeated_appearance_fields_are_not_silent() {
    for finish in [
        r#"(copper_finish)"#,
        r#"(copper_finish "")"#,
        r#"(copper_finish (x))"#,
        r#"(copper_finish "ENIG") (copper_finish "OSP")"#,
    ] {
        let o = inline(finish);
        assert!(o.notes.iter().any(
            |n| n.message.contains("unused appearance") && n.message.contains("copper_finish")
        ));
    }
    for layer in ["F.Mask", "B.Mask", "F.SilkS", "B.SilkS"] {
        for fields in [
            format!(r#"(layer "{layer}" (color "Red") (color "Blue"))"#),
            format!(r#"(layer "{layer}" (color "Red")) (layer "{layer}" (color "Blue"))"#),
        ] {
            let o = inline(&fields);
            assert!(o
                .notes
                .iter()
                .any(|n| n.message.contains("unused appearance") && n.message.contains("Blue")));
        }
    }
}

#[test]
fn electrical_values_obey_physical_ranges() {
    for field in ["(epsilon_r 0)", "(epsilon_r 0.5)", "(loss_tangent 5)"] {
        let o = inline(&format!(r#"(layer "dielectric 1" {field})"#));
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.contains(field)));
    }
}

#[test]
fn hex_alpha_finish_dielectric_color_and_copper_only_stack() {
    let o = inline(
        r##"(layer F.Cu (thickness 0.07)) (layer B.Cu (thickness 0.07))
        (layer F.Mask (color "#ff000080")) (layer B.Mask (color "#0000ff"))
        (layer F.SilkS (color "#ffffff80")) (layer "dielectric 1" (color "Brown"))
        (copper_finish "HAL lead-free")"##,
    );
    let a = o.board.appearance;
    assert_eq!(a.top_solder_mask.unwrap().opacity, Some(128.0 / 255.0));
    assert_eq!(a.bottom_solder_mask.unwrap().b, 231);
    assert_eq!(a.top_silkscreen.unwrap().opacity, Some(128.0 / 255.0));
    assert_eq!(a.top_finish.unwrap().process, "HASL");
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("(color \"Brown\")")));
    let copper = inline("(layer F.Cu (thickness 0.07)) (layer B.Cu (thickness 0.07))");
    assert!((copper.board.stack.unwrap().body_top - 1.51).abs() < 0.001);
    assert!(copper
        .notes
        .iter()
        .any(|n| n.message.contains("no dielectric")));
}

#[test]
fn resaved_kicad10_stackups_have_grouped_info_and_no_warnings() {
    for name in [
        "stackup-4layer-0p8",
        "stackup-6layer-0p8",
        "stackup-4layer-2p4",
        "stackup-6layer-2p4",
        "k10-all-features",
    ] {
        let suffix = if name.starts_with("stackup") {
            "-resaved"
        } else {
            ""
        };
        let o = kicad_pcb::KiCad
            .read(
                &std::fs::read(format!(
                    "{}/tests/boards/{name}{suffix}.kicad_pcb",
                    env!("CARGO_MANIFEST_DIR")
                ))
                .unwrap(),
            )
            .unwrap();
        let notes: Vec<_> = o
            .notes
            .iter()
            .filter(|n| n.message.contains("stack-up"))
            .collect();
        assert!(
            notes.iter().all(|n| n.severity != Severity::Warning),
            "{name}: {notes:?}"
        );
        assert!(notes.len() <= 3, "{name}: {notes:?}");
        assert!(notes
            .iter()
            .any(|n| n.message.contains("stack-up field(s)")));
    }
}

#[test]
fn excluded_silk_thickness_is_reported_in_one_group() {
    let o = inline(
        r#"(layer "dielectric 1" (thickness 0.8)) (layer "F.SilkS" (thickness 0.012)) (layer "B.SilkS" (thickness 0.012))"#,
    );
    assert!((o.board.thickness.unwrap() - 0.8).abs() < 0.001);
    let notes: Vec<_> = o
        .notes
        .iter()
        .filter(|n| n.message.contains("(thickness 0.012)"))
        .collect();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].message.starts_with("2 stack-up field(s)"));
    assert!(!o.notes.iter().any(|n| n.message.contains("nonphysical")));
}
