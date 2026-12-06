//! Flex and rigid-flex boards (#166): read as one flat rigid board at one stack's thickness, with
//! a note naming the regions, their stacks and their bend lines. Numbers from
//! tests/boards/README.txt ("Flex and rigid-flex boards").

use altium_pcbdoc::Altium;
use board_model::{InputFormat, ReadOutcome, Severity};

const TOLERANCE: f64 = 0.001;

fn read(name: &str) -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    Ok(Altium.read(&std::fs::read(path)?)?)
}

/// The notes that name the board's regions.
fn region_notes(out: &ReadOutcome) -> Vec<(Severity, String)> {
    out.notes
        .iter()
        .filter(|n| n.message.contains("flat rigid board") || n.message.contains("layer stack"))
        .map(|n| (n.severity, n.message.clone()))
        .collect()
}

/// The depth and thickness of a copper layer in the stack.
fn copper(out: &ReadOutcome, name: &str) -> Option<(f64, f64)> {
    let layer = out.board.layers.iter().find(|l| l.name == name)?;
    layer.position.map(|p| (p.depth, p.thickness))
}

#[test]
fn rigid_flex_reads_at_the_rigid_stack_and_names_its_three_regions(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = read("rigid-flex.PcbDoc")?;
    let t = out.board.thickness.ok_or("no thickness")?;
    // Before: 1.7 (both stacks added up). The rigid stack alone is 1.6.
    assert!((t - 1.6).abs() <= TOLERANCE, "thickness {t}");
    assert_eq!(
        region_notes(&out),
        vec![(
            Severity::Warning,
            "the board is read as one flat rigid board at Board Layer Stack's thickness 1.6 mm, \
             with no bend folded; regions: Flex Region: Flex (flexible), 0.19 mm, 1 bend line \
             (90°, r 4 mm); Rigid B: Board Layer Stack, 1.6 mm; Rigid A: Board Layer Stack, \
             1.6 mm, locked in 3D"
                .to_string()
        )]
    );
    // The copper lies in the rigid stack: Dielectric 2 (Flex only) adds nothing.
    let (top, top_t) = copper(&out, "Top Layer").ok_or("no Top Layer position")?;
    let (bottom, bottom_t) = copper(&out, "Bottom Layer").ok_or("no Bottom Layer position")?;
    assert!((top - 0.01).abs() <= TOLERANCE && (top_t - 0.035).abs() <= TOLERANCE);
    assert!(
        (bottom - 1.555).abs() <= TOLERANCE,
        "bottom copper at {bottom}"
    );
    assert!((bottom_t - 0.035).abs() <= TOLERANCE);
    // Both tracks are read.
    assert_eq!(out.board.copper.len(), 2, "{:?}", out.board.copper);
    Ok(())
}

#[test]
fn flex_reads_at_its_flexible_stack_and_names_the_bend_line(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = read("flex.PcbDoc")?;
    let t = out.board.thickness.ok_or("no thickness")?;
    assert!((t - 0.19).abs() <= TOLERANCE, "thickness {t}");
    assert_eq!(
        region_notes(&out),
        vec![(
            Severity::Warning,
            "the board is read as one flat rigid board at Board Layer Stack's thickness 0.19 mm, \
             with no bend folded; regions: Flex Region: Board Layer Stack (flexible), 0.19 mm, \
             1 bend line (90°, r 0.254 mm)"
                .to_string()
        )]
    );
    let (bottom, _) = copper(&out, "Bottom Layer").ok_or("no Bottom Layer position")?;
    assert!(
        (bottom - 0.145).abs() <= TOLERANCE,
        "bottom copper at {bottom}"
    );
    assert_eq!(out.board.copper.len(), 1);
    Ok(())
}

#[test]
fn a_plain_board_gets_no_region_note() -> Result<(), Box<dyn std::error::Error>> {
    for name in [
        "empty-outline.PcbDoc",
        "four-layer.PcbDoc",
        "all-features.PcbDoc",
    ] {
        let out = read(name)?;
        assert!(region_notes(&out).is_empty(), "{name}: {:?}", out.notes);
    }
    Ok(())
}
