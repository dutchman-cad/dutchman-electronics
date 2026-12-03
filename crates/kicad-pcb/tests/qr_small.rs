//! The compact CC0 QR fixture keeps both ink faces and a mask opening.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Graphic, InputFormat, Segment};
use kicad_pcb::KiCad;

#[test]
fn small_qr_board_keeps_its_outline_mask_and_both_silkscreens() {
    let outcome = KiCad
        .read(include_bytes!("boards/k10-qr-small.kicad_pcb"))
        .unwrap();
    let board = outcome.board;
    assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
    let mut bounds = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for segment in &board.outline.outer.segments {
        if let Segment::Line { from, to } = segment {
            for p in [from, to] {
                bounds.0 = bounds.0.min(p.x);
                bounds.1 = bounds.1.min(p.y);
                bounds.2 = bounds.2.max(p.x);
                bounds.3 = bounds.3.max(p.y);
            }
        }
    }
    for (actual, expected) in [bounds.0, bounds.1, bounds.2, bounds.3]
        .into_iter()
        .zip([0.0, -30.0, 36.0, 0.0])
    {
        assert!((actual - expected).abs() < 0.001);
    }
    assert!(board.outline.cutouts.is_empty());
    assert!(!board.mask_openings.is_empty());
    for name in ["F.SilkS", "B.SilkS"] {
        let layer = board.layers.iter().position(|l| l.name == name).unwrap();
        assert!(
            board.graphics.iter().any(|g| matches!(g,
            Graphic::Area { layer: at, .. } if *at == layer)),
            "{name}"
        );
    }
    // Captions are hidden; only the knockout symbol carries an empty text
    // whose knockout shape cuts the modules out of the silkscreen.
    assert_eq!(board.texts.len(), 1);
    assert!(board.texts[0].content.is_empty());
    assert!(board.texts[0].knockout_shape.is_some());
    assert!(board.copper.is_empty());
}

/// Cell centers from the independent KiCad 10.0.8 polygon probe, in the
/// symbol frame: columns right, rows down, before bottom reflection/rotation.
#[test]
fn small_qr_modules_match_every_independent_polygon_cell() {
    let samples: serde_json::Value =
        serde_json::from_str(include_str!("boards/k10-qr-small.matrices.json")).unwrap();
    let board = KiCad
        .read(include_bytes!("boards/k10-qr-small.kicad_pcb"))
        .unwrap()
        .board;
    let mut differences = Vec::new();
    for (index, sample) in samples.as_array().unwrap().iter().enumerate() {
        let layer_name = sample["layer"].as_str().unwrap();
        let layer = board
            .layers
            .iter()
            .position(|l| l.name == layer_name)
            .unwrap();
        let contours: Vec<_> = if layer_name == "F.Mask" {
            board
                .mask_openings
                .iter()
                .map(|o| &o.contour)
                .collect()
        } else if sample["knockout"].as_bool().unwrap() {
            board.texts[0]
                .knockout_shape
                .as_ref()
                .unwrap()
                .holes
                .iter()
                .collect()
        } else {
            board
                .graphics
                .iter()
                .filter_map(|g| match g {
                    Graphic::Area {
                        layer: at, contour, ..
                    } if *at == layer => Some(contour),
                    _ => None,
                })
                .collect()
        };
        let rows = sample["rows"].as_array().unwrap();
        let n = rows.len();
        let mut actual = vec![vec![false; n]; n];
        let (sin, cos) = sample["angle"].as_f64().unwrap().to_radians().sin_cos();
        for contour in contours {
            let points: Vec<_> = contour
                .segments
                .iter()
                .filter_map(|s| match s {
                    Segment::Line { from, .. } => Some(from),
                    _ => None,
                })
                .collect();
            assert_eq!(points.len(), 4);
            let dx = points.iter().map(|p| p.x).sum::<f64>() / 4.0 - sample["x"].as_f64().unwrap();
            let dy = points.iter().map(|p| p.y).sum::<f64>() / 4.0 + sample["y"].as_f64().unwrap();
            let mut x = dx * cos + dy * sin;
            if layer_name.starts_with("B.") {
                x = -x;
            }
            let y = -dx * sin + dy * cos;
            let col = ((x + 3.0) * n as f64 / 6.0).floor() as usize;
            let row = ((3.0 - y) * n as f64 / 6.0).floor() as usize;
            assert!(
                col < n && row < n,
                "symbol {}: module outside bounds",
                index + 1
            );
            assert!(!actual[row][col], "duplicate module {col},{row}");
            actual[row][col] = true;
        }
        println!("symbol {}:", index + 1);
        for (row, expected) in rows.iter().enumerate() {
            let dump: String = actual[row]
                .iter()
                .map(|&bit| if bit { '1' } else { '0' })
                .collect();
            println!("{dump}");
            for (col, bit) in expected.as_str().unwrap().bytes().enumerate() {
                if actual[row][col] != (bit == b'1') {
                    differences.push((index + 1, col, row, bit == b'1', actual[row][col]));
                }
            }
        }
    }
    assert!(
        differences.is_empty(),
        "(symbol, column, row, expected, actual): {differences:?}"
    );
}
