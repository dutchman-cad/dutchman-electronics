//! Compare reader geometry before overlay clipping or tessellation.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "odbpp",
    feature = "ipc2581"
))]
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
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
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
        Graphic::Line {
            layer, from, to, ..
        } => (
            *layer,
            vec![Segment::Line {
                from: *from,
                to: *to,
            }],
        ),
        Graphic::Arc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => (
            *layer,
            vec![Segment::Arc {
                center: *center,
                radius: *radius,
                start_deg: *start_deg,
                end_deg: *end_deg,
                clockwise: false,
            }],
        ),
        Graphic::Path { layer, contour, .. } | Graphic::Area { layer, contour, .. } => {
            (*layer, contour.segments.clone())
        }
    }
}

fn drawing(board: &Board, side: Side, keep: impl Fn(Point) -> bool) -> Drawing {
    let mut out = Drawing::default();
    let mut arcs = std::collections::BTreeMap::<String, (usize, f64)>::new();
    for g in &board.graphics {
        let (layer, segments) = pieces(g);
        if !board
            .layers
            .get(layer)
            .is_some_and(|l| l.kind == LayerKind::Silkscreen && l.side == Some(side))
        {
            continue;
        }
        let mut item = Drawing::default();
        for s in &segments {
            item.segment(s);
        }
        let Some([x0, y0, x1, y1]) = item.bounds else {
            continue;
        };
        if !keep(Point { x: x0, y: y0 }) || !keep(Point { x: x1, y: y1 }) {
            continue;
        }
        // A circular outline may be stored as one arc or four corner arcs. Count it once.
        let circle = segments.iter().all(|s| matches!(s, Segment::Arc { .. }))
            && (segments
                .iter()
                .filter_map(Segment::sweep_deg)
                .map(f64::abs)
                .sum::<f64>()
                - 360.0)
                .abs()
                < 1e-6;
        let count = if circle { 1 } else { item.strokes };
        if segments.iter().all(|s| matches!(s, Segment::Arc { .. })) {
            if let Some(Segment::Arc { center, radius, .. }) = segments.first() {
                let key = format!("{:.3},{:.3},{:.3}", center.x, center.y, radius);
                let entry = arcs.entry(key).or_default();
                entry.0 += count;
                entry.1 += segments
                    .iter()
                    .filter_map(Segment::sweep_deg)
                    .map(f64::abs)
                    .sum::<f64>();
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

/// Gerber keeps silkscreen as its drawn image: each stroke is read as the filled outline of
/// its ink, not as a centerline, so stroke counts and lengths do not carry over. The ink must
/// still cover the centerline bounds and reach past them by no more than half a stroke width
/// (KiCad silkscreen strokes on these boards are under 1 mm wide).
fn compare_ink_bounds(reference: &Drawing, export: &Drawing, label: &str) {
    let (Some([a0, b0, a1, b1]), Some([x0, y0, x1, y1])) = (reference.bounds, export.bounds) else {
        assert_eq!(
            reference.bounds.is_some(),
            export.bounds.is_some(),
            "{label}: empty side"
        );
        return;
    };
    for outward in [a0 - x0, b0 - y0, x1 - a1, y1 - b1] {
        assert!(
            (-0.001..=0.5).contains(&outward),
            "{label}: ink bounds {export:?} vs centerline {reference:?}"
        );
    }
}

fn compare(reference: &Drawing, export: &Drawing, label: &str) {
    assert_eq!(reference.strokes, export.strokes, "{label}: stroke count");
    assert!(
        (reference.length - export.length).abs() <= 0.01,
        "{label}: length {reference:?} != {export:?}"
    );
    match (reference.bounds, export.bounds) {
        (Some(a), Some(b)) => {
            for (a, b) in a.into_iter().zip(b) {
                assert!(
                    (a - b).abs() <= 0.001,
                    "{label}: bounds {reference:?} != {export:?}"
                );
            }
        }
        (a, b) => assert_eq!(a, b, "{label}: empty side"),
    }
}

#[test]
fn k10_silkscreen_odb_and_ipc_geometry_agrees() -> Result<(), Failure> {
    let reference = kicad_pcb::KiCad
        .read(&std::fs::read(
            boards("kicad-pcb").join("k10-silkscreen.kicad_pcb"),
        )?)?
        .board;
    let ipc = ipc2581::Ipc2581
        .read(&std::fs::read(
            boards("ipc2581").join("k10-silkscreen.xml"),
        )?)?
        .board;
    let odb = odb("k10-silkscreen")?;
    // HELLO is a Text in KiCad, but the exports flatten it to strokes. The observed export
    // coordinates in k10-silkscreen.xml and f.silkscreen/features put all those strokes at
    // x=126..134, y=-123..-121. They cannot be compared as native text objects.
    let nontext = |p: Point| !(p.x > 125.0 && p.x < 134.0 && p.y > -124.0 && p.y < -120.0);
    assert_eq!(
        reference
            .texts
            .iter()
            .filter(|t| t.content == "HELLO")
            .count(),
        1
    );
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
    let reference = kicad_pcb::KiCad
        .read(&std::fs::read(
            boards("kicad-pcb").join("k10-all-features.kicad_pcb"),
        )?)?
        .board;
    let export = gerber_all_features()?;
    // The source's free line, quarter arc, circle, rectangle, and polygon occupy this band.
    // Text (including the embedded font's filled regions) and the filled disk at (165,-148)
    // are outside it. This compares drawn outlines rather than font-dependent lettering.
    let outlines = |p: Point| p.x >= 149.0 && p.y >= -125.0 && p.y <= -118.0;
    for side in [Side::Top, Side::Bottom] {
        let expected = drawing(&reference, side, outlines);
        assert_eq!(expected.strokes, if side == Side::Top { 11 } else { 0 });
        compare_ink_bounds(&expected, &drawing(&export, side, outlines), "Gerber");
    }
    Ok(())
}

fn gerber_all_features() -> Result<Board, Failure> {
    let root = boards("gerber").join("kicad-all-features");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            let bytes = std::fs::read(entry.path())?;
            if gerber::is_set_file(&bytes) {
                files.push(gerber::SetFile {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    bytes,
                });
            }
        }
    }
    Ok(gerber::read_set("k10-all-features-job.gbrjob", &files)?.board)
}

fn text_board(reference: &Board, content: &str) -> Board {
    let text = reference
        .texts
        .iter()
        .find(|t| t.content == content)
        .expect("fixture text");
    let (paths, width) =
        dutchman_electronics::overlay::stroke_text_paths(text).expect("complete stroke font");
    let mut board = reference.clone();
    board.graphics = paths
        .into_iter()
        .map(|path| Graphic::Path {
            layer: text.layer,
            contour: board_model::Contour {
                segments: path
                    .windows(2)
                    .map(|pair| Segment::Line {
                        from: pair[0],
                        to: pair[1],
                    })
                    .collect(),
            },
            width,
            owner: None,
        })
        .collect();
    board.texts.clear();
    board
}

fn in_box(p: Point, bounds: [f64; 4]) -> bool {
    p.x >= bounds[0] && p.y >= bounds[1] && p.x <= bounds[2] && p.y <= bounds[3]
}

fn check_text(reference: &Board, export: &Board, content: &str, side: Side, image: bool) {
    let native = text_board(reference, content);
    let expected = drawing(&native, side, |_| true);
    assert!(expected.length > 0.0);
    let [x0, y0, x1, y1] = expected.bounds.expect("letter bounds");
    let window = [x0 - 0.5, y0 - 0.5, x1 + 0.5, y1 + 0.5];
    // Native KiCad text retains its string, font, and anchor. These exports discard those
    // editable properties but keep the same centerline segments (polylines may be split).
    let actual = drawing(export, side, |p| in_box(p, window));
    if image {
        compare_ink_bounds(&expected, &actual, content);
    } else {
        compare(&expected, &actual, content);
    }
    let other = if side == Side::Top {
        Side::Bottom
    } else {
        Side::Top
    };
    assert_eq!(drawing(export, other, |p| in_box(p, window)).strokes, 0);
}

#[test]
fn k10_lettering_keeps_centerline_length_and_bounds() -> Result<(), Failure> {
    let reference = kicad_pcb::KiCad
        .read(&std::fs::read(
            boards("kicad-pcb").join("k10-silkscreen.kicad_pcb"),
        )?)?
        .board;
    let ipc = ipc2581::Ipc2581
        .read(&std::fs::read(
            boards("ipc2581").join("k10-silkscreen.xml"),
        )?)?
        .board;
    check_text(&reference, &ipc, "HELLO", Side::Top, false);
    check_text(
        &reference,
        &odb("k10-silkscreen")?,
        "HELLO",
        Side::Top,
        false,
    );
    let variables = kicad_pcb::Variables {
        project: kicad_pcb::project_variables(&std::fs::read(
            boards("kicad-pcb").join("k10-all-features.kicad_pro"),
        )?)?,
        ..kicad_pcb::Variables::default()
    };
    let reference = kicad_pcb::read_with(
        &std::fs::read(boards("kicad-pcb").join("k10-all-features.kicad_pcb"))?,
        &variables,
    )?
    .board;
    let export = gerber_all_features()?;
    // Resolve project variables just as the fabrication export did. Check the free labels
    // and footprint references too, including mirrored lettering on the bottom.
    let mut checked = 0;
    for text in &reference.texts {
        let layer = &reference.layers[text.layer];
        if layer.kind == LayerKind::Silkscreen
            && matches!(text.font, board_model::TextFont::Stroke { .. })
        {
            check_text(
                &reference,
                &export,
                &text.content,
                layer.side.expect("text side"),
                true,
            );
            checked += 1;
        }
    }
    assert!(checked >= 4);
    Ok(())
}

/// Render only the selected artwork, with no pads or drills clipping the ink.
fn ink(board: &Board, fonts: &[board_model::EmbeddedFont], side: Side) -> geo::MultiPolygon {
    use geo::BooleanOps;
    let isolated = Board {
        layers: board.layers.clone(),
        outline: board.outline.clone(),
        graphics: board.graphics.clone(),
        texts: board.texts.clone(),
        ..Board::default()
    };
    let (overlays, notes) = dutchman_electronics::overlay::gerber_overlays(
        &isolated,
        fonts,
        1.6,
        "board",
        dutchman_electronics::overlay::Copper::Outer,
        dutchman_electronics::overlay::Mask::Conformal,
    );
    assert!(
        !notes
            .iter()
            .any(|n| n["severity"] == "Dropped" || n["severity"] == "Degraded"),
        "{notes:?}"
    );
    let mut result = geo::MultiPolygon::new(vec![]);
    let side_name = if side == Side::Top { "top" } else { "bottom" };
    for overlay in overlays {
        if overlay["kind"] != "silkscreen" || overlay["side"] != side_name {
            continue;
        }
        let ring = |value: &serde_json::Value| {
            geo::LineString::new(
                value
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| geo::Coord {
                        x: p[0].as_f64().unwrap(),
                        y: p[1].as_f64().unwrap(),
                    })
                    .collect(),
            )
        };
        for area in overlay["areas"].as_array().unwrap() {
            let polygon = geo::Polygon::new(
                ring(&area["outer"]),
                area["holes"].as_array().unwrap().iter().map(ring).collect(),
            );
            result = result.union(&geo::MultiPolygon::new(vec![polygon]));
        }
    }
    result
}

fn select_graphics(board: &Board, window: [f64; 4]) -> Board {
    let mut selected = board.clone();
    selected.texts.clear();
    selected.graphics.retain(|g| {
        let (_, segments) = pieces(g);
        let mut d = Drawing::default();
        for s in &segments {
            d.segment(s);
        }
        d.bounds.is_some_and(|[x0, y0, x1, y1]| {
            in_box(Point { x: x0, y: y0 }, window) && in_box(Point { x: x1, y: y1 }, window)
        })
    });
    selected
}

fn compare_ink(reference: &geo::MultiPolygon, export: &geo::MultiPolygon, label: &str) {
    use geo::{Area, BooleanOps, BoundingRect};
    assert!(
        reference.unsigned_area() > 0.0,
        "{label}: missing reference ink"
    );
    assert!(
        (reference.unsigned_area() - export.unsigned_area()).abs() <= 0.01,
        "{label}: area {} != {}",
        reference.unsigned_area(),
        export.unsigned_area()
    );
    assert!(
        reference.xor(export).unsigned_area() <= 0.01,
        "{label}: displaced ink"
    );
    let a = reference.bounding_rect().unwrap();
    let b = export.bounding_rect().unwrap();
    for (a, b) in [a.min().x, a.min().y, a.max().x, a.max().y]
        .into_iter()
        .zip([b.min().x, b.min().y, b.max().x, b.max().y])
    {
        assert!((a - b).abs() <= 0.001, "{label}: bound {a} != {b}");
    }
}

#[test]
fn k10_filled_silkscreen_and_outline_font_keep_ink() -> Result<(), Failure> {
    let source = kicad_pcb::KiCad.read(&std::fs::read(
        boards("kicad-pcb").join("k10-all-features.kicad_pcb"),
    )?)?;
    let export = gerber_all_features()?;
    // The filled disk's source numbers are in k10-all-features.README.txt. Gerber encodes
    // it as two semicircular sweeps of a 2 mm aperture about a 1 mm radius, rather than an
    // editable filled circle. The union must still be the same radius-2 disk.
    let disk_window = [162.5, -150.5, 167.5, -145.5];
    let reference_disk = select_graphics(&source.board, disk_window);
    let export_disk = select_graphics(&export, disk_window);
    let a = ink(&reference_disk, &[], Side::Top);
    let b = ink(&export_disk, &[], Side::Top);
    compare_ink(&a, &b, "filled disk");
    use geo::Area;
    assert!((a.unsigned_area() - 4.0 * std::f64::consts::PI).abs() <= 0.01);
    assert!(ink(&export_disk, &[], Side::Bottom).0.is_empty());

    // The embedded TrueType text becomes filled Gerber regions, including the counters in
    // 8 and 9. Its string and font identity are lost; centerline length is undefined. Compare
    // ink area and bounds against the KiCad text rendered with its own embedded font instead.
    let mut reference_text = source.board.clone();
    reference_text.graphics.clear();
    reference_text.texts.retain(|t| t.content == "TrueType 789");
    assert_eq!(reference_text.texts.len(), 1);
    let text = &reference_text.texts[0];
    assert!(
        source.font(&text.font).is_some(),
        "use the embedded font, without substitution"
    );
    assert!(dutchman_electronics::overlay::stroke_text_paths(text).is_none());
    let a = ink(&reference_text, &source.fonts, Side::Top);
    use geo::BoundingRect;
    let bounds = a.bounding_rect().expect("embedded text ink");
    let window = [
        bounds.min().x - 0.1,
        bounds.min().y - 0.1,
        bounds.max().x + 0.1,
        bounds.max().y + 0.1,
    ];
    let export_text = select_graphics(&export, window);
    assert!(!export_text.graphics.is_empty());
    let b = ink(&export_text, &[], Side::Top);
    compare_ink(&a, &b, "flattened TrueType text");
    assert!(ink(&export_text, &[], Side::Bottom).0.is_empty());
    Ok(())
}
