//! The board outline: `steps/<step>/profile` (the closed polygons that say which contour is the
//! board and which are cutouts) and the `EDGE.CUTS` layer's features (the exact lines, arcs and
//! circles those polygons were cut from). See docs/odbpp/format-notes.md.
use super::*;
use board_model::{Contour, Outline, Point, Segment};

/// The most contours and points of a profile, and edges of the exact outline, we read.
/// Chaining edges is quadratic, so the edge limit is the tight one.
const MAX_CONTOURS: usize = 10_000;
const MAX_POINTS: usize = 1_000_000;
const MAX_EDGES: usize = 10_000;
const MAX_SYMBOLS: usize = 4096;
/// The most vertices looked at while the exact edges and circles look for their contours. 10,000
/// circles in 10,000 cutouts need at most half of it.
const MAX_MATCH_TESTS: usize = 200_000_000;
/// The largest coordinate we accept, in mm: ten times a large panel.
const MAX_COORD: f64 = 100_000.0;
/// Points closer than this, in mm, are the same point.
const TOLERANCE: f64 = 0.001;
/// How far a profile vertex of a circle may lie from the exact circle, in mm. KiCad writes
/// circles into the profile as polygons whose vertices are off the circle by up to 0.003 mm.
const CIRCLE_TOLERANCE: f64 = 0.01;

/// The profile's polygons: the one island (the board) and the holes (cutouts).
#[derive(Debug)]
pub(super) struct Profile {
    pub outer: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}

/// The exact outline records of the outline layer.
#[derive(Debug, Default)]
pub(super) struct Edges {
    /// Each edge as (start, end, segment), in file order.
    pub edges: Vec<(Point, Point, Segment)>,
    /// Circles as (center, radius).
    pub circles: Vec<(Point, f64)>,
    /// Records we could not use: unknown kinds, arcs of unseen direction, other pads.
    pub dropped: usize,
}

pub(super) fn number(t: &str) -> Option<f64> {
    t.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= MAX_COORD)
}

fn point(x: &str, y: &str) -> Option<Point> {
    Some(Point {
        x: number(x)?,
        y: number(y)?,
    })
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < TOLERANCE
}

/// Checks a `UNITS=` line of a features-style file: only millimeters are read.
pub(super) fn units(value: &str, what: &str) -> Result<(), ReadError> {
    if value.trim() == "MM" {
        Ok(())
    } else {
        Err(ReadError::NotYet(format!(
            "{what} is in {} units; only MM is read",
            value.trim().chars().take(16).collect::<String>()
        )))
    }
}

fn shown(tag: &str) -> String {
    tag.chars().take(16).collect()
}

pub(super) fn parse_profile(bytes: &[u8]) -> Result<Profile, ReadError> {
    let all = text_lines(bytes, MAX_FEATURE_BYTES, "profile")?;
    let (mut surfaces, mut in_surface) = (0usize, false);
    let mut current: Option<(bool, Vec<Point>)> = None;
    let mut islands: Vec<Vec<Point>> = Vec::new();
    let mut holes: Vec<Vec<Point>> = Vec::new();
    let mut points = 0usize;
    for line in all {
        if line.starts_with('#') {
            continue;
        }
        if let Some(value) = line.strip_prefix("UNITS=") {
            units(value, "the profile")?;
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(tag) = words.next() else { continue };
        let rest: Vec<&str> = words.collect();
        match tag {
            "F" => {}
            "S" => {
                if in_surface {
                    return Err(bad("profile: a surface inside a surface"));
                }
                surfaces = surfaces.saturating_add(1);
                if surfaces > 1 {
                    return Err(ReadError::NotYet("profile: several surfaces".into()));
                }
                in_surface = true;
            }
            "OB" => {
                if !in_surface || current.is_some() {
                    return Err(bad("profile: a contour starts out of place"));
                }
                if islands.len().saturating_add(holes.len()) >= MAX_CONTOURS {
                    return Err(bad("profile: too many contours"));
                }
                let start = rest
                    .first()
                    .zip(rest.get(1))
                    .and_then(|(x, y)| point(x, y))
                    .ok_or_else(|| bad("profile: a contour start is not two numbers"))?;
                let island = match rest.get(2).copied() {
                    Some("I") => true,
                    Some("H") => false,
                    _ => return Err(bad("profile: a contour is neither island nor hole")),
                };
                current = Some((island, vec![start]));
            }
            "OS" => {
                let (_, pts) = current
                    .as_mut()
                    .ok_or_else(|| bad("profile: a point outside a contour"))?;
                points = points.saturating_add(1);
                if points > MAX_POINTS {
                    return Err(bad("profile: too many points"));
                }
                pts.push(
                    rest.first()
                        .zip(rest.get(1))
                        .and_then(|(x, y)| point(x, y))
                        .ok_or_else(|| bad("profile: a point is not two numbers"))?,
                );
            }
            "OE" => {
                let (island, mut pts) = current
                    .take()
                    .ok_or_else(|| bad("profile: a contour ends out of place"))?;
                // The first point is written twice: after OB and as the first OS.
                if pts
                    .get(1)
                    .zip(pts.first())
                    .is_some_and(|(b, a)| near(*a, *b))
                {
                    pts.remove(1);
                }
                let closed = pts
                    .first()
                    .zip(pts.last())
                    .is_some_and(|(a, b)| near(*a, *b));
                if pts.len() < 4 || !closed {
                    return Err(bad("profile: a contour is not closed"));
                }
                if island {
                    islands.push(pts);
                } else {
                    holes.push(pts);
                }
            }
            "SE" => {
                if !in_surface || current.is_some() {
                    return Err(bad("profile: a surface ends out of place"));
                }
                in_surface = false;
            }
            other => {
                return Err(ReadError::NotYet(format!(
                    "profile: the record `{}` is not understood",
                    shown(other)
                )))
            }
        }
    }
    if in_surface || current.is_some() {
        return Err(bad("profile: a surface or contour is not closed"));
    }
    let mut islands = islands.into_iter();
    match (islands.next(), islands.next()) {
        (Some(outer), None) => Ok(Profile { outer, holes }),
        (None, _) => Err(bad("profile: no board contour")),
        (Some(_), Some(_)) => Err(ReadError::NotYet(
            "profile: several board contours (islands)".into(),
        )),
    }
}

/// The radius of a circle drawn as a donut symbol `donut_r<outer>x<inner>`, in mm: the middle of
/// its ring, with the symbol's sizes in micrometers.
fn donut_radius(name: &str) -> Option<f64> {
    let (outer, inner) = name.strip_prefix("donut_r")?.split_once('x')?;
    let (outer, inner) = (number(outer)?, number(inner)?);
    (outer > inner && inner >= 0.0).then_some((outer + inner) / 4000.0)
}

pub(super) fn parse_edges(bytes: &[u8]) -> Result<Edges, ReadError> {
    let all = text_lines(bytes, MAX_FEATURE_BYTES, "the outline layer")?;
    let mut out = Edges::default();
    let mut symbols: BTreeMap<usize, String> = BTreeMap::new();
    for line in all {
        if line.starts_with('#') {
            continue;
        }
        if let Some(value) = line.strip_prefix("UNITS=") {
            units(value, "the outline layer")?;
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(tag) = words.next() else { continue };
        let rest: Vec<&str> = words.collect();
        let num = |i: usize| rest.get(i).copied().and_then(number);
        if let Some(index) = tag.strip_prefix('$') {
            if let (Ok(index), Some(name)) = (index.parse::<usize>(), rest.first()) {
                if symbols.len() >= MAX_SYMBOLS {
                    return Err(bad("the outline layer has too many symbols"));
                }
                symbols.insert(index, (*name).to_string());
            }
            continue;
        }
        if tag == "F" {
            continue;
        }
        if out.edges.len().saturating_add(out.circles.len()) >= MAX_EDGES {
            return Err(bad("the outline layer has too many records"));
        }
        let positive = |i: usize| rest.get(i).copied() == Some("P");
        let record = match tag {
            "L" if positive(5) => {
                num(0)
                    .zip(num(1))
                    .zip(num(2).zip(num(3)))
                    .map(|((x1, y1), (x2, y2))| {
                        let (from, to) = (Point { x: x1, y: y1 }, Point { x: x2, y: y2 });
                        if near(from, to) {
                            // A line without length is no edge: alone it would look like a
                            // closed loop and take the place of the contour at its point.
                            out.dropped = out.dropped.saturating_add(1);
                        } else {
                            out.edges.push((from, to, Segment::Line { from, to }));
                        }
                    })
            }
            // `Y` is clockwise, measured on three arcs. `N` is in none of our exports, so its
            // meaning is not established and such an arc is left to the profile's polygon.
            "A" if positive(7) && rest.get(9).copied() == Some("Y") => {
                let (from, to, center) = (
                    num(0).zip(num(1)).map(|(x, y)| Point { x, y }),
                    num(2).zip(num(3)).map(|(x, y)| Point { x, y }),
                    num(4).zip(num(5)).map(|(x, y)| Point { x, y }),
                );
                from.zip(to).zip(center).and_then(|((from, to), center)| {
                    let radius = (from.x - center.x).hypot(from.y - center.y);
                    let end_radius = (to.x - center.x).hypot(to.y - center.y);
                    ((radius - end_radius).abs() < TOLERANCE && radius > TOLERANCE).then(|| {
                        let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
                        out.edges.push((
                            from,
                            to,
                            Segment::Arc {
                                center,
                                radius,
                                start_deg: angle(from),
                                end_deg: angle(to),
                                clockwise: true,
                            },
                        ));
                    })
                })
            }
            "P" if positive(3) => {
                let radius = rest
                    .get(2)
                    .and_then(|s| s.parse::<usize>().ok())
                    .and_then(|i| symbols.get(&i))
                    .and_then(|name| donut_radius(name));
                num(0)
                    .zip(num(1))
                    .zip(radius)
                    .map(|((x, y), radius)| out.circles.push((Point { x, y }, radius)))
            }
            _ => None,
        };
        if record.is_none() {
            out.dropped = out.dropped.saturating_add(1);
        }
    }
    Ok(out)
}

fn flip(s: &mut Segment) {
    match s {
        Segment::Line { from, to } => std::mem::swap(from, to),
        Segment::Arc {
            start_deg,
            end_deg,
            clockwise,
            ..
        } => {
            std::mem::swap(start_deg, end_deg);
            *clockwise = !*clockwise;
        }
    }
}

/// The area a contour encloses, positive when it runs counter-clockwise, in mm squared.
pub fn signed_area(c: &Contour) -> f64 {
    c.segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let a = start_deg.to_radians();
                let b = end_deg.to_radians();
                let sweep = s.sweep_deg().unwrap_or(0.0).to_radians();
                (center.x * radius * (b.sin() - a.sin())
                    + center.y * radius * (a.cos() - b.cos())
                    + radius * radius * sweep)
                    / 2.0
            }
        })
        .sum()
}

/// Turns a contour around when it does not run the way asked (counter-clockwise for the board,
/// clockwise for a cutout).
fn wind(c: &mut Contour, counter_clockwise: bool) {
    if (signed_area(c) > 0.0) != counter_clockwise {
        c.segments.reverse();
        c.segments.iter_mut().for_each(flip);
    }
}

fn polygon(points: &[Point]) -> Contour {
    Contour {
        segments: points
            .windows(2)
            .filter_map(|w| w.first().zip(w.get(1)))
            .map(|(a, b)| Segment::Line { from: *a, to: *b })
            .collect(),
    }
}

/// How the outline was put together, for the notes.
#[derive(Debug, Default)]
pub(super) struct Report {
    /// Contours (board and cutouts) now drawn from exact lines and arcs.
    pub exact: usize,
    /// Contours left as the profile's polygon.
    pub polygons: usize,
    /// Edges that chain into no closed loop, or into one no profile contour matches.
    pub unused_edges: usize,
    /// Circles that match no cutout.
    pub unused_circles: usize,
    /// Records of the outline layer we could not use.
    pub dropped: usize,
}

/// The cell a point lies in, for finding the points within [`TOLERANCE`] of another: they are in the
/// same cell or one beside it.
fn cell(p: Point) -> (i64, i64) {
    (
        (p.x / (2.0 * TOLERANCE)).floor() as i64,
        (p.y / (2.0 * TOLERANCE)).floor() as i64,
    )
}

/// The outline from the profile, with each contour replaced by its exact chain of lines and arcs
/// where the outline layer gives one.
pub(super) fn build(
    profile: &Profile,
    edges: Option<Edges>,
) -> Result<(Outline, Report), ReadError> {
    build_within(profile, edges, MAX_MATCH_TESTS)
}

fn build_within(
    profile: &Profile,
    edges: Option<Edges>,
    most: usize,
) -> Result<(Outline, Report), ReadError> {
    let mut contours: Vec<Contour> = std::iter::once(&profile.outer)
        .chain(&profile.holes)
        .map(|p| polygon(p))
        .collect();
    let mut exact = vec![false; contours.len()];
    let mut report = Report::default();
    if let Some(edges) = edges {
        report.dropped = edges.dropped;
        let mut tests = Budget::new(most, "the outline has too many points to match");
        // Every vertex with its contour, by cell, so that a chain finds its contour without a walk
        // over all of them.
        let mut vertices: BTreeMap<(i64, i64), Vec<(usize, Point)>> = BTreeMap::new();
        for (i, c) in contours.iter().enumerate() {
            for s in &c.segments {
                if let Segment::Line { from, .. } = s {
                    vertices.entry(cell(*from)).or_default().push((i, *from));
                }
            }
        }
        let mut pending = edges.edges;
        while !pending.is_empty() {
            let (first, mut end, s) = pending.remove(0);
            let mut chain = vec![s];
            let mut closed = near(first, end);
            while !closed {
                let Some(i) = pending
                    .iter()
                    .position(|(a, b, _)| near(*a, end) || near(*b, end))
                else {
                    break;
                };
                let (a, b, mut s) = pending.swap_remove(i);
                if near(b, end) && !near(a, end) {
                    flip(&mut s);
                    end = a;
                } else {
                    end = b;
                }
                chain.push(s);
                closed = near(first, end);
            }
            // A chain matches the first profile contour that has one of its vertices at its start.
            let mut twin: Option<usize> = None;
            let (x, y) = cell(first);
            for (dx, dy) in (-1i64..=1).flat_map(|dx| (-1i64..=1).map(move |dy| (dx, dy))) {
                let at = (x.saturating_add(dx), y.saturating_add(dy));
                let Some(found) = vertices.get(&at).filter(|_| closed) else {
                    continue;
                };
                tests.spend(found.len())?;
                for (i, from) in found {
                    if twin.is_none_or(|t| *i < t)
                        && !exact.get(*i).copied().unwrap_or(true)
                        && near(*from, first)
                    {
                        twin = Some(*i);
                    }
                }
            }
            match twin.and_then(|i| contours.get_mut(i).zip(exact.get_mut(i))) {
                Some((c, e)) => {
                    *c = Contour { segments: chain };
                    *e = true;
                }
                None => report.unused_edges = report.unused_edges.saturating_add(chain.len()),
            }
        }
        for (center, radius) in edges.circles {
            let mut twin = None;
            for (i, c) in contours.iter().enumerate() {
                tests.spend(1)?;
                if exact.get(i).copied().unwrap_or(true) || c.segments.is_empty() {
                    continue;
                }
                let on_circle = c
                    .segments
                    .iter()
                    .take_while(|s| {
                        matches!(s, Segment::Line { from, .. }
                        if ((from.x - center.x).hypot(from.y - center.y) - radius).abs()
                            < CIRCLE_TOLERANCE)
                    })
                    .count();
                tests.spend(on_circle)?;
                if on_circle == c.segments.len() {
                    twin = Some(i);
                    break;
                }
            }
            match twin.and_then(|i| contours.get_mut(i).zip(exact.get_mut(i))) {
                Some((c, e)) => {
                    *c = Contour {
                        segments: vec![Segment::Arc {
                            center,
                            radius,
                            start_deg: 0.0,
                            end_deg: 0.0,
                            clockwise: false,
                        }],
                    };
                    *e = true;
                }
                None => report.unused_circles = report.unused_circles.saturating_add(1),
            }
        }
    }
    report.exact = exact.iter().filter(|e| **e).count();
    report.polygons = exact.len().saturating_sub(report.exact);
    let mut contours = contours.into_iter();
    let mut outline = Outline {
        outer: contours.next().unwrap_or_default(),
        cutouts: contours.collect(),
    };
    wind(&mut outline.outer, true);
    outline.cutouts.iter_mut().for_each(|c| wind(c, false));
    Ok((outline, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, side: f64) -> Vec<Point> {
        [
            (0.0, 0.0),
            (side, 0.0),
            (side, side),
            (0.0, side),
            (0.0, 0.0),
        ]
        .map(|(dx, dy)| Point { x: x + dx, y: dy })
        .to_vec()
    }

    fn edges_of(ring: &[Point]) -> Vec<(Point, Point, Segment)> {
        ring.windows(2)
            .map(|w| {
                let (from, to) = (w[0], w[1]);
                (from, to, Segment::Line { from, to })
            })
            .collect()
    }

    /// Fifty cutouts, their exact edges last cutout first, and a circle in one more cutout.
    fn cutouts() -> (Profile, Edges) {
        let mut holes: Vec<Vec<Point>> = (0..50)
            .map(|i| square(1.0 + f64::from(i) * 2.0, 1.0))
            .collect();
        let mut edges = Edges::default();
        for hole in holes.iter().rev() {
            edges.edges.extend(edges_of(hole));
        }
        holes.push(square(200.0, 2.0));
        let center = Point { x: 201.0, y: 1.0 };
        edges.circles.push((center, 2f64.sqrt()));
        let outer = square(0.0, 300.0);
        (Profile { outer, holes }, edges)
    }

    #[test]
    fn every_chain_and_circle_finds_its_own_contour() {
        let (profile, edges) = cutouts();
        let (outline, report) = build(&profile, Some(edges)).unwrap();
        assert_eq!((report.exact, report.polygons), (51, 1));
        assert_eq!((report.unused_edges, report.unused_circles), (0, 0));
        for (i, cutout) in outline.cutouts.iter().take(50).enumerate() {
            let left = 1.0 + i as f64 * 2.0;
            assert_eq!(cutout.segments.len(), 4);
            assert!((signed_area(cutout) + 1.0).abs() < 0.001);
            assert!(cutout.segments.iter().all(|s| matches!(s,
                Segment::Line { from, .. } if from.x >= left && from.x <= left + 1.0)));
        }
        assert!(matches!(
            outline.cutouts[50].segments.as_slice(),
            [Segment::Arc { radius, .. }] if (radius - 2f64.sqrt()).abs() < 0.001
        ));
    }

    #[test]
    fn matching_looks_only_at_nearby_vertices() {
        // A walk over all contours would look at more than 4,000 vertices for the chains alone.
        let (profile, edges) = cutouts();
        assert!(build_within(&profile, Some(edges), 200).is_ok());
    }

    #[test]
    fn too_many_vertices_at_one_position_are_refused() {
        // Thirty cutouts and thirty closed chains, all at one point: 900 pairs or more.
        let ring = square(5.0, 1.0);
        let mut edges = Edges::default();
        for _ in 0..30 {
            edges.edges.extend(edges_of(&ring));
        }
        let profile = Profile {
            outer: square(0.0, 300.0),
            holes: vec![ring; 30],
        };
        let refused = build_within(&profile, Some(edges), 100);
        assert!(matches!(refused, Err(ReadError::Invalid(why)) if why.contains("too many points")));
    }
}
