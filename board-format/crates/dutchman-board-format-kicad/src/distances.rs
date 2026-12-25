//! The smallest distances of the written board that KiCad has a board minimum for: from a hole to
//! copper it is not joined with, and from copper to the edge of the board.
//!
//! We measure in the finished board text, so every object counts exactly as KiCad gets it, whichever
//! part of the writer made it. Which objects KiCad 10.0.9 compares is measured in
//! `docs/neutral-format/kicad-writer.md`. Points here are in the frame of the file, with Y down.
use crate::sizes::{steps, EDGE_CLEARANCE, HOLE_CLEARANCE};
use dutchman_board_core::{Refusal, WorkMeter};
use dutchman_board_model::{Bounds, BoxIndex, Point};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

mod held;
mod lone;
mod room;
pub(super) use held::settle;
pub(super) use lone::note as note_lone_copper;
pub(super) use room::{measure as measure_zone_room, Room};

/// KiCad 10.0.9 reports a distance only when it is more than this below the minimum, in millimeters.
/// A distance no larger than this is contact for us: as a minimum it would turn the check off.
const TOLERANCE: f64 = 0.0005;

/// An arc with a larger radius than this, in millimeters, is measured as two lines.
const FLAT: f64 = 1e7;

/// The least distances, in KiCad steps. `None` when no distance is below KiCad's own minimum.
pub(super) struct Distances {
    pub hole_to_copper: Option<f64>,
    pub copper_to_edge: Option<f64>,
}

/// Measures a board this crate wrote.
pub(super) fn measure(board: &str, meter: &mut WorkMeter) -> Result<Distances, Refusal> {
    let mut parts = Parts::default();
    forms(board, |form| {
        meter.spend(1)?;
        parts.add(form);
        Ok(())
    })?;
    let mut rings = Rings::default();
    Ok(Distances {
        hole_to_copper: parts.hole_to_copper(&mut rings, meter)?,
        copper_to_edge: parts.copper_to_edge(&mut rings, meter)?,
    })
}

// ----- the text -----

/// A token of the board, or a list of them. The text of a string stays escaped.
enum Node<'t> {
    Word(&'t str),
    List(Vec<Node<'t>>),
}

/// Calls `each` with every form directly inside the board's own list.
fn forms<'t>(
    text: &'t str,
    mut each: impl FnMut(&[Node<'t>]) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let mut open: Vec<Vec<Node>> = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else {
            return Ok(());
        };
        let end = match first {
            '(' | ')' => 1,
            '"' => string_end(rest),
            _ => rest
                .find(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '"'))
                .unwrap_or(rest.len()),
        };
        let (token, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
        rest = after;
        match first {
            '(' => open.push(Vec::new()),
            ')' => {
                let Some(list) = open.pop() else {
                    return Ok(());
                };
                // The board's list never holds more than the form we are in.
                if open.len() == 1 {
                    each(&list)?;
                } else if let Some(parent) = open.last_mut() {
                    parent.push(Node::List(list));
                }
            }
            _ => {
                let string = token.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
                if let Some(list) = open.last_mut() {
                    list.push(Node::Word(string.unwrap_or(token)));
                }
            }
        }
    }
}

/// The length of the string `text` starts with, with both quotation marks.
fn string_end(text: &str) -> usize {
    let mut escaped = false;
    for (i, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return i + 1,
            _ => {}
        }
    }
    text.len()
}

fn word<'t>(list: &[Node<'t>], i: usize) -> Option<&'t str> {
    match list.get(i)? {
        Node::Word(word) => Some(*word),
        Node::List(_) => None,
    }
}

fn number(list: &[Node], i: usize) -> Option<f64> {
    word(list, i)?.parse().ok()
}

fn lists<'a, 't>(list: &'a [Node<'t>]) -> impl Iterator<Item = &'a [Node<'t>]> {
    list.iter().filter_map(|node| match node {
        Node::List(list) => Some(list.as_slice()),
        Node::Word(_) => None,
    })
}

fn find<'a, 't>(list: &'a [Node<'t>], name: &str) -> Option<&'a [Node<'t>]> {
    lists(list).find(|l| word(l, 0) == Some(name))
}

fn value(list: &[Node], name: &str) -> Option<f64> {
    number(find(list, name)?, 1)
}

fn place(list: &[Node], name: &str) -> Option<Point> {
    let list = find(list, name)?;
    Some(Point::new(number(list, 1)?, number(list, 2)?))
}

fn net<'t>(list: &[Node<'t>]) -> &'t str {
    find(list, "net").and_then(|n| word(n, 1)).unwrap_or("")
}

/// The place of the back copper in the bits of a layer set.
const BACK: u32 = 31;

/// The copper layers a name stands for, one bit each from the front to the back.
fn layers(name: &str) -> u64 {
    let inner = |name: &str| {
        let number = name.strip_prefix("In")?.strip_suffix(".Cu")?;
        number.parse::<u32>().ok()
    };
    match name {
        "*.Cu" => u64::MAX,
        "F.Cu" => 1,
        "B.Cu" => 1 << BACK,
        "F&B.Cu" => 1 | (1 << BACK),
        _ => inner(name).and_then(|n| 1u64.checked_shl(n)).unwrap_or(0),
    }
}

// ----- lines and arcs -----

fn sub(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

fn cross(a: Point, b: Point) -> f64 {
    a.x * b.y - a.y * b.x
}

/// On which side of the line from `a` to `b` a point lies, as a sign.
fn side(a: Point, b: Point, p: Point) -> f64 {
    cross(sub(b, a), sub(p, a))
}

/// The same sign, and never zero for a point on the line: it counts as lying a little to the right,
/// and less than that up. Both directions of a line give opposite signs, without rounding noise, so
/// a point on the line between two half circles is in exactly one of them.
fn firm_side(a: Point, b: Point, p: Point) -> f64 {
    if (b.x, b.y) < (a.x, a.y) {
        return -firm_side(b, a, p);
    }
    let side = side(a, b, p);
    if side != 0.0 {
        side
    } else if a.y != b.y {
        a.y - b.y
    } else {
        b.x - a.x
    }
}

/// `angle` counterclockwise in the drawing, the way KiCad turns pads and footprints.
fn turned(p: Point, degrees: f64) -> Point {
    let (s, c) = (degrees % 360.0).to_radians().sin_cos();
    Point::new(p.x * c + p.y * s, p.y * c - p.x * s)
}

/// The point as KiCad stores it, in whole nanometers. Pieces that meet in the file by all but
/// rounding noise, such as the two halves of a circle, then share their end, so the outline closes.
fn stored(p: Point) -> Point {
    const STEPS: f64 = 1e6;
    Point::new((p.x * STEPS).round() / STEPS, (p.y * STEPS).round() / STEPS)
}

/// A piece of an outline. A line may be a single point. Angles are in radians.
#[derive(Clone, Copy)]
struct Edge {
    from: Point,
    to: Point,
    bend: Option<Bend>,
}

#[derive(Clone, Copy)]
struct Bend {
    center: Point,
    radius: f64,
    start: f64,
    sweep: f64,
}

impl Bend {
    /// The point of the full circle in the direction of `p`. None from the center itself.
    fn toward(&self, p: Point) -> Option<Point> {
        let d = sub(p, self.center);
        let length = d.x.hypot(d.y);
        (length > 0.0).then(|| {
            let k = self.radius / length;
            Point::new(self.center.x + d.x * k, self.center.y + d.y * k)
        })
    }

    fn at(&self, angle: f64) -> Point {
        let (s, c) = angle.sin_cos();
        Point::new(
            self.center.x + self.radius * c,
            self.center.y + self.radius * s,
        )
    }

    /// Whether the arc reaches the direction of `p`.
    fn reaches(&self, p: Point) -> bool {
        let angle = (p.y - self.center.y).atan2(p.x - self.center.x);
        ((angle - self.start) * self.sweep.signum()).rem_euclid(TAU) <= self.sweep.abs()
    }
}

impl Edge {
    fn line(from: Point, to: Point) -> Edge {
        Edge {
            from,
            to,
            bend: None,
        }
    }

    fn dot(at: Point) -> Edge {
        Edge::line(at, at)
    }

    /// The arc through three points, or two lines when they are as good as straight.
    fn arc(from: Point, mid: Point, to: Point) -> Vec<Edge> {
        let (b, c) = (sub(mid, from), sub(to, from));
        let twice = 2.0 * cross(b, c);
        let (bb, cc) = (b.x * b.x + b.y * b.y, c.x * c.x + c.y * c.y);
        let u = Point::new((c.y * bb - b.y * cc) / twice, (b.x * cc - c.x * bb) / twice);
        let radius = u.x.hypot(u.y);
        if !radius.is_finite() || radius > FLAT {
            return vec![Edge::line(from, mid), Edge::line(mid, to)];
        }
        let center = Point::new(from.x + u.x, from.y + u.y);
        let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x);
        let start = angle(from);
        let mut sweep = (angle(to) - start).rem_euclid(TAU);
        if (angle(mid) - start).rem_euclid(TAU) > sweep {
            sweep -= TAU;
        }
        vec![Edge {
            from,
            to,
            bend: Some(Bend {
                center,
                radius,
                start,
                sweep,
            }),
        }]
    }

    /// A full circle as two halves.
    fn circle(center: Point, radius: f64) -> [Edge; 2] {
        let (a, b) = (
            Point::new(center.x + radius, center.y),
            Point::new(center.x - radius, center.y),
        );
        [(a, b, 0.0), (b, a, PI)].map(|(from, to, start)| Edge {
            from,
            to,
            bend: Some(Bend {
                center,
                radius,
                start,
                sweep: PI,
            }),
        })
    }

    fn bounds(&self) -> Bounds {
        let ends = Bounds::around([self.from, self.to]);
        let Some(bend) = &self.bend else {
            return ends;
        };
        let (c, r) = (bend.center, bend.radius);
        let extremes = [(r, 0.0), (0.0, r), (-r, 0.0), (0.0, -r)]
            .map(|(x, y)| Point::new(c.x + x, c.y + y))
            .into_iter()
            .filter(|p| bend.reaches(*p));
        ends.with(&Bounds::around(extremes))
    }

    /// The point of this piece that is closest to `p`.
    fn closest(&self, p: Point) -> Point {
        if let Some(bend) = &self.bend {
            if let Some(q) = bend.toward(p).filter(|q| bend.reaches(*q)) {
                return q;
            }
            return if p.distance(self.from) <= p.distance(self.to) {
                self.from
            } else {
                self.to
            };
        }
        let (d, q) = (sub(self.to, self.from), sub(p, self.from));
        let square = d.x * d.x + d.y * d.y;
        if square <= 0.0 {
            return self.from;
        }
        let t = ((q.x * d.x + q.y * d.y) / square).clamp(0.0, 1.0);
        Point::new(self.from.x + d.x * t, self.from.y + d.y * t)
    }

    /// Whether an arc and a line, or two arcs, or two lines cross each other.
    fn crosses(&self, other: &Edge) -> bool {
        match (&self.bend, &other.bend) {
            (None, None) => {
                let (a, b, c, d) = (self.from, self.to, other.from, other.to);
                side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
            }
            (None, Some(bend)) => crosses_arc(self, bend),
            (Some(bend), None) => crosses_arc(other, bend),
            (Some(a), Some(b)) => {
                let d = sub(b.center, a.center);
                let apart = d.x.hypot(d.y);
                let along =
                    (apart * apart + a.radius * a.radius - b.radius * b.radius) / (2.0 * apart);
                let up = (a.radius * a.radius - along * along).sqrt();
                // Not a number when the circles do not meet.
                [up, -up].into_iter().any(|up| {
                    let p = Point::new(
                        a.center.x + (along * d.x - up * d.y) / apart,
                        a.center.y + (along * d.y + up * d.x) / apart,
                    );
                    p.x.is_finite() && p.y.is_finite() && a.reaches(p) && b.reaches(p)
                })
            }
        }
    }

    /// The least distance to another piece, and the point of this one where it is.
    fn gap(&self, other: &Edge) -> (f64, Point) {
        if self.crosses(other) {
            return (0.0, self.from);
        }
        let mut pairs = vec![
            (self.from, other.closest(self.from)),
            (self.to, other.closest(self.to)),
            (self.closest(other.from), other.from),
            (self.closest(other.to), other.to),
        ];
        // Away from the ends, the shortest way to an arc runs through its center.
        match (&self.bend, &other.bend) {
            (None, Some(bend)) => {
                let p = self.closest(bend.center);
                pairs.push((p, other.closest(p)));
            }
            (Some(bend), None) => {
                let p = other.closest(bend.center);
                pairs.push((self.closest(p), p));
            }
            (Some(a), Some(b)) => {
                for (own, circle, center) in [(true, a, b.center), (false, b, a.center)] {
                    let Some(p) = circle.toward(center) else {
                        continue;
                    };
                    let across =
                        Point::new(2.0 * circle.center.x - p.x, 2.0 * circle.center.y - p.y);
                    for p in [p, across].into_iter().filter(|p| circle.reaches(*p)) {
                        pairs.push(if own {
                            (p, other.closest(p))
                        } else {
                            (self.closest(p), p)
                        });
                    }
                }
            }
            (None, None) => {}
        }
        let mut best = (f64::INFINITY, self.from);
        for (own, far) in pairs {
            let d = own.distance(far);
            if d < best.0 {
                best = (d, own);
            }
        }
        best
    }

    /// Whether a ray from `p` to the right crosses this piece an odd number of times. Asked of
    /// every piece of closed contours, it tells whether they hold `p`.
    fn turns_inside_out(&self, p: Point) -> bool {
        let (a, b) = (self.from, self.to);
        let left = firm_side(a, b, p) > 0.0;
        let chord = (a.y > p.y) != (b.y > p.y) && left == (b.y > a.y);
        // Between an arc and its chord, inside and outside change places.
        let segment = self.bend.as_ref().is_some_and(|bend| {
            let mid = bend.at(bend.start + bend.sweep / 2.0);
            p.distance(bend.center) < bend.radius && left == (side(a, b, mid) > 0.0)
        });
        chord != segment
    }
}

fn crosses_arc(line: &Edge, bend: &Bend) -> bool {
    let (d, q) = (sub(line.to, line.from), sub(line.from, bend.center));
    let square = d.x * d.x + d.y * d.y;
    if square <= 0.0 {
        return false;
    }
    let half = q.x * d.x + q.y * d.y;
    let rest = half * half - square * (q.x * q.x + q.y * q.y - bend.radius * bend.radius);
    if rest < 0.0 {
        return false;
    }
    [-1.0, 1.0].into_iter().any(|sign| {
        let t = (sign * rest.sqrt() - half) / square;
        (0.0..=1.0).contains(&t)
            && bend.reaches(Point::new(line.from.x + d.x * t, line.from.y + d.y * t))
    })
}

// ----- the objects -----

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A track or a via.
    Route,
    Pad,
    /// A drawing on a copper layer.
    Drawing,
    Fill,
}

/// The pad of a footprint, by the place of both in the file.
#[derive(Clone, Copy)]
struct PadName<'t> {
    footprint: usize,
    number: &'t str,
}

/// Copper that KiCad compares as one object.
struct Copper<'t> {
    /// A drawing inside a footprint. KiCad reports no open connection for one.
    of_part: bool,
    kind: Kind,
    net: &'t str,
    layers: u64,
    /// The hole that belongs to it, by its place in the list of holes.
    hole: Option<usize>,
    pad: Option<PadName<'t>>,
    /// The filled contours it has, by their place in the list of pieces.
    filled: Vec<std::ops::Range<usize>>,
}

/// A line or arc with the copper around it.
struct Piece {
    copper: usize,
    edge: Edge,
    /// Half the width of the stroke.
    half: f64,
}

struct Hole<'t> {
    /// The middle line of a slot, or the center.
    axis: Edge,
    radius: f64,
    layers: u64,
    net: &'t str,
    pad: Option<PadName<'t>>,
    plated: bool,
}

impl Hole<'_> {
    fn slot(&self) -> bool {
        self.axis.from != self.axis.to
    }
}

/// The copper of one object before it has a place: contours with half their stroke, and whether
/// each is filled.
type Outline = Vec<(Vec<Edge>, f64, bool)>;

#[derive(Default)]
struct Parts<'t> {
    copper: Vec<Copper<'t>>,
    pieces: Vec<Piece>,
    holes: Vec<Hole<'t>>,
    outline: Vec<Edge>,
    footprints: usize,
}

impl<'t> Parts<'t> {
    fn add(&mut self, form: &[Node<'t>]) {
        // The writer always writes these forms whole; one that is not whole is no object.
        let _whole = match word(form, 0).unwrap_or_default() {
            "segment" | "arc" => self.track(form),
            "via" => self.via(form),
            "zone" => {
                for fill in lists(form).filter(|l| word(l, 0) == Some("filled_polygon")) {
                    let contour = find(fill, "pts").map(|p| corners(p, &|p| p));
                    let layer = find(fill, "layer").and_then(|l| word(l, 1));
                    if let (Some(contour), Some(layer)) = (contour, layer) {
                        self.put(
                            Kind::Fill,
                            net(form),
                            layers(layer),
                            vec![(contour, 0.0, true)],
                        );
                    }
                }
                Some(())
            }
            "footprint" => self.footprint(form),
            name if name.starts_with("gr_") => self.drawing(form, &|p| p),
            _ => None,
        };
    }

    /// Adds one object and returns its place.
    fn put(&mut self, kind: Kind, net: &'t str, layers: u64, outline: Outline) -> usize {
        let copper = self.copper.len();
        let mut contours = Vec::new();
        for (edges, half, filled) in outline {
            let first = self.pieces.len();
            self.pieces
                .extend(edges.into_iter().map(|edge| Piece { copper, edge, half }));
            if filled {
                contours.push(first..self.pieces.len());
            }
        }
        self.copper.push(Copper {
            of_part: false,
            kind,
            net,
            layers,
            hole: None,
            pad: None,
            filled: contours,
        });
        copper
    }

    fn track(&mut self, form: &[Node<'t>]) -> Option<()> {
        let (from, to) = (place(form, "start")?, place(form, "end")?);
        let edges = match place(form, "mid") {
            Some(mid) => Edge::arc(from, mid, to),
            None => vec![Edge::line(from, to)],
        };
        let layer = layers(word(find(form, "layer")?, 1)?);
        let half = value(form, "width")? / 2.0;
        self.put(Kind::Route, net(form), layer, vec![(edges, half, false)]);
        Some(())
    }

    fn via(&mut self, form: &[Node<'t>]) -> Option<()> {
        let at = Edge::dot(place(form, "at")?);
        let span = find(form, "layers")?;
        let (first, last) = (layers(word(span, 1)?), layers(word(span, 2)?));
        // Every layer from the first to the last one.
        let layers = (last << 1).wrapping_sub(first);
        let half = value(form, "size")? / 2.0;
        let radius = value(form, "drill")? / 2.0;
        // A `padstack` gives some layers a size of their own.
        let mut sizes = vec![(layers, half)];
        if let Some(stack) = find(form, "padstack") {
            for entry in lists(stack).filter(|l| word(l, 0) == Some("layer")) {
                let own = self::layers(word(entry, 1)?) & layers;
                let radius = value(entry, "size")? / 2.0;
                if own == 0 || radius == half {
                    continue;
                }
                for size in &mut sizes {
                    size.0 &= !own;
                }
                sizes.push((own, radius));
            }
        }
        for (layers, half) in sizes {
            let outline = vec![(vec![at], half, false)];
            let copper = self.put(Kind::Route, net(form), layers, outline);
            self.belongs(copper, Some(self.holes.len()), None);
        }
        self.holes.push(Hole {
            axis: at,
            radius,
            layers,
            net: net(form),
            pad: None,
            plated: true,
        });
        Some(())
    }

    /// Says which hole and which pad an object is part of.
    fn belongs(&mut self, copper: usize, hole: Option<usize>, pad: Option<PadName<'t>>) {
        if let Some(copper) = self.copper.get_mut(copper) {
            copper.hole = hole;
            copper.pad = pad;
        }
    }

    /// A line, arc, circle, or polygon on copper or on the board outline. `at` puts it in place.
    fn drawing(&mut self, form: &[Node<'t>], at: &dyn Fn(Point) -> Point) -> Option<()> {
        let layer = word(find(form, "layer")?, 1)?;
        let outline = layer == "Edge.Cuts";
        if !outline && layers(layer) == 0 {
            return None;
        }
        let point = |name| place(form, name).map(|p| stored(at(p)));
        let half = find(form, "stroke")
            .and_then(|s| value(s, "width"))
            .unwrap_or(0.0)
            / 2.0;
        let filled = find(form, "fill").and_then(|f| word(f, 1)) == Some("yes");
        // Text has no outline here: only KiCad knows the letters.
        let (edges, half, filled) = match word(form, 0)?.get(3..)? {
            "line" => (
                vec![Edge::line(point("start")?, point("end")?)],
                half,
                false,
            ),
            "arc" => {
                let edges = Edge::arc(point("start")?, point("mid")?, point("end")?);
                (edges, half, false)
            }
            "circle" => {
                let center = point("center")?;
                let radius = center.distance(point("end")?);
                if filled {
                    (vec![Edge::dot(center)], radius + half, false)
                } else {
                    (Edge::circle(center, radius).to_vec(), half, false)
                }
            }
            "poly" => (corners(find(form, "pts")?, at), half, filled),
            _ => return None,
        };
        if outline {
            self.outline.extend(edges);
        } else {
            self.put(
                Kind::Drawing,
                net(form),
                layers(layer),
                vec![(edges, half, filled)],
            );
        }
        Some(())
    }

    fn footprint(&mut self, form: &[Node<'t>]) -> Option<()> {
        self.footprints += 1;
        let origin = place(form, "at")?;
        let rotation = number(find(form, "at")?, 3).unwrap_or(0.0);
        let at = |p: Point| {
            let p = turned(p, rotation);
            Point::new(origin.x + p.x, origin.y + p.y)
        };
        for part in lists(form) {
            match word(part, 0) {
                Some("pad") => self.pad(part, &at),
                Some(name) if name.starts_with("fp_") => {
                    let first = self.copper.len();
                    let drawn = self.drawing(part, &at);
                    for shape in self.copper.iter_mut().skip(first) {
                        shape.of_part = true;
                    }
                    drawn
                }
                _ => None,
            };
        }
        Some(())
    }

    fn pad(&mut self, form: &[Node<'t>], at: &dyn Fn(Point) -> Point) -> Option<()> {
        let center = at(place(form, "at")?);
        // The angle of a pad already includes that of its footprint.
        let rotation = number(find(form, "at")?, 3).unwrap_or(0.0);
        let from_hole = |p: Point| {
            let p = turned(p, rotation);
            Point::new(center.x + p.x, center.y + p.y)
        };
        let name = PadName {
            footprint: self.footprints,
            number: word(form, 1)?,
        };
        let mut all = find(form, "layers")?
            .iter()
            .filter_map(|l| match l {
                Node::Word(name) => Some(layers(name)),
                Node::List(_) => None,
            })
            .fold(0, |all, layer| all | layer);
        let size = |of: &[Node]| {
            let size = find(of, "size")?;
            Some((number(size, 1)?, number(size, 2)?))
        };
        let (width, height) = size(form)?;
        let plated = word(form, 2)? != "np_thru_hole";
        // KiCad 10.0.9 plots a plated pad on every copper layer, whichever it names
        // (`k10-pad-layers`).
        if all != 0 && word(form, 2)? == "thru_hole" {
            all = u64::MAX;
        }
        let mut offset = Point::default();
        let mut hole = None;
        if let Some(drill) = find(form, "drill") {
            offset = place(drill, "offset").unwrap_or_default();
            let (x, y) = if word(drill, 1) == Some("oval") {
                (number(drill, 2)?, number(drill, 3)?)
            } else {
                (number(drill, 1)?, number(drill, 1)?)
            };
            let radius = x.min(y) / 2.0;
            let end = Point::new(x / 2.0 - radius, y / 2.0 - radius);
            let axis = Edge::line(
                from_hole(Point::new(-end.x, -end.y)),
                from_hole(Point::new(end.x, end.y)),
            );
            // An unplated pad of the size of its hole has no copper.
            hole = Some((axis, radius, plated || width > x || height > y));
        }
        let of_copper = |p: Point| from_hole(Point::new(p.x + offset.x, p.y + offset.y));
        // The front has the pad's own shape; a padstack gives those of the inner and back layers.
        let mut shapes = vec![(all, word(form, 3)?, (width, height), form)];
        if let Some(stack) = find(form, "padstack") {
            shapes = vec![(all & 1, word(form, 3)?, (width, height), form)];
            for layer in lists(stack).filter(|l| word(l, 0) == Some("layer")) {
                let own = match word(layer, 1)? {
                    "Inner" => !(1 | (1 << BACK)),
                    name => layers(name),
                };
                let shape = word(find(layer, "shape")?, 1)?;
                shapes.push((all & own, shape, size(layer)?, layer));
            }
        }
        let place = hole.map(|_| self.holes.len());
        if let Some((axis, radius, _)) = hole {
            self.holes.push(Hole {
                axis,
                radius,
                layers: u64::MAX,
                net: net(form),
                pad: Some(name),
                plated,
            });
        }
        if hole.is_some_and(|(.., copper)| !copper) {
            return Some(());
        }
        for (layers, shape, size, source) in shapes {
            let outline = pad_outline(shape, size, source, &of_copper)?;
            let copper = self.put(Kind::Pad, net(form), layers, outline);
            self.belongs(copper, place, Some(name));
        }
        Some(())
    }
}

/// The copper of a pad shape. `at` puts a point of the shape's own frame in place.
fn pad_outline(
    shape: &str,
    (width, height): (f64, f64),
    form: &[Node],
    at: &dyn Fn(Point) -> Point,
) -> Option<Outline> {
    let ring = |points: &[(f64, f64)]| -> Vec<Edge> {
        let points: Vec<Point> = points.iter().map(|(x, y)| at(Point::new(*x, *y))).collect();
        let next = points.iter().cycle().skip(1);
        let edges = points.iter().zip(next);
        edges.map(|(a, b)| Edge::line(*a, *b)).collect()
    };
    let rectangle = |x: f64, y: f64| ring(&[(-x, -y), (x, -y), (x, y), (-x, y)]);
    let (x, y) = (width / 2.0, height / 2.0);
    let short = width.min(height);
    let outline = match shape {
        "circle" => (vec![Edge::dot(at(Point::default()))], x, false),
        "oval" => {
            let half = short / 2.0;
            let end = Point::new(x - half, y - half);
            let axis = Edge::line(at(Point::new(-end.x, -end.y)), at(end));
            (vec![axis], half, false)
        }
        "rect" => (rectangle(x, y), 0.0, true),
        "roundrect" => match find(form, "chamfer") {
            Some(cut) => {
                let cuts = |corner| (1..cut.len()).any(|i| word(cut, i) == Some(corner));
                let c = value(form, "chamfer_ratio")? * short;
                let mut points = Vec::new();
                for (corner, right, down) in [
                    ("top_left", -1.0, -1.0),
                    ("top_right", 1.0, -1.0),
                    ("bottom_right", 1.0, 1.0),
                    ("bottom_left", -1.0, 1.0),
                ] {
                    let (beside, above) =
                        ((right * x, down * (y - c)), (right * (x - c), down * y));
                    if !cuts(corner) {
                        points.push((right * x, down * y));
                    } else if right == down {
                        points.extend([beside, above]);
                    } else {
                        points.extend([above, beside]);
                    }
                }
                (ring(&points), 0.0, true)
            }
            None => {
                let radius = value(form, "roundrect_rratio")? * short;
                (rectangle(x - radius, y - radius), radius, true)
            }
        },
        "trapezoid" => {
            let delta = find(form, "rect_delta")?;
            let (dx, dy) = (number(delta, 1)? / 2.0, number(delta, 2)? / 2.0);
            let points = [
                (-x - dy, y + dx),
                (x + dy, y - dx),
                (x - dy, -y + dx),
                (-x + dy, -y - dx),
            ];
            (ring(&points), 0.0, true)
        }
        "custom" => {
            let anchor = (vec![Edge::dot(at(Point::default()))], x, false);
            let drawn = lists(find(form, "primitives")?).filter_map(|part| {
                let half = value(part, "width")? / 2.0;
                Some((corners(find(part, "pts")?, at), half, true))
            });
            return Some(std::iter::once(anchor).chain(drawn).collect());
        }
        _ => return None,
    };
    Some(vec![outline])
}

/// The closed contour of a `pts` list, with every point moved by `at`.
fn corners(list: &[Node], at: &dyn Fn(Point) -> Point) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut first = None;
    let mut last: Option<Point> = None;
    for entry in lists(list) {
        let entry = if word(entry, 0) == Some("xy") {
            let (Some(x), Some(y)) = (number(entry, 1), number(entry, 2)) else {
                continue;
            };
            let p = at(Point::new(x, y));
            (p, Vec::new(), p)
        } else {
            let [Some(from), Some(mid), Some(to)] =
                ["start", "mid", "end"].map(|name| place(entry, name).map(at))
            else {
                continue;
            };
            (from, Edge::arc(from, mid, to), to)
        };
        let (from, bend, to) = entry;
        if let Some(last) = last.filter(|p| *p != from) {
            edges.push(Edge::line(last, from));
        }
        edges.extend(bend);
        first = first.or(Some(from));
        last = Some(to);
    }
    if let (Some(first), Some(last)) = (first, last) {
        edges.push(Edge::line(last, first));
    }
    edges
}

// ----- the distances -----

/// An index over the pieces of each filled contour that was asked about a point.
#[derive(Default)]
struct Rings(BTreeMap<usize, BoxIndex>);

/// Whether closed contours hold a point.
fn holds<'e>(
    index: &BoxIndex,
    edge: impl Fn(usize) -> Option<&'e Edge>,
    p: Point,
    meter: &mut WorkMeter,
) -> Result<bool, Refusal> {
    let row = Bounds {
        left: f64::NEG_INFINITY,
        right: f64::INFINITY,
        ..Bounds::around([p])
    };
    let on_row = index.near(&row, meter)?;
    let crossed = on_row
        .into_iter()
        .filter_map(edge)
        .filter(|e| e.turns_inside_out(p));
    Ok(crossed.count() % 2 == 1)
}

impl Parts<'_> {
    /// Whether the filled part of an object holds a point.
    fn covers(
        &self,
        copper: &Copper,
        p: Point,
        rings: &mut Rings,
        meter: &mut WorkMeter,
    ) -> Result<bool, Refusal> {
        for contour in &copper.filled {
            let pieces = self.pieces.get(contour.clone()).unwrap_or_default();
            let index = match rings.0.entry(contour.start) {
                std::collections::btree_map::Entry::Occupied(known) => known.into_mut(),
                std::collections::btree_map::Entry::Vacant(new) => {
                    meter.spend(pieces.len() as u64)?;
                    new.insert(BoxIndex::new(pieces.iter().map(|p| p.edge.bounds())))
                }
            };
            if holds(index, |i| pieces.get(i).map(|p| &p.edge), p, meter)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn hole_to_copper(
        &self,
        rings: &mut Rings,
        meter: &mut WorkMeter,
    ) -> Result<Option<f64>, Refusal> {
        let limit = HOLE_CLEARANCE.default - TOLERANCE;
        let around = |p: &Piece| p.edge.bounds().grown(p.half);
        let index = BoxIndex::new(self.pieces.iter().map(around));
        let mut least = limit;
        for (i, hole) in self.holes.iter().enumerate() {
            let place = hole.axis.bounds().grown(hole.radius + limit);
            let mut found: BTreeMap<usize, f64> = BTreeMap::new();
            for piece in index.near(&place, meter)? {
                let Some(piece) = self.pieces.get(piece) else {
                    continue;
                };
                let Some(copper) = self.copper.get(piece.copper) else {
                    continue;
                };
                if copper.layers & hole.layers == 0 || !compared(i, hole, copper) {
                    continue;
                }
                meter.spend(1)?;
                let gap = piece.edge.gap(&hole.axis).0 - piece.half - hole.radius;
                let known = found.entry(piece.copper).or_insert(gap);
                *known = known.min(gap);
            }
            for (copper, gap) in found {
                if gap <= TOLERANCE || gap >= least {
                    continue;
                }
                let Some(copper) = self.copper.get(copper) else {
                    continue;
                };
                // A hole deep inside a pour is far from its contour, and still in its copper.
                if !self.covers(copper, hole.axis.from, rings, meter)? {
                    least = gap;
                }
            }
        }
        Ok((least < limit).then(|| steps(least)))
    }

    /// `None` also when copper outside the board is as close to the edge as the copper inside:
    /// KiCad does not tell the two apart, and it has to go on reporting the first.
    fn copper_to_edge(
        &self,
        rings: &mut Rings,
        meter: &mut WorkMeter,
    ) -> Result<Option<f64>, Refusal> {
        let limit = EDGE_CLEARANCE.default - TOLERANCE;
        // KiCad takes an unplated slot for an edge too.
        let slots: Vec<(usize, &Hole)> = self
            .holes
            .iter()
            .enumerate()
            .filter(|(_, hole)| !hole.plated && hole.slot())
            .collect();
        let edge = |i: usize| match self.outline.get(i) {
            Some(edge) => Some((edge, 0.0, None)),
            None => {
                let (place, hole) = slots.get(i.checked_sub(self.outline.len())?)?;
                Some((&hole.axis, hole.radius, Some(*place)))
            }
        };
        let outline = BoxIndex::new(self.outline.iter().map(Edge::bounds));
        let index = BoxIndex::new((0..self.outline.len() + slots.len()).map(|i| {
            edge(i).map_or(Bounds::EMPTY, |(edge, radius, _)| {
                edge.bounds().grown(radius)
            })
        }));
        let mut least = limit;
        let mut outside = 0.0_f64;
        for (i, pieces) in self
            .pieces
            .chunk_by(|a, b| a.copper == b.copper)
            .filter_map(|p| Some((p.first()?.copper, p)))
        {
            let Some(copper) = self.copper.get(i) else {
                continue;
            };
            let mut found: BTreeMap<usize, (f64, Point)> = BTreeMap::new();
            for piece in pieces {
                let place = piece.edge.bounds().grown(piece.half + limit);
                for near in index.near(&place, meter)? {
                    let Some((edge, radius, hole)) = edge(near) else {
                        continue;
                    };
                    // The copper of a slot's own pad.
                    if hole.is_some() && hole == copper.hole {
                        continue;
                    }
                    meter.spend(1)?;
                    let (gap, at) = piece.edge.gap(edge);
                    let gap = gap - piece.half - radius;
                    let known = found.entry(near).or_insert((gap, at));
                    if gap < known.0 {
                        *known = (gap, at);
                    }
                }
            }
            for (near, (gap, at)) in found {
                if gap <= TOLERANCE || gap >= limit {
                    continue;
                }
                let Some((edge, _, hole)) = edge(near) else {
                    continue;
                };
                if self.covers(copper, edge.from, rings, meter)? {
                    continue;
                }
                let on_board =
                    hole.is_some() || holds(&outline, |i| self.outline.get(i), at, meter)?;
                if on_board {
                    least = least.min(gap);
                } else {
                    outside = outside.max(gap);
                }
            }
        }
        Ok((least < limit && outside < least - TOLERANCE).then(|| steps(least)))
    }
}

/// Whether KiCad compares a hole with the copper of another object.
fn compared(place: usize, hole: &Hole, copper: &Copper) -> bool {
    if copper.hole == Some(place) {
        return false;
    }
    if let (Some(a), Some(b)) = (hole.pad, copper.pad) {
        // Pads of one part with the same number are one connection.
        if a.footprint == b.footprint && a.number == b.number && !a.number.is_empty() {
            return false;
        }
    }
    if hole.net != copper.net || !hole.net.is_empty() {
        return hole.net != copper.net;
    }
    // Without a net on either, KiCad compares some kinds and not others.
    match copper.kind {
        Kind::Pad | Kind::Fill => true,
        Kind::Drawing => hole.pad.is_some(),
        Kind::Route => false,
    }
}
