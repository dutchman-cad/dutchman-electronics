//! The `layers` listing on our CC0 test boards (tests/boards/README.txt): every name it lists
//! is one `--layer` takes, what each layer is drawn as without a mapping, the mechanical layer
//! kinds and pairs, and the object counts the README gives.

use altium_pcbdoc::Altium;
use board_model::{
    Board, DrawnAs, Graphic, InputFormat, Layer, LayerCounts, LayerKind, LayerListing, LayerMap,
    LayerPurpose, Side,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn board(name: &str) -> Result<Vec<u8>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    Ok(std::fs::read(path)?)
}

fn find<'a>(listed: &'a [LayerListing], name: &str) -> Result<&'a LayerListing> {
    listed
        .iter()
        .find(|l| l.name == name)
        .ok_or_else(|| format!("{name} not listed: {listed:?}").into())
}

fn counts(lines: usize, arcs: usize, areas: usize, texts: usize, pads: usize) -> LayerCounts {
    LayerCounts {
        lines,
        arcs,
        areas,
        texts,
        pads,
        bodies: 0,
        vias: 0,
    }
}

#[test]
fn every_listed_name_is_one_a_mapping_takes() -> Result<()> {
    for name in [
        "mechanical-layers.PcbDoc",
        "mech-layer-kinds.PcbDoc",
        "four-layer-planes.PcbDoc",
        "one-resistor.PcbDoc",
        "keepouts.PcbDoc",
        "paste.PcbDoc",
    ] {
        let bytes = board(name)?;
        let listed = Altium.layers(&bytes)?;
        assert!(!listed.is_empty(), "{name}");
        for layer in &listed {
            // As `--layer NAME=none` gives it.
            let mut mapping = LayerMap::default();
            mapping.push(&format!("{}=none", layer.name))?;
            Altium
                .read_mapped(&bytes, &mapping)
                .map_err(|e| format!("{name}: {}: {e}", layer.name))?;
        }
        let mut names: Vec<&str> = listed.iter().map(|l| l.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), listed.len(), "{name}: a name listed twice");
    }
    Ok(())
}

#[test]
fn mechanical_artwork_is_counted_and_left_out() -> Result<()> {
    // mechanical-layers: a track and two arcs on Mechanical 1, a fill and a text on
    // Mechanical 2, a triangular region on Mechanical 13; nothing else.
    let listed = Altium.layers(&board("mechanical-layers.PcbDoc")?)?;
    for (name, expected) in [
        ("Mechanical 1", counts(1, 2, 0, 0, 0)),
        ("Mechanical 2", counts(0, 0, 1, 1, 0)),
        ("Mechanical 13", counts(0, 0, 1, 0, 0)),
        ("Top Layer", LayerCounts::default()),
        ("Top Overlay", LayerCounts::default()),
    ] {
        assert_eq!(find(&listed, name)?.counts, expected, "{name}");
    }
    let mech = find(&listed, "Mechanical 13")?;
    assert_eq!(
        (mech.drawn_as, mech.side, &mech.kind, &mech.pair),
        (DrawnAs::LeftOut, None, &None, &None)
    );
    // The stack in its order, then the other layers the board uses by layer number. Unused
    // signal and plane layers Altium names on every board are not listed.
    let names: Vec<&str> = listed.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Top Paste",
            "Top Overlay",
            "Top Solder",
            "Top Layer",
            "Bottom Layer",
            "Bottom Solder",
            "Bottom Overlay",
            "Bottom Paste",
            "Mechanical 1",
            "Mechanical 2",
            "Mechanical 13",
            "Multi-Layer",
        ]
    );
    let drawn: Vec<String> = listed.iter().map(|l| l.drawn_as.name()).collect();
    assert_eq!(
        drawn,
        [
            "left-out",
            "silkscreen-top",
            "mask-top",
            "copper-1",
            "copper-2",
            "mask-bottom",
            "silkscreen-bottom",
            "left-out",
            "left-out",
            "left-out",
            "left-out",
            "copper-all",
        ]
    );
    assert_eq!(find(&listed, "Bottom Paste")?.side, Some(Side::Bottom));
    Ok(())
}

#[test]
fn typed_mechanical_layers_keep_their_kind_and_pair() -> Result<()> {
    let listed = Altium.layers(&board("mech-layer-kinds.PcbDoc")?)?;
    for (name, kind, side, pair, expected) in [
        (
            "Top Courtyard",
            "courtyard",
            Side::Top,
            "Bottom Courtyard",
            counts(4, 0, 0, 0, 0),
        ),
        (
            "Bottom Courtyard",
            "courtyard",
            Side::Bottom,
            "Top Courtyard",
            counts(1, 0, 0, 0, 0),
        ),
        (
            "Top Assembly",
            "assembly",
            Side::Top,
            "Bottom Assembly",
            counts(4, 0, 0, 0, 0),
        ),
        (
            "Top Component Outline",
            "component outline",
            Side::Top,
            "Bottom Component Outline",
            counts(4, 0, 0, 0, 0),
        ),
        (
            "Top Designator",
            "designator",
            Side::Top,
            "Bottom Designator",
            counts(0, 0, 0, 2, 0),
        ),
        (
            "Top 3D Body",
            "3D body",
            Side::Top,
            "Bottom 3D Body",
            LayerCounts {
                bodies: 1,
                ..LayerCounts::default()
            },
        ),
    ] {
        let layer = find(&listed, name)?;
        assert_eq!(layer.kind.as_deref(), Some(kind), "{name}");
        assert_eq!(layer.side, Some(side), "{name}");
        assert_eq!(layer.pair.as_deref(), Some(pair), "{name}");
        assert_eq!(layer.counts, expected, "{name}");
        assert_eq!(layer.drawn_as, DrawnAs::LeftOut, "{name}");
    }
    // R1's two pads (one-resistor) on Top Layer; its designator on Top Overlay.
    assert_eq!(find(&listed, "Top Layer")?.counts, counts(0, 0, 0, 0, 2));
    assert_eq!(find(&listed, "Top Overlay")?.counts, counts(0, 0, 0, 1, 0));
    Ok(())
}

#[test]
fn planes_are_numbered_copper_with_their_split_regions() -> Result<()> {
    // four-layer-planes: two internal planes, Layer 1 and Layer 2, between the outer copper;
    // each has the four pull-back tracks, and Layer 2 the split line too.
    let listed = Altium.layers(&board("four-layer-planes.PcbDoc")?)?;
    let copper: Vec<(&str, String)> = listed
        .iter()
        .filter(|l| matches!(l.drawn_as, DrawnAs::Copper(_)))
        .map(|l| (l.name.as_str(), l.drawn_as.name()))
        .collect();
    assert_eq!(
        copper,
        [
            ("Top Layer", "copper-1".to_string()),
            ("Layer 1", "copper-2".to_string()),
            ("Layer 2", "copper-3".to_string()),
            ("Bottom Layer", "copper-4".to_string()),
        ]
    );
    for name in ["Layer 1", "Layer 2"] {
        let plane = find(&listed, name)?;
        assert_eq!(plane.kind.as_deref(), Some("plane"), "{name}");
        assert_eq!(plane.side, None, "{name}");
        assert!(plane.counts.lines >= 4, "{name}: {:?}", plane.counts);
        assert!(plane.counts.areas >= 1, "{name}: {:?}", plane.counts);
    }
    assert!(!listed.iter().any(|l| l.name == "Internal Plane 3"));
    Ok(())
}

#[test]
fn the_keepout_layer_is_listed_as_left_out() -> Result<()> {
    // keepouts: a track, arc, fill and region on the Keep-Out layer.
    let listed = Altium.layers(&board("keepouts.PcbDoc")?)?;
    let keepout = find(&listed, "Keep-Out Layer")?;
    assert_eq!(keepout.drawn_as, DrawnAs::LeftOut);
    assert_eq!(keepout.counts, counts(1, 1, 2, 0, 0));
    Ok(())
}

#[test]
fn a_damaged_file_is_an_error_not_a_listing() {
    assert!(Altium.layers(b"not an OLE file").is_err());
    assert!(Altium.lists_layers());
}

/// The board's layers as `read` gives them (part 2 of #167): every layer `layers` lists is there
/// with the same counts; the layers that were left out before come after all the others, as
/// `Other`; and no board item lies on one of them.
fn board_layers(name: &str, mapping: &LayerMap) -> Result<Board> {
    let bytes = board(name)?;
    let listed = Altium.layers(&bytes)?;
    let board = Altium.read_mapped(&bytes, mapping)?.board;
    for entry in &listed {
        let layer = board
            .layers
            .iter()
            .find(|l| l.name == entry.name)
            .ok_or_else(|| format!("{name}: {} is not in Board.layers", entry.name))?;
        assert_eq!(layer.counts, Some(entry.counts), "{name}: {}", entry.name);
    }
    if mapping.0.is_empty() {
        let first_other = board
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Other)
            .unwrap_or(board.layers.len());
        assert!(
            board
                .layers
                .iter()
                .skip(first_other)
                .all(|l| l.kind == LayerKind::Other),
            "{name}: {:?}",
            board.layers
        );
        let used: Vec<usize> = board
            .graphics
            .iter()
            .map(|g| match g {
                Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. }
                | Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. } => *layer,
            })
            .chain(board.texts.iter().map(|t| t.layer))
            .collect();
        assert!(
            used.iter().all(|&l| l < first_other),
            "{name}: an item lies on a layer that is not drawn"
        );
    }
    Ok(board)
}

fn layer<'a>(board: &'a Board, name: &str) -> Result<(usize, &'a Layer)> {
    board
        .layers
        .iter()
        .enumerate()
        .find(|(_, l)| l.name == name)
        .ok_or_else(|| format!("{name} not in {:?}", board.layers).into())
}

#[test]
fn every_listed_layer_is_in_the_board_with_its_counts() -> Result<()> {
    for name in [
        "mechanical-layers.PcbDoc",
        "mech-layer-kinds.PcbDoc",
        "mechanical-pair-resistor.PcbDoc",
        "four-layer-planes.PcbDoc",
        "one-resistor.PcbDoc",
        "keepouts.PcbDoc",
        "paste.PcbDoc",
        "all-features.PcbDoc",
    ] {
        board_layers(name, &LayerMap::default())?;
    }
    Ok(())
}

#[test]
fn typed_mechanical_layers_have_their_purpose_and_pair() -> Result<()> {
    // mech-layer-kinds (README.txt): the pairs Mechanical 2/3 (3D Body, from one-resistor),
    // 4/5 Courtyard, 6/7 Assembly, 8/9 Component Outline and 10/11 Designator.
    let board = board_layers("mech-layer-kinds.PcbDoc", &LayerMap::default())?;
    for (top, bottom, purpose, top_counts, bottom_counts) in [
        (
            "Top 3D Body",
            "Bottom 3D Body",
            LayerPurpose::Body3D,
            LayerCounts {
                bodies: 1,
                ..LayerCounts::default()
            },
            LayerCounts::default(),
        ),
        (
            "Top Courtyard",
            "Bottom Courtyard",
            LayerPurpose::Courtyard,
            counts(4, 0, 0, 0, 0),
            counts(1, 0, 0, 0, 0),
        ),
        (
            "Top Assembly",
            "Bottom Assembly",
            LayerPurpose::Assembly,
            counts(4, 0, 0, 0, 0),
            LayerCounts::default(),
        ),
        (
            "Top Component Outline",
            "Bottom Component Outline",
            LayerPurpose::ComponentOutline,
            counts(4, 0, 0, 0, 0),
            LayerCounts::default(),
        ),
        (
            "Top Designator",
            "Bottom Designator",
            LayerPurpose::Designator,
            counts(0, 0, 0, 2, 0),
            LayerCounts::default(),
        ),
    ] {
        let (t, top_layer) = layer(&board, top)?;
        let (b, bottom_layer) = layer(&board, bottom)?;
        for (l, side, expected, other) in [
            (top_layer, Side::Top, top_counts, b),
            (bottom_layer, Side::Bottom, bottom_counts, t),
        ] {
            assert_eq!(l.kind, LayerKind::Other, "{}", l.name);
            assert_eq!(l.purpose.as_ref(), Some(&purpose), "{}", l.name);
            assert_eq!(l.side, Some(side), "{}", l.name);
            assert_eq!(l.pair, Some(other), "{}", l.name);
            assert_eq!(l.counts, Some(expected), "{}", l.name);
        }
    }
    // The copper and overlay layers keep no purpose; R1's pads and designator are counted.
    let (_, top) = layer(&board, "Top Layer")?;
    assert_eq!((&top.purpose, top.pair), (&None, None));
    assert_eq!(top.counts, Some(counts(0, 0, 0, 0, 2)));
    assert_eq!(
        layer(&board, "Top Overlay")?.1.counts,
        Some(counts(0, 0, 0, 1, 0))
    );
    // Nothing on the mechanical layers is in the board: R1's designator is the only text.
    assert_eq!(board.texts.len(), 1, "{:?}", board.texts);
    Ok(())
}

#[test]
fn untyped_mechanical_layers_have_no_purpose_but_keep_their_pair() -> Result<()> {
    // mechanical-layers: objects on Mechanical 1, 2 and 13, none of them typed.
    let board = board_layers("mechanical-layers.PcbDoc", &LayerMap::default())?;
    for (name, expected) in [
        ("Mechanical 1", counts(1, 2, 0, 0, 0)),
        ("Mechanical 2", counts(0, 0, 1, 1, 0)),
        ("Mechanical 13", counts(0, 0, 1, 0, 0)),
    ] {
        let (_, l) = layer(&board, name)?;
        assert_eq!(l.kind, LayerKind::Other, "{name}");
        assert_eq!((&l.purpose, l.side), (&None, None), "{name}");
        assert_eq!(l.counts, Some(expected), "{name}");
    }
    assert!(board.graphics.is_empty(), "{:?}", board.graphics);
    assert!(board.texts.is_empty(), "{:?}", board.texts);
    // mechanical-pair-resistor: Mechanical 13 paired with Mechanical 15 (MECHPAIR1), R1's five
    // assembly tracks on Mechanical 13.
    let board = board_layers("mechanical-pair-resistor.PcbDoc", &LayerMap::default())?;
    let (m13, l13) = layer(&board, "Mechanical 13")?;
    let (m15, l15) = layer(&board, "Mechanical 15")?;
    assert_eq!((l13.pair, l15.pair), (Some(m15), Some(m13)));
    assert_eq!(l13.counts, Some(counts(5, 0, 0, 0, 0)));
    assert_eq!(l15.counts, Some(LayerCounts::default()));
    assert_eq!((&l13.purpose, &l15.purpose), (&None, &None));
    Ok(())
}

#[test]
fn a_mapped_mechanical_layer_is_drawn_and_keeps_its_counts() -> Result<()> {
    let mut mapping = LayerMap::default();
    mapping.push("Mechanical 1=silkscreen-top")?;
    let board = board_layers("mechanical-layers.PcbDoc", &mapping)?;
    let (index, mech) = layer(&board, "Mechanical 1")?;
    assert_eq!(mech.kind, LayerKind::Silkscreen);
    assert_eq!(mech.counts, Some(counts(1, 2, 0, 0, 0)));
    assert_eq!(
        board
            .layers
            .iter()
            .filter(|l| l.name == "Mechanical 1")
            .count(),
        1
    );
    let drawn = board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Line { layer, .. } | Graphic::Arc { layer, .. } if *layer == index))
        .count();
    assert_eq!(drawn, 3);
    Ok(())
}

/// How many board graphics lie on a layer.
fn graphics_on(board: &Board, index: usize) -> usize {
    board
        .graphics
        .iter()
        .filter(|g| match g {
            Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. } => *layer == index,
        })
        .count()
}

#[test]
fn a_purpose_mapping_draws_every_layer_of_that_purpose() -> Result<()> {
    // mech-layer-kinds (README.txt): four courtyard lines on Top Courtyard (Mechanical 4), one on
    // Bottom Courtyard (Mechanical 5).
    let read = |text: &str| -> Result<board_model::ReadOutcome> {
        Ok(Altium.read_mapped(&board("mech-layer-kinds.PcbDoc")?, &LayerMap::parse(text)?)?)
    };
    let outcome = read("purpose:CourtyardTop = silkscreen-top")?;
    let board = &outcome.board;
    let (top, top_layer) = layer(board, "Top Courtyard")?;
    assert_eq!(top_layer.kind, LayerKind::Silkscreen);
    assert_eq!(top_layer.side, Some(Side::Top));
    assert_eq!(top_layer.purpose, Some(LayerPurpose::Courtyard));
    assert_eq!(graphics_on(board, top), 4);
    let (bottom, bottom_layer) = layer(board, "Bottom Courtyard")?;
    assert_eq!(bottom_layer.kind, LayerKind::Other);
    assert_eq!(graphics_on(board, bottom), 0);
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.message
            == "Top Courtyard drawn as top silkscreen (mapping, purpose:CourtyardTop)"));

    // Without a side, both courtyards; a name entry before it still wins for its layer.
    let outcome = read("Top Courtyard = none\npurpose:courtyard = silkscreen-bottom")?;
    let board = &outcome.board;
    let (top, top_layer) = layer(board, "Top Courtyard")?;
    let (bottom, bottom_layer) = layer(board, "Bottom Courtyard")?;
    assert_eq!(top_layer.kind, LayerKind::Other);
    // Switched off as by the name entry alone (its objects come in on a layer that is not drawn).
    let by_name = read("Top Courtyard = none")?;
    assert_eq!(graphics_on(board, top), graphics_on(&by_name.board, top));
    assert_eq!(bottom_layer.kind, LayerKind::Silkscreen);
    assert_eq!(bottom_layer.side, Some(Side::Bottom));
    assert_eq!(graphics_on(board, bottom), 1);
    assert_eq!(
        (top_layer.pair, bottom_layer.pair),
        (Some(bottom), Some(top))
    );

    // A purpose the board lacks is a note; a misspelled one never gets this far.
    let outcome = read("purpose:GoldPlating = silkscreen-top")?;
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.message == "layer mapping: no layer on this board matches purpose:GoldPlating"));
    assert!(LayerMap::parse("purpose:Courtyards = silkscreen-top").is_err());
    Ok(())
}

#[test]
fn bodies_count_on_their_stored_layer() -> Result<()> {
    // README.txt: one box, two boxes on Mechanical 2, and a tilted bottom body on Mechanical 3.
    for (name, layer, expected) in [
        ("one-resistor.PcbDoc", "Top 3D Body", 1),
        ("mech-layer-kinds.PcbDoc", "Top 3D Body", 1),
        ("body-two-extruded.PcbDoc", "Top 3D Body", 2),
        ("body-cylinder-bottom-tilt-turn.PcbDoc", "Bottom 3D Body", 1),
        ("one-step-resistor.PcbDoc", "Mechanical 1", 1),
    ] {
        let bytes = board(name)?;
        let listed = Altium.layers(&bytes)?;
        assert_eq!(find(&listed, layer)?.counts.bodies, expected, "{name}");
        board_layers(name, &LayerMap::default())?;
    }
    Ok(())
}

#[test]
fn vias_count_on_every_layer_of_their_readme_spans() -> Result<()> {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards/vias-blind-buried.PcbDoc"),
    )?;
    let listed = Altium.layers(&bytes)?;
    let read = Altium.read(&bytes)?;
    for (name, count) in [
        ("Top Layer", 3),
        ("Layer 1", 4),
        ("Layer 2", 4),
        ("Bottom Layer", 2),
        ("Multi-Layer", 5),
    ] {
        assert_eq!(find(&listed, name)?.counts.vias, count, "{name}");
        assert_eq!(
            read.board
                .layers
                .iter()
                .find(|l| l.name == name)
                .and_then(|l| l.counts)
                .map(|c| c.vias),
            Some(count),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn through_vias_count_on_internal_planes() -> Result<()> {
    // README.txt: three Top Layer to Bottom Layer vias, including two inner planes.
    let listed = Altium.layers(&board("four-layer-planes.PcbDoc")?)?;
    for name in [
        "Top Layer",
        "Layer 1",
        "Layer 2",
        "Bottom Layer",
        "Multi-Layer",
    ] {
        assert_eq!(find(&listed, name)?.counts.vias, 3, "{name}");
    }
    Ok(())
}
