//! Original inline test board made for Dutchman Electronics. Released under CC0 1.0
//! (public domain): https://creativecommons.org/publicdomain/zero/1.0/
//! Synthetic records use the published grammar: a 20 x 10 mm outline, User.1 line
//! (2, 3) to (8, 3), 0.2 mm wide, a filled 2 x 2 mm rectangle, and 1 mm text.
use board_model::{Graphic, InputFormat, LayerKind, LayerMap, Side};
use kicad_pcb::KiCad;

const BOARD: &[u8] = br#"(kicad_pcb (version 20241229) (generator_version "9.0")
 (general (thickness 1.6))
 (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (44 "Edge.Cuts" user) (50 "User.1" user))
 (gr_rect (start 0 0) (end 20 10) (stroke (width 0.05) (type default)) (fill none) (layer "Edge.Cuts"))
 (gr_line (start 2 3) (end 8 3) (stroke (width 0.2) (type default)) (layer "User.1"))
 (gr_rect (start 3 4) (end 5 6) (stroke (width 0) (type default)) (fill solid) (layer "User.1"))
 (gr_text "ART" (at 5 5) (layer "User.1") (effects (font (size 1 1) (thickness 0.15)))))"#;

#[test]
fn user_artwork_can_feed_either_silkscreen_and_copper() {
    for (role, kind, side) in [
        ("silkscreen-top", LayerKind::Silkscreen, Side::Top),
        ("silkscreen-bottom", LayerKind::Silkscreen, Side::Bottom),
        ("copper-F.Cu", LayerKind::Copper, Side::Top),
        ("paste-top", LayerKind::Paste, Side::Top),
    ] {
        let mapping = LayerMap::parse(&format!("User.1={role}")).unwrap();
        let out = KiCad.read_mapped(BOARD, &mapping).unwrap();
        let layer = out
            .board
            .layers
            .iter()
            .position(|l| l.name == "User.1")
            .unwrap();
        assert_eq!(
            (out.board.layers[layer].kind, out.board.layers[layer].side),
            (kind, Some(side))
        );
        assert_eq!(out.board.texts.len(), 1);
        assert!(out.notes.iter().any(|n| n.message.contains("(mapping)")));
        if kind != LayerKind::Copper {
            assert_eq!(out.board.graphics.len(), 2);
            assert!(
                matches!(out.board.graphics[0], Graphic::Line { width, from, to, .. } if (width - 0.2).abs() < 0.001 && (from.y + 3.0).abs() < 0.001 && (to.x - 8.0).abs() < 0.001)
            );
            assert!(matches!(out.board.graphics[1], Graphic::Area { .. }));
        }
    }
    let off = KiCad
        .read_mapped(BOARD, &LayerMap::parse("User.1=none").unwrap())
        .unwrap();
    assert!(off.board.graphics.is_empty() && off.board.texts.is_empty());
    assert!(KiCad
        .read_mapped(BOARD, &LayerMap::parse("typo=silkscreen-top").unwrap())
        .is_err());
}

// Original CC0 synthetic pad: 2 x 1 mm, at (5,5), with a 0.8 mm plated drill.
#[allow(clippy::unwrap_used)]
fn pad_board(layer: &str, through: bool) -> Vec<u8> {
    let prefix = std::str::from_utf8(BOARD).unwrap();
    let kind = if through { "thru_hole" } else { "smd" };
    format!("{} (footprint \"probe\" (layer \"F.Cu\") (at 0 0) (pad \"1\" {kind} rect (at 5 5) (size 2 1) {} (layers \"{layer}\"))))", prefix.strip_suffix(')').unwrap(), if through { "(drill 0.8)" } else { "" }).into_bytes()
}

#[test]
fn pad_copper_follows_roles_and_drills_survive() {
    use board_model::CopperItem;
    for source in ["F.Cu", "*.Cu"] {
        for role in ["none", "silkscreen-top", "mask-bottom", "copper-B.Cu"] {
            let out = KiCad
                .read_mapped(
                    &pad_board(source, true),
                    &LayerMap::parse(&format!("F.Cu={role}")).unwrap(),
                )
                .unwrap();
            let holes: Vec<_> = out
                .board
                .copper
                .iter()
                .filter_map(|c| match c {
                    CopperItem::PolygonPad {
                        hole: Some(h),
                        plated,
                        ..
                    } => Some((h.width(), *plated)),
                    _ => None,
                })
                .collect();
            assert_eq!(holes, vec![(0.8, true)], "{source} {role}");
            let pads: Vec<_> = out
                .board
                .copper
                .iter()
                .filter_map(|c| match c {
                    CopperItem::Pad {
                        layer,
                        hole: None,
                        size_x,
                        size_y,
                        ..
                    } => Some((*layer, *size_x, *size_y)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                pads.len(),
                usize::from(source == "*.Cu") + usize::from(role == "copper-B.Cu"),
                "{source} {role}"
            );
            for (layer, x, y) in pads {
                assert_eq!(out.board.layers[layer].kind, LayerKind::Copper);
                assert_eq!((x, y), (2.0, 1.0));
            }
            if role == "silkscreen-top" || role == "mask-bottom" {
                assert!(out.board.graphics.iter().any(
                    |g| matches!(g, Graphic::Area { contour, .. } if contour.segments.len() == 4)
                ));
            }
        }
    }
}

#[test]
fn non_copper_pad_mapped_to_copper_is_covered_artwork() {
    use board_model::CopperItem;
    let out = KiCad
        .read_mapped(
            &pad_board("User.1", false),
            &LayerMap::parse("User.1=copper-F.Cu").unwrap(),
        )
        .unwrap();
    assert!(!out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. })));
    assert!(out
        .board
        .graphics
        .iter()
        .any(|g| matches!(g, Graphic::Area { .. })));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("no mask opening")));
}

#[test]
fn mask_text_is_default_and_paste_artwork_needs_mapping() {
    // Reuse the CC0 board's known line, rectangle, and text on each face.
    for (name, id, role, default_texts) in [
        ("F.Mask", 39, "mask-top", 1),
        ("B.Mask", 38, "mask-bottom", 1),
        ("F.Paste", 35, "paste-top", 0),
        ("B.Paste", 34, "paste-bottom", 0),
    ] {
        let source = std::str::from_utf8(BOARD)
            .unwrap()
            .replace("50 \"User.1\"", &format!("{id} \"{name}\""))
            .replace("User.1", name);
        let default = KiCad.read(source.as_bytes()).unwrap();
        assert_eq!(default.board.texts.len(), default_texts, "{name}");
        assert!(default.board.graphics.is_empty(), "{name}");
        if default_texts == 0 {
            assert!(default.notes.iter().any(|n| n.message.contains(name)));
        } else {
            assert_eq!(default.board.mask_openings.len(), 2, "{name}");
        }
        let mapping = LayerMap::parse(&format!("{name}={role}")).unwrap();
        let mapped = KiCad.read_mapped(source.as_bytes(), &mapping).unwrap();
        assert_eq!(mapped.board.texts.len(), 1, "{name}");
        if default_texts == 0 {
            assert_eq!(mapped.board.graphics.len(), 2, "{name}");
        } else {
            assert!(mapped.board.graphics.is_empty(), "{name}");
            assert_eq!(mapped.board.mask_openings, default.board.mask_openings);
        }
    }
}

#[test]
fn courtyard_mapping_retains_both_sides_and_part_ownership() {
    // k10-feature-sweep.README.txt: U1 courtyard rectangles at
    // (115,130)-(119,134) front and (121,130)-(125,134) back, stroke 0.1 mm.
    let bytes = include_bytes!("boards/k10-feature-sweep.kicad_pcb");
    let plain = KiCad.read(bytes).unwrap();
    let mapping = LayerMap::parse("F.CrtYd=silkscreen-top\nB.CrtYd=silkscreen-bottom").unwrap();
    let mapped = KiCad.read_mapped(bytes, &mapping).unwrap();
    for (name, side, left, right) in [
        ("F.CrtYd", Side::Top, 115.0, 119.0),
        ("B.CrtYd", Side::Bottom, 121.0, 125.0),
    ] {
        assert!(plain
            .notes
            .iter()
            .any(|n| { n.severity == board_model::Severity::Dropped && n.message.contains(name) }));
        assert!(!mapped
            .notes
            .iter()
            .any(|n| { n.severity == board_model::Severity::Dropped && n.message.contains(name) }));
        let layer = mapped
            .board
            .layers
            .iter()
            .position(|l| l.name == name)
            .unwrap();
        assert_eq!(mapped.board.layers[layer].side, Some(side));
        let lines: Vec<_> = mapped
            .board
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Line {
                    layer: index,
                    from,
                    to,
                    width,
                    owner,
                } if *index == layer => {
                    assert_eq!(owner.as_deref(), Some("U1"));
                    assert!((*width - 0.1).abs() < 0.001);
                    Some((*from, *to))
                }
                _ => None,
            })
            .collect();
        assert_eq!(lines.len(), 4);
        // The neutral model flips KiCad's Y axis.
        for (x, y) in [
            (left, -130.0),
            (right, -130.0),
            (right, -134.0),
            (left, -134.0),
        ] {
            assert!(lines.iter().any(|(a, b)| [a, b]
                .iter()
                .any(|p| (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001)));
        }
    }
}
