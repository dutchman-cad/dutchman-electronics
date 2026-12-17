//! Compare reader geometry before overlay clipping or tessellation.
#![cfg(all(feature = "kicad", feature = "gerber", feature = "odbpp", feature = "ipc2581"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use board_model::{Board, Graphic, InputFormat, LayerKind, Point, ReadError, Segment, Side};
use std::path::{Path, PathBuf};

type Failure = Box<dyn std::error::Error>;

fn boards(crate_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_name)
        .join("tests/boards")
}

struct Folder(PathBuf);
impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

fn odb(name: &str) -> Result<Board, Failure> {
    let root = boards("odbpp").join(name);
    Ok(odbpp::read_job(
        &std::fs::read(root.join(odbpp::INFO_PATH))?,
        &std::fs::read(root.join(odbpp::MATRIX_PATH))?,
    )?
    .read(&Folder(root))?
    .board)
}

#[derive(Debug, Default)]
struct Drawing {
    strokes: usize,
    length: f64,
    bounds: Option<[f64; 4]>,
}
impl Drawing {
    fn point(&mut self, p: Point) {
        self.bounds = Some(match self.bounds {
            None => [p.x, p.y, p.x, p.y],
            Some([x0, y0, x1, y1]) => [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
        });
    }
    fn segment(&mut self, s: &Segment) {
        match *s {
            Segment::Line { from, to } => {
                self.strokes += 1;
                self.length += (to.x - from.x).hypot(to.y - from.y);
                self.point(from);
                self.point(to);
            }
            Segment::Arc { center, radius, start_deg, .. } => {
                let sweep = s.sweep_deg().unwrap();
                self.strokes += 1;
                self.length += radius * sweep.to_radians().abs();
                let at = |a: f64| Point {
                    x: center.x + radius * a.to_radians().cos(),
                    y: center.y + radius * a.to_radians().sin(),
                };
                self.point(at(start_deg));
                self.point(at(start_deg + sweep));
                for a in [0.0, 90.0, 180.0, 270.0] {
                    let distance = if sweep > 0.0 {
                        (a - start_deg).rem_euclid(360.0)
                    } else {
                        (start_deg - a).rem_euclid(360.0)
                    };
                    if distance <= sweep.abs() + 1e-9 {
                        self.point(at(a));
                    }
                }
            }
        }
    }
}

fn pieces(g: &Graphic) -> (usize, Vec<Segment>) {
    match g {
        Graphic::Line { layer, from, to, .. } => (*layer, vec![Segment::Line { from: *from, to: *to }]),
        Graphic::Arc { layer, center, radius, start_deg, end_deg, .. } => (*layer, vec![Segment::Arc {
            center: *center, radius: *radius, start_deg: *start_deg, end_deg: *end_deg, clockwise: false,
        }]),
        Graphic::Path { layer, contour, .. } | Graphic::Area { layer, contour, .. } => (*layer, contour.segments.clone()),
    }
}

fn drawing(board: &Board, side: Side, keep: impl Fn(Point) -> bool) -> Drawing {
    let mut out = Drawing::default();
    let mut arcs = std::collections::BTreeMap::<String, (usize, f64)>::new();
    for g in &board.graphics {
        let (layer, segments) = pieces(g);
        if !board.layers.get(layer).is_some_and(|l| l.kind == LayerKind::Silkscreen && l.side == Some(side)) {
            continue;
        }
        let mut item = Drawing::default();
        for s in &segments {
            item.segment(s);
        }
        let Some([x0, y0, x1, y1]) = item.bounds else { continue };
        if !keep(Point { x: x0, y: y0 }) || !keep(Point { x: x1, y: y1 }) {
            continue;
        }
        // A circular outline may be stored as one arc or four corner arcs. Count it once.
        let circle = segments.iter().all(|s| matches!(s, Segment::Arc { .. }))
            && (segments.iter().filter_map(Segment::sweep_deg).map(f64::abs).sum::<f64>() - 360.0).abs() < 1e-6;
        let count = if circle { 1 } else { item.strokes };
        if segments.iter().all(|s| matches!(s, Segment::Arc { .. })) {
            if let Some(Segment::Arc { center, radius, .. }) = segments.first() {
                let key = format!("{:.3},{:.3},{:.3}", center.x, center.y, radius);
                let entry = arcs.entry(key).or_default();
                entry.0 += count;
                entry.1 += segments.iter().filter_map(Segment::sweep_deg).map(f64::abs).sum::<f64>();
            }
        }
        out.strokes += count;
        out.length += item.length;
        out.point(Point { x: x0, y: y0 });
        out.point(Point { x: x1, y: y1 });
    }
    for (count, sweep) in arcs.values() {
        if (*sweep - 360.0).abs() < 1e-6 {
            out.strokes -= count - 1;
        }
    }
    out
}

fn compare(reference: &Drawing, export: &Drawing, label: &str) {
    assert_eq!(reference.strokes, export.strokes, "{label}: stroke count");
    assert!((reference.length - export.length).abs() <= 0.01, "{label}: length {reference:?} != {export:?}");
    match (reference.bounds, export.bounds) {
        (Some(a), Some(b)) => {
            for (a, b) in a.into_iter().zip(b) {
                assert!((a - b).abs() <= 0.001, "{label}: bounds {reference:?} != {export:?}");
            }
        }
        (a, b) => assert_eq!(a, b, "{label}: empty side"),
    }
}

#[test]
fn k10_silkscreen_odb_and_ipc_geometry_agrees() -> Result<(), Failure> {
    let reference = kicad_pcb::KiCad.read(&std::fs::read(boards("kicad-pcb").join("k10-silkscreen.kicad_pcb"))?)?.board;
    let ipc = ipc2581::Ipc2581.read(&std::fs::read(boards("ipc2581").join("k10-silkscreen.xml"))?)?.board;
    let odb = odb("k10-silkscreen")?;
    // HELLO is a Text in KiCad, but the exports flatten it to strokes. The observed export
    // coordinates in k10-silkscreen.xml and f.silkscreen/features put all those strokes at
    // x=126..134, y=-123..-121. They cannot be compared as native text objects.
    let nontext = |p: Point| !(p.x > 125.0 && p.x < 134.0 && p.y > -124.0 && p.y < -120.0);
    assert_eq!(reference.texts.iter().filter(|t| t.content == "HELLO").count(), 1);
    for side in [Side::Top, Side::Bottom] {
        let expected = drawing(&reference, side, nontext);
        assert_eq!(expected.strokes, if side == Side::Top { 6 } else { 0 });
        for (label, board) in [("ODB++", &odb), ("IPC-2581", &ipc)] {
            compare(&expected, &drawing(board, side, nontext), label);
            if side == Side::Top {
                // Both exports retain the lettering as additional drawn strokes.
                assert!(drawing(board, side, |_| true).strokes > expected.strokes);
            }
        }
    }
    Ok(())
}

#[test]
fn k10_gerber_drawn_outlines_agree() -> Result<(), Failure> {
    let reference = kicad_pcb::KiCad.read(&std::fs::read(boards("kicad-pcb").join("k10-all-features.kicad_pcb"))?)?.board;
    let root = boards("gerber").join("kicad-all-features");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            let bytes = std::fs::read(entry.path())?;
            if gerber::is_set_file(&bytes) {
                files.push(gerber::SetFile { name: entry.file_name().to_string_lossy().into_owned(), bytes });
            }
        }
    }
    let export = gerber::read_set("k10-all-features-job.gbrjob", &files)?.board;
    // The source's free line, quarter arc, circle, rectangle, and polygon occupy this band.
    // Text (including the embedded font's filled regions) and the filled disk at (165,-148)
    // are outside it. This compares drawn outlines rather than font-dependent lettering.
    let outlines = |p: Point| p.x >= 149.0 && p.y >= -125.0 && p.y <= -118.0;
    for side in [Side::Top, Side::Bottom] {
        let expected = drawing(&reference, side, outlines);
        assert_eq!(expected.strokes, if side == Side::Top { 11 } else { 0 });
        compare(&expected, &drawing(&export, side, outlines), "Gerber");
    }
    Ok(())
}
