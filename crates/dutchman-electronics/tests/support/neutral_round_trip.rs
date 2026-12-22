//! Compares an Altium board with the same board after the neutral document, a writer, and that
//! writer's reader. Every source object must come back within 0.001 mm, or a loss note must
//! name it; an object inside the writer's documented envelope must come back.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, InputFormat, Layer, LayerKind, PadShape, Placement,
    Point, Segment, Side,
};
use dutchman_board_core::Budget;
use std::collections::BTreeSet;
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
}

/// Every committed Altium test board, by path.
pub fn boards() -> Vec<PathBuf> {
    fn visit(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, found);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("PcbDoc"))
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    visit(&root(), &mut found);
    found.sort();
    assert!(!found.is_empty());
    found
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards")
}

pub fn named(name: &str, target: Target) -> Trip {
    trip(&root().join(name), target)
}

/// Reads, converts, writes, and reads back one board. No step may fail.
pub fn trip(path: &Path, target: Target) -> Trip {
    let label = format!("{} to {target:?}", path.display());
    let read = altium_pcbdoc::Altium
        .read(&std::fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{label}: read: {e}"));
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
            let nets = tree
                .children("net")
                .filter_map(|n| n.str_at(0))
                .map(str::to_string)
                .collect();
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

fn samples(c: &Contour) -> Vec<Point> {
    const PARTS: u32 = 16;
    let mut out = Vec::new();
    for s in &c.segments {
        for i in 0..PARTS {
            let t = f64::from(i) / f64::from(PARTS);
            out.push(match s {
                Segment::Line { from, to } => Point {
                    x: from.x + (to.x - from.x) * t,
                    y: from.y + (to.y - from.y) * t,
                },
                Segment::Arc { center, radius, .. } => {
                    let (start, sweep) = turn_of(s);
                    on_circle(*center, *radius, start + sweep * t)
                }
            });
        }
    }
    out
}

/// The exact area inside a contour and the length of its edge.
fn area_and_edge(c: &Contour) -> (f64, f64) {
    let (twice, edge) = c.segments.iter().fold((0.0, 0.0), |(twice, edge), s| {
        let (more, length) = match s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y, distance(*from, *to)),
            Segment::Arc { center, radius, .. } => {
                let (start, sweep) = turn_of(s);
                let a = on_circle(*center, *radius, start);
                let b = on_circle(*center, *radius, start + sweep);
                let turn = sweep.to_radians();
                let sector = radius * radius * turn;
                let moved = center.x * (b.y - a.y) - center.y * (b.x - a.x);
                (sector + moved, radius * turn.abs())
            }
        };
        (twice + more, edge + length)
    });
    (f64::abs(twice / 2.0), edge)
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
    let covers = |a: &Contour, b: &Contour| {
        samples(a)
            .into_iter()
            .all(|p| b.segments.iter().any(|s| to_segment(p, s) <= TOLERANCE))
    };
    !a.segments.is_empty() && !b.segments.is_empty() && covers(a, b) && covers(b, a)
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

impl Trip {
    fn is_lost(&self, path: &str) -> bool {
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

    /// The stack when the KiCad writer names its layers: two or four of them. Empty otherwise.
    fn kicad_stack(&self) -> Vec<usize> {
        let stack = self.faced_stack();
        if matches!(stack.len(), 2 | 4) {
            stack
        } else {
            Vec::new()
        }
    }

    /// What the target calls a source copper layer, if it can hold a track there.
    fn target_layer(&self, layer: usize) -> Option<String> {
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
        assert_eq!(self.nets, nets, "{label}: net names");
        for (path, present) in [
            ("/variants", !self.source.variants.is_empty()),
            ("/free_models", !self.source.free_models.is_empty()),
        ] {
            assert!(!present || self.is_lost(path), "{label}: {path}");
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
            let same = |b: &Placement| {
                b.designator == c.designator
                    && close(b.at, c.at)
                    && same_angle(b.rotation_deg, c.rotation_deg, 360.0)
                    && b.side == c.side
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
                CopperItem::PolygonPad { .. } => {
                    self.settle(false, false, &self.pad_path(i, item), item);
                }
                CopperItem::Region { .. } => self.region(i, item, &mut left),
            }
        }
        assert!(
            left.is_empty(),
            "{}: copper that is not in the source: {left:?}",
            self.label
        );
    }

    /// A KiCad track needs a net; a Circuit JSON one does not.
    fn holds_track(&self, layer: usize, net: &Option<String>) -> bool {
        self.target_layer(layer).is_some() && (self.target == Target::Circuit || net.is_some())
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
        self.settle(found, self.holds_track(*layer, net), &path, item);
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
        self.settle(found, self.holds_track(*layer, net), &path, item);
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
            Target::Kicad => net.is_some() && !self.kicad_stack().is_empty(),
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

    fn pad(&self, i: usize, item: &CopperItem, left: &mut Vec<CopperItem>) {
        let CopperItem::Pad {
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
        // One shape on every copper layer the pad has.
        let uniform =
            !all || (inner.is_empty() && bottom.is_none_or(|b| b == (*shape, *size_x, *size_y)));
        let owner = match self.owner(item) {
            Some(j) => self.source.components[j].designator.clone(),
            None => format!("loose-pad-{i}"),
        };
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
        let circuit = self.target == Target::Circuit;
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
                let CopperItem::Pad {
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
                n == net
                    && more.is_empty()
                    && other.is_none()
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
            });
        let path = self.pad_path(i, item);
        let quarter = |turn: f64| turn.rem_euclid(90.0) == 0.0;
        let round = *shape == PadShape::Round && size_x == size_y;
        let oval = matches!(shape, PadShape::Round | PadShape::Oval) && !round;
        let in_envelope = uniform
            && match (self.target, all, hole) {
                (Target::Kicad, false, None) => match self.owner(item) {
                    Some(j) => on.side == Some(self.source.components[j].side),
                    None => on.side.is_some(),
                },
                (Target::Kicad, true, Some(Hole::Round { .. })) => true,
                (Target::Kicad, true, Some(Hole::Slot { rotation_deg, .. })) => {
                    quarter(*rotation_deg)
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
            // The source has no pad numbers. KiCad gets an empty one. Circuit JSON needs a named
            // port to hold a net, so a pad on a net gets a generated name.
            let number = format!("{path}/number");
            let noted = match self.target {
                Target::Kicad => self.is_lost(&number),
                Target::Circuit => self.generated.contains(&number) == net.is_some(),
            };
            assert!(noted, "{}: {number}", self.label);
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
            self.kicad_region(&path, *layer, contour, holes, left);
            return;
        }
        let found = take(left, |b| {
            let CopperItem::Region {
                layer: l,
                contour: c,
                holes: h,
                net: n,
            } = b
            else {
                return false;
            };
            let mut others: Vec<&Contour> = h.iter().collect();
            self.on_layer(*layer, *l)
                && n == net
                && same_contour(contour, c)
                && holes
                    .iter()
                    .all(|hole| take(&mut others, |other| same_contour(hole, other)))
                && others.is_empty()
        });
        self.settle(found, self.target_layer(*layer).is_some(), &path, item);
        assert!(
            net.is_some() || self.is_lost(&format!("{path}/net")),
            "{}: {path}/net",
            self.label
        );
    }

    /// A region is one filled KiCad shape. Holes join its edge through zero-width
    /// bridges, so the shape must follow every contour and cover exactly the same area.
    fn kicad_region(
        &self,
        path: &str,
        layer: usize,
        contour: &Contour,
        holes: &[Contour],
        left: &mut Vec<CopperItem>,
    ) {
        let own_area =
            area_and_edge(contour).0 - holes.iter().map(|h| area_and_edge(h).0).sum::<f64>();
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
            // Moving an edge by the tolerance changes the area by at most its length times that.
            let (covered, edge) = area_and_edge(c);
            std::iter::once(contour).chain(holes).all(|part| {
                samples(part)
                    .into_iter()
                    .all(|p| c.segments.iter().any(|s| to_segment(p, s) <= TOLERANCE))
            }) && (covered - own_area).abs() <= edge * TOLERANCE
        });
        let written = self.target_layer(layer).is_some();
        if found || written {
            assert!(found, "{}: {path} did not come back", self.label);
            return;
        }
        // A layer without a KiCad name loses the region.
        assert!(self.is_lost(path), "{}: {path}", self.label);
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
