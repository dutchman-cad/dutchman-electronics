//! Compare our CC0 exports with their KiCad source, before package tessellation.
#![cfg(all(
    feature = "kicad",
    feature = "odbpp",
    feature = "ipc2581",
    feature = "gerber"
))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Board, Contour, CopperItem, Graphic, InputFormat, Point, ReadError, Segment};
use std::path::{Path, PathBuf};

fn fixture(crate_name: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../{crate_name}/tests/boards/{name}"))
}

fn kicad(name: &str) -> Board {
    kicad_pcb::KiCad
        .read(&std::fs::read(fixture("kicad-pcb", &format!("{name}.kicad_pcb"))).unwrap())
        .unwrap()
        .board
}

struct Folder(PathBuf);
impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) => {
                assert!(bytes.len() <= most);
                Ok(Some(bytes))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }

    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        use std::io::Read;
        match std::fs::File::open(self.0.join(path)) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(most as u64).read_to_end(&mut bytes).unwrap();
                Ok(Some(bytes))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }
}

fn odb(name: &str) -> Board {
    let root = fixture("odbpp", name);
    odbpp::read_job(
        &std::fs::read(root.join("misc/info")).unwrap(),
        &std::fs::read(root.join("matrix/matrix")).unwrap(),
    )
    .unwrap()
    .read(&Folder(root))
    .unwrap()
    .board
}

fn arc(center: Point, radius: f64, start_deg: f64, end_deg: f64) -> Segment {
    Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise: false,
    }
}

// TrackArc and Graphic::Arc have an implicit counter-clockwise direction.
fn strokes(board: &Board) -> Vec<(Segment, f64)> {
    let mut out = Vec::new();
    for item in &board.copper {
        if let CopperItem::TrackArc {
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } = *item
        {
            out.push((arc(center, radius, start_deg, end_deg), width));
        }
    }
    for item in &board.graphics {
        match item {
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => out.push((arc(*center, *radius, *start_deg, *end_deg), *width)),
            Graphic::Path { contour, width, .. } => {
                // A circle may be stored as four adjacent quarter arcs. We
                // compare that closed path as one circle, as KiCad stores it.
                let pieces = &contour.segments;
                if let Some(Segment::Arc { center, radius, .. }) = pieces.first() {
                    let circular = pieces.iter().all(|s| {
                        matches!(s,
                        Segment::Arc { center: c, radius: r, clockwise: false, .. }
                        if near(c.x, center.x) && near(c.y, center.y) && near(*r, *radius))
                    });
                    let sweep: f64 = pieces.iter().filter_map(Segment::sweep_deg).sum();
                    if circular && angle_near(sweep, 360.0) && sweep > 0.0 {
                        out.push((arc(*center, *radius, 0.0, 0.0), *width));
                        continue;
                    }
                }
                out.extend(
                    pieces
                        .iter()
                        .filter(|s| matches!(s, Segment::Arc { .. }))
                        .cloned()
                        .map(|s| (s, *width)),
                );
            }
            _ => {}
        }
    }
    out
}

fn outline(board: &Board) -> Vec<Segment> {
    std::iter::once(&board.outline.outer)
        .chain(&board.outline.cutouts)
        .flat_map(|c| &c.segments)
        .filter(|s| matches!(s, Segment::Arc { .. }))
        .cloned()
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}
fn angle_near(a: f64, b: f64) -> bool {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() <= 0.001
}
fn same(a: &Segment, b: &Segment) -> bool {
    match (a, b) {
        (
            Segment::Arc {
                center: a,
                radius: ar,
                start_deg: sa,
                end_deg: ea,
                clockwise: ca,
            },
            Segment::Arc {
                center: b,
                radius: br,
                start_deg: sb,
                end_deg: eb,
                clockwise: cb,
            },
        ) => {
            near(a.x, b.x)
                && near(a.y, b.y)
                && near(*ar, *br)
                && angle_near(*sa, *sb)
                && angle_near(*ea, *eb)
                && ca == cb
        }
        _ => false,
    }
}
fn compare(expected: Vec<Segment>, mut actual: Vec<Segment>, context: &str) {
    assert!(!expected.is_empty(), "{context}: no reference arcs");
    assert_eq!(expected.len(), actual.len(), "{context}: arc count");
    for arc in expected {
        let index = actual
            .iter()
            .position(|s| same(&arc, s))
            .unwrap_or_else(|| panic!("{context}: missing {arc:?}; got {actual:?}"));
        actual.remove(index);
    }
}

#[test]
fn outline_track_and_graphic_arcs_agree_with_kicad() {
    for name in [
        "k10-outline-shapes",
        "k10-one-track-arc-via",
        "k10-silkscreen",
    ] {
        let reference = kicad(name);
        let ipc = ipc2581::Ipc2581
            .read(&std::fs::read(fixture("ipc2581", &format!("{name}.xml"))).unwrap())
            .unwrap()
            .board;
        for (format, board) in [("ODB++", odb(name)), ("IPC-2581", ipc)] {
            let context = format!("{name} {format}");
            if name == "k10-outline-shapes" {
                compare(outline(&reference), outline(&board), &context);
            } else {
                compare(
                    strokes(&reference).into_iter().map(|(s, _)| s).collect(),
                    strokes(&board).into_iter().map(|(s, _)| s).collect(),
                    &context,
                );
            }
        }
    }
}

fn distance(p: Point, a: Point, b: Point) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

#[test]
fn gerber_outline_arcs_and_stroke_endpoints_agree_with_kicad() {
    let reference = kicad("k10-all-features");
    let root = fixture("gerber", "kicad-all-features");
    let files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            gerber::SetFile {
                name: path.file_name().unwrap().to_string_lossy().into_owned(),
                bytes: std::fs::read(path).unwrap(),
            }
        })
        .filter(|f| gerber::is_set_file(&f.bytes))
        .collect();
    let board = gerber::read_set("k10-all-features-job.gbrjob", &files)
        .unwrap()
        .board;
    compare(outline(&reference), outline(&board), "Gerber outline");
    // Gerber copper and legend strokes become filled polygons of line pieces.
    // Compare both endpoints on both offset edges (radius +/- half the stroke
    // width), rather than asking those polygon boundaries for a centerline arc.
    let mut boundaries: Vec<&Contour> = Vec::new();
    for item in &board.copper {
        if let CopperItem::Region { contour, holes, .. } = item {
            boundaries.push(contour);
            boundaries.extend(holes);
        }
    }
    for item in &board.graphics {
        if let Graphic::Area { contour, holes, .. } = item {
            boundaries.push(contour);
            boundaries.extend(holes);
        }
    }
    let arcs = strokes(&reference);
    assert!(!arcs.is_empty());
    for (s, width) in arcs {
        if let Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } = s
        {
            for angle in [start_deg, end_deg] {
                for r in [radius - width / 2.0, radius + width / 2.0] {
                    let p = Point {
                        x: center.x + r * angle.to_radians().cos(),
                        y: center.y + r * angle.to_radians().sin(),
                    };
                    let nearest = boundaries
                        .iter()
                        .flat_map(|c| &c.segments)
                        .filter_map(|s| match *s {
                            Segment::Line { from, to } => Some(distance(p, from, to)),
                            _ => None,
                        })
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        nearest <= 0.001,
                        "{s:?}: endpoint {p:?} is {nearest} mm from Gerber"
                    );
                }
            }
        }
    }
}
