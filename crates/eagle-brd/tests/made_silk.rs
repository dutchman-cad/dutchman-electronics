#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Our choice by layer name, on hand-written CC0 boards with known placements.
use board_model::{
    Graphic, InputFormat, LayerKind, LayerMap, ReadOutcome, Segment, Severity, Side,
};
use eagle_brd::{Eagle, PartText, ReadOptions, SilkFrom};
const FULL: &[u8] = include_bytes!("written-boards/made-silk/full.brd");
const PARTIAL: &[u8] = include_bytes!("written-boards/made-silk/partial.brd");

fn read(bytes: &[u8], silk_from: SilkFrom) -> ReadOutcome {
    Eagle
        .read_with_options(
            bytes,
            &LayerMap::default(),
            &ReadOptions {
                silk_from,
                ..Default::default()
            },
        )
        .unwrap()
}
fn contents(out: &ReadOutcome, side: Side) -> Vec<&str> {
    out.board
        .texts
        .iter()
        .filter(|t| {
            let layer = &out.board.layers[t.layer];
            layer.kind == LayerKind::Silkscreen && layer.side == Some(side)
        })
        .map(|t| t.content.as_str())
        .collect()
}
fn choice(out: &ReadOutcome, name: &str) -> String {
    let notes: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.message.contains("choice by layer name") && n.message.contains(name))
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", out.notes);
    assert_eq!(notes[0].severity, Severity::Info);
    notes[0].message.clone()
}
#[test]
fn each_side_chooses_independently_and_counts_placed_drawings() {
    for (bytes, top, bottom) in [
        (FULL, true, true),
        (
            include_bytes!("written-boards/made-silk/top.brd").as_slice(),
            true,
            false,
        ),
        (
            include_bytes!("written-boards/made-silk/bottom.brd").as_slice(),
            false,
            true,
        ),
    ] {
        let out = read(bytes, SilkFrom::Auto);
        for (side, made, new, old) in [
            (Side::Top, top, "REV-MADE-TOP", "REV-DRAWING-TOP"),
            (
                Side::Bottom,
                bottom,
                "REV-MADE-BOTTOM",
                "REV-DRAWING-BOTTOM",
            ),
        ] {
            let texts = contents(&out, side);
            assert_eq!(texts.contains(&new), made);
            assert_eq!(texts.contains(&old), !made);
        }
        if top {
            let note = choice(&out, "_tsilk");
            assert!(note.contains("4/4 parts"));
            assert!(note.contains("5 on layer 21, 4 on layer 25, 4 on layer 27"));
            assert!(note.contains("_tsilk (121)"));
            assert!(note.contains("--silk-from auto|drawing|made"));
        }
        if bottom {
            assert!(choice(&out, "_bsilk").contains("2/2 parts"));
        }
    }
}
#[test]
fn the_name_matters_and_the_number_does_not() {
    let other = read(
        include_bytes!("written-boards/made-silk/other-name.brd"),
        SilkFrom::Auto,
    );
    assert!(contents(&other, Side::Top).contains(&"REV-DRAWING-TOP"));
    assert!(contents(&other, Side::Bottom).contains(&"REV-DRAWING-BOTTOM"));
    assert!(!other
        .notes
        .iter()
        .any(|n| n.message.contains("--silk-from")));
    let other = read(
        include_bytes!("written-boards/made-silk/other-number.brd"),
        SilkFrom::Auto,
    );
    assert_eq!(contents(&other, Side::Top), ["REV-MADE-TOP"]);
    assert!(choice(&other, "_TSILK").contains("203"));
}
#[test]
fn empty_extra_layers_change_nothing() {
    let bytes = include_bytes!("written-boards/made-silk/empty.brd");
    assert_eq!(read(bytes, SilkFrom::Auto), Eagle.read(bytes).unwrap());
    let made = read(bytes, SilkFrom::Made);
    assert!(contents(&made, Side::Top).is_empty());
    assert!(contents(&made, Side::Bottom).is_empty());
    assert!(made
        .notes
        .iter()
        .any(|n| n.severity == Severity::Info && n.message.contains("no readable drawings")));
}
#[test]
fn a_small_logo_joins_the_normal_ink_and_made_prints_it_alone() {
    let auto = read(PARTIAL, SilkFrom::Auto);
    assert!(contents(&auto, Side::Top).contains(&"REV-DRAWING-TOP"));
    assert!(choice(&auto, "_tsilk").contains("0/4 parts"));
    assert!(choice(&auto, "_tsilk").contains("together with the normal layers"));
    assert!(auto.board.graphics.iter().any(
        |g| matches!(g, Graphic::Area {layer, ..} if auto.board.layers[*layer].kind == LayerKind::Silkscreen)
    ));
    let made = read(PARTIAL, SilkFrom::Made);
    assert!(contents(&made, Side::Top).is_empty()); // The extra layer is just a disc.
    assert!(choice(&made, "_tsilk").contains("We print _tsilk"));
    assert!(made.board.graphics.iter().any(
        |g| matches!(g, Graphic::Area {layer, ..} if made.board.layers[*layer].name == "_tsilk")
    ));
}
#[test]
fn labels_join_the_normal_layers_and_own_part_names_replace_the_name_layer() {
    let bytes = include_bytes!("written-boards/made-silk/labels.brd");
    let labels = read(bytes, SilkFrom::Auto);
    let texts = contents(&labels, Side::Top);
    for text in ["VBB", "GND", "5V", "A", "B", "C", "D", "REV-DRAWING-TOP"] {
        assert_eq!(texts.iter().filter(|t| **t == text).count(), 1, "{text}");
    }
    let note = choice(&labels, "_tsilk");
    assert!(note.contains("0/4 parts") && note.contains("together with the normal layers"));
    let drawing = contents(&read(bytes, SilkFrom::Drawing), Side::Top).len();
    assert_eq!(texts.len(), drawing + 3);

    let bytes = include_bytes!("written-boards/made-silk/own-names.brd");
    let own = read(bytes, SilkFrom::Auto);
    let texts = contents(&own, Side::Top);
    for (text, count) in [("A", 1), ("B", 1), ("C", 0), ("D", 0), ("5V", 1)] {
        assert_eq!(
            texts.iter().filter(|t| **t == text).count(),
            count,
            "{text}"
        );
    }
    assert!(texts.contains(&"REV-DRAWING-TOP") && texts.contains(&"value-A"));
    assert!(choice(&own, "_tsilk").contains("writes 2 part names itself"));
    // The outlines on layer 21 stay.
    let outlines = |out: &ReadOutcome| {
        let on = |l: usize| out.board.layers[l].name == "tPlace";
        let lines = out.board.graphics.iter();
        lines
            .filter(|g| matches!(g, Graphic::Path {layer, ..} if on(*layer)))
            .count()
    };
    assert_eq!(outlines(&own), 4);
}
#[test]
fn both_adds_the_extra_layer_where_auto_would_print_it_alone() {
    let both = read(FULL, SilkFrom::Both);
    for (side, new, old) in [
        (Side::Top, "REV-MADE-TOP", "REV-DRAWING-TOP"),
        (Side::Bottom, "REV-MADE-BOTTOM", "REV-DRAWING-BOTTOM"),
    ] {
        let texts = contents(&both, side);
        assert!(texts.contains(&new) && texts.contains(&old));
    }
}
#[test]
fn half_is_enough_and_no_parts_uses_drawing_counts() {
    let half = read(
        include_bytes!("written-boards/made-silk/half.brd"),
        SilkFrom::Auto,
    );
    assert_eq!(contents(&half, Side::Top), ["REV-MADE-TOP"]);
    assert!(choice(&half, "_tsilk").contains("2/4 parts"));
    let full = read(
        include_bytes!("written-boards/made-silk/no-parts.brd"),
        SilkFrom::Auto,
    );
    assert_eq!(contents(&full, Side::Top), ["REV-MADE-TOP"]);
    assert!(choice(&full, "_tsilk").contains("0/0 parts"));
    let partial = read(
        include_bytes!("written-boards/made-silk/no-parts-partial.brd"),
        SilkFrom::Auto,
    );
    assert!(contents(&partial, Side::Top).contains(&"REV-DRAWING-TOP"));
    assert!(contents(&partial, Side::Top).contains(&"REV-MADE-TOP"));
    assert!(choice(&partial, "_tsilk").contains("6 normal place/name drawings"));
}
#[test]
fn drawing_and_conversion_keep_editable_layers_and_stored_values() {
    let drawing = read(FULL, SilkFrom::Drawing);
    assert_eq!(drawing, Eagle.read(FULL).unwrap());
    assert!(contents(&drawing, Side::Top).contains(&"REV-DRAWING-TOP"));
    assert!(contents(&drawing, Side::Top).contains(&"value-A"));
    let auto = read(FULL, SilkFrom::Auto);
    assert_eq!(auto.board.components, drawing.board.components);
    assert_eq!(auto.board.copper, drawing.board.copper);
    assert_eq!(auto.board.outline, drawing.board.outline);
    assert_eq!(auto.board.stack, drawing.board.stack);
    assert_eq!(auto.board.strata, drawing.board.strata);
    assert_eq!(auto.models, drawing.models);
    assert!(choice(&drawing, "_tsilk").contains("_tsilk (121)"));
}
#[test]
fn part_text_only_affects_sides_using_normal_layers() {
    let bytes = include_bytes!("written-boards/made-silk/top.brd");
    for part_text in [PartText::All, PartText::Names, PartText::None] {
        let out = Eagle
            .read_with_options(
                bytes,
                &LayerMap::default(),
                &ReadOptions {
                    silk_from: SilkFrom::Auto,
                    part_text,
                    part_text_given: true,
                },
            )
            .unwrap();
        assert_eq!(contents(&out, Side::Top), ["REV-MADE-TOP"]);
        assert!(choice(&out, "_tsilk").contains("--part-text was given and has no effect"));
        let bottom = contents(&out, Side::Bottom);
        assert_eq!(bottom.contains(&"value-E"), part_text == PartText::All);
        assert_eq!(bottom.contains(&"E"), part_text != PartText::None);
        // Body sizing still sees all omitted package artwork.
        let (_, omitted, _) = Eagle
            .read_for_print(
                bytes,
                &LayerMap::default(),
                &ReadOptions {
                    silk_from: SilkFrom::Auto,
                    part_text,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(omitted.len(), 4);
    }
}
#[test]
fn explicit_mapping_wins_and_can_match_the_automatic_picture() {
    let mut mapping = LayerMap::default();
    for entry in [
        "_tsilk=silkscreen-top",
        "tPlace=left-out",
        "tNames=left-out",
        "tValues=left-out",
        "_bsilk=silkscreen-bottom",
        "bPlace=left-out",
        "bNames=left-out",
        "bValues=left-out",
    ] {
        mapping.push(entry).unwrap();
    }
    let mapped = Eagle
        .read_with_options(
            FULL,
            &mapping,
            &ReadOptions {
                silk_from: SilkFrom::Auto,
                ..Default::default()
            },
        )
        .unwrap();
    let auto = read(FULL, SilkFrom::Auto);
    assert_eq!(mapped.board.graphics, auto.board.graphics);
    assert_eq!(mapped.board.texts, auto.board.texts);
    assert!(choice(&mapped, "_tsilk").contains("explicit --layer"));
    let mut mapping = LayerMap::default();
    mapping.push("_tsilk=left-out").unwrap();
    let out = Eagle
        .read_with_options(
            FULL,
            &mapping,
            &ReadOptions {
                silk_from: SilkFrom::Made,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(contents(&out, Side::Top).contains(&"REV-DRAWING-TOP"));
    assert!(!contents(&out, Side::Top).contains(&"REV-MADE-TOP"));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("geometry is broken")));
    assert!(out.notes.iter().any(|n| n
        .message
        .contains("layer 121 (_tsilk) omitted: we do not draw this layer")));
}
#[test]
fn all_package_shapes_use_the_existing_transforms_and_named_side_assumption() {
    let out = read(
        include_bytes!("written-boards/made-silk/shapes.brd"),
        SilkFrom::Auto,
    );
    assert_eq!(contents(&out, Side::Top), ["NEW", "NEW"]);
    assert_eq!(contents(&out, Side::Bottom), ["BOTTOM", "BOTTOM"]);
    assert!(choice(&out, "_tsilk").contains("10 readable"));
    assert!(choice(&out, "_tsilk").contains("We assume drawings of mirrored packages stay"));
    let mut arcs = Vec::new();
    for g in &out.board.graphics {
        if let Graphic::Path { contour, .. } = g {
            if let [Segment::Arc {
                center,
                radius,
                clockwise,
                ..
            }] = contour.segments.as_slice()
            {
                if (*radius - 2f64.sqrt()).abs() < 0.001 {
                    arcs.push((*center, *clockwise));
                }
            }
        }
    }
    assert_eq!(arcs.len(), 2);
    assert!((arcs[0].0.x - 9.0).abs() < 0.001 && (arcs[0].0.y - 11.0).abs() < 0.001);
    assert!((arcs[1].0.x - 41.0).abs() < 0.001 && (arcs[1].0.y - 11.0).abs() < 0.001);
    assert!(!arcs[0].1 && arcs[1].1);
    assert_eq!(out.board.texts[0].rotation_deg, 270.0); // spin preserves R90 + SR180.
    assert!(out.board.texts.iter().any(|t| t.mirrored));
}

#[test]
fn an_enclosing_ring_is_not_coverage_and_unread_artwork_has_the_layer_reason() {
    let ring = read(
        include_bytes!("written-boards/made-silk/ring.brd"),
        SilkFrom::Auto,
    );
    assert!(choice(&ring, "_tsilk").contains("0/4 parts"));
    assert!(contents(&ring, Side::Top).contains(&"REV-DRAWING-TOP"));
    let out = read(
        include_bytes!("written-boards/made-silk/unreadable.brd"),
        SilkFrom::Auto,
    );
    assert!(choice(&out, "_tsilk").contains("5 drawings, 0 readable"));
    assert!(contents(&out, Side::Top).contains(&"REV-DRAWING-TOP"));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("geometry is broken")));
    assert!(out.notes.iter().any(|n| n
        .message
        .contains("4 wire on layer 121 (_tsilk) omitted: we do not draw this layer")));
}

#[test]
fn body_sizing_restores_the_original_roles_even_without_omitted_graphics() {
    let bytes = include_bytes!("written-boards/made-silk/shapes.brd");
    let original = Eagle.read(bytes).unwrap();
    let (printed, omitted, layers) = Eagle
        .read_for_print(
            bytes,
            &LayerMap::default(),
            &ReadOptions {
                silk_from: SilkFrom::Auto,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(omitted.is_empty()); // Only the normal plain text was removed.
    assert_eq!(layers, original.board.layers);
    assert!(layers
        .iter()
        .filter(|l| l.name.starts_with('_'))
        .all(|l| l.kind == LayerKind::Other));
    assert!(printed
        .board
        .layers
        .iter()
        .filter(|l| l.name.starts_with('_'))
        .all(|l| l.kind == LayerKind::Silkscreen));
    assert_eq!(printed.board.graphics, original.board.graphics);
}
