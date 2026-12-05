//! Original inline test board made for Dutchman Electronics. Released under CC0 1.0
//! (public domain): https://creativecommons.org/publicdomain/zero/1.0/
//! Synthetic records use the published grammar: a 20 x 10 mm outline, on User.1 ("Artwork") a
//! line, a filled rectangle and a text; on F.SilkS an arc and an unfilled circle; one top track
//! and one zone on both outer copper layers; and a footprint with an F.Fab line, a shown
//! Reference on F.SilkS, a hidden Value on F.Fab and one through-hole pad on `*.Cu` and `*.Mask`.
//! Also the CC0 board `k10-one-resistor` (tests/boards).

use board_model::{DrawnAs, InputFormat, LayerCounts, LayerListing, LayerMap, Side};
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
