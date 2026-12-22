//! Compares an Altium or KiCad board with the same board after the neutral document, a writer,
//! and that writer's reader. Every source object must come back within 0.001 mm, or a loss note
//! must name it; an object inside the writer's documented envelope must come back.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, InputFormat, Layer, LayerKind, PadShape, Placement,
    Point, ReadError, ReadOutcome, Segment, Side,
};
use dutchman_board_core::Budget;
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

/// One board before and after its trip through one target format.
pub struct Trip {
    label: String,
    target: Target,
    pub source: Board,
    pub back: Board,
    /// Net names as the written file lists them.
    nets: BTreeSet<String>,
    /// Paths of the notes that report a loss, and of those that report an approximation.
    lost: BTreeSet<String>,
    approximated: BTreeSet<String>,
    /// Paths of values the writer had to generate.
    generated: BTreeSet<String>,
    /// The copper regions of the neutral document, by object ID.
    regions: BTreeMap<String, Vec<(Contour, Vec<Contour>)>>,
}

/// Every committed Altium test board, by path.
#[allow(dead_code)]
pub fn boards() -> Vec<PathBuf> {
    find(&altium_root(), &|name| {
        name.to_ascii_lowercase().ends_with(".pcbdoc")
    })
}

/// Every committed KiCad 10 test board of our own, by path.
#[allow(dead_code)]
pub fn kicad_boards() -> Vec<PathBuf> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    find(&crates, &|name| {
        name.starts_with("k10-") && name.ends_with(".kicad_pcb")
    })
}

/// The files below a folder whose name fits, sorted. At least one must.
fn find(dir: &Path, fits: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    fn visit(dir: &Path, fits: &dyn Fn(&str) -> bool, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, fits, found);
            } else if path.file_name().and_then(|n| n.to_str()).is_some_and(fits) {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    visit(dir, fits, &mut found);
    found.sort();
    assert!(!found.is_empty());
    found
}

fn altium_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards")
}

#[allow(dead_code)]
pub fn named(name: &str, target: Target) -> Trip {
    trip(&altium_root().join(name), target)
}

/// One of our KiCad boards, by its name without the extension.
#[allow(dead_code)]
pub fn kicad_named(name: &str, target: Target) -> Trip {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    trip(&root.join(format!("{name}.kicad_pcb")), target)
}

/// Reads a board with the reader of its format.
fn read(path: &Path) -> Result<ReadOutcome, ReadError> {
    let bytes = std::fs::read(path).unwrap();
    if path.extension().is_some_and(|e| e == "kicad_pcb") {
        kicad_pcb::KiCad.read(&bytes)
    } else {
        altium_pcbdoc::Altium.read(&bytes)
    }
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

/// Reads, converts, writes, and reads back one board. No step may fail.
pub fn trip(path: &Path, target: Target) -> Trip {
    let label = format!("{} to {target:?}", path.display());
    let read = read(path).unwrap_or_else(|e| panic!("{label}: read: {e}"));
    let doc = board_neutral::convert(&read.board, &read.notes)
        .unwrap_or_else(|e| panic!("{label}: convert: {e}"));
    let budget = Budget::default();
    let mut notes = doc.notes.clone();
    let (back, nets) = match target {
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
            (back.board, nets)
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
            let back = tscircuit_json::CircuitJson
                .read(&written.bytes)
                .unwrap_or_else(|e| panic!("{label}: read back: {e}"));
            (back.board, nets)
        }
    };
    let paths = |code: &str| {
        notes
            .iter()
            .filter(|n| n.code == code)
            .flat_map(|n| n.field_paths.iter().cloned())
            .collect::<BTreeSet<_>>()
    };
    Trip {
        target,
        nets,
        lost: paths("target.feature_dropped"),
        approximated: paths("geometry.approximated"),
        generated: paths("source.recovery_applied"),
        regions: doc.boards["board"]
            .copper_regions
            .iter()
            .map(|(id, c)| {
                let area = |r: &n::Region| (drawn(&r.outer), r.holes.iter().map(drawn).collect());
                (id.clone(), c.regions.iter().map(area).collect())
            })
            .collect(),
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

fn to_segment(p: Point, s: &Segment) -> f64 {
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
    let covers = |a: &Contour, b: &Contour| walk(a).all(|p| on_edge(p, [b]));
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
/// round, and a rounded rectangle without a radius is a rectangle.
fn outline_of(shape: PadShape, x: f64, y: f64) -> (&'static str, f64, f64, f64) {
    match shape {
        PadShape::Round | PadShape::Oval if near(x, y) => ("round", x, y, 0.0),
        PadShape::Round | PadShape::Oval => ("oval", x, y, 0.0),
        PadShape::Rectangle => ("rectangle", x, y, 0.0),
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

/// Whether contours are one circle, oval, rectangle, or evenly rounded rectangle that is centered
/// on a pad and turned with it: a shape that KiCad has a name for.
fn has_plain_name(contours: &[Contour], at: Point, turn: f64) -> bool {
    let [contour] = contours else {
        return false;
    };
    let (sin, cos) = turn.to_radians().sin_cos();
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    for p in walk(contour) {
        let (dx, dy) = (p.x - at.x, p.y - at.y);
        x = x.max((dx * cos + dy * sin).abs());
        y = y.max((dy * cos - dx * sin).abs());
    }
    let corner = contour.segments.iter().find_map(|s| match s {
        Segment::Arc { radius, .. } => Some(*radius),
        Segment::Line { .. } => None,
    });
    let shape = PadShape::RoundedRectangle {
        radius_ratio: corner.unwrap_or(0.0) / (2.0 * x.min(y)),
    };
    same_contour(&plain_contour(shape, 2.0 * x, 2.0 * y, at, turn), contour)
}

/// Whether one contour is this area with its holes joined to the edge through zero-width bridges:
/// it follows every contour and covers exactly the same area.
fn bridged(contour: &Contour, holes: &[Contour], c: &Contour) -> bool {
    let own_area = area_and_edge(contour).0 - holes.iter().map(|h| area_and_edge(h).0).sum::<f64>();
    // Moving an edge by the tolerance changes the area by at most its length times it.
    let (covered, edge) = area_and_edge(c);
    std::iter::once(contour)
        .chain(holes)
        .all(|part| walk(part).all(|p| on_edge(p, [c])))
        && (covered - own_area).abs() <= edge * TOLERANCE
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
    pub fn is_lost(&self, path: &str) -> bool {
        self.lost.contains(path)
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

    fn on_layer(&self, layer: usize, back: usize) -> bool {
        self.target_layer(layer)
            .is_some_and(|name| self.back.layers[back].name == name)
    }

    /// Whether every object of the source is accounted for, and nothing else came back.
    pub fn check(&self) {
        self.check_board();
        self.check_components();
        self.check_copper();
        self.check_drawings();
    }

    fn check_board(&self) {
        let label = &self.label;
        let thickness = self.source.thickness.unwrap();
        assert!(near(self.back.thickness.unwrap(), thickness), "{label}");
        let (from, to) = (&self.source.outline, &self.back.outline);
        assert!(same_contour(&from.outer, &to.outer), "{label}: outline");
        let mut left = to.cutouts.clone();
        for (i, cutout) in from.cutouts.iter().enumerate() {
            assert!(
                take(&mut left, |c| same_contour(cutout, c)),
                "{label}: cutout {i}"
            );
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
            let same = |b: &Placement| {
                b.designator == designator
                    && close(b.at, c.at)
                    && same_angle(b.rotation_deg, c.rotation_deg, 360.0)
                    && b.side == c.side
                    && b.fitted == c.fitted
                    && (self.target == Target::Circuit
                        || (b.comment == c.comment
                            && Some(b.footprint.as_str()) == c.footprint.rsplit(':').next()))
            };
            assert!(
                take(&mut left, same),
                "{label}: component {c:?}, left {left:?}"
            );
            if self.target == Target::Circuit {
                assert!(c.comment.is_empty() || self.is_lost(&format!("{path}/value")));
                assert!(self.is_lost(&format!("{path}/footprint/name")), "{path}");
            }
            assert!(
                c.models.is_empty() || self.is_lost(&format!("/components/{j}")),
                "{label}: models of component {j}"
            );
        }
        // A pad without a component is carried by a generated one, and a note says so.
        for (i, item) in self.source.copper.iter().enumerate() {
            let pad = matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. });
            if pad && self.owner(item).is_none() {
                let carrier = format!("loose-pad-{i}");
                assert!(
                    take(&mut left, |b| b.designator == carrier),
                    "{label}: {carrier}"
                );
                assert!(self.is_lost(&format!("/copper/{i}/owner")), "{label}: {i}");
            }
        }
        assert!(left.is_empty(), "{label}: extra components {left:?}");
    }

    fn check_copper(&self) {
        let mut left = self.back.copper.clone();
        // Arcs come last: a target may hold one as many short tracks.
        let arc = |c: &CopperItem| matches!(c, CopperItem::TrackArc { .. });
        let items = || self.source.copper.iter().enumerate();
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
        self.copper_curves(&mut left);
        assert!(
            left.is_empty(),
            "{}: copper that is not in the source: {left:?}",
            self.label
        );
    }

    /// A curve drawn on copper is a graphic of the source. KiCad gets its pieces as lines, and
    /// our reader gives a line on copper as a track without a net.
    fn copper_curves(&self, left: &mut Vec<CopperItem>) {
        for (i, graphic) in self.source.graphics.iter().enumerate() {
            let Graphic::Path {
                layer,
                contour,
                width,
                ..
            } = graphic
            else {
                continue;
            };
            let path = format!("/boards/board/graphics/graphic-{i}");
            if self.source.layers[*layer].kind != LayerKind::Copper || self.is_lost(&path) {
                continue;
            }
            for (k, segment) in contour.segments.iter().enumerate() {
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
                        self.on_layer(*layer, *l)
                            && ((close(*a, *from) && close(*z, *to))
                                || (close(*a, *to) && close(*z, *from)))
                            && near(*w, *width)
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
        let found = take(left, |b| {
            matches!(b, CopperItem::Track { layer: l, from: a, to: z, width: w, net: n }
                if self.on_layer(*layer, *l)
                    && ((close(*a, *from) && close(*z, *to)) || (close(*a, *to) && close(*z, *from)))
                    && near(*w, *width)
                    && n == net)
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
    }

    fn pad_path(&self, i: usize, item: &CopperItem) -> String {
        let owner = match self.owner(item) {
            Some(j) => format!("component-{j}"),
            None => format!("loose-component-{i}"),
        };
        format!("/boards/board/components/{owner}/pads/pad-{i}")
    }

    /// The name the written file gives the component of a pad.
    fn owner_name(&self, i: usize, item: &CopperItem) -> String {
        match self.owner(item) {
            Some(j) => self.source.components[j].designator.clone(),
            None => format!("loose-pad-{i}"),
        }
    }

    /// Whether a surface pad lies on the side its component is on.
    fn on_own_side(&self, item: &CopperItem, side: Option<Side>) -> bool {
        match self.owner(item) {
            Some(j) => side == Some(self.source.components[j].side),
            None => side.is_some(),
        }
    }

    /// A drawn pad: KiCad holds it as a custom pad when each layer has the same contours.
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
        let on: &Layer = &self.source.layers[*layer];
        let all = on.side.is_none() && on.position.is_none();
        let owner = self.owner_name(i, item);
        let found = self.target == Target::Kicad
            && take(left, |b| {
                matches!(b, CopperItem::PolygonPad {
                    number: name, net: n, inner: more, layer: l, at: p, shapes: s, bottom: other, hole: h,
                    plated: metal, owner: o, ..
                } if n == net
                    && name == number
                    && more.is_empty()
                    && other.is_none()
                    && self.back.layers[*l].side == on.side
                    // Without a hole, the pad position is only where the anchor fits.
                    && (hole.is_none() || close(*p, *at))
                    && same_hole(*hole, 0.0, *h, 0.0)
                    && metal == plated
                    && o.as_deref() == Some(owner.as_str())
                    && drawn_as(shapes, s))
            });
        let in_envelope = self.target == Target::Kicad
            && inner.is_empty()
            && bottom.is_none()
            && match hole {
                None => !all && self.on_own_side(item, on.side),
                Some(Hole::Square { .. }) => false,
                Some(_) => all,
            };
        self.settle(found, in_envelope, &self.pad_path(i, item), item);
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
        let on: &Layer = &self.source.layers[*layer];
        let all = on.side.is_none() && on.position.is_none();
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
                    && within.iter().all(|c| has_plain_name(c, *at, *rotation_deg))
            };
        let inside = |more: &[(usize, Vec<Contour>)]| {
            more.len() <= between.len()
                && between.iter().zip(&within).all(|(l, wanted)| {
                    let own = more.iter().find(|(k, _)| self.on_layer(*l, *k));
                    alike(wanted, own.map_or(front_only, |(_, c)| c.as_slice()))
                })
        };
        let owner = self.owner_name(i, item);
        // The Circuit JSON reader looks an owner up by position, so pads that share one are
        // compared without it.
        let shares_place = self
            .source
            .copper
            .iter()
            .filter(|c| match c {
                CopperItem::Pad { at: p, .. } | CopperItem::PolygonPad { at: p, .. } => {
                    close(*p, *at)
                }
                _ => false,
            })
            .count()
            > 1;
        let same_layer = |back: usize| {
            if all {
                self.back.layers[back].side.is_none()
            } else {
                self.on_layer(*layer, back)
            }
        };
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
                        && name == number
                        && n == net
                        && more.is_empty()
                        && same_layer(*l)
                        && close(*p, *at)
                        && drawn_as(std::slice::from_ref(&front), shapes)
                        && same_hole(*hole, *rotation_deg, *h, 0.0)
                        && metal == plated
                        && o.as_deref() == Some(owner.as_str());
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
                (name == number || (circuit && number.is_none() && net.is_some()))
                    && n == net
                    && (more.is_empty() || behind.is_some() || !inner.is_empty())
                    && match (behind, other) {
                        (None, None) => true,
                        (Some((s, x, y)), Some((t, w, h))) => {
                            let (a, b) = (outline_of(s, x, y), outline_of(*t, *w, *h));
                            a.0 == b.0 && near(a.1, b.1) && near(a.2, b.2) && near(a.3, b.3)
                        }
                        _ => false,
                    }
                    && same_layer(*l)
                    && close(*p, *at)
                    && got.0 == expected.0
                    && near(got.1, expected.1)
                    && near(got.2, expected.2)
                    && near(got.3, expected.3)
                    && (got.0 == "round" || same_angle(*r, *rotation_deg, 180.0))
                    && same_hole(*hole, *rotation_deg, *h, *r)
                    && metal == plated
                    && ((circuit && shares_place) || o.as_deref() == Some(owner.as_str()))
                    && inside(more)
            });
        let path = self.pad_path(i, item);
        let quarter = |turn: f64| turn.rem_euclid(90.0) == 0.0;
        let round = *shape == PadShape::Round && size_x == size_y;
        let oval = matches!(shape, PadShape::Round | PadShape::Oval) && !round;
        let in_envelope = uniform
            && match (self.target, all, hole) {
                (Target::Kicad, false, None) => self.on_own_side(item, on.side),
                (Target::Kicad, true, Some(Hole::Round { .. })) => true,
                (Target::Kicad, true, Some(Hole::Slot { rotation_deg, .. })) => {
                    behind.is_none() || quarter(*rotation_deg)
                }
                (Target::Circuit, false, None) => on.side.is_some() && !oval,
                (Target::Circuit, true, Some(Hole::Round { .. })) => {
                    *plated && (round || *shape == PadShape::Rectangle)
                }
                (Target::Circuit, true, Some(Hole::Slot { rotation_deg, .. })) => {
                    *plated && oval && *rotation_deg == 0.0
                }
                _ => false,
            };
        self.settle(found, in_envelope, &path, item);
        if found {
            // Only a pad without a number carries a note for it. KiCad gets an empty one. Circuit
            // JSON needs a named port to hold a net, so a pad on a net gets a generated name.
            assert_eq!(
                self.is_lost(&format!("/copper/{i}/number")),
                number.is_none(),
                "{}: {path}/number",
                self.label
            );
            let own = format!("{path}/number");
            assert!(
                number.is_none() || !self.is_lost(&own),
                "{}: {own}",
                self.label
            );
            assert_eq!(
                self.generated.contains(&own),
                self.target == Target::Circuit && number.is_none() && net.is_some(),
                "{}: {own}",
                self.label
            );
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
        for (k, part) in std::iter::once(contour).chain(holes).enumerate() {
            for p in samples(part) {
                // A point that another hole cuts away borders no copper.
                let cut = holes
                    .iter()
                    .enumerate()
                    .any(|(j, h)| j + 1 != k && within(p, h));
                let outside = k > 0 && !within(p, contour);
                assert!(
                    on_edge(p, written.iter().copied()) || cut || outside,
                    "{label}: {path} has no edge at {p:?}"
                );
            }
        }
        for (_, _, n) in &parts {
            assert_eq!(n, net, "{label}: {path}");
        }
        assert_eq!(
            self.is_lost(&format!("{path}/net")),
            net.is_none(),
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
                && std::iter::once(c).chain(h).all(|part| {
                    walk(part).all(|p| on_edge(p, std::iter::once(contour).chain(holes)))
                });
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
                if !self.on_layer(layer, *l) || !h.is_empty() {
                    return false;
                }
                if holes.is_empty() {
                    return same_contour(contour, c);
                }
                bridged(contour, holes, c)
            });
            assert!(
                found,
                "{}: {path}/regions/{k} did not come back",
                self.label
            );
        }
    }

    /// Each drawing carries a note at its own path, or the KiCad file has it. Exact shapes are
    /// compared in `neutral_kicad_annotations.rs`; here every drawing must be accounted for.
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
                    || self.drawn_in_kicad(layer)
                        && (!self.reads_back(layer) || self.back.graphics.iter().any(back)),
                "{}: {path}",
                self.label
            );
        }
        for i in 0..self.source.mask_openings.len() {
            let path = format!("/boards/board/graphics/mask-opening-{i}");
            assert!(
                self.is_lost(&path)
                    || self.target == Target::Kicad && !self.back.mask_openings.is_empty(),
                "{}: {path}",
                self.label
            );
        }
        for (i, text) in self.source.texts.iter().enumerate() {
            let path = format!("/boards/board/texts/text-{i}");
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
                // A text that is written still loses its font.
                Target::Circuit => self.is_lost(&format!("{path}/font")),
                Target::Kicad => {
                    self.drawn_in_kicad(text.layer)
                        && (!self.reads_back(text.layer)
                            || self.back.texts.iter().any(|b| {
                                self.same_drawing_layer(text.layer, b.layer)
                                    && close(b.at, text.at)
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
        fn areas(board: &Board) -> Vec<Filled<'_>> {
            let graphics = board.graphics.iter().enumerate();
            graphics
                .filter_map(|(i, g)| match g {
                    Graphic::Area {
                        layer,
                        contour,
                        holes,
                        ..
                    } => {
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
        self.filled("a filled drawing", &areas(&self.source), &areas(&self.back));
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
        self.filled("a mask opening", &areas(&self.source), &areas(&self.back));
    }

    /// The lines and arcs of the stroked silkscreen drawings. A drawing on copper is copper.
    fn stroked_drawings(&self) {
        fn strokes(board: &Board, g: &Graphic) -> Vec<Stroke> {
            let (layer, width, segments) = match g {
                Graphic::Area { .. } => return Vec::new(),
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
            if t.content.trim().is_empty() {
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
