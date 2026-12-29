//! Compares a board as its reader gives it with the same board after the neutral document, a
//! writer, and that writer's reader. Every source object must come back within 0.001 mm, or a loss
//! note must name it; an object inside the writer's documented envelope must come back.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, InputFormat, Layer, LayerKind, PadShape, Placement,
    Point, ReadOutcome, Segment, Side,
};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model as n;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Millimeters, and degrees where an angle is compared on its own.
pub const TOLERANCE: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Kicad,
    Circuit,
}

/// The copper of a pad on one layer: its outline, the diameter of the circle around the pad's
/// place that fits into it, and whether it is that circle.
struct Copper {
    contour: Contour,
    extent: f64,
    round: bool,
}

/// One board before and after its trip through one target format.
pub struct Trip {
    pub label: String,
    target: Target,
    pub source: Board,
    pub back: Board,
    /// Net names as the written file lists them.
    nets: BTreeSet<String>,
    /// The texts of the document that a Circuit JSON file has, by path. Our reader gives them back
    /// as strokes. Empty for KiCad.
    written_texts: BTreeSet<String>,
    /// The objects of the document that a Circuit JSON file has elements for, by path. Empty for
    /// KiCad.
    written: BTreeSet<String>,
    /// Paths of the notes that report a loss, and of those that report an approximation.
    lost: BTreeSet<String>,
    approximated: BTreeSet<String>,
    /// Paths of values the writer had to generate.
    generated: BTreeSet<String>,
    /// Every note of the reader, the adapter, and the writer.
    pub notes: Vec<Note>,
    /// Whether the dimensions of the source are only lines and texts in the written file, as a
    /// note of its reader says.
    #[allow(dead_code)]
    pub dimensions_are_drawings: bool,
    /// The written file.
    #[allow(dead_code)]
    bytes: Vec<u8>,
    /// The copper items that are the saved fill of a pour, by index. The document holds them in
    /// a zone.
    poured: BTreeSet<usize>,
    /// The copper regions of the neutral document, by object ID; for the items of a pour, those
    /// of the same board without its pours.
    regions: BTreeMap<String, Vec<(Contour, Vec<Contour>)>>,
    /// Source items that an earlier item stands for, by index. Only the ODB++ test fills it,
    /// after it has compared each of them with that item.
    pub joined: BTreeSet<usize>,
}

/// Every file under a folder whose name ends in `ending`, in any case, by path.
pub fn files(root: &Path, ending: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(&ending.to_lowercase()) {
                found.push(path);
            }
        }
    }
    found.sort();
    assert!(!found.is_empty(), "{}: no {ending}", root.display());
    found
}

/// A neutral contour of lines and circular arcs as the reader model has it.
fn drawn(path: &n::Path) -> Contour {
    let segment = |used: &n::CurveUse| {
        let (a, b) = used.effective_interval().unwrap();
        let (a, b) = if used.reversed { (b, a) } else { (a, b) };
        let at = |t: f64| {
            let p = used.curve.point_at(t).unwrap();
            Point { x: p.x, y: p.y }
        };
        let (center, radius, start, sweep) = match &used.curve {
            n::Curve::Line { .. } => {
                return Segment::Line {
                    from: at(a),
                    to: at(b),
                }
            }
            n::Curve::Arc {
                center,
                radius,
                start_angle,
                sweep,
            } => (center, *radius, *start_angle, *sweep),
            n::Curve::Circle { center, radius } => (center, *radius, 0.0, 360.0),
            other => panic!("{other:?}"),
        };
        Segment::Arc {
            center: Point {
                x: center.x,
                y: center.y,
            },
            radius,
            start_deg: start + sweep * a,
            end_deg: start + sweep * b,
            clockwise: sweep * (b - a) < 0.0,
        }
    };
    Contour {
        segments: path.iter().map(segment).collect(),
    }
}

/// Where KiCad has this text. A one-line TrueType text that another source places by its baseline
/// has its bottom anchor 0.17 sizes under that place, in its own frame.
fn kicad_place(source: &board_model::Text, back: &board_model::Text) -> Point {
    let moved = matches!(
        &source.font,
        board_model::TextFont::TrueType { name, .. } if !name.trim().is_empty()
    ) && source.anchor.vertical == board_model::VerticalAnchor::Baseline
        && source.line_pitch.is_none()
        && !source.content.contains('\n');
    if !moved {
        return source.at;
    }
    let down = 0.17 * back.height;
    let (sin, cos) = source.rotation_deg.to_radians().sin_cos();
    Point {
        x: source.at.x + down * sin,
        y: source.at.y - down * cos,
    }
}

/// The drawings and texts that a counted note stands for but does not list: those of the layer of
/// its first path that are neither written nor listed, in order, and as many as its count is above
/// the number of its paths.
fn unlisted(board: &n::Board, notes: &[Note], written: &BTreeSet<String>) -> BTreeSet<String> {
    const GRAPHICS: &str = "/boards/board/graphics/";
    const TEXTS: &str = "/boards/board/texts/";
    let dropped = || notes.iter().filter(|n| n.code == "target.feature_dropped");
    let listed: BTreeSet<&String> = dropped().flat_map(|n| &n.field_paths).collect();
    let mut found = BTreeSet::new();
    for note in dropped() {
        let shown = note.field_paths.len() as u64;
        let Some(first) = note.field_paths.first().filter(|_| note.count > shown) else {
            continue;
        };
        let (prefix, ids): (&str, Vec<(&String, &String)>) =
            if let Some(id) = first.strip_prefix(GRAPHICS) {
                let Some(layer) = board.graphics.get(id).map(|g| &g.layer) else {
                    continue;
                };
                let same = board.graphics.iter().filter(|(_, g)| &g.layer == layer);
                (GRAPHICS, same.map(|(id, g)| (id, &g.layer)).collect())
            } else if let Some(id) = first.strip_prefix(TEXTS) {
                let Some(layer) = board.texts.get(id).map(|t| &t.layer) else {
                    continue;
                };
                let same = board.texts.iter().filter(|(_, t)| &t.layer == layer);
                (TEXTS, same.map(|(id, t)| (id, &t.layer)).collect())
            } else {
                continue;
            };
        let more: Vec<String> = ids
            .into_iter()
            .map(|(id, _)| format!("{prefix}{id}"))
            .filter(|p| !listed.contains(p) && !written.contains(p) && !found.contains(p))
            .take(usize::try_from(note.count - shown).unwrap())
            .collect();
        found.extend(more);
    }
    found
}

/// Converts, writes, and reads back one board that was read. No step may fail.
pub fn trip(name: &str, read: ReadOutcome, target: Target) -> Trip {
    let label = format!("{name} to {target:?}");
    let doc =
        board_neutral::convert_read(&read).unwrap_or_else(|e| panic!("{label}: convert: {e}"));
    let budget = Budget::default();
    let mut notes = doc.notes.clone();
    let mut written_texts = BTreeSet::new();
    let mut in_file = BTreeSet::new();
    let (back, nets, bytes) = match target {
        Target::Kicad => {
            let written = dutchman_board_format_kicad::encode(&doc, &budget, false)
                .unwrap_or_else(|e| panic!("{label}: write: {e}"));
            notes.extend(written.notes);
            let tree =
                kicad_pcb::sexpr::parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap();
            let mut nets = BTreeSet::new();
            net_names(&tree, &mut nets);
            let back = kicad_pcb::read_with(&written.bytes, &Default::default())
                .unwrap_or_else(|e| panic!("{label}: read back: {e}"));
            (back.board, nets, written.bytes)
        }
        Target::Circuit => {
            let written = dutchman_board_format_tscircuit::encode(&doc, &budget, false)
                .unwrap_or_else(|e| panic!("{label}: write: {e}"));
            notes.extend(written.notes);
            let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
            let nets = elements
                .iter()
                .filter(|e| e["type"] == "source_net")
                .filter_map(|e| e["name"].as_str())
                .map(str::to_string)
                .collect();
            for e in &elements {
                for kind in ["silkscreen", "copper", "fabrication_note", "note"] {
                    let id = e[format!("pcb_{kind}_text_id")].as_str();
                    written_texts.extend(id.map(str::to_string));
                }
                // The ID of a piece of an object goes on from the object's path.
                for (key, value) in e.as_object().into_iter().flatten() {
                    let id = value.as_str().filter(|_| key.ends_with("_id"));
                    if let Some(id) = id.filter(|id| id.starts_with("/boards/")) {
                        let object: Vec<&str> = id.split('/').take(5).collect();
                        in_file.insert(object.join("/"));
                    }
                }
            }
            let back = tscircuit_json::CircuitJson
                .read(&written.bytes)
                .unwrap_or_else(|e| panic!("{label}: read back: {e}"));
            (back.board, nets, written.bytes)
        }
    };
    let unlisted = match target {
        Target::Circuit => unlisted(&doc.boards["board"], &notes, &in_file),
        Target::Kicad => BTreeSet::new(),
    };
    let paths = |code: &str| {
        notes
            .iter()
            .filter(|n| n.code == code)
            .flat_map(|n| n.field_paths.iter().cloned())
            .collect::<BTreeSet<_>>()
    };
    let dimensions_are_drawings = doc.notes.iter().any(|note| {
        let said = "dimension(s) are drawn as lines, arrows, and text that do not follow";
        note.message.contains(said)
            && (target == Target::Circuit
                || !dutchman_board_format_kicad::keeps_shared_setting(&doc, note))
    });
    let poured: BTreeSet<usize> = read
        .board
        .pours
        .iter()
        .flat_map(|p| p.copper.iter().copied())
        .collect();
    let plain = if poured.is_empty() {
        None
    } else {
        let mut plain = read.board.clone();
        plain.pours.clear();
        let plain = board_neutral::convert(&plain, &read.notes);
        Some(plain.unwrap_or_else(|e| panic!("{label}: convert without pours: {e}")))
    };
    let mut lost = paths("target.feature_dropped");
    lost.extend(unlisted);
    Trip {
        target,
        nets,
        written_texts,
        written: in_file,
        lost,
        approximated: paths("geometry.approximated"),
        generated: paths("source.recovery_applied"),
        notes,
        regions: plain.as_ref().unwrap_or(&doc).boards["board"]
            .copper_regions
            .iter()
            .map(|(id, c)| {
                let area = |r: &n::Region| (drawn(&r.outer), r.holes.iter().map(drawn).collect());
                (id.clone(), c.regions.iter().map(area).collect())
            })
            .collect(),
        poured,
        joined: BTreeSet::new(),
        dimensions_are_drawings,
        bytes,
        source: read.board,
        back,
        label,
    }
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}
pub fn close(a: Point, b: Point) -> bool {
    distance(a, b) <= TOLERANCE
}
fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
/// Whether two angles are the same direction, for a shape that repeats every `period` degrees.
pub fn same_angle(a: f64, b: f64, period: f64) -> bool {
    let turn = (a - b).rem_euclid(period);
    turn.min(period - turn) <= TOLERANCE
}
fn direction(center: Point, p: Point) -> f64 {
    (p.y - center.y).atan2(p.x - center.x).to_degrees()
}
fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}
/// The counter-clockwise sweep of a track arc; equal angles are a whole circle.
fn ccw_sweep(start: f64, end: f64) -> f64 {
    let sweep = (end - start).rem_euclid(360.0);
    if sweep < 1e-9 {
        360.0
    } else {
        sweep
    }
}

/// The start and signed sweep of an arc segment.
fn turn_of(s: &Segment) -> (f64, f64) {
    let start = match s {
        Segment::Arc { start_deg, .. } => *start_deg,
        Segment::Line { .. } => 0.0,
    };
    (start, s.sweep_deg().unwrap_or(0.0))
}

/// Sixteen points along each piece of a contour, from its start.
fn walk(c: &Contour) -> impl Iterator<Item = Point> + '_ {
    const PARTS: u32 = 16;
    c.segments.iter().flat_map(|s| {
        (0..PARTS).map(move |i| {
            let t = f64::from(i) / f64::from(PARTS);
            match s {
                Segment::Line { from, to } => Point {
                    x: from.x + (to.x - from.x) * t,
                    y: from.y + (to.y - from.y) * t,
                },
                Segment::Arc { center, radius, .. } => {
                    let (start, sweep) = turn_of(s);
                    on_circle(*center, *radius, start + sweep * t)
                }
            }
        })
    })
}

fn samples(c: &Contour) -> Vec<Point> {
    walk(c).collect()
}

/// The area inside a contour and the length of its edge, both exact.
pub fn area_and_edge(c: &Contour) -> (f64, f64) {
    let (mut twice, mut edge) = (0.0, 0.0);
    for s in &c.segments {
        let (a, b) = match s {
            Segment::Line { from, to } => {
                edge += distance(*from, *to);
                (*from, *to)
            }
            Segment::Arc { center, radius, .. } => {
                let (start, sweep) = turn_of(s);
                let turn = sweep.to_radians();
                edge += radius * turn.abs();
                twice += radius * radius * (turn - turn.sin());
                (
                    on_circle(*center, *radius, start),
                    on_circle(*center, *radius, start + sweep),
                )
            }
        };
        twice += a.x * b.y - b.x * a.y;
    }
    (f64::abs(twice / 2.0), edge)
}

/// Whether a point lies on the edge of one of the contours.
fn on_edge<'a>(p: Point, contours: impl IntoIterator<Item = &'a Contour>) -> bool {
    contours
        .into_iter()
        .flat_map(|c| &c.segments)
        .any(|s| to_segment(p, s) <= TOLERANCE)
}

/// Whether every sampled point of a contour lies on one of the edges. Points next to each other lie
/// on the same edge or on one beside it, so the search starts at the last edge found and goes
/// outward from there: a contour with thousands of pieces takes no time that way.
fn follows(part: &Contour, edges: &[&Segment]) -> bool {
    let count = edges.len();
    let mut last = 0;
    walk(part).all(|p| {
        let mut outward = (0..count).map(|k| {
            let step = if k.is_multiple_of(2) {
                k / 2
            } else {
                count - k.div_ceil(2)
            };
            (last + step) % count
        });
        match outward.find(|i| to_segment(p, edges[*i]) <= TOLERANCE) {
            Some(i) => {
                last = i;
                true
            }
            None => false,
        }
    })
}

fn edges_of<'a>(contours: impl IntoIterator<Item = &'a Contour>) -> Vec<&'a Segment> {
    contours.into_iter().flat_map(|c| &c.segments).collect()
}

/// Whether a point lies inside a contour, or so close to its edge that chords cannot tell.
fn within(p: Point, c: &Contour) -> bool {
    let points = samples(c);
    let next = points.iter().cycle().skip(1);
    let crossings = points
        .iter()
        .zip(next)
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        })
        .count();
    crossings % 2 == 1 || c.segments.iter().any(|s| to_segment(p, s) <= 0.02)
}

pub fn to_segment(p: Point, s: &Segment) -> f64 {
    match s {
        Segment::Line { from, to } => {
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let length = dx * dx + dy * dy;
            let t = if length > 0.0 {
                (((p.x - from.x) * dx + (p.y - from.y) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            distance(
                p,
                Point {
                    x: from.x + dx * t,
                    y: from.y + dy * t,
                },
            )
        }
        Segment::Arc { center, radius, .. } => {
            let (start, sweep) = turn_of(s);
            let along = (direction(*center, p) - start) * sweep.signum();
            if along.rem_euclid(360.0) <= sweep.abs() {
                (distance(p, *center) - radius).abs()
            } else {
                distance(p, on_circle(*center, *radius, start))
                    .min(distance(p, on_circle(*center, *radius, start + sweep)))
            }
        }
    }
}

/// Whether each contour runs within the tolerance of the other, in any winding or splitting.
pub fn same_contour(a: &Contour, b: &Contour) -> bool {
    let covers = |a: &Contour, b: &Contour| follows(a, &edges_of([b]));
    !a.segments.is_empty() && !b.segments.is_empty() && covers(a, b) && covers(b, a)
}

/// Every net name that an object of a KiCad file carries.
fn net_names(node: &kicad_pcb::sexpr::Node, names: &mut BTreeSet<String>) {
    if node.head() == Some("net") {
        // Copper without a net has an empty name.
        names.extend(node.str_at(0).filter(|n| !n.is_empty()).map(str::to_string));
    }
    for child in node.args() {
        net_names(child, names);
    }
}

/// The circle that a pen of `width` leaves where it does not move.
pub fn dot(center: Point, width: f64) -> Contour {
    Contour {
        segments: vec![Segment::Arc {
            center,
            radius: width / 2.0,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    }
}

/// Removes the first item that matches.
fn take<T>(left: &mut Vec<T>, matches: impl Fn(&T) -> bool) -> bool {
    match left.iter().position(matches) {
        Some(i) => {
            left.remove(i);
            true
        }
        None => false,
    }
}

/// A pad's shape without the names that mean the same copper: an oval as wide as it is high is
/// round, a rounded rectangle without a radius is a rectangle, and one with a radius of half its
/// shorter side is an oval.
fn outline_of(shape: PadShape, x: f64, y: f64) -> (&'static str, f64, f64, f64) {
    match shape {
        PadShape::Round | PadShape::Oval if near(x, y) => ("round", x, y, 0.0),
        PadShape::Round | PadShape::Oval => ("oval", x, y, 0.0),
        PadShape::Rectangle => ("rectangle", x, y, 0.0),
        PadShape::RoundedRectangle { radius_ratio } if near(radius_ratio, 0.5) => {
            outline_of(PadShape::Oval, x, y)
        }
        PadShape::RoundedRectangle { radius_ratio } => ("rectangle", x, y, radius_ratio),
    }
}

/// Hole sizes, and the hole's turn on the board where it has one.
fn same_hole(a: Option<Hole>, a_turn: f64, b: Option<Hole>, b_turn: f64) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Hole::Round { diameter: a }), Some(Hole::Round { diameter: b })) => near(a, b),
        (
            Some(Hole::Slot {
                width,
                length,
                rotation_deg,
            }),
            Some(Hole::Slot {
                width: w,
                length: l,
                rotation_deg: r,
            }),
        ) => {
            near(width, w)
                && near(length, l)
                && same_angle(a_turn + rotation_deg, b_turn + r, 180.0)
        }
        _ => false,
    }
}

/// The outline of a plain pad on the board.
fn plain_contour(shape: PadShape, x: f64, y: f64, at: Point, turn: f64) -> Contour {
    let r = match shape {
        PadShape::Rectangle => 0.0,
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::RoundedRectangle { radius_ratio } => radius_ratio * x.min(y),
    };
    let on = |px: f64, py: f64| on_circle(at, px.hypot(py), py.atan2(px).to_degrees() + turn);
    let (x, y) = (x / 2.0, y / 2.0);
    let mut segments = Vec::new();
    for (sx, sy, start) in [
        (-1.0, -1.0, 180.0),
        (1.0, -1.0, 270.0),
        (1.0, 1.0, 0.0),
        (-1.0, 1.0, 90.0),
    ] {
        let center = on(sx * (x - r), sy * (y - r));
        let start = start + turn;
        if r > 0.0 {
            segments.push(Segment::Arc {
                center,
                radius: r,
                start_deg: start,
                end_deg: start + 90.0,
                clockwise: false,
            });
        }
        // The straight edge that follows this corner, counterclockwise.
        let (nx, ny) = if sx == sy { (-sx, sy) } else { (sx, -sy) };
        segments.push(Segment::Line {
            from: on_circle(center, r, start + 90.0),
            to: on_circle(on(nx * (x - r), ny * (y - r)), r, start + 90.0),
        });
    }
    Contour { segments }
}

/// Whether an outline of straight lines is the edge of these pieces of straight lines together:
/// each of its corners lies on a piece, each corner of a piece that lies in no other piece is on
/// it, and both cover the same points.
fn outline_around(pieces: &[Contour], outline: &Contour) -> bool {
    const STEPS: u32 = 96;
    let corners = |c: &Contour| -> Option<Vec<Point>> {
        let start = |s: &Segment| match s {
            Segment::Line { from, .. } => Some(*from),
            Segment::Arc { .. } => None,
        };
        c.segments.iter().map(start).collect()
    };
    let Some(around) = corners(outline) else {
        return false;
    };
    let Some(parts) = pieces.iter().map(corners).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let holds = |p: Point, points: &[Point]| {
        let next = points.iter().cycle().skip(1);
        let crossed = points.iter().zip(next).filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        });
        crossed.count() % 2 == 1
    };
    let near_edge = |p: Point, c: &Contour| c.segments.iter().any(|s| to_segment(p, s) < 0.001);
    let inside = |p: Point, own: usize| {
        let mut others = parts.iter().zip(pieces).enumerate();
        others.any(|(i, (points, c))| i != own && holds(p, points) && !near_edge(p, c))
    };
    let kept = around.iter().all(|p| on_edge(*p, pieces))
        && parts.iter().enumerate().all(|(i, points)| {
            points
                .iter()
                .all(|p| inside(*p, i) || near_edge(*p, outline))
        });
    let all = || parts.iter().flatten().chain(&around);
    let low = |v: fn(&Point) -> f64| all().map(v).fold(f64::MAX, f64::min);
    let high = |v: fn(&Point) -> f64| all().map(v).fold(f64::MIN, f64::max);
    let (x0, x1) = (low(|p| p.x), high(|p| p.x));
    let (y0, y1) = (low(|p| p.y), high(|p| p.y));
    kept && (0..STEPS * STEPS).all(|step| {
        let part = |k: u32| (f64::from(k) + 0.5) / f64::from(STEPS);
        let p = Point {
            x: x0 + (x1 - x0) * part(step % STEPS),
            y: y0 + (y1 - y0) * part(step / STEPS),
        };
        near_edge(p, outline)
            || pieces.iter().any(|c| near_edge(p, c))
            || parts.iter().any(|c| holds(p, c)) == holds(p, &around)
    })
}

/// Whether one contour is this area with its holes joined to the edge through zero-width bridges:
/// it follows every contour and covers exactly the same area.
fn bridged(contour: &Contour, holes: &[Contour], c: &Contour) -> bool {
    let own_area = area_and_edge(contour).0 - holes.iter().map(|h| area_and_edge(h).0).sum::<f64>();
    // Moving an edge by the tolerance changes the area by at most its length times it.
    let (covered, edge) = area_and_edge(c);
    let edges = edges_of([c]);
    // The areas first: they are quick, and most contours that are not this one differ there.
    (covered - own_area).abs() <= edge * TOLERANCE
        && std::iter::once(contour)
            .chain(holes)
            .all(|part| follows(part, &edges))
}

/// Words of the writer's note on a large area that it wrote as several shapes.
const IN_PIECES: &str = "pieces that share their edges";

/// A point in the middle of each straight edge of a contour.
fn midpoints(c: &Contour) -> impl Iterator<Item = Point> + '_ {
    c.segments.iter().map(|s| match s {
        Segment::Line { from, to } => Point {
            x: (from.x + to.x) / 2.0,
            y: (from.y + to.y) / 2.0,
        },
        Segment::Arc { .. } => panic!("a piece of a large area has no arc: {s:?}"),
    })
}

fn axis_parallel(s: &Segment) -> bool {
    matches!(s, Segment::Line { from, to } if near(from.x, to.x) || near(from.y, to.y))
}

/// Whether the union of the pieces is the area with its holes: their areas add up to its area,
/// every edge of the area has a piece along it, and every edge of a piece runs along an edge of
/// the area or along another edge of the pieces, where a neighbor or a bridge is.
fn make_up(edges: &[&Segment], contour: &Contour, holes: &[Contour], pieces: &[Contour]) -> bool {
    let own = area_and_edge(contour).0 - holes.iter().map(|h| area_and_edge(h).0).sum::<f64>();
    let length: f64 = std::iter::once(contour)
        .chain(holes)
        .map(|c| area_and_edge(c).1)
        .sum();
    let covered: f64 = pieces.iter().map(|c| area_and_edge(c).0).sum();
    if (covered - own).abs() > length * TOLERANCE {
        return false;
    }
    let theirs = edges_of(pieces.iter());
    let bordered = std::iter::once(contour)
        .chain(holes)
        .all(|part| follows(part, &theirs));
    bordered
        && pieces.iter().all(|piece| {
            midpoints(piece).zip(&piece.segments).all(|(p, own)| {
                edges.iter().any(|s| to_segment(p, s) <= TOLERANCE)
                    || theirs
                        .iter()
                        .any(|s| !std::ptr::eq(*s, own) && to_segment(p, s) <= TOLERANCE)
            })
        })
}

/// A filled drawing, by the path of its notes.
#[allow(dead_code)]
struct Filled<'a> {
    path: String,
    side: Option<Side>,
    contour: &'a Contour,
    holes: &'a [Contour],
}

#[allow(dead_code)]
impl Filled<'_> {
    /// The square of a 0.01 mm grid that the middle of the drawing's box falls in.
    fn cell(&self) -> (i64, i64) {
        let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in walk(self.contour) {
            low = (low.0.min(p.x), low.1.min(p.y));
            high = (high.0.max(p.x), high.1.max(p.y));
        }
        let cell = |a: f64, b: f64| ((a + b) / 2.0 / 0.01).floor() as i64;
        (cell(low.0, high.0), cell(low.1, high.1))
    }
}

/// One stroked piece of a drawing: its side, its width, and its line or arc.
#[allow(dead_code)]
type Stroke = (Option<Side>, f64, Segment);

/// The one circle that the arcs of a drawing go around. A new board has one circle for it.
#[allow(dead_code)]
fn one_circle(segments: &[Segment]) -> Option<Segment> {
    let [Segment::Arc { center, radius, .. }, _, ..] = segments else {
        return None;
    };
    let mut around = 0.0;
    for segment in segments {
        let Segment::Arc {
            center: c,
            radius: r,
            ..
        } = segment
        else {
            return None;
        };
        if !close(*c, *center) || !near(*r, *radius) {
            return None;
        }
        around += turn_of(segment).1;
    }
    near(around.abs(), 360.0).then_some(Segment::Arc {
        center: *center,
        radius: *radius,
        start_deg: 0.0,
        end_deg: 360.0,
        clockwise: false,
    })
}

/// Removes the line, or the arcs that follow each other along the whole sweep of the arc.
#[allow(dead_code)]
fn take_stroke((side, width, segment): &Stroke, left: &mut Vec<Stroke>) -> bool {
    let (center, radius) = match segment {
        Segment::Line { from, to } => {
            return take(left, |(s, w, b)| {
                matches!(b, Segment::Line { from: a, to: z }
                    if s == side
                        && near(*w, *width)
                        && ((close(*a, *from) && close(*z, *to))
                            || (close(*a, *to) && close(*z, *from))))
            })
        }
        Segment::Arc { center, radius, .. } => (*center, *radius),
    };
    // Every arc as a counterclockwise one.
    let run = |s: &Segment| {
        let (start, sweep) = turn_of(s);
        (if sweep < 0.0 { start + sweep } else { start }, sweep.abs())
    };
    let (start, whole) = run(segment);
    // A whole circle is the same one wherever it starts.
    if near(whole, 360.0)
        && take(left, |(s, w, b)| {
            matches!(b, Segment::Arc { center: c, radius: r, .. }
                if s == side
                    && near(*w, *width)
                    && close(*c, center)
                    && near(*r, radius)
                    && near(run(b).1, 360.0))
        })
    {
        return true;
    }
    let mut done = 0.0;
    while !near((whole - done).to_radians() * radius, 0.0) {
        let from = on_circle(center, radius, start + done);
        let next = left.iter().position(|(s, w, b)| match b {
            Segment::Arc {
                center: c,
                radius: r,
                ..
            } => {
                let (a, sweep) = run(b);
                s == side
                    && near(*w, *width)
                    && close(*c, center)
                    && near(*r, radius)
                    && close(on_circle(*c, *r, a), from)
                    && (done + sweep - whole).to_radians() * radius <= TOLERANCE
            }
            Segment::Line { .. } => false,
        });
        let Some(i) = next else {
            return false;
        };
        let (_, _, piece) = left.remove(i);
        done += run(&piece).1;
    }
    true
}

/// Whether a pad KiCad draws holds exactly these contours, besides the anchor inside them.
fn drawn_as(wanted: &[Contour], drawn: &[Contour]) -> bool {
    let mut left = drawn.to_vec();
    wanted
        .iter()
        .all(|c| take(&mut left, |d| same_contour(c, d)))
        && match left.as_slice() {
            [] => true,
            [anchor] => match anchor.segments.as_slice() {
                [Segment::Arc { center, radius, .. }] => wanted
                    .iter()
                    .any(|c| c.segments.iter().all(|s| to_segment(*center, s) >= *radius)),
                _ => false,
            },
            _ => false,
        }
}

impl Trip {
    /// Reads the written file as the `convert` command reads a board that it converts again: with
    /// all that the design says, also what a finished board does not show.
    #[allow(dead_code)]
    pub fn reread(&self) -> ReadOutcome {
        match self.target {
            Target::Kicad => kicad_pcb::read_for_design(&self.bytes, &Default::default()),
            Target::Circuit => tscircuit_json::CircuitJson.read_design(&self.bytes, None),
        }
        .unwrap_or_else(|e| panic!("{}: read again: {e}", self.label))
    }

    #[allow(dead_code)]
    pub fn target(&self) -> Target {
        self.target
    }

    /// Converts the written file to another target, or to the same one a second time.
    #[allow(dead_code)]
    pub fn onward(&self, target: Target) -> Trip {
        let mut read = self.reread();
        read.keep_zone_notes(target == Target::Kicad);
        trip(&self.label, read, target)
    }

    pub fn is_lost(&self, path: &str) -> bool {
        self.lost.contains(path)
    }

    /// The messages of the loss notes at exactly this path.
    pub fn reasons(&self, path: &str) -> Vec<&str> {
        self.notes
            .iter()
            .filter(|n| n.code == "target.feature_dropped")
            .filter(|n| n.field_paths.iter().any(|p| p == path))
            .map(|n| n.message.as_str())
            .collect()
    }

    /// Fails unless the object came back, or its own path carries a loss note and the writer's
    /// documented envelope leaves it out.
    fn settle(&self, found: bool, in_envelope: bool, path: &str, object: &dyn std::fmt::Debug) {
        if found {
            return;
        }
        assert!(
            !in_envelope,
            "{}: {path} did not come back: {object:?}",
            self.label
        );
        assert!(
            self.is_lost(path),
            "{}: {path} is missing without a note: {object:?}",
            self.label
        );
    }

    /// Copper layers with a place in the stack, top to bottom, as source layer indexes.
    fn stack(&self) -> Vec<usize> {
        let mut stack: Vec<_> = self
            .source
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
            .filter_map(|(i, l)| l.position.map(|p| (p.depth, i)))
            .collect();
        stack.sort_by(|a, b| a.0.total_cmp(&b.0));
        stack.into_iter().map(|(_, i)| i).collect()
    }

    /// The stack when it runs from the top face to the bottom face. Empty otherwise.
    fn faced_stack(&self) -> Vec<usize> {
        let stack = self.stack();
        let side = |i: Option<&usize>| i.and_then(|i| self.source.layers[*i].side);
        if side(stack.first()) == Some(Side::Top) && side(stack.last()) == Some(Side::Bottom) {
            stack
        } else {
            Vec::new()
        }
    }

    /// The stack when the KiCad writer names its layers: an even number of them, 2 to 32.
    /// Empty otherwise.
    fn kicad_stack(&self) -> Vec<usize> {
        let stack = self.faced_stack();
        if (2..=32).contains(&stack.len()) && stack.len().is_multiple_of(2) {
            stack
        } else {
            Vec::new()
        }
    }

    /// What the target calls a source copper layer, if it can hold a track there.
    pub fn target_layer(&self, layer: usize) -> Option<String> {
        let side = self.source.layers[layer].side;
        match (self.target, side) {
            (Target::Kicad, Some(Side::Top)) => Some("F.Cu".into()),
            (Target::Kicad, Some(Side::Bottom)) => Some("B.Cu".into()),
            (Target::Kicad, None) => self
                .kicad_stack()
                .iter()
                .position(|i| *i == layer)
                .map(|rank| format!("In{rank}.Cu")),
            (Target::Circuit, Some(Side::Top)) => Some("top".into()),
            (Target::Circuit, Some(Side::Bottom)) => Some("bottom".into()),
            // Circuit JSON names eight inner layers.
            (Target::Circuit, None) => self
                .faced_stack()
                .iter()
                .position(|i| *i == layer)
                .filter(|rank| *rank <= 8)
                .map(|rank| format!("inner{rank}")),
        }
    }

    /// From the top of the highest copper layer to the bottom of the lowest one.
    fn copper_span(&self) -> f64 {
        let places = || self.source.layers.iter().filter_map(|l| l.position);
        let top = places().map(|p| p.depth).fold(f64::MAX, f64::min);
        let bottom = places().map(|p| p.depth + p.thickness);
        bottom.fold(f64::MIN, f64::max) - top
    }

    fn on_layer(&self, layer: usize, back: usize) -> bool {
        self.target_layer(layer)
            .is_some_and(|name| self.back.layers[back].name == name)
    }

    /// Whether every object of the source is accounted for, and nothing else came back.
    pub fn check(&self) {
        self.check_board();
        self.check_nets_stated();
        self.check_components();
        self.check_copper();
        self.check_drawings();
    }

    /// When the source says which net all copper is on, no net is lost.
    fn check_nets_stated(&self) {
        if !self.source.nets_stated {
            return;
        }
        for path in &self.lost {
            assert!(
                !path.ends_with("/net") && !path.contains("/pad_nets/"),
                "{}: {path}",
                self.label
            );
        }
    }

    fn check_board(&self) {
        let label = &self.label;
        // A source without a thickness still places its copper. Circuit JSON gets the distance
        // between the outer faces, with a note, and our KiCad reader takes 1.6 mm by itself.
        let thickness = self.source.thickness.unwrap_or_else(|| self.copper_span());
        assert!(near(self.back.thickness.unwrap(), thickness), "{label}");
        assert_eq!(
            self.generated
                .contains("/boards/board/stackup/nominal_thickness"),
            self.target == Target::Circuit && self.source.thickness.is_none(),
            "{label}: thickness note"
        );
        let (from, to) = (&self.source.outline, &self.back.outline);
        assert!(same_contour(&from.outer, &to.outer), "{label}: outline");
        let mut left = to.cutouts.clone();
        for (i, cutout) in from.cutouts.iter().enumerate() {
            assert!(
                take(&mut left, |c| same_contour(cutout, c)),
                "{label}: cutout {i}"
            );
        }
        // Our Circuit JSON reader gives an unplated hole as a cutout.
        if self.target == Target::Circuit {
            for (i, item) in self.source.copper.iter().enumerate() {
                if self.joined.contains(&i) {
                    continue;
                }
                let opening = self.unplated_opening(item);
                if opening.is_none() && self.repeats_a_hole(i, item) {
                    continue;
                }
                if let Some(opening) = opening.or_else(|| self.hole_in_copper(i, item)) {
                    assert!(
                        take(&mut left, |c| same_contour(&opening, c)),
                        "{label}: hole {i}"
                    );
                }
            }
        }
        assert!(left.is_empty(), "{label}: extra cutouts {left:?}");
        let arcs = from
            .outer
            .segments
            .iter()
            .any(|s| matches!(s, Segment::Arc { .. }));
        if self.target == Target::Circuit {
            assert_eq!(
                self.approximated.contains("/boards/board/boundary"),
                arcs,
                "{label}: outline chords"
            );
        }
        let nets: BTreeSet<_> = self
            .source
            .copper
            .iter()
            .filter_map(|c| c.net().map(str::to_string))
            .collect();
        match self.target {
            // KiCad names a net only on its objects, and some of those are left out with a
            // note. Each object that came back is compared with its own net.
            Target::Kicad => assert!(self.nets.is_subset(&nets), "{label}: net names"),
            Target::Circuit => assert_eq!(self.nets, nets, "{label}: net names"),
        }
        assert!(
            self.source.free_models.is_empty() || self.is_lost("/free_models"),
            "{label}: free models"
        );
        match self.target {
            Target::Kicad => assert_eq!(self.back.variants, self.source.variants, "{label}"),
            Target::Circuit => {
                assert!(self.back.variants.is_empty(), "{label}");
                for i in 0..self.source.variants.len() {
                    let path = format!("/boards/board/variants/variant-{i}");
                    assert!(self.is_lost(&path), "{label}: {path}");
                }
            }
        }
    }

    /// The component that owns a pad, by the adapter's rule: the first with that designator.
    fn owner(&self, item: &CopperItem) -> Option<usize> {
        let (CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. }) = item else {
            return None;
        };
        let owner = owner.as_ref()?;
        self.source
            .components
            .iter()
            .position(|c| c.designator == *owner)
    }

    fn check_components(&self) {
        let label = &self.label;
        let mut left = self.back.components.clone();
        for (j, c) in self.source.components.iter().enumerate() {
            let path = format!("/boards/board/components/component-{j}");
            // A document names one part by a designator: the first one keeps it.
            let earlier = &self.source.components[..j];
            let repeated =
                !c.designator.is_empty() && earlier.iter().any(|e| e.designator == c.designator);
            assert_eq!(
                self.is_lost(&format!("/components/{j}/designator")),
                repeated,
                "{label}: designator of component {j}"
            );
            let designator = if repeated { "" } else { c.designator.as_str() };
            // Our writer names a footprint of at most 256 bytes in a Circuit JSON file.
            let name = if c.footprint.len() > 256 {
                ""
            } else {
                c.footprint.as_str()
            };
            let value = if c.comment.len() > 256 {
                ""
            } else {
                c.comment.as_str()
            };
            // What a KiCad board names the footprint: with its library in front.
            let id = match &c.footprint_library {
                Some(library) => format!("{library}:{}", c.footprint),
                None => c.footprint.clone(),
            };
            let same = |b: &Placement| {
                b.designator == designator
                    && close(b.at, c.at)
                    && same_angle(b.rotation_deg, c.rotation_deg, 360.0)
                    && b.side == c.side
                    && b.fitted == c.fitted
                    && if self.target == Target::Circuit {
                        b.comment == value && b.footprint == name
                    } else {
                        b.comment == c.comment
                            && Some(b.footprint.as_str()) == id.rsplit(':').next()
                            && b.footprint_library.as_deref()
                                == id.rsplit_once(':').map(|(library, _)| library)
                    }
            };
            assert!(
                take(&mut left, same),
                "{label}: component {c:?}, left {left:?}"
            );
            if self.target == Target::Circuit {
                assert!(!self.is_lost(&format!("{path}/value")), "{path}");
                let named = format!("/boards/board/footprints/footprint-{j}/name");
                let lost = self.is_lost(&named);
                assert_eq!(lost, c.footprint.len() > 256, "{path}");
            }
            // A model file that the source holds goes into the document; any other is noted.
            let part = format!("/components/{j}");
            for (k, model) in c.models.iter().enumerate() {
                let held = matches!(model.source, board_model::ModelSource::Embedded { .. });
                let noted = self.is_lost(&part) || self.is_lost(&format!("{part}/models/{k}"));
                assert!(held || noted, "{label}: model {k} of component {j}");
            }
        }
        // A pad without a component is held by a generated one in the document, and a note says
        // so. No target has it as a part: the pad comes back without one.
        for (i, item) in self.source.copper.iter().enumerate() {
            let pad = matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. });
            if pad && self.owner(item).is_none() && !self.joined.contains(&i) {
                assert!(self.is_lost(&format!("/copper/{i}/owner")), "{label}: {i}");
            }
        }
        assert!(left.is_empty(), "{label}: extra components {left:?}");
    }

    fn check_copper(&self) {
        let mut left = self.back.copper.clone();
        let layered = self.layered_pads(&mut left);
        // Arcs come last: a target may hold one as many short tracks.
        let arc = |c: &CopperItem| matches!(c, CopperItem::TrackArc { .. });
        let (copper, joined, layered) = (&self.source.copper, &self.joined, &layered);
        let items = || {
            let all = copper.iter().enumerate();
            all.filter(move |(i, _)| !joined.contains(i) && !layered.contains(i))
        };
        for (i, item) in items()
            .filter(|(_, c)| !arc(c))
            .chain(items().filter(|(_, c)| arc(c)))
        {
            match item {
                CopperItem::Track { .. } => self.track(i, item, &mut left),
                CopperItem::TrackArc { .. } => self.track_arc(i, item, &mut left),
                CopperItem::Via { .. } => self.via(i, item, &mut left),
                CopperItem::Pad { .. } => self.pad(i, item, &mut left),
                CopperItem::PolygonPad { .. } => self.polygon_pad(i, item, &mut left),
                CopperItem::Region { .. } => self.region(i, item, &mut left),
            }
        }
        self.copper_drawings(&mut left);
        assert!(
            left.is_empty(),
            "{}: copper that is not in the source: {left:?}",
            self.label
        );
    }

    /// The source pads that came back as one pad whose copper differs from layer to layer. Our
    /// Circuit JSON reader makes one pad of a plated hole and the surface pads over it, so all
    /// pads of one number at one place are compared with it together, copper layer by copper
    /// layer. Surface pads that stayed apart from it are part of the comparison.
    fn layered_pads(&self, left: &mut Vec<CopperItem>) -> BTreeSet<usize> {
        let mut done = BTreeSet::new();
        let stack = self.faced_stack();
        if self.target != Target::Circuit || stack.is_empty() {
            return done;
        }
        for (i, item) in self.source.copper.iter().enumerate() {
            let (at, hole, rotation_deg) = match item {
                CopperItem::Pad {
                    at,
                    hole: Some(hole),
                    rotation_deg,
                    plated: true,
                    ..
                } => (at, hole, rotation_deg),
                // The turn of a drawn pad's hole is its turn on the board.
                CopperItem::PolygonPad {
                    at,
                    hole: Some(hole),
                    plated: true,
                    ..
                } => (at, hole, &0.0),
                _ => continue,
            };
            if done.contains(&i) || self.joined.contains(&i) {
                continue;
            }
            let owner = self.owner_name(item);
            // Every source pad that is part of this one.
            let family: Vec<usize> = (0..self.source.copper.len())
                .filter(|j| !self.joined.contains(j))
                .filter(|&j| {
                    let other = &self.source.copper[j];
                    matches!(other, CopperItem::Pad { at: p, .. }
                        | CopperItem::PolygonPad { at: p, .. } if close(*p, *at))
                        && self.owner_name(other) == owner
                        && other.net() == item.net()
                        && other.pad_number() == item.pad_number()
                })
                .collect();
            // Copper that a note gives up is left to the other checks.
            let given_up = family.iter().any(|&j| {
                let path = self.pad_path(j, &self.source.copper[j]);
                let layers = format!("{path}/padstack/layers/");
                self.lost.iter().any(|p| p.starts_with(&layers))
            });
            // So is a drawn pad with several pieces on one layer, or with chords for its arcs.
            let pieces = family.iter().any(|&j| match &self.source.copper[j] {
                other @ CopperItem::PolygonPad {
                    shapes,
                    bottom,
                    inner,
                    ..
                } => {
                    shapes.len() != 1
                        || bottom.as_ref().is_some_and(|b| b.len() > 1)
                        || inner.iter().any(|(_, c)| c.len() > 1)
                        || self.approximated.contains(&self.pad_path(j, other))
                }
                _ => false,
            });
            if given_up || pieces {
                continue;
            }
            let same_pad = |b: &CopperItem| {
                let (p, o) = match b {
                    CopperItem::Pad { at, owner, .. }
                    | CopperItem::PolygonPad { at, owner, .. } => (*at, owner),
                    _ => return false,
                };
                close(p, *at)
                    && o.as_deref() == owner.as_deref()
                    && b.net() == item.net()
                    && (b.pad_number() == item.pad_number()
                        || (item.pad_number().is_none() && item.net().is_some()))
            };
            let joined = left.iter().position(|b| {
                let layered = match b {
                    CopperItem::Pad {
                        layer,
                        hole: Some(h),
                        rotation_deg: r,
                        bottom,
                        inner,
                        plated: true,
                        ..
                    } => {
                        self.on_all_copper(*layer)
                            && same_hole(Some(*hole), *rotation_deg, Some(*h), *r)
                            && (bottom.is_some() || !inner.is_empty())
                    }
                    CopperItem::PolygonPad {
                        layer,
                        hole: Some(h),
                        bottom,
                        inner,
                        plated: true,
                        ..
                    } => {
                        self.on_all_copper(*layer)
                            && same_hole(Some(*hole), *rotation_deg, Some(*h), 0.0)
                            && (bottom.is_some() || !inner.is_empty())
                    }
                    _ => false,
                };
                layered && same_pad(b)
            });
            let Some(joined) = joined else {
                continue;
            };
            let whole = left.remove(joined);
            let apart = |b: &CopperItem| {
                let surface = matches!(
                    b,
                    CopperItem::Pad { hole: None, layer, .. }
                    | CopperItem::PolygonPad { hole: None, layer, .. }
                        if !self.on_all_copper(*layer)
                );
                surface && same_pad(b)
            };
            let surface: Vec<CopperItem> = left.iter().filter(|b| apart(b)).cloned().collect();
            left.retain(|b| !apart(b));
            self.same_layers(&family, &stack, (&whole, &surface), *at);
            for &j in &family {
                let other = &self.source.copper[j];
                let path = self.pad_path(j, other);
                assert!(!self.is_lost(&path), "{}: {path} is there", self.label);
                self.check_number(j, other);
                done.insert(j);
            }
        }
        done
    }

    /// Fails unless every copper layer has the copper of the source pads, no more and no less.
    fn same_layers(
        &self,
        family: &[usize],
        stack: &[usize],
        (whole, surface): (&CopperItem, &[CopperItem]),
        at: Point,
    ) {
        let mut used = 0;
        for (rank, &layer) in stack.iter().enumerate() {
            let last = rank + 1 == stack.len();
            let wanted: Vec<Copper> = family
                .iter()
                .filter_map(|&j| self.source_copper(&self.source.copper[j], layer, last))
                .collect();
            let over: Vec<&CopperItem> = surface
                .iter()
                .filter(|b| {
                    matches!(b, CopperItem::Pad { layer: k, .. }
                        | CopperItem::PolygonPad { layer: k, .. } if self.on_layer(layer, *k))
                })
                .collect();
            assert!(over.len() <= 1, "{}: {over:?}", self.label);
            used += over.len();
            let got = match over.first() {
                Some(pad) => self.back_copper(pad, layer, rank == 0, last),
                None => self.back_copper(whole, layer, rank == 0, last),
            };
            let largest = wanted.iter().max_by(|a, b| a.extent.total_cmp(&b.extent));
            let fits = match largest {
                Some(largest) => {
                    // The others add nothing to the largest one.
                    for other in &wanted {
                        assert!(
                            same_contour(&other.contour, &largest.contour)
                                || (other.round && other.extent <= largest.extent + TOLERANCE),
                            "{}: layer {layer} of {family:?} has copper that crosses",
                            self.label
                        );
                    }
                    got.len() == 1 && drawn_as(std::slice::from_ref(&largest.contour), &got)
                }
                // The source has no ring of its own here, as on a plane, and our reader draws
                // the plated hole on every layer: what it draws lies inside all of the copper.
                None => {
                    let all = family.iter().flat_map(|&j| {
                        let item = &self.source.copper[j];
                        let ends = [(stack.first(), false), (stack.last(), true)];
                        ends.into_iter().filter_map(move |(layer, last)| {
                            self.source_copper(item, *layer?, last)
                        })
                    });
                    let least = all.min_by(|a, b| a.extent.total_cmp(&b.extent));
                    least.is_some_and(|least| {
                        let size = least.extent;
                        let ring = plain_contour(PadShape::Round, size, size, at, 0.0);
                        got.len() == 1
                            && (drawn_as(std::slice::from_ref(&ring), &got)
                                || drawn_as(std::slice::from_ref(&least.contour), &got))
                    })
                }
            };
            assert!(
                fits,
                "{}: layer {layer} of {family:?} came back as {got:?}, wanted {:?}",
                self.label,
                largest.map(|c| &c.contour)
            );
        }
        assert_eq!(used, surface.len(), "{}: {surface:?}", self.label);
    }

    /// The copper a source pad has on one layer of the stack, if it has any there.
    fn source_copper(&self, item: &CopperItem, layer: usize, last: bool) -> Option<Copper> {
        let (own, at, front, back, inner, drilled) = match item {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                bottom,
                inner,
                hole,
                ..
            } => {
                let drawn = |(shape, x, y)| vec![plain_contour(shape, x, y, *at, *rotation_deg)];
                let front = drawn((*shape, *size_x, *size_y));
                (*layer, *at, front, bottom.map(drawn), inner, hole.is_some())
            }
            CopperItem::PolygonPad {
                layer,
                at,
                shapes,
                bottom,
                inner,
                hole,
                ..
            } => {
                let front = shapes.clone();
                (*layer, *at, front, bottom.clone(), inner, hole.is_some())
            }
            _ => return None,
        };
        // The one outline, with the widest circle around the pad's place that fits into it.
        let only = |contours: &[Contour]| {
            let [contour] = contours else {
                return None;
            };
            let edges = contour.segments.iter().map(|s| to_segment(at, s));
            // A round pad has straight pieces of no length between its arcs.
            let round = contour.segments.iter().all(|s| match s {
                Segment::Arc { center, radius, .. } => {
                    close(*center, at) && near(*radius, to_segment(at, s))
                }
                Segment::Line { from, to } => close(*from, *to),
            });
            Some(Copper {
                contour: contour.clone(),
                extent: 2.0 * edges.fold(f64::INFINITY, f64::min),
                round,
            })
        };
        if own == layer {
            return only(&front);
        }
        if !self.source.is_all_copper(own) {
            return None;
        }
        if let Some((_, contours)) = inner.iter().find(|(k, _)| *k == layer) {
            return only(contours);
        }
        if let Some(back) = back.filter(|_| last) {
            return only(&back);
        }
        let plane = self.source.layers[layer].kind == LayerKind::Plane;
        (!(plane && drilled)).then(|| only(&front)).flatten()
    }

    /// What a pad that came back draws on the layer of the source layer `layer`.
    fn back_copper(
        &self,
        item: &CopperItem,
        layer: usize,
        first: bool,
        last: bool,
    ) -> Vec<Contour> {
        let (front, back, inner) = match item {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                bottom,
                inner,
                ..
            } => {
                let drawn = |(shape, x, y)| vec![plain_contour(shape, x, y, *at, *rotation_deg)];
                let front = drawn((*shape, *size_x, *size_y));
                (front, bottom.map(drawn), inner)
            }
            CopperItem::PolygonPad {
                shapes,
                bottom,
                inner,
                ..
            } => (shapes.clone(), bottom.clone(), inner),
            _ => return Vec::new(),
        };
        if first {
            front
        } else if last {
            back.unwrap_or(front)
        } else {
            let own = inner.iter().find(|(k, _)| self.on_layer(layer, *k));
            own.map_or(front, |(_, contours)| contours.clone())
        }
    }

    /// A curve drawn on copper is a graphic of the source, and so is a stroke of a Circuit JSON
    /// text on copper. KiCad gets them as lines, and our reader gives a line on copper as a track
    /// without a net, or as a filled circle where the pen does not move.
    fn copper_drawings(&self, left: &mut Vec<CopperItem>) {
        for (i, graphic) in self.source.graphics.iter().enumerate() {
            let (layer, width, segments) = match graphic {
                Graphic::Path {
                    layer,
                    contour,
                    width,
                    ..
                } => (*layer, *width, contour.segments.clone()),
                Graphic::Line {
                    layer,
                    from,
                    to,
                    width,
                    ..
                } => {
                    let (from, to) = (*from, *to);
                    (*layer, *width, vec![Segment::Line { from, to }])
                }
                _ => continue,
            };
            let path = format!("/boards/board/graphics/graphic-{i}");
            if self.source.layers[layer].kind != LayerKind::Copper || self.is_lost(&path) {
                continue;
            }
            for (k, segment) in segments.iter().enumerate() {
                let found = take(left, |b| match (segment, b) {
                    (
                        Segment::Line { from, to },
                        CopperItem::Track {
                            layer: l,
                            from: a,
                            to: z,
                            width: w,
                            net: None,
                        },
                    ) => {
                        self.on_layer(layer, *l)
                            && ((close(*a, *from) && close(*z, *to))
                                || (close(*a, *to) && close(*z, *from)))
                            && near(*w, width)
                    }
                    (
                        Segment::Line { from, to },
                        CopperItem::Region {
                            layer: l,
                            contour,
                            net: None,
                            ..
                        },
                    ) => {
                        from == to
                            && self.on_layer(layer, *l)
                            && same_contour(&dot(*from, width), contour)
                    }
                    _ => false,
                });
                assert!(found, "{}: {path} piece {k}: {segment:?}", self.label);
            }
        }
    }

    fn track(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::Track {
            layer,
            from,
            to,
            width,
            net,
        } = item
        else {
            return;
        };
        // A track of no length comes back as the filled circle that its pen leaves.
        let dot = (from == to && *width > 0.0).then(|| dot(*from, *width));
        let found = take(left, |b| match (&dot, b) {
            (
                Some(dot),
                CopperItem::Region {
                    layer: l,
                    contour,
                    net: n,
                    ..
                },
            ) => self.on_layer(*layer, *l) && same_contour(dot, contour) && n == net,
            (
                None,
                CopperItem::Track {
                    layer: l,
                    from: a,
                    to: z,
                    width: w,
                    net: n,
                },
            ) => {
                self.on_layer(*layer, *l)
                    && ((close(*a, *from) && close(*z, *to))
                        || (close(*a, *to) && close(*z, *from)))
                    && near(*w, *width)
                    && n == net
            }
            _ => false,
        });
        let path = format!("/boards/board/routes/copper-{i}");
        self.settle(found, self.target_layer(*layer).is_some(), &path, item);
    }

    /// The pieces of an arc: arcs of its circle, or chords of it, that add up to its sweep.
    fn track_arc(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            net,
        } = item
        else {
            return;
        };
        let whole = ccw_sweep(*start_deg, *end_deg);
        let piece = |b: &CopperItem| -> Option<f64> {
            let (l, w, n, from, sweep) = match b {
                CopperItem::TrackArc {
                    layer: l,
                    center: c,
                    radius: r,
                    start_deg: a,
                    end_deg: z,
                    width: w,
                    net: n,
                } if close(*c, *center) && near(*r, *radius) => (l, w, n, *a, ccw_sweep(*a, *z)),
                CopperItem::Track {
                    layer: l,
                    from: a,
                    to: z,
                    width: w,
                    net: n,
                } if near(distance(*a, *center), *radius)
                    && near(distance(*z, *center), *radius) =>
                {
                    let (a, z) = (direction(*center, *a), direction(*center, *z));
                    let turn = (z - a).rem_euclid(360.0);
                    if turn <= 180.0 {
                        (l, w, n, a, turn)
                    } else {
                        (l, w, n, z, 360.0 - turn)
                    }
                }
                _ => return None,
            };
            let middle = (from + sweep / 2.0 - start_deg).rem_euclid(360.0);
            (self.on_layer(*layer, *l) && near(*w, *width) && n == net && middle <= whole)
                .then_some(sweep)
        };
        let total: f64 = left.iter().filter_map(piece).sum();
        let found = near((total - whole).to_radians() * radius, 0.0);
        let path = format!("/boards/board/routes/copper-{i}");
        if found {
            let chords = left
                .iter()
                .any(|b| piece(b).is_some() && matches!(b, CopperItem::Track { .. }));
            assert!(
                !chords || self.approximated.contains(&path),
                "{}: chords of {path} have no note",
                self.label
            );
            left.retain(|b| piece(b).is_none());
        }
        self.settle(found, self.target_layer(*layer).is_some(), &path, item);
    }

    fn via(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::Via {
            net,
            at,
            diameter,
            drill,
            layers,
            protection,
            ..
        } = item
        else {
            return;
        };
        let side = |l: usize| self.source.layers[l].side;
        let through = layers.is_none_or(|(a, z)| {
            matches!(
                (side(a), side(z)),
                (Some(Side::Top), Some(Side::Bottom)) | (Some(Side::Bottom), Some(Side::Top))
            )
        });
        let ends = layers
            .filter(|_| !through)
            .map(|(a, z)| BTreeSet::from([self.target_layer(a), self.target_layer(z)]));
        let found = take(left, |b| {
            matches!(b, CopperItem::Via { net: n, at: p, diameter: d, drill: h, layers: l, .. }
                if n == net
                    && close(*p, *at)
                    && near(*d, *diameter)
                    && near(*h, *drill)
                    && l.map(|(a, z)| {
                        BTreeSet::from([a, z].map(|l| Some(self.back.layers[l].name.clone())))
                    }) == ends)
        });
        let in_envelope = match self.target {
            Target::Kicad => !self.kicad_stack().is_empty(),
            Target::Circuit => {
                through
                    || layers.is_some_and(|(a, z)| {
                        self.target_layer(a).is_some() && self.target_layer(z).is_some()
                    })
            }
        };
        let path = format!("/boards/board/vias/copper-{i}");
        self.settle(found, in_envelope, &path, item);
        // A via that comes back protected in another way has a note of its own.
        let kept = self.back.copper.iter().any(|b| {
            matches!(b, CopperItem::Via { at: p, protection: q, .. }
                if close(*p, *at) && q == protection)
        });
        if found && !kept {
            let own = [
                format!("/copper/{i}/protection"),
                format!("{path}/protection"),
            ];
            let noted = self
                .lost
                .iter()
                .any(|l| own.iter().any(|path| l.starts_with(path.as_str())));
            assert!(
                noted,
                "{}: {path} has another protection without a note: {protection:?}",
                self.label
            );
        }
    }

    /// Whether KiCad has a hole of this shape. KiCad 10.0.9, run as a program, knows only round
    /// and oblong drills, so a square hole is the one pad of our boards that it cannot hold.
    fn kicad_drills(hole: Option<Hole>) -> bool {
        !matches!(hole, Some(Hole::Square { .. }))
    }

    /// A pad on all copper comes back on the layer that stands for all copper, and any other pad
    /// on its own layer.
    fn on_pad_layer(&self, layer: usize, back: usize) -> bool {
        let on: &Layer = &self.source.layers[layer];
        if on.side.is_none() && on.position.is_none() {
            self.on_all_copper(back)
        } else {
            self.on_layer(layer, back)
        }
    }

    /// Whether this layer of the final read stands for all copper.
    fn on_all_copper(&self, back: usize) -> bool {
        let back = &self.back.layers[back];
        back.side.is_none() && back.position.is_none()
    }

    /// The drawings of a drilled pad that the source draws once on each copper layer, alike on
    /// all of them. Empty for any other pad.
    fn drawings(&self, item: &CopperItem) -> Vec<usize> {
        // The same pad on another layer is equal in everything else.
        let moved = |c: &CopperItem, to: usize| {
            let mut c = c.clone();
            if let CopperItem::Pad { layer, .. } = &mut c {
                *layer = to;
            }
            c
        };
        let mut stack = self.faced_stack();
        match item {
            CopperItem::Pad {
                hole: Some(_),
                layer,
                ..
            } if stack.contains(layer) => {}
            _ => return Vec::new(),
        }
        let wanted = moved(item, 0);
        let (mut found, mut on) = (Vec::new(), Vec::new());
        for (i, c) in self.source.copper.iter().enumerate() {
            if let CopperItem::Pad { layer, .. } = c {
                if moved(c, 0) == wanted {
                    found.push(i);
                    on.push(*layer);
                }
            }
        }
        stack.sort_unstable();
        on.sort_unstable();
        if on == stack {
            found
        } else {
            Vec::new()
        }
    }

    /// Whether a pad came back with its number. KiCad cannot say that a number is unknown, so
    /// its board states an empty one there.
    fn same_number(&self, back: &Option<String>, source: &Option<String>) -> bool {
        back == source
            || (self.target == Target::Kicad && source.is_none() && back.as_deref() == Some(""))
    }

    /// Only a pad without a number carries a note for it. KiCad gets an empty one. Circuit JSON
    /// needs a named port to hold a net, so a pad on a net gets a generated name. A hole has no
    /// port there, so its number is lost. KiCad saves an unplated pad without its number.
    fn check_number(&self, i: usize, item: &CopperItem) {
        let circuit = self.target == Target::Circuit;
        let hole = circuit && self.unplated_opening(item).is_some();
        let unnumbered = match item {
            CopperItem::Pad { hole, plated, .. } | CopperItem::PolygonPad { hole, plated, .. } => {
                hole.is_some() && !plated
            }
            _ => false,
        };
        let loses = if circuit { hole } else { unnumbered };
        let own = format!("{}/number", self.pad_path(i, item));
        let number = item.pad_number();
        assert_eq!(
            self.is_lost(&format!("/copper/{i}/number")),
            number.is_none(),
            "{}: {own}",
            self.label
        );
        // A stated empty number is nothing to lose.
        assert!(
            number.is_none() || self.is_lost(&own) == (loses && number != Some("")),
            "{}: {own}",
            self.label
        );
        assert_eq!(
            self.generated.contains(&own),
            circuit && !hole && number.is_none() && item.net().is_some(),
            "{}: {own}",
            self.label
        );
    }

    pub fn pad_path(&self, i: usize, item: &CopperItem) -> String {
        let owner = match self.owner(item) {
            Some(j) => format!("footprint-{j}"),
            None => format!("loose-footprint-{i}"),
        };
        format!("/boards/board/footprints/{owner}/pads/pad-{i}")
    }

    /// The name the written file gives the component of a pad, if it has one.
    fn owner_name(&self, item: &CopperItem) -> Option<String> {
        let part = self.owner(item)?;
        Some(self.source.components[part].designator.clone())
    }

    /// The length, width, and turn of a hole that is round or a slot.
    fn hole_size(hole: Hole) -> Option<(f64, f64, f64)> {
        match hole {
            Hole::Round { diameter } => Some((diameter, diameter, 0.0)),
            Hole::Slot {
                width,
                length,
                rotation_deg,
            } => Some((length, width, rotation_deg)),
            Hole::Square { .. } => None,
        }
    }

    /// Whether a round or an oval pad of this size lies inside its hole.
    fn inside_hole(x: f64, y: f64, hole: Hole) -> bool {
        let fits = |copper: f64, hole: f64| copper - hole <= 1e-6;
        match hole {
            Hole::Round { diameter } => fits(x.max(y), diameter),
            Hole::Slot { width, .. } if x == y => fits(x, width),
            Hole::Slot {
                width,
                length,
                rotation_deg,
            } => {
                let along = same_angle(rotation_deg, 0.0, 180.0) && fits(x, length);
                let across = same_angle(rotation_deg, 90.0, 180.0) && fits(y, length);
                along && fits(y, width) || across && fits(x, width)
            }
            Hole::Square { .. } => false,
        }
    }

    /// Whether an earlier item is this pad on another layer, with the same hole. A KiCad pad on
    /// `F&B.Cu` has copper on the front and the back, and one hole. A second pad on the same
    /// layer is a pad of its own.
    fn repeats_a_hole(&self, i: usize, item: &CopperItem) -> bool {
        let moved = |c: &CopperItem, to: usize| {
            let mut c = c.clone();
            if let CopperItem::Pad { layer, .. } = &mut c {
                *layer = to;
            }
            c
        };
        let CopperItem::Pad {
            layer,
            hole: Some(_),
            ..
        } = item
        else {
            return false;
        };
        let wanted = moved(item, 0);
        let mut earlier = self.source.copper[..i]
            .iter()
            .filter(|c| moved(c, 0) == wanted)
            .peekable();
        earlier.peek().is_some()
            && earlier.all(|c| !matches!(c, CopperItem::Pad { layer: on, .. } if on == layer))
    }

    /// The edge of an unplated hole that leaves copper of its pad, plain or drawn. Our Circuit
    /// JSON writer makes a hole of its own out of it, and surface pads of the copper.
    fn hole_in_copper(&self, i: usize, item: &CopperItem) -> Option<Contour> {
        let (at, hole, pad_turn) = match item {
            CopperItem::Pad {
                at,
                rotation_deg,
                hole: Some(hole),
                plated: false,
                ..
            } => (at, hole, *rotation_deg),
            // The turn of a drawn pad's hole is its turn on the board.
            CopperItem::PolygonPad {
                at,
                shapes,
                hole: Some(hole),
                plated: false,
                ..
            } if !shapes.is_empty() => (at, hole, 0.0),
            _ => return None,
        };
        let later = self.drawings(item).first().is_some_and(|first| *first != i);
        if self.target == Target::Kicad || self.unplated_opening(item).is_some() || later {
            return None;
        }
        let (length, width, turn) = Self::hole_size(*hole)?;
        let turn = pad_turn + turn;
        Some(plain_contour(PadShape::Round, length, width, *at, turn))
    }

    /// The copper of a drawn pad around an unplated hole: surface pads on each of its layers,
    /// compared by the area they cover. `check_board` compares the hole.
    fn drawn_copper_around_hole(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::PolygonPad { layer, .. } = item else {
            return;
        };
        let on: &Layer = &self.source.layers[*layer];
        let layers = if on.side.is_none() && on.position.is_none() {
            self.faced_stack()
        } else {
            vec![*layer]
        };
        assert!(!layers.is_empty(), "{}: no layer of {item:?}", self.label);
        for on in layers {
            let mut copper = item.clone();
            if let CopperItem::PolygonPad { layer, hole, .. } = &mut copper {
                *layer = on;
                *hole = None;
            }
            let found = self.kept_pieces(i, &copper, left);
            assert!(found, "{}: layer {on} of {item:?}: {left:?}", self.label);
        }
        self.check_number(i, item);
    }

    /// The copper around an unplated hole: one surface pad on each layer. `check_board` compares
    /// the hole.
    fn copper_around_hole(
        &self,
        (i, item): (usize, &CopperItem),
        layers: &[usize],
        left: &mut Vec<CopperItem>,
    ) {
        let CopperItem::Pad {
            number,
            net,
            inner,
            at,
            shape,
            size_x,
            size_y,
            bottom,
            rotation_deg,
            ..
        } = item
        else {
            return;
        };
        assert!(inner.is_empty(), "{}: inner shapes of {item:?}", self.label);
        let owner = self.owner_name(item);
        for on in layers {
            let below = self.source.layers[*on].side == Some(Side::Bottom);
            let own = bottom.filter(|_| below && layers.len() > 1);
            let (s, x, y) = own.unwrap_or((*shape, *size_x, *size_y));
            let wanted = outline_of(s, x, y);
            let found = take(left, |b| {
                matches!(b, CopperItem::Pad {
                    number: name, net: n, layer: l, at: p, shape: s, size_x: x, size_y: y,
                    rotation_deg: r, hole: None, owner: o, ..
                } if (self.same_number(name, number) || (number.is_none() && net.is_some()))
                    && n == net
                    && self.on_layer(*on, *l)
                    && close(*p, *at)
                    && outline_of(*s, *x, *y).0 == wanted.0
                    && near(*x, wanted.1)
                    && near(*y, wanted.2)
                    && near(outline_of(*s, *x, *y).3, wanted.3)
                    && (wanted.0 == "round" || same_angle(*r, *rotation_deg, 180.0))
                    && o.as_deref() == owner.as_deref())
            });
            assert!(found, "{}: layer {on} of {item:?}: {left:?}", self.label);
        }
        self.check_number(i, item);
    }

    /// Whether a plated pad came back as its hole with surface pads over it, which together are
    /// its copper on every layer. `wanted` has that copper for each layer of the faced stack. A
    /// layer without a surface pad has the copper of the hole's pad.
    fn stacked_hole(
        &self,
        item: &CopperItem,
        wanted: &[&[Contour]],
        left: &mut Vec<CopperItem>,
    ) -> bool {
        let CopperItem::Pad { at, .. } = item else {
            return false;
        };
        let owner = self.owner_name(item);
        // The layer, whether there is a hole, and the drawing of a plain pad at this place.
        let here = |b: &CopperItem| match b {
            CopperItem::Pad {
                at: p,
                layer,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                owner: o,
                ..
            } if close(*p, *at)
                && o.as_deref() == owner.as_deref()
                && b.net() == item.net()
                && b.pad_number() == item.pad_number() =>
            {
                let drawn = plain_contour(*shape, *size_x, *size_y, *p, *rotation_deg);
                Some((*layer, hole.is_some(), drawn))
            }
            _ => None,
        };
        let found: Vec<_> = left.iter().filter_map(here).collect();
        let Some(hole) = found.iter().find(|(_, hole, _)| *hole) else {
            return false;
        };
        let stack = self.faced_stack();
        if found.len() < 2 || stack.len() != wanted.len() {
            return false;
        }
        let mut used = 0;
        for (layer, wanted) in stack.iter().zip(wanted) {
            let over = found
                .iter()
                .find(|(back, hole, _)| !*hole && self.on_layer(*layer, *back));
            used += usize::from(over.is_some());
            let got = &over.unwrap_or(hole).2;
            assert!(
                drawn_as(wanted, std::slice::from_ref(got)),
                "{}: layer {layer} of {item:?} came back as {got:?}",
                self.label
            );
        }
        assert_eq!(
            used + 1,
            found.len(),
            "{}: more pads than layers: {item:?}",
            self.label
        );
        left.retain(|b| here(b).is_none());
        true
    }

    /// Whether a plated pad kept its hole where Circuit JSON cannot hold its copper on every layer.
    /// Then a note names the layers that differ, or says that arcs became chords.
    fn kept_hole(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) -> bool {
        /// The place, the hole with its turn on the board, the layer, and the owner.
        fn drill(c: &CopperItem) -> Option<(Point, Hole, f64, usize, Option<&str>)> {
            match c {
                CopperItem::Pad {
                    at,
                    hole: Some(hole),
                    rotation_deg,
                    plated: true,
                    layer,
                    owner,
                    ..
                } => Some((*at, *hole, *rotation_deg, *layer, owner.as_deref())),
                CopperItem::PolygonPad {
                    at,
                    hole: Some(hole),
                    plated: true,
                    layer,
                    owner,
                    ..
                } => Some((*at, *hole, 0.0, *layer, owner.as_deref())),
                _ => None,
            }
        }
        let Some((at, hole, turn, ..)) = drill(item).filter(|_| self.target == Target::Circuit)
        else {
            return false;
        };
        let owner = self.owner_name(item);
        let place = left.iter().position(|b| {
            drill(b).is_some_and(|(p, h, r, layer, o)| {
                close(p, at)
                    && same_hole(Some(hole), turn, Some(h), r)
                    && self.on_all_copper(layer)
                    && o == owner.as_deref()
            }) && b.net() == item.net()
                && (b.pad_number() == item.pad_number()
                    || (item.pad_number().is_none() && item.net().is_some()))
        });
        let Some(kept) = place.map(|k| left.remove(k)) else {
            return false;
        };
        // A drawn circle comes back as a round pad, with nothing to say about it.
        let circle = match (item, &kept) {
            (
                CopperItem::PolygonPad { shapes, .. },
                CopperItem::Pad {
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                    ..
                },
            ) => {
                let came = plain_contour(*shape, *size_x, *size_y, *at, *rotation_deg);
                matches!(shapes.as_slice(), [only] if same_contour(only, &came))
            }
            _ => false,
        };
        // Straight pieces that overlap come back as the one outline around them: the same copper.
        let joined = match (item, &kept) {
            (
                CopperItem::PolygonPad {
                    shapes,
                    inner,
                    bottom: None,
                    ..
                },
                CopperItem::PolygonPad {
                    shapes: drawn,
                    inner: more,
                    bottom: None,
                    ..
                },
            ) => {
                let [only] = drawn.as_slice() else {
                    panic!("{}: {kept:?}", self.label);
                };
                inner.is_empty() && more.is_empty() && outline_around(shapes, only)
            }
            _ => false,
        };
        let path = self.pad_path(i, item);
        let layers = format!("{path}/padstack/layers/");
        let said = self.lost.iter().any(|p| p.starts_with(&layers));
        assert!(
            circle || joined || said || self.approximated.contains(&path),
            "{}: {path} came back as {kept:?} without a note",
            self.label
        );
        assert!(!self.is_lost(&path), "{}: {path} is there", self.label);
        true
    }

    /// The opening of an unplated hole without copper. IPC-2581 files give one as a round pad of
    /// the hole's own size on one copper layer. The Circuit JSON writer looks at the copper that
    /// is left, so there it is every round or oval pad that lies inside its hole.
    fn unplated_opening(&self, item: &CopperItem) -> Option<Contour> {
        let mut pad_turn = 0.0;
        let (at, hole) = match item {
            CopperItem::PolygonPad {
                at,
                shapes,
                hole: Some(hole),
                plated: false,
                ..
            } if shapes.is_empty() => (at, hole),
            CopperItem::Pad {
                at,
                layer,
                shape: shape @ (PadShape::Round | PadShape::Oval),
                size_x,
                size_y,
                rotation_deg,
                hole: Some(hole),
                plated: false,
                ..
            } if match self.target {
                Target::Circuit => Self::inside_hole(*size_x, *size_y, *hole),
                Target::Kicad => {
                    *shape == PadShape::Round
                        && matches!(hole, Hole::Round { diameter } if size_x == diameter)
                        && size_x == size_y
                        && self.source.layers[*layer].position.is_some()
                }
            } =>
            {
                pad_turn = *rotation_deg;
                (at, hole)
            }
            _ => return None,
        };
        let (length, width, turn) = Self::hole_size(*hole)?;
        let turn = pad_turn + turn;
        Some(plain_contour(PadShape::Round, length, width, *at, turn))
    }

    /// A hole without copper, as a Gerber set's drill files or an IPC-2581 file give it. KiCad
    /// gives back a pad of the hole's own size, plated or not; a plated one has no ring on any
    /// layer. Circuit JSON gives an unplated one back as a cutout, which `check_board` compares,
    /// and a plated one as a pad of the hole's own size. A square hole has no form in either.
    fn bare_hole(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let (CopperItem::PolygonPad {
            net,
            at,
            hole: Some(hole),
            plated,
            ..
        }
        | CopperItem::Pad {
            net,
            at,
            hole: Some(hole),
            plated,
            ..
        }) = item
        else {
            panic!("{}: a pad without copper or a hole: {item:?}", self.label);
        };
        let unplated = self.unplated_opening(item).is_some();
        let owner = self.owner_name(item);
        let size = Self::hole_size(*hole);
        let circuit = self.target == Target::Circuit;
        let walled = circuit && *plated && size.is_some();
        let path = self.pad_path(i, item);
        // An unplated KiCad pad comes back with an empty number.
        let number = if circuit { item.pad_number() } else { Some("") };
        let written = (*plated || !circuit) && {
            take(left, |b| {
                matches!(b, CopperItem::Pad {
                    net: n, layer: l, at: p, shape: PadShape::Round | PadShape::Oval,
                    size_x, size_y, rotation_deg, hole: h, plated: metal, owner: o, ..
                } if metal == plated
                    && (b.pad_number() == number || (circuit && number.is_none() && net.is_some()))
                    && n == net
                    && self.on_all_copper(*l)
                    && close(*p, *at)
                    && size.is_some_and(|(x, y, _)| near(*size_x, x) && near(*size_y, y))
                    && same_hole(Some(*hole), 0.0, *h, *rotation_deg)
                    && o.as_deref() == owner.as_deref())
            })
        };
        let found = written || (circuit && unplated);
        let held = !circuit && *plated && size.is_some();
        self.settle(found, unplated || walled || held, &path, item);
        assert!(
            !walled || self.flattened(&format!("{path}/padstack/layers")),
            "{}: nothing says that {path} is only a wall",
            self.label
        );
        if found {
            self.check_number(i, item);
        }
    }

    /// Whether the writer says that it wrote something at this path in a simpler form.
    fn flattened(&self, path: &str) -> bool {
        let mut notes = self.notes.iter();
        notes
            .any(|n| n.code == "target.intent_flattened" && n.field_paths.iter().any(|p| p == path))
    }

    /// Whether the copper of a drawn surface pad came back as polygons, one for each piece of it.
    /// Then notes say that arcs became chords, and that there are several pieces.
    fn kept_pieces(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) -> bool {
        const STEPS: u32 = 48;
        let CopperItem::PolygonPad {
            number,
            net,
            layer,
            shapes,
            hole: None,
            ..
        } = item
        else {
            return false;
        };
        let owner = self.owner_name(item);
        let corners = |c: &Contour| -> Option<Vec<Point>> {
            let start = |s: &Segment| match s {
                Segment::Line { from, .. } => Some(*from),
                Segment::Arc { .. } => None,
            };
            c.segments.iter().map(start).collect()
        };
        let mut pieces: Vec<Vec<Point>> = Vec::new();
        left.retain(|b| {
            let CopperItem::PolygonPad {
                number: name,
                net: n,
                layer: l,
                shapes: drawn,
                hole: None,
                owner: o,
                ..
            } = b
            else {
                return true;
            };
            let own = (self.same_number(name, number) || (number.is_none() && net.is_some()))
                && n == net
                && self.on_layer(*layer, *l)
                && o.as_deref() == owner.as_deref();
            let points = match drawn.as_slice() {
                [only] if own => corners(only),
                _ => None,
            };
            // A cut to a gap crosses the copper, so only its ends lie on the edge.
            match points.filter(|points| points.iter().all(|p| on_edge(*p, shapes))) {
                Some(points) => pieces.push(points),
                None => return true,
            }
            false
        });
        if pieces.is_empty() {
            return false;
        }
        let holds = |p: Point, points: &[Point]| {
            let next = points.iter().cycle().skip(1);
            let crossed = points.iter().zip(next).filter(|(a, b)| {
                (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
            });
            crossed.count() % 2 == 1
        };
        let source: Vec<Vec<Point>> = shapes.iter().map(samples).collect();
        let all = || source.iter().flatten();
        let low = |v: fn(&Point) -> f64| all().map(v).fold(f64::MAX, f64::min);
        let high = |v: fn(&Point) -> f64| all().map(v).fold(f64::MIN, f64::max);
        let (x0, x1) = (low(|p| p.x), high(|p| p.x));
        let (y0, y1) = (low(|p| p.y), high(|p| p.y));
        let path = self.pad_path(i, item);
        for step in 0..STEPS * STEPS {
            let part = |k: u32| (f64::from(k) + 0.5) / f64::from(STEPS);
            let p = Point {
                x: x0 + (x1 - x0) * part(step % STEPS),
                y: y0 + (y1 - y0) * part(step / STEPS),
            };
            // The samples of a whole circle lie up to 0.02 of its radius beside it.
            let near_edge = |c: &Contour| c.segments.iter().any(|s| to_segment(p, s) < 0.05);
            if shapes.iter().any(near_edge) {
                continue;
            }
            assert_eq!(
                source.iter().any(|c| holds(p, c)),
                pieces.iter().any(|c| holds(p, c)),
                "{}: {path}: copper at {p:?}",
                self.label
            );
        }
        let arc = |s: &Segment| matches!(s, Segment::Arc { .. });
        let arcs = shapes.iter().any(|c| c.segments.iter().any(arc));
        assert!(
            !arcs || self.approximated.contains(&path),
            "{}: chords of {path} have no note",
            self.label
        );
        assert!(
            pieces.len() == 1 || self.flattened(&format!("{path}/padstack/layers")),
            "{}: {} pieces of {path} have no note",
            self.label,
            pieces.len()
        );
        assert!(!self.is_lost(&path), "{}: {path} is there", self.label);
        true
    }

    /// A drawn pad: KiCad holds it as a custom pad, with its other layers in a padstack, and
    /// Circuit JSON as a polygon for each piece of its copper.
    fn polygon_pad(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::PolygonPad {
            number,
            net,
            inner,
            layer,
            at,
            shapes,
            bottom,
            hole,
            plated,
            ..
        } = item
        else {
            return;
        };
        if shapes.is_empty() {
            return self.bare_hole(i, item, left);
        }
        if self.hole_in_copper(i, item).is_some() {
            assert!(
                inner.is_empty() && bottom.is_none(),
                "{}: {item:?}",
                self.label
            );
            return self.drawn_copper_around_hole(i, item, left);
        }
        let owner = self.owner_name(item);
        let circuit = self.target == Target::Circuit;
        let found = inner.is_empty()
            && bottom.is_none()
            && take(left, |b| {
                matches!(b, CopperItem::PolygonPad {
                    number: name, net: n, inner: more, layer: l, at: p, shapes: s, bottom: other,
                    hole: h, plated: metal, owner: o, ..
                } if (self.same_number(name, number) || (circuit && number.is_none() && net.is_some()))
                    && n == net
                    && more.is_empty()
                    && other.is_none()
                    && self.on_pad_layer(*layer, *l)
                    // Without a hole, the pad position is only where the anchor fits.
                    && (hole.is_none() || close(*p, *at))
                    && same_hole(*hole, 0.0, *h, 0.0)
                    && metal == plated
                    && o.as_deref() == owner.as_deref()
                    && drawn_as(shapes, s))
            });
        let on: &Layer = &self.source.layers[*layer];
        let all = on.side.is_none() && on.position.is_none();
        let straight = matches!(shapes.as_slice(), [only]
            if only.segments.iter().all(|s| matches!(s, Segment::Line { .. })));
        let in_envelope = match (self.target, hole) {
            _ if !inner.is_empty() || bottom.is_some() => false,
            (Target::Kicad, None) if !all => on.side.is_some(),
            (Target::Kicad, _) => Self::kicad_drills(*hole),
            (Target::Circuit, None) => on.side.is_some(),
            (Target::Circuit, Some(Hole::Square { .. })) => false,
            (Target::Circuit, Some(_)) => straight && all && *plated,
        };
        // A drawing that is exactly a plain shape comes back as that shape. KiCad also holds a
        // plain shape of its own on the back.
        let plainly = !found
            && inner.is_empty()
            && (bottom.is_none() || !circuit)
            && take(left, |b| {
                matches!(b, CopperItem::Pad {
                    number: name, net: n, inner: more, layer: l, at: p, shape, size_x, size_y,
                    bottom: other, rotation_deg, hole: h, plated: metal, owner: o, ..
                } if (self.same_number(name, number) || (circuit && number.is_none() && net.is_some()))
                    && n == net
                    && match (bottom, other) {
                        (None, None) => more.is_empty(),
                        // An inner layer KiCad names repeats the front shape.
                        (Some(back), Some((s, x, y))) => {
                            more.iter().all(|(_, own)| drawn_as(shapes, own))
                                && matches!(back.as_slice(), [only] if same_contour(
                                    only,
                                    &plain_contour(*s, *x, *y, *p, *rotation_deg),
                                ))
                        }
                        _ => false,
                    }
                    && self.on_pad_layer(*layer, *l)
                    && same_hole(*hole, 0.0, *h, *rotation_deg)
                    && metal == plated
                    && o.as_deref() == owner.as_deref()
                    && matches!(shapes.as_slice(), [only] if same_contour(
                        only,
                        &plain_contour(*shape, *size_x, *size_y, *p, *rotation_deg),
                    ))
                    && (hole.is_none() || close(*p, *at)))
            });
        // KiCad holds a drawn pad with other inner or back copper in a padstack.
        let layered = !circuit
            && (!inner.is_empty() || bottom.is_some())
            && take(left, |b| {
                let CopperItem::PolygonPad {
                    number: name,
                    net: n,
                    inner: more,
                    layer: l,
                    at: p,
                    shapes: s,
                    bottom: other,
                    hole: h,
                    plated: metal,
                    owner: o,
                    ..
                } = b
                else {
                    return false;
                };
                let back = bottom.as_deref().unwrap_or(shapes);
                self.same_number(name, number)
                    && n == net
                    && self.on_pad_layer(*layer, *l)
                    && (hole.is_none() || close(*p, *at))
                    && same_hole(*hole, 0.0, *h, 0.0)
                    && metal == plated
                    && o.as_deref() == owner.as_deref()
                    && drawn_as(shapes, s)
                    && drawn_as(back, other.as_deref().unwrap_or(s))
                    && inner.iter().all(|(k, wanted)| {
                        let own = more.iter().find(|(j, _)| self.on_layer(*k, *j));
                        drawn_as(wanted, own.map_or(s.as_slice(), |(_, c)| c.as_slice()))
                    })
            });
        // Arcs of a drawn pad become chords, and gaps around a hole are filled.
        let found = found
            || plainly
            || layered
            || (circuit && in_envelope && hole.is_none() && self.kept_pieces(i, item, left))
            || (!in_envelope && self.kept_hole(i, item, left));
        self.settle(found, in_envelope, &self.pad_path(i, item), item);
        if found {
            self.check_number(i, item);
        }
    }

    fn pad(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::Pad {
            number,
            net,
            inner,
            layer,
            at,
            shape,
            size_x,
            size_y,
            bottom,
            rotation_deg,
            hole,
            plated,
            ..
        } = item
        else {
            return;
        };
        if self.unplated_opening(item).is_some() {
            return self.bare_hole(i, item, left);
        }
        // One pad stands for all drawings of a drilled pad, and each later drawing has a note.
        let drawings = self.drawings(item);
        if drawings.first().is_some_and(|first| *first != i) {
            let path = format!("/copper/{i}");
            let noted = self
                .notes
                .iter()
                .any(|n| n.code == "target.intent_flattened" && n.field_paths.contains(&path));
            assert!(noted, "{}: {path} has no note: {item:?}", self.label);
            return;
        }
        let on: &Layer = &self.source.layers[*layer];
        let all = on.side.is_none() && on.position.is_none() || !drawings.is_empty();
        let on_pad_layer = |back: usize| {
            if all {
                self.on_all_copper(back)
            } else {
                self.on_layer(*layer, back)
            }
        };
        if self.hole_in_copper(i, item).is_some() {
            let stack = if all {
                self.faced_stack()
            } else {
                vec![*layer]
            };
            return self.copper_around_hole((i, item), &stack, left);
        }
        let circuit = self.target == Target::Circuit;
        // A back shape of its own. KiCad holds it in a padstack; Circuit JSON has one shape.
        let behind = bottom.filter(|b| all && *b != (*shape, *size_x, *size_y));
        let front = plain_contour(*shape, *size_x, *size_y, *at, *rotation_deg);
        // An inner layer without a shape of its own repeats the front one.
        let stack = self.faced_stack();
        let between = stack.get(1..stack.len().max(2) - 1).unwrap_or(&[]);
        let front_only = std::slice::from_ref(&front);
        let within: Vec<&[Contour]> = between
            .iter()
            .map(|l| {
                let own = inner.iter().find(|(k, _)| k == l);
                own.map_or(front_only, |(_, c)| c.as_slice())
            })
            .collect();
        let alike = |a: &[Contour], b: &[Contour]| match (a, b) {
            ([a], [b]) => same_contour(a, b),
            _ => false,
        };
        // KiCad names one shape for the front, one for all inner layers, and one for the back.
        let uniform = !all
            || if circuit {
                behind.is_none() && within.iter().all(|c| alike(c, front_only))
            } else {
                within.windows(2).all(|two| alike(two[0], two[1]))
            };
        let inside = |more: &[(usize, Vec<Contour>)]| {
            more.len() <= between.len()
                && between.iter().zip(&within).all(|(l, wanted)| {
                    let own = more.iter().find(|(k, _)| self.on_layer(*l, *k));
                    let got = own.map_or(front_only, |(_, c)| c.as_slice());
                    // A drawn layer comes back with the anchor of its custom shape.
                    drawn_as(wanted, got)
                })
        };
        let owner = self.owner_name(item);
        let expected = outline_of(*shape, *size_x, *size_y);
        let found = uniform
            && take(left, |b| {
                // KiCad turns a pad with its slot, so a shape turned from its slot is drawn.
                if let CopperItem::PolygonPad {
                    number: name,
                    net: n,
                    inner: more,
                    layer: l,
                    at: p,
                    shapes,
                    bottom: None,
                    hole: h,
                    plated: metal,
                    owner: o,
                    ..
                } = b
                {
                    return behind.is_none()
                        && within.iter().all(|c| alike(c, front_only))
                        && !circuit
                        && self.same_number(name, number)
                        && n == net
                        && more.is_empty()
                        && on_pad_layer(*l)
                        && close(*p, *at)
                        && drawn_as(std::slice::from_ref(&front), shapes)
                        && same_hole(*hole, *rotation_deg, *h, 0.0)
                        && metal == plated
                        && o.as_deref() == owner.as_deref();
                }
                let CopperItem::Pad {
                    number: name,
                    net: n,
                    inner: more,
                    layer: l,
                    at: p,
                    shape: s,
                    size_x: x,
                    size_y: y,
                    bottom: other,
                    rotation_deg: r,
                    hole: h,
                    plated: metal,
                    owner: o,
                    ..
                } = b
                else {
                    return false;
                };
                let got = outline_of(*s, *x, *y);
                // A padstack names its back shape also where it is the front one.
                let other = other.filter(|o| *o != (*s, *x, *y));
                (self.same_number(name, number) || (circuit && number.is_none() && net.is_some()))
                    && n == net
                    && (more.is_empty() || behind.is_some() || !inner.is_empty())
                    && match (behind, other) {
                        (None, None) => true,
                        (Some((s, x, y)), Some((t, w, h))) => {
                            let (a, b) = (outline_of(s, x, y), outline_of(t, w, h));
                            a.0 == b.0 && near(a.1, b.1) && near(a.2, b.2) && near(a.3, b.3)
                        }
                        _ => false,
                    }
                    && on_pad_layer(*l)
                    && close(*p, *at)
                    && got.0 == expected.0
                    && near(got.1, expected.1)
                    && near(got.2, expected.2)
                    && near(got.3, expected.3)
                    && (got.0 == "round" || same_angle(*r, *rotation_deg, 180.0))
                    && same_hole(*hole, *rotation_deg, *h, *r)
                    && metal == plated
                    && o.as_deref() == owner.as_deref()
                    && inside(more)
            });
        let path = self.pad_path(i, item);
        let in_envelope = match (self.target, all, hole) {
            _ if !uniform => false,
            // KiCad has surface pads on the two sides of the board only.
            (Target::Kicad, false, None) => on.side.is_some(),
            (Target::Kicad, ..) => Self::kicad_drills(*hole),
            (Target::Circuit, false, None) => on.side.is_some(),
            (Target::Circuit, true, Some(Hole::Round { .. } | Hole::Slot { .. })) => *plated,
            _ => false,
        };
        // Where one shape lies inside all the others, Circuit JSON holds them as a plated hole
        // with surface pads over it.
        let found = found
            || (circuit && !uniform && *plated && {
                let back = behind
                    .map(|(s, x, y)| plain_contour(s, x, y, *at, *rotation_deg))
                    .unwrap_or_else(|| front.clone());
                let mut wanted = vec![front_only];
                wanted.extend(within.iter().copied());
                wanted.push(std::slice::from_ref(&back));
                self.stacked_hole(item, &wanted, left)
            })
            || (!in_envelope && self.kept_hole(i, item, left));
        // KiCad names one shape for all inner layers. Where they differ, the writer keeps the
        // hole with copper that lies within each, and says so at those layers.
        let layers = format!("{path}/padstack/layers/");
        let simpler = self.notes.iter().any(|n| {
            n.code == "geometry.approximated"
                && n.field_paths.iter().any(|p| p.starts_with(&layers))
        });
        if !found && !circuit && !uniform && simpler {
            return;
        }
        self.settle(found, in_envelope, &path, item);
        if found {
            self.check_number(i, item);
        }
    }

    fn region(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::Region {
            layer,
            contour,
            holes,
            net,
        } = item
        else {
            return;
        };
        let path = format!("/boards/board/copper_regions/copper-{i}");
        if self.target == Target::Kicad {
            self.kicad_region(i, *layer, left);
            return;
        }
        // Holes that touch come back as one, and copper they cut off as a region of its own.
        let parts = self.region_parts(*layer, contour, holes, left);
        let name = self.target_layer(*layer);
        self.settle(!parts.is_empty(), name.is_some(), &path, item);
        if parts.is_empty() {
            return;
        }
        let label = &self.label;
        let written: Vec<&Contour> = parts
            .iter()
            .flat_map(|(c, h, _)| std::iter::once(c).chain(h))
            .collect();
        let edges = edges_of(written.iter().copied());
        for (k, part) in std::iter::once(contour).chain(holes).enumerate() {
            // Only a point off every written edge needs the slow questions below.
            if follows(part, &edges) {
                continue;
            }
            for p in samples(part) {
                if on_edge(p, written.iter().copied()) {
                    continue;
                }
                // A point that another hole cuts away borders no copper.
                let cut = holes
                    .iter()
                    .enumerate()
                    .any(|(j, h)| j + 1 != k && within(p, h));
                let outside = k > 0 && !within(p, contour);
                assert!(cut || outside, "{label}: {path} has no edge at {p:?}");
            }
        }
        for (_, _, n) in &parts {
            assert_eq!(n, net, "{label}: {path}");
        }
        assert_eq!(
            self.is_lost(&format!("{path}/net")),
            net.is_none() && !self.source.nets_stated,
            "{label}: {path}/net"
        );
    }

    /// Takes the regions that came back on this layer with every edge on an edge of the source.
    fn region_parts(
        &self,
        layer: usize,
        contour: &Contour,
        holes: &[Contour],
        left: &mut Vec<CopperItem>,
    ) -> Vec<(Contour, Vec<Contour>, Option<String>)> {
        let name = self.target_layer(layer);
        let mut parts = Vec::new();
        let edges = edges_of(std::iter::once(contour).chain(holes));
        left.retain(|b| {
            let CopperItem::Region {
                layer: l,
                contour: c,
                holes: h,
                net,
            } = b
            else {
                return true;
            };
            let ours = name.as_ref() == Some(&self.back.layers[*l].name)
                && std::iter::once(c)
                    .chain(h)
                    .all(|part| follows(part, &edges));
            if ours {
                parts.push((c.clone(), h.clone(), net.clone()));
            }
            !ours
        });
        parts
    }

    /// Each region of the neutral document is one filled KiCad shape. Holes join its edge through
    /// zero-width bridges, so the shape must follow every contour and cover exactly the same area.
    /// We compare with the document because touching holes of the source are one hole there.
    fn kicad_region(&self, i: usize, layer: usize, left: &mut Vec<CopperItem>) {
        let path = format!("/boards/board/copper_regions/copper-{i}");
        if self.target_layer(layer).is_none() {
            assert!(self.is_lost(&path), "{}: {path}", self.label);
            return;
        }
        let regions = &self.regions[&format!("copper-{i}")];
        assert!(!regions.is_empty(), "{}: {path}", self.label);
        for (k, (contour, holes)) in regions.iter().enumerate() {
            let found = take(left, |b| {
                let CopperItem::Region {
                    layer: l,
                    contour: c,
                    holes: h,
                    ..
                } = b
                else {
                    return false;
                };
                if !self.on_layer(layer, *l) {
                    return false;
                }
                // Our reader takes the holes out of a zone's fill again.
                if !h.is_empty() {
                    return self.poured.contains(&i)
                        && h.len() == holes.len()
                        && same_contour(contour, c)
                        && holes.iter().all(|a| h.iter().any(|b| same_contour(a, b)));
                }
                if holes.is_empty() {
                    return same_contour(contour, c);
                }
                bridged(contour, holes, c)
            });
            // A large area comes back as the pieces its note tells of. The saved copper of a
            // pour is a zone's fill in the document, and its note is at the fill.
            let region = format!("{path}/regions/{k}");
            let said = |p: &String| {
                *p == region || (self.poured.contains(&i) && p.starts_with("/boards/board/zones/"))
            };
            let in_pieces = !found
                && self
                    .notes
                    .iter()
                    .any(|n| n.message.contains(IN_PIECES) && n.field_paths.iter().any(said))
                && self.take_pieces(layer, contour, holes, left);
            assert!(
                found || in_pieces,
                "{}: {path}/regions/{k} did not come back",
                self.label
            );
        }
    }

    /// Takes the shapes that lie within a large area, when together they make it up.
    fn take_pieces(
        &self,
        layer: usize,
        contour: &Contour,
        holes: &[Contour],
        left: &mut Vec<CopperItem>,
    ) -> bool {
        let edges = edges_of(std::iter::once(contour).chain(holes));
        let piece = |b: &CopperItem| match b {
            CopperItem::Region {
                layer: l,
                contour: c,
                holes: h,
                ..
            } if self.on_layer(layer, *l)
                && h.is_empty()
                // The writer makes the pieces of straight edges.
                && c.segments.iter().all(|s| matches!(s, Segment::Line { .. })) =>
            {
                // A cut runs along an axis, so every other edge is an edge of the area. This
                // leaves out other copper that overlaps it.
                let cut = midpoints(c).zip(&c.segments).all(|(p, own)| {
                    axis_parallel(own) || on_edge(p, std::iter::once(contour).chain(holes))
                });
                // Within the area, and not the copper of another shape clearly inside one of its
                // holes. A sliver of the area itself runs along the edge of a hole.
                let inside = cut
                    && midpoints(c).all(|p| within(p, contour))
                    && !holes
                        .iter()
                        .any(|h| midpoints(c).all(|p| within(p, h) && !on_edge(p, [h])));
                inside.then(|| c.clone())
            }
            _ => None,
        };
        let pieces: Vec<Contour> = left.iter().filter_map(piece).collect();
        if !make_up(&edges, contour, holes, &pieces) {
            return false;
        }
        left.retain(|b| piece(b).is_none());
        true
    }

    /// Each drawing carries a note at its own path, or the written file has it. Exact shapes are
    /// compared in `neutral_kicad_annotations.rs` and `tscircuit_neutral_round_trip.rs`; here
    /// every drawing must be accounted for.
    fn check_drawings(&self) {
        let graphics = self.source.graphics.iter().enumerate().map(|(i, g)| {
            let layer = match g {
                Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. }
                | Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. } => *layer,
            };
            (format!("graphic-{i}"), layer)
        });
        for (id, layer) in graphics {
            let path = format!("/boards/board/graphics/{id}");
            let back = |b: &Graphic| match b {
                Graphic::Path { layer: l, .. }
                | Graphic::Area { layer: l, .. }
                | Graphic::Line { layer: l, .. }
                | Graphic::Arc { layer: l, .. } => self.same_drawing_layer(layer, *l),
            };
            assert!(
                self.is_lost(&path)
                    || self.written.contains(&path)
                    || self.target == Target::Circuit && self.back.graphics.iter().any(back)
                    || self.drawn_in_kicad(layer)
                        && (!self.reads_back(layer) || self.back.graphics.iter().any(back)),
                "{}: {path}",
                self.label
            );
        }
        // A note of a layer that counts very many openings says how many it does not list.
        let mut unnamed: u64 = self
            .notes
            .iter()
            .filter(|n| n.code == "target.feature_dropped" && n.message.contains("(solder mask,"))
            .map(|n| n.omitted_examples)
            .sum();
        for (i, opening) in self.source.mask_openings.iter().enumerate() {
            let path = format!("/boards/board/graphics/mask-opening-{i}");
            // Circuit JSON holds an opening only as copper of the same outline without mask.
            let came_back = || {
                self.back.mask_openings.iter().any(|b| {
                    b.side == opening.side
                        && b.holes.len() == opening.holes.len()
                        && same_contour(&b.contour, &opening.contour)
                })
            };
            if self.is_lost(&path)
                || self.target == Target::Kicad && !self.back.mask_openings.is_empty()
                || self.target == Target::Circuit && came_back()
                || self.target == Target::Kicad
                    && self.opens_a_via(opening.side, &opening.contour, &opening.holes)
            {
                continue;
            }
            assert!(
                self.target == Target::Circuit && unnamed > 0,
                "{}: {path}",
                self.label
            );
            unnamed -= 1;
        }
        for (i, text) in self.source.texts.iter().enumerate() {
            let path = format!("/boards/board/texts/text-{i}");
            if self.copper_text_left_out(i) {
                continue;
            }
            if text.content.trim().is_empty() {
                // Nothing to write; the note is the one of the conversion.
                assert!(
                    self.is_lost(&format!("/texts/{i}")),
                    "{}: {path}",
                    self.label
                );
                continue;
            }
            let written = match self.target {
                Target::Circuit => self.written_texts.contains(&path),
                Target::Kicad => {
                    self.drawn_in_kicad(text.layer)
                        && (!self.reads_back(text.layer)
                            || self.back.texts.iter().any(|b| {
                                self.same_drawing_layer(text.layer, b.layer)
                                    && close(b.at, kicad_place(text, b))
                                    && b.content == text.content
                            }))
                }
            };
            assert!(written || self.is_lost(&path), "{}: {path}", self.label);
        }
    }

    /// Whether each silkscreen drawing, mask opening, and text came back from KiCad as it was, or
    /// has a note at its own path, and nothing else came back.
    #[allow(dead_code)]
    pub fn check_drawings_exactly(&self) {
        assert_eq!(self.target, Target::Kicad);
        self.filled_drawings();
        self.stroked_drawings();
        self.mask_openings();
        self.texts();
    }

    /// Each filled area must come back on its side. A grid finds it: a board may have thousands.
    fn filled(&self, what: &str, wanted: &[Filled], back: &[Filled]) {
        let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for (i, area) in back.iter().enumerate() {
            cells.entry(area.cell()).or_default().push(i);
        }
        let mut used = vec![false; back.len()];
        for area in wanted {
            let (x, y) = area.cell();
            let around = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)));
            let found = around
                .filter_map(|cell| cells.get(&cell))
                .flatten()
                .copied()
                .find(|i| {
                    let b = &back[*i];
                    !used[*i]
                        && b.side == area.side
                        && b.holes.is_empty()
                        && if area.holes.is_empty() {
                            same_contour(area.contour, b.contour)
                        } else {
                            bridged(area.contour, area.holes, b.contour)
                        }
                });
            match found {
                Some(i) => used[i] = true,
                None => assert!(
                    self.is_lost(&area.path),
                    "{}: {} is missing without a note: {:?}",
                    self.label,
                    area.path,
                    area.contour
                ),
            }
        }
        for (area, used) in back.iter().zip(&used) {
            assert!(
                *used,
                "{}: {what} not in the source: {:?}",
                self.label, area.contour
            );
        }
    }

    fn filled_drawings(&self) {
        /// The silkscreen lines of no length, which the document holds as filled circles.
        fn dots(board: &Board) -> BTreeMap<usize, Contour> {
            let graphics = board.graphics.iter().enumerate();
            graphics
                .filter_map(|(i, g)| match g {
                    Graphic::Line {
                        layer,
                        from,
                        to,
                        width,
                        ..
                    } if from == to && *width > 0.0 => (board.layers[*layer].kind
                        == LayerKind::Silkscreen)
                        .then(|| (i, dot(*from, *width))),
                    _ => None,
                })
                .collect()
        }
        fn areas<'a>(board: &'a Board, dots: &'a BTreeMap<usize, Contour>) -> Vec<Filled<'a>> {
            let graphics = board.graphics.iter().enumerate();
            graphics
                .filter_map(|(i, g)| match g {
                    Graphic::Line { layer, .. } => dots.get(&i).map(|contour| Filled {
                        path: format!("/boards/board/graphics/graphic-{i}"),
                        side: board.layers[*layer].side,
                        contour,
                        holes: &[],
                    }),
                    Graphic::Area {
                        layer,
                        contour,
                        holes,
                        ..
                    } => {
                        // Our KiCad reader does not read solder paste back.
                        if board.layers[*layer].kind == LayerKind::Paste {
                            return None;
                        }
                        assert_eq!(board.layers[*layer].kind, LayerKind::Silkscreen);
                        Some(Filled {
                            path: format!("/boards/board/graphics/graphic-{i}"),
                            side: board.layers[*layer].side,
                            contour,
                            holes,
                        })
                    }
                    _ => None,
                })
                .collect()
        }
        let (from, to) = (dots(&self.source), dots(&self.back));
        let wanted = areas(&self.source, &from);
        self.filled("a filled drawing", &wanted, &areas(&self.back, &to));
    }

    fn mask_openings(&self) {
        fn areas(board: &Board) -> Vec<Filled<'_>> {
            let openings = board.mask_openings.iter().enumerate();
            openings
                .map(|(i, m)| Filled {
                    path: format!("/boards/board/graphics/mask-opening-{i}"),
                    side: Some(m.side),
                    contour: &m.contour,
                    holes: &m.holes,
                })
                .collect()
        }
        let wanted: Vec<_> = areas(&self.source)
            .into_iter()
            .filter(|a| {
                a.side
                    .is_none_or(|side| !self.opens_a_via(side, a.contour, a.holes))
            })
            .collect();
        self.filled("a mask opening", &wanted, &areas(&self.back));
    }

    /// Whether a mask opening came back from KiCad as the opening of a via: a circle about the
    /// via's middle, as wide as the via's own opening. We read a covered via under such a circle
    /// as an open via.
    fn opens_a_via(&self, side: Side, contour: &Contour, holes: &[Contour]) -> bool {
        let Some(Segment::Arc { center, radius, .. }) = contour.segments.first() else {
            return false;
        };
        let round = contour.segments.iter().all(|s| {
            matches!(s, Segment::Arc { center: c, radius: r, .. }
                if close(*c, *center) && (r - radius).abs() <= TOLERANCE)
        });
        let sweep: f64 = (contour.segments.iter())
            .map(|s| s.sweep_deg().unwrap_or(0.0).abs())
            .sum();
        let face = usize::from(side == Side::Bottom);
        holes.is_empty()
            && round
            && (sweep - 360.0).abs() <= TOLERANCE
            && self.back.copper.iter().any(|item| {
                matches!(item, CopperItem::Via { at, diameter, tented, mask_expansion, .. }
                    if close(*at, *center)
                        && tented[face] == Some(false)
                        && mask_expansion[face]
                            .is_some_and(|m| (diameter / 2.0 + m - radius).abs() <= TOLERANCE))
            })
    }

    /// The lines and arcs of the stroked silkscreen drawings. A drawing on copper is copper.
    fn stroked_drawings(&self) {
        fn strokes(board: &Board, g: &Graphic) -> Vec<Stroke> {
            let (layer, width, segments) = match g {
                Graphic::Area { .. } => return Vec::new(),
                // A line of no length is a filled circle: see `filled_drawings`.
                Graphic::Line {
                    from, to, width, ..
                } if from == to && *width > 0.0 => return Vec::new(),
                Graphic::Path {
                    layer,
                    contour,
                    width,
                    ..
                } => (*layer, *width, contour.segments.clone()),
                Graphic::Line {
                    layer,
                    from,
                    to,
                    width,
                    ..
                } => {
                    let (from, to) = (*from, *to);
                    (*layer, *width, vec![Segment::Line { from, to }])
                }
                Graphic::Arc {
                    layer,
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    width,
                    ..
                } => {
                    let arc = Segment::Arc {
                        center: *center,
                        radius: *radius,
                        start_deg: *start_deg,
                        end_deg: *end_deg,
                        clockwise: false,
                    };
                    (*layer, *width, vec![arc])
                }
            };
            let on = &board.layers[layer];
            if on.kind != LayerKind::Silkscreen {
                return Vec::new();
            }
            let segments = one_circle(&segments).map_or(segments, |circle| vec![circle]);
            let stroke = |s| (on.side, width, s);
            segments.into_iter().map(stroke).collect()
        }
        let mut left: Vec<Stroke> = self
            .back
            .graphics
            .iter()
            .flat_map(|g| strokes(&self.back, g))
            .collect();
        for (i, graphic) in self.source.graphics.iter().enumerate() {
            let path = format!("/boards/board/graphics/graphic-{i}");
            for stroke in strokes(&self.source, graphic) {
                assert!(
                    take_stroke(&stroke, &mut left) || self.is_lost(&path),
                    "{}: {path} is missing without a note: {stroke:?}",
                    self.label
                );
            }
        }
        assert!(
            left.is_empty(),
            "{}: strokes that are not in the source: {left:?}",
            self.label
        );
    }

    fn texts(&self) {
        let mut left: Vec<_> = self.back.texts.iter().collect();
        for (i, t) in self.source.texts.iter().enumerate() {
            if t.content.trim().is_empty() || self.copper_text_left_out(i) {
                continue;
            }
            let path = format!("/boards/board/texts/text-{i}");
            let found = take(&mut left, |b| {
                self.same_drawing_layer(t.layer, b.layer)
                    && close(b.at, t.at)
                    && b.content == t.content
                    && near(b.height, t.height)
                    && same_angle(b.rotation_deg, t.rotation_deg, 360.0)
                    && b.mirrored == t.mirrored
                    && b.knockout == t.knockout
                    && b.anchor == t.anchor
            });
            assert!(
                found || self.is_lost(&path),
                "{}: {path} is missing without a note: {t:?}",
                self.label
            );
        }
        assert!(
            left.is_empty(),
            "{}: texts that are not in the source: {left:?}",
            self.label
        );
    }

    /// Whether the conversion left this text out because it is on copper and its letters are not
    /// known exactly.
    fn copper_text_left_out(&self, i: usize) -> bool {
        self.reasons(&format!("/texts/{i}"))
            .iter()
            .any(|r| r.contains("is on copper and is left out"))
    }

    fn drawn_in_kicad(&self, layer: usize) -> bool {
        self.target == Target::Kicad && self.source.layers.get(layer).is_some()
    }

    /// Our KiCad reader keeps silkscreen drawings; it only counts those on other layers.
    fn reads_back(&self, layer: usize) -> bool {
        self.source.layers[layer].kind == LayerKind::Silkscreen
    }

    fn same_drawing_layer(&self, source: usize, back: usize) -> bool {
        let (a, b) = (&self.source.layers[source], &self.back.layers[back]);
        a.kind == b.kind && a.side == b.side
    }
}
