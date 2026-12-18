//! Tokens the reader does not use are counted in a note, or are editor bookkeeping listed in
//! the crate README. Counts come from our CC0 boards' own files.

#![allow(clippy::unwrap_used, clippy::panic)]
use board_model::InputFormat;
use kicad_pcb::KiCad;

fn notes(text: &str) -> Vec<String> {
    KiCad
        .read(text.as_bytes())
        .unwrap()
        .notes
        .into_iter()
        .map(|n| n.message)
        .collect()
}

#[test]
fn zone_settings_are_counted() {
    // k10-one-zone has one zone: its connect_pads, min_thickness, hatch, fill, and polygon
    // (one each) are in the file.
    let n = notes(include_str!("boards/k10-one-zone.kicad_pcb"));
    let line = n
        .iter()
        .find(|m| m.contains("zone setting(s)"))
        .unwrap_or_else(|| panic!("{n:?}"));
    assert!(line.starts_with("5 zone setting(s)"), "{line}");
    for head in ["connect_pads", "min_thickness", "hatch", "fill", "polygon"] {
        assert!(line.contains(head), "{line}");
    }
}

#[test]
fn bill_of_materials_marks_are_counted() {
    // k10-dnp: R3 excludes position files, R4 the bill of materials, R5 is board only.
    let n = notes(include_str!("boards/k10-dnp.kicad_pcb"));
    assert!(
        n.iter()
            .any(|m| m.starts_with("3 footprint(s) marked out of")),
        "{n:?}"
    );
}

#[test]
fn thermal_bridge_angles_of_pads_are_counted() {
    let text = include_str!("boards/k10-one-resistor.kicad_pcb");
    let n = notes(text);
    let want = text.matches("(thermal_bridge_angle").count();
    assert!(want > 0);
    assert!(
        n.iter().any(|m| m
            == &format!("{want} thermal_bridge_angle field(s) (source metadata is not retained)")),
        "{n:?}"
    );
}

#[test]
fn a_dashed_graphic_stroke_is_drawn_solid_with_a_warning() {
    let text = include_str!("boards/k10-copper-shapes.kicad_pcb");
    let changed = text.replacen("(type default)", "(type dash)", 1);
    assert_ne!(text, changed);
    let n = notes(&changed);
    assert!(
        n.iter().any(|m| m.contains("dashed or dotted stroke")),
        "{n:?}"
    );
}

#[test]
fn each_silent_head_is_listed_in_the_readme() {
    let readme = include_str!("../README.md");
    for head in [
        "version",
        "generator",
        "generator_version",
        "general",
        "paper",
        "group",
        "uuid",
        "tstamp",
        "path",
        "sheetname",
        "sheetfile",
        "descr",
        "tags",
        "embedded_fonts",
        "render_cache",
        "net_name",
        "island",
        "pcbplotparams",
        "zone_defaults",
    ] {
        assert!(readme.contains(&format!("`{head}`")), "{head}");
    }
}
