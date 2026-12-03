//! Package colors from the observations of our own board in docs/kicad-colors.md.
#![cfg(feature = "kicad")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use dutchman_electronics::package;
use std::path::Path;

#[test]
fn red_kicad_mask_keeps_the_substrate_edge_color() {
    let bytes = br#"(kicad_pcb (version 20241229) (general (thickness 1.6))
      (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
      (setup (stackup (layer "F.Mask" (color "Red")) (layer "B.Mask" (color "Red"))))
      (gr_rect (start 0 0) (end 10 5) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts")))"#;
    let p = package::build(
        Path::new("red.kicad_pcb"),
        bytes,
        &[],
        &[],
        Default::default(),
    )
    .unwrap();
    let parts = p.manifest["parts"].as_array().unwrap();
    assert_eq!(
        parts.iter().find(|p| p["name"] == "Board").unwrap()["color"],
        "#adb393"
    );
    let masks: Vec<_> = p.manifest["overlays"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["kind"] == "mask")
        .collect();
    assert!(masks.len() >= 2);
    for mask in masks {
        assert_eq!(mask["color"], "#c64549");
    }
}

#[test]
fn kicad_finishes_select_the_packages_existing_pad_looks() {
    use dutchman_electronics::{board_model::InputFormat, colors::pad_look, kicad_pcb::KiCad};
    for (names, expected) in [
        (
            &["ENIG", "ENEPIG", "Immersion gold", "Hard gold"][..],
            "#d4af37",
        ),
        (
            &[
                "HAL SnPb",
                "HAL lead-free",
                "Immersion tin",
                "Immersion silver",
                "Immersion nickel",
            ][..],
            "#c9ccd1",
        ),
        (&["OSP", "HT_OSP", "None"][..], "#b87333"),
        (&["User defined", "Unknown finish"][..], "#d4af37"),
    ] {
        for name in names {
            let text = format!(
                r#"(kicad_pcb (version 20241229) (setup (stackup (copper_finish "{name}"))))"#
            );
            let o = KiCad.read(text.as_bytes()).unwrap();
            for finish in [
                &o.board.appearance.top_finish,
                &o.board.appearance.bottom_finish,
            ] {
                let (look, known) = pad_look(finish.as_ref());
                assert!(known);
                assert_eq!(look.color, expected, "{name}");
            }
        }
    }
}
