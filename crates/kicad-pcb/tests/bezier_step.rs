//! Dimensions and derivative calculations are in the board README.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
use board_model::{Graphic, InputFormat, Segment};
use kicad_pcb::KiCad;

#[test]
fn curvature_chords_match_all_controlled_tool_measurements() {
    let outcome = KiCad
        .read(include_bytes!("boards/bezier-step.kicad_pcb"))
        .unwrap();
    let measured: serde_json::Value =
        serde_json::from_str(include_str!("boards/bezier-step.points.json")).unwrap();
    for row in measured.as_array().unwrap() {
        let start = row["start"][1].as_f64().unwrap() / 1e6;
        let points = row["pts"].as_array().unwrap();
        for (layer, shift) in [("F.Cu", 0.0), ("F.SilkS", 40.0)] {
            let contour = outcome
                .board
                .graphics
                .iter()
                .find_map(|g| match g {
                    Graphic::Path {
                        layer: index,
                        contour,
                        ..
                    } if outcome.board.layers[*index].name == layer => {
                        let Segment::Line { from, .. } = contour.segments.first()? else {
                            return None;
                        };
                        ((from.y + start).abs() < 1e-6).then_some(contour)
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(contour.segments.len() + 1, points.len(), "row {start}");
            for (i, segment) in contour.segments.iter().enumerate() {
                let Segment::Line { from, to } = segment else {
                    panic!("centerline is chorded")
                };
                for (p, q) in [(from, &points[i]), (to, &points[i + 1])] {
                    assert!((p.x - shift - q[0].as_f64().unwrap()).abs() <= 0.0000011);
                    assert!((p.y + q[1].as_f64().unwrap()).abs() <= 0.0000011);
                }
            }
        }
    }
}
