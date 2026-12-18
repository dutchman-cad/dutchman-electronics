//! We compare our CC0 k10 boards with their manufacturing exports, one text at a time.
#![cfg(all(feature = "kicad", feature = "ipc2581", feature = "odbpp"))]
#![allow(clippy::expect_used, clippy::indexing_slicing)]

use board_model::{Board, Graphic, InputFormat, LayerKind, Point, ReadError, Side};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Folder(PathBuf);
impl odbpp::Tree for Folder {
    fn file(&self, name: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(name)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }
    fn head(&self, name: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(name, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn bounds(lines: &[(Point, Point, f64)]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for (a, z, pen) in lines {
        for p in [a, z] {
            b[0] = b[0].min(p.x - pen / 2.0);
            b[1] = b[1].min(p.y - pen / 2.0);
            b[2] = b[2].max(p.x + pen / 2.0);
            b[3] = b[3].max(p.y + pen / 2.0);
        }
    }
    b
}

fn compare(reference: &Board, export: &Board, label: &str) -> usize {
    let mut checked = 0;
    for text in &reference.texts {
        let layer = &reference.layers[text.layer];
        if layer.kind != LayerKind::Silkscreen {
            continue;
        }
        assert!(matches!(layer.side, Some(Side::Top | Side::Bottom)));
        let context = format!("{label} {:?} {:?}", layer.side, text.content);
        if let Some(actual) = export
            .texts
            .iter()
            .find(|t| t.content == text.content && export.layers[t.layer].side == layer.side)
        {
            assert!(
                distance(actual.at, text.at) <= 0.001,
                "{context}: insertion"
            );
            assert!(
                (actual.height - text.height).abs() <= 0.001,
                "{context}: height"
            );
            let angle = (actual.rotation_deg - text.rotation_deg + 180.0).rem_euclid(360.0) - 180.0;
            assert!(angle.abs() <= 0.001, "{context}: rotation");
            assert_eq!(actual.mirrored, text.mirrored, "{context}: mirror");
        } else {
            // These exports retain glyph strokes, not text anchors, heights, or angles.
            // We compare each text's ink bounding box, including half the stroke width,
            // against the KiCad reading rendered with its font, justification, and mirror.
            let drawn = super::text::draw(text).expect("drawable fixture text");
            assert_eq!(drawn.missing, 0, "{context}");
            assert_eq!(drawn.cut, 0, "{context}");
            let expected: Vec<_> = drawn
                .strokes
                .iter()
                .flat_map(|s| s.windows(2))
                .map(|p| (p[0], p[1], drawn.pen))
                .collect();
            assert!(!expected.is_empty(), "{context}");
            let mut candidates = Vec::new();
            for graphic in &export.graphics {
                let (i, segments, width) = match graphic {
                    Graphic::Line {
                        layer,
                        from,
                        to,
                        width,
                        ..
                    } => (
                        *layer,
                        vec![board_model::Segment::Line {
                            from: *from,
                            to: *to,
                        }],
                        *width,
                    ),
                    Graphic::Path {
                        layer,
                        contour,
                        width,
                        ..
                    } => (*layer, contour.segments.clone(), *width),
                    _ => continue,
                };
                if export.layers[i].kind != LayerKind::Silkscreen
                    || export.layers[i].side != layer.side
                {
                    continue;
                }
                for segment in segments {
                    if let board_model::Segment::Line { from, to } = segment {
                        candidates.push((from, to, width));
                    }
                }
            }
            let mut actual = Vec::new();
            for (a, b, _) in &expected {
                // Match a stroke in either direction. The one-millimeter search radius
                // identifies nearby glyph strokes; it is not the comparison tolerance.
                let (score, line) = candidates
                    .iter()
                    .map(|line| {
                        let (c, d, _) = *line;
                        let score = (distance(*a, c) + distance(*b, d))
                            .min(distance(*a, d) + distance(*b, c));
                        (score, line)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("export strokes");
                assert!(score < 1.0, "{context}: missing stroke");
                actual.push(*line);
            }
            // Curved glyph strokes (the bowl of a U) are polylines, and a renderer may split
            // a curve into a different number of pieces, which moves its extreme point by a
            // few micrometers (k10-model-placements' U4: 0.008 mm).
            for (a, b) in bounds(&expected).into_iter().zip(bounds(&actual)) {
                assert!((a - b).abs() <= 0.01, "{context}: bounds {a} != {b}");
            }
        }
        checked += 1;
    }
    checked
}

#[test]
fn k10_text_agrees_across_formats() -> Result<()> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut boards = 0;
    let mut texts = 0;
    for entry in std::fs::read_dir(crates.join("odbpp/tests/boards"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type()?.is_dir() || !name.starts_with("k10-") {
            continue;
        }
        let source = crates
            .join("kicad-pcb/tests/boards")
            .join(format!("{name}.kicad_pcb"));
        let ipc = crates
            .join("ipc2581/tests/boards")
            .join(format!("{name}.xml"));
        if !source.is_file() || !ipc.is_file() {
            continue;
        }
        let reference = kicad_pcb::KiCad.read(&std::fs::read(source)?)?.board;
        let ipc = ipc2581::Ipc2581.read(&std::fs::read(ipc)?)?.board;
        let job = odbpp::read_job(
            &std::fs::read(entry.path().join(odbpp::INFO_PATH))?,
            &std::fs::read(entry.path().join(odbpp::MATRIX_PATH))?,
        )?;
        let odb = job.read(&Folder(entry.path()))?.board;
        texts += compare(&reference, &ipc, &format!("{name} IPC-2581"));
        compare(&reference, &odb, &format!("{name} ODB++"));
        boards += 1;
    }
    assert!(boards >= 10, "fixture coverage: {boards}");
    assert!(texts > 0, "no text comparisons");
    Ok(())
}
