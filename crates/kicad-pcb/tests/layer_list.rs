//! Original inline test board made for Dutchman Electronics. Released under CC0 1.0
//! (public domain): https://creativecommons.org/publicdomain/zero/1.0/
//! Synthetic records use the published grammar: a 20 x 10 mm outline, on User.1 ("Artwork") a
//! line, a filled rectangle and a text; on F.SilkS an arc and an unfilled circle; one top track
//! and one zone on both outer copper layers; and a footprint with an F.Fab line, a shown
//! Reference on F.SilkS, a hidden Value on F.Fab and one through-hole pad on `*.Cu` and `*.Mask`.
//! Also the CC0 board `k10-one-resistor` (tests/boards).

use board_model::{
    DrawnAs, Graphic, InputFormat, LayerCounts, LayerKind, LayerListing, LayerMap, LayerPurpose,
    Side,
};
use kicad_pcb::KiCad;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const BOARD: &[u8] = br#"(kicad_pcb (version 20241229) (generator_version "9.0")
 (general (thickness 1.6))
 (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (37 "F.SilkS" user "F.Silkscreen")
  (39 "F.Mask" user) (38 "B.Mask" user) (49 "F.Fab" user) (44 "Edge.Cuts" user)
  (50 "User.1" user "Artwork"))
 (gr_rect (start 0 0) (end 20 10) (stroke (width 0.05) (type default)) (fill none) (layer "Edge.Cuts"))
 (gr_line (start 2 3) (end 8 3) (stroke (width 0.2) (type default)) (layer "User.1"))
 (gr_rect (start 3 4) (end 5 6) (stroke (width 0) (type default)) (fill solid) (layer "User.1"))
 (gr_text "ART" (at 5 5) (layer "User.1") (effects (font (size 1 1) (thickness 0.15))))
 (gr_arc (start 10 2) (mid 11 1) (end 12 2) (stroke (width 0.15) (type default)) (layer "F.SilkS"))
 (gr_circle (center 15 5) (end 16 5) (stroke (width 0.15) (type default)) (fill none) (layer "F.SilkS"))
 (segment (start 1 1) (end 4 1) (width 0.25) (layer "F.Cu") (net 0))
 (zone (net 0) (net_name "") (layers "F&B.Cu") (hatch edge 0.5)
  (polygon (pts (xy 12 6) (xy 18 6) (xy 18 9) (xy 12 9))))
 (footprint "Test:Pin" (layer "F.Cu") (at 10 5)
  (property "Reference" "J1" (at 0 -2 0) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
  (property "Value" "PIN" (at 0 2 0) (layer "F.Fab") (hide yes) (effects (font (size 1 1) (thickness 0.15))))
  (fp_line (start -1 -1) (end 1 -1) (stroke (width 0.1) (type default)) (layer "F.Fab"))
  (pad "1" thru_hole circle (at 0 0) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask"))))"#;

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

/// Every listed name, given as `--layer NAME=none`, is one the reader resolves.
fn names_resolve(bytes: &[u8], listed: &[LayerListing]) -> Result<()> {
    for layer in listed {
        let mut mapping = LayerMap::default();
        mapping.push(&format!("{}=none", layer.name))?;
        KiCad
            .read_mapped(bytes, &mapping)
            .map_err(|e| format!("{}: {e}", layer.name))?;
    }
    Ok(())
}

#[test]
fn the_layer_table_is_listed_in_stack_order_with_counts() -> Result<()> {
    let listed = KiCad.layers(BOARD)?;
    let names: Vec<&str> = listed.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "F.SilkS",
            "F.Mask",
            "F.Cu",
            "B.Cu",
            "B.Mask",
            "F.Fab",
            "Edge.Cuts",
            "User.1"
        ]
    );
    for (name, drawn, side, kind, user, expected) in [
        (
            "User.1",
            DrawnAs::LeftOut,
            None,
            "user",
            Some("Artwork"),
            counts(1, 0, 1, 1, 0),
        ),
        (
            "F.SilkS",
            DrawnAs::Silkscreen(Some(Side::Top)),
            Some(Side::Top),
            "user",
            Some("F.Silkscreen"),
            counts(0, 2, 0, 1, 0),
        ),
        (
            "F.Cu",
            DrawnAs::Copper(Some(1)),
            Some(Side::Top),
            "signal",
            None,
            counts(1, 0, 1, 0, 1),
        ),
        (
            "B.Cu",
            DrawnAs::Copper(Some(2)),
            Some(Side::Bottom),
            "signal",
            None,
            counts(0, 0, 1, 0, 1),
        ),
        (
            "F.Mask",
            DrawnAs::Mask(Side::Top),
            Some(Side::Top),
            "user",
            None,
            counts(0, 0, 0, 0, 1),
        ),
        (
            "B.Mask",
            DrawnAs::Mask(Side::Bottom),
            Some(Side::Bottom),
            "user",
            None,
            counts(0, 0, 0, 0, 1),
        ),
        (
            "F.Fab",
            DrawnAs::LeftOut,
            Some(Side::Top),
            "user",
            None,
            counts(1, 0, 0, 0, 0),
        ),
        (
            "Edge.Cuts",
            DrawnAs::Outline,
            None,
            "user",
            None,
            counts(1, 0, 0, 0, 0),
        ),
    ] {
        let layer = find(&listed, name)?;
        assert_eq!(layer.drawn_as, drawn, "{name}");
        assert_eq!(layer.side, side, "{name}");
        assert_eq!(layer.kind.as_deref(), Some(kind), "{name}");
        assert_eq!(layer.user_name.as_deref(), user, "{name}");
        assert_eq!(layer.pair, None, "{name}");
        assert_eq!(layer.counts, expected, "{name}");
    }
    names_resolve(BOARD, &listed)
}

#[test]
fn a_saved_board_lists_names_a_mapping_takes() -> Result<()> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/k10-one-resistor.kicad_pcb");
    let bytes = std::fs::read(path)?;
    let listed = KiCad.layers(&bytes)?;
    // R1's two SMD pads, each on F.Cu, F.Paste and F.Mask (one-resistor.README.txt).
    for name in ["F.Cu", "F.Paste", "F.Mask"] {
        assert_eq!(find(&listed, name)?.counts.pads, 2, "{name}");
    }
    assert_eq!(find(&listed, "F.Paste")?.drawn_as, DrawnAs::LeftOut);
    assert_eq!(find(&listed, "B.Cu")?.drawn_as, DrawnAs::Copper(Some(2)));
    assert_eq!(
        find(&listed, "F.CrtYd")?.user_name.as_deref(),
        Some("F.Courtyard")
    );
    names_resolve(&bytes, &listed)
}

#[test]
fn a_board_of_another_version_or_no_board_is_refused() {
    assert!(KiCad.layers(b"(kicad_pcb (version 20000101))").is_err());
    assert!(KiCad.layers(b"(kicad_sch)").is_err());
    assert!(KiCad.lists_layers());
}

/// The board's layers as `read` gives them (part 2 of #167): every layer `layers` lists is
/// there, with the same counts.
fn board_layers_match_the_listing(bytes: &[u8]) -> Result<Vec<board_model::Layer>> {
    let listed = KiCad.layers(bytes)?;
    let board = KiCad.read(bytes)?.board;
    for entry in &listed {
        let layer = board
            .layers
            .iter()
            .find(|l| l.name == entry.name)
            .ok_or_else(|| format!("{} is not in Board.layers", entry.name))?;
        assert_eq!(layer.counts, Some(entry.counts), "{}", entry.name);
    }
    Ok(board.layers)
}

#[test]
fn every_layer_has_its_counts_and_purpose_in_the_board() -> Result<()> {
    let out = KiCad.read(BOARD)?;
    let layers = board_layers_match_the_listing(BOARD)?;
    let find = |name: &str| layers.iter().position(|l| l.name == name);
    let fab = find("F.Fab").ok_or("no F.Fab")?;
    assert_eq!(layers[fab].purpose, Some(LayerPurpose::Assembly));
    // No B.Fab on this board, so nothing to pair with.
    assert_eq!(layers[fab].pair, None);
    for name in ["User.1", "F.SilkS", "F.Cu", "Edge.Cuts"] {
        let layer = &layers[find(name).ok_or(name)?];
        assert_eq!((&layer.purpose, layer.pair), (&None, None), "{name}");
    }
    // Not drawn without a mapping: nothing in the board lies on User.1 or F.Fab, though both
    // are counted.
    let user = find("User.1").ok_or("no User.1")?;
    assert_eq!(layers[user].counts, Some(counts(1, 0, 1, 1, 0)));
    assert_eq!(layers[user].kind, LayerKind::Other);
    let on = |layer: usize| {
        out.board.graphics.iter().any(|g| match g {
            Graphic::Path { layer: l, .. }
            | Graphic::Area { layer: l, .. }
            | Graphic::Line { layer: l, .. }
            | Graphic::Arc { layer: l, .. } => *l == layer,
        }) || out.board.texts.iter().any(|t| t.layer == layer)
    };
    assert!(!on(user) && !on(fab));
    Ok(())
}

#[test]
fn courtyard_fab_and_adhesive_layers_are_paired_front_to_back() -> Result<()> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/k10-one-resistor.kicad_pcb");
    let layers = board_layers_match_the_listing(&std::fs::read(path)?)?;
    let at = |name: &str| layers.iter().position(|l| l.name == name);
    for (front, back, purpose) in [
        ("F.CrtYd", "B.CrtYd", LayerPurpose::Courtyard),
        ("F.Fab", "B.Fab", LayerPurpose::Assembly),
        ("F.Adhes", "B.Adhes", LayerPurpose::GluePoints),
    ] {
        let (f, b) = (at(front).ok_or(front)?, at(back).ok_or(back)?);
        assert_eq!(layers[f].purpose.as_ref(), Some(&purpose), "{front}");
        assert_eq!(layers[b].purpose.as_ref(), Some(&purpose), "{back}");
        assert_eq!(
            (layers[f].pair, layers[b].pair),
            (Some(b), Some(f)),
            "{front}"
        );
        assert_eq!(layers[f].side, Some(Side::Top), "{front}");
        assert_eq!(layers[b].side, Some(Side::Bottom), "{back}");
    }
    for (name, words) in [("Dwgs.User", "drawings"), ("Cmts.User", "comments")] {
        let layer = &layers[at(name).ok_or(name)?];
        assert_eq!(layer.purpose.as_ref().map(LayerPurpose::words), Some(words));
        assert_eq!(layer.pair, None, "{name}");
    }
    // Copper, mask and silkscreen have no purpose and no pair: their kind and side say it all.
    for name in ["F.Cu", "B.Cu", "F.Mask", "B.SilkS"] {
        let layer = &layers[at(name).ok_or(name)?];
        assert_eq!((&layer.purpose, layer.pair), (&None, None), "{name}");
    }
    Ok(())
}

#[test]
fn a_purpose_mapping_draws_what_the_name_mapping_draws() -> Result<()> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/k10-one-resistor.kicad_pcb");
    let bytes = std::fs::read(path)?;
    let listed = KiCad.layers(&bytes)?;
    assert_eq!(
        find(&listed, "F.Fab")?.purpose,
        Some(LayerPurpose::Assembly)
    );
    assert_eq!(find(&listed, "F.Cu")?.purpose, None);
    let read = |text: &str| -> Result<board_model::ReadOutcome> {
        Ok(KiCad.read_mapped(&bytes, &LayerMap::parse(text)?)?)
    };
    let by_name = read("F.Fab=silkscreen-top")?;
    let by_purpose = read("purpose:AssemblyTop=silkscreen-top")?;
    let fab = by_purpose
        .board
        .layers
        .iter()
        .position(|l| l.name == "F.Fab")
        .ok_or("no F.Fab")?;
    assert_eq!(by_purpose.board.layers[fab].kind, LayerKind::Silkscreen);
    assert_eq!(
        by_purpose.board.layers[fab].purpose,
        Some(LayerPurpose::Assembly)
    );
    let on_fab = by_purpose
        .board
        .graphics
        .iter()
        .filter(|g| match g {
            Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. } => *layer == fab,
        })
        .count()
        + by_purpose
            .board
            .texts
            .iter()
            .filter(|t| t.layer == fab)
            .count();
    assert!(on_fab > 0, "nothing on F.Fab was drawn");
    assert_eq!(by_purpose.board.graphics, by_name.board.graphics);
    assert_eq!(by_purpose.board.texts, by_name.board.texts);
    assert!(by_purpose
        .notes
        .iter()
        .any(|n| n.message == "F.Fab drawn as top silkscreen (mapping, purpose:AssemblyTop)"));
    // A name entry wins over a purpose entry that comes after it.
    let both = read("F.Fab=none\npurpose:Assembly=silkscreen-top")?;
    let kind = |name: &str| {
        both.board
            .layers
            .iter()
            .find(|l| l.name == name)
            .map(|l| l.kind)
    };
    assert_eq!(kind("F.Fab"), Some(LayerKind::Other));
    assert_eq!(kind("B.Fab"), Some(LayerKind::Silkscreen));
    Ok(())
}

#[test]
fn vias_count_on_every_layer_of_their_readme_spans() -> Result<()> {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards/k10-via-tenting-spans.kicad_pcb"),
    )?;
    let listed = KiCad.layers(&bytes)?;
    let read = KiCad.read(&bytes)?;
    for (name, count) in [("F.Cu", 6), ("In1.Cu", 7), ("In2.Cu", 6), ("B.Cu", 5)] {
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
