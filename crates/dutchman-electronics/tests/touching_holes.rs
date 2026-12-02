//! We check the construction numbers in each original CC0 fixture's README.txt.
#![cfg(feature = "kicad")]
use board_model::{Contour, InputFormat, Segment, Severity};
use dutchman_electronics::package;
use kicad_pcb::KiCad;
use std::path::Path;

fn area(contour: &Contour) -> f64 {
    contour
        .segments
        .iter()
        .map(|segment| match *segment {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let a = start_deg.to_radians();
                let b = end_deg.to_radians();
                let theta = segment.sweep_deg().unwrap_or_default().to_radians();
                (radius * center.x * (b.sin() - a.sin()) - radius * center.y * (b.cos() - a.cos())
                    + radius * radius * theta)
                    / 2.0
            }
        })
        .sum::<f64>()
        .abs()
}

#[test]
fn kicad_slot_contacts_reach_the_board_and_plating() -> Result<(), Box<dyn std::error::Error>> {
    for (name, merged, separate) in [
        ("overlap", 1, 0),
        ("turned-overlap", 1, 0),
        ("edge-touch", 1, 0),
        ("point-touch", 0, 2),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kicad-pcb/tests/boards")
            .join(format!("k10-holes-{name}.kicad_pcb"));
        let bytes = std::fs::read(&path)?;
        let outcome = KiCad.read(&bytes)?;
        let board = &outcome.board;
        let step = board_step::write(board, name)?;
        assert_eq!(step.merged.len(), merged, "{name}");
        assert_eq!(step.holes.len(), separate, "{name}");
        assert_eq!(step.plated_holes_cut(), 2, "{name}");
        // README construction: overlapping capsules extend the straight section from
        // 2 to 3 mm; touching capsules retain two disjoint 2 x 1 mm interiors.
        let expected_area = if name.contains("overlap") {
            3.0 + std::f64::consts::PI / 4.0
        } else {
            4.0 + std::f64::consts::PI / 2.0
        };
        let removed_area: f64 = step
            .merged
            .iter()
            .filter_map(|m| m.outline.as_ref())
            .map(area)
            .chain(
                step.holes
                    .iter()
                    .filter_map(|h| h.shape.map(|s| area(&s.outline(h.at, 0.0)))),
            )
            .sum();
        assert!(
            (removed_area - expected_area).abs() < 0.001,
            "{name}: {removed_area}"
        );
        assert!(
            step.notes.iter().all(|n| n.severity != Severity::Dropped),
            "{name}: {:?}",
            step.notes
        );
        // README: 50 x 30 mm, with a 1.51 mm substrate inside the copper stack.
        assert!((step.thickness - 1.51).abs() < 0.001, "{name}");
        let pkg = package::build(&path, &bytes, &[], &[], Default::default())?;
        let (_, plating) = pkg
            .files
            .iter()
            .find(|(n, _)| n == "plating.step")
            .ok_or("the plated slots have no lining")?;
        let text = std::str::from_utf8(plating)?;
        assert_eq!(
            text.matches("MANIFOLD_SOLID_BREP(").count(),
            merged + separate,
            "{name}"
        );
    }
    Ok(())
}
