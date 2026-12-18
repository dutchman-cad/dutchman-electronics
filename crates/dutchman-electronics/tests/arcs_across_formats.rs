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
/// An arc as a counterclockwise span: center, radius, start angle, and sweep.
/// Formats may store the same arc in either direction, or split it where a
/// file's drawing commands stop, so we compare spans and join touching pieces.
#[derive(Clone, Copy, Debug)]
struct Span {
    x: f64,
    y: f64,
    r: f64,
    start: f64,
    sweep: f64,
}

fn span(s: &Segment) -> Option<Span> {
    let Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    } = s
    else {
        return None;
    };
    let sweep = s.sweep_deg()?.abs();
    let start = if *clockwise { *end_deg } else { *start_deg };
    Some(Span {
        x: center.x,
        y: center.y,
        r: *radius,
        start: start.rem_euclid(360.0),
        sweep,
    })
}

fn same_circle(a: &Span, b: &Span) -> bool {
    near(a.x, b.x) && near(a.y, b.y) && near(a.r, b.r)
}

fn joined(segments: &[Segment]) -> Vec<Span> {
    let mut spans: Vec<Span> = segments.iter().filter_map(span).collect();
    loop {
        let mut merged = false;
        'outer: for i in 0..spans.len() {
            for j in 0..spans.len() {
                let (a, b) = (spans[i], spans[j]);
                if i != j
                    && same_circle(&a, &b)
                    && a.sweep + b.sweep <= 360.0 + 0.001
                    && angle_near(a.start + a.sweep, b.start)
                {
                    spans[i].sweep = a.sweep + b.sweep;
                    spans.remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged {
            return spans;
        }
    }
}

fn same(a: &Span, b: &Span) -> bool {
    let full = |s: &Span| (s.sweep - 360.0).abs() <= 0.001;
    same_circle(a, b)
        && (a.sweep - b.sweep).abs() <= 0.001
        && (full(a) && full(b) || angle_near(a.start, b.start))
}

fn compare(expected: Vec<Segment>, actual: Vec<Segment>, context: &str) {
    let expected = joined(&expected);
    let mut actual = joined(&actual);
    assert!(!expected.is_empty(), "{context}: no reference arcs");
    assert_eq!(
        expected.len(),
        actual.len(),
        "{context}: arc count\nexpected {expected:?}\nactual {actual:?}"
    );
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

/// Distance from p to an arc edge: to its circle where p lies within the
/// sweep, otherwise to the nearer end.
fn arc_distance(p: Point, s: &Segment) -> Option<f64> {
    let Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    } = *s
    else {
        return None;
    };
    let sweep = s.sweep_deg()?.abs();
    let from = if clockwise { end_deg } else { start_deg };
    let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
    let into = (angle - from).rem_euclid(360.0);
    if into <= sweep + 1e-9 {
        return Some(((p.x - center.x).hypot(p.y - center.y) - radius).abs());
    }
    let end = |deg: f64| Point {
        x: center.x + radius * deg.to_radians().cos(),
        y: center.y + radius * deg.to_radians().sin(),
    };
    let (a, b) = (end(start_deg), end(end_deg));
    Some(
        (p.x - a.x)
            .hypot(p.y - a.y)
            .min((p.x - b.x).hypot(p.y - b.y)),
    )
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
                            Segment::Arc { .. } => arc_distance(p, s),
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
