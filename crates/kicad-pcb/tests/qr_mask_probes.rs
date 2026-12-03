//! Independent KiCad polygon samples keep STEP mask artifacts out of QR encoding.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{InputFormat, Segment};
use kicad_pcb::KiCad;

#[test]
fn mask_modules_match_independent_raw_polygons_for_all_payloads() {
    let samples: serde_json::Value =
        serde_json::from_str(include_str!("boards/k10-qr-mask-probes.matrices.json")).unwrap();
    let encoder: serde_json::Value =
        serde_json::from_str(include_str!("boards/k10-qr-encoder.matrices.json")).unwrap();
    for sample in samples
        .as_array()
        .unwrap()
        .iter()
        .chain(encoder.as_array().unwrap())
    {
        let text = sample["text"].as_str().unwrap();
        let ecc = sample["ecc"].as_str().unwrap_or("L");
        let rows = sample["rows"].as_array().unwrap();
        let n = rows.len();
        let sizes: &[f64] = if sample["name"].is_string() {
            &[8.0]
        } else {
            &[4.0, 8.0, 16.0]
        };
        let angles: &[f64] = if sample["name"].is_string() {
            &[0.0]
        } else {
            &[0.0, 37.0, 90.0]
        };
        for layer in ["F.Mask", "B.Mask"] {
            for &size in sizes {
                for &angle in angles {
                    let source = format!(
                        r#"(kicad_pcb (version 20260206) (generator_version "10.0")
                      (layers (1 "F.Mask" user) (3 "B.Mask" user))
                      (barcode (type qr) (at 20 30 {angle}) (size {size} {size})
                      (text "{text}") (layer "{layer}") (ecc_level {ecc})
                      (text_height 1.27) (hide yes) (knockout no)))"#
                    );
                    let b = KiCad.read(source.as_bytes()).unwrap().board;
                    let mut actual = vec![vec![false; n]; n];
                    let (sin, cos) = angle.to_radians().sin_cos();
                    for opening in &b.mask_openings {
                        let points: Vec<_> = opening
                            .contour
                            .segments
                            .iter()
                            .map(|s| {
                                let Segment::Line { from, .. } = s else {
                                    panic!("QR rectangle")
                                };
                                *from
                            })
                            .collect();
                        let dx = points.iter().map(|p| p.x).sum::<f64>() / 4.0 - 20.0;
                        let dy = points.iter().map(|p| p.y).sum::<f64>() / 4.0 + 30.0;
                        let x = (dx * cos + dy * sin) * if layer == "B.Mask" { -1.0 } else { 1.0 };
                        let y = -dx * sin + dy * cos;
                        let col = ((x + size / 2.0) * n as f64 / size).floor() as usize;
                        let row = ((size / 2.0 - y) * n as f64 / size).floor() as usize;
                        assert!(!actual[row][col]);
                        actual[row][col] = true;
                    }
                    for (r, row) in rows.iter().enumerate() {
                        for (c, bit) in row.as_str().unwrap().bytes().enumerate() {
                            assert_eq!(
                                actual[r][c],
                                bit == b'1',
                                "{text} {layer} {size} {angle}: {c},{r}"
                            );
                        }
                    }
                }
            }
        }
    }
}
