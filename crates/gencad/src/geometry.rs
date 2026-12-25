//! Lines and arcs as the file writes them, joined into closed contours.
use crate::{bad, Budget};
use board_model::{Contour, Point, ReadError, Segment};
use std::collections::BTreeMap;

/// How far apart, in mm, two ends may lie that are one corner. KiCad's exports repeat a corner's
/// numbers exactly; this leaves room for a program that rounds them.
pub(crate) const JOIN: f64 = 0.001;
/// Shorter lines and smaller radii, in mm, draw nothing.
const NOTHING: f64 = 1e-9;
/// How much, in mm, the two ends of an arc may differ in their distance from its center.
const ROUND: f64 = 0.01;

pub(crate) fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn degrees(center: Point, p: Point) -> f64 {
    (p.y - center.y)
        .atan2(p.x - center.x)
        .to_degrees()
        .rem_euclid(360.0)
}

/// A straight piece, or `None` when it has no length.
pub(crate) fn line(from: Point, to: Point) -> Option<Segment> {
    (distance(from, to) > NOTHING).then_some(Segment::Line { from, to })
}

/// The arc that runs counter-clockwise from `from` to `to` about `center`, a whole circle when the
/// two are one point. `None` when the points do not lie on one circle.
///
/// Proof for the direction: `k10-one-track-arc-via` has an arc from (130, 110) to (135, 115) that
/// bulges to the upper right on the screen; the export writes it from (135, -115) to (130, -110).
pub(crate) fn arc(from: Point, to: Point, center: Point) -> Option<Segment> {
    let radius = distance(from, center);
    if radius <= NOTHING || (distance(to, center) - radius).abs() > ROUND {
        return None;
    }
    let start_deg = degrees(center, from);
    let end_deg = if distance(from, to) <= NOTHING {
        start_deg
    } else {
        degrees(center, to)
    };
    Some(Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise: false,
    })
}

/// The point of a circle at an angle in degrees.
pub(crate) fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

/// Where a piece starts and ends.
pub(crate) fn ends(s: &Segment) -> (Point, Point) {
    match *s {
        Segment::Line { from, to } => (from, to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => (
            on_circle(center, radius, start_deg),
            on_circle(center, radius, end_deg),
        ),
    }
}

/// The same piece run the other way.
fn reverse(s: &mut Segment) {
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

/// How one frame lies in another: mirrored across its own X axis if at all, then turned
/// counter-clockwise, then moved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Motion {
    pub(crate) mirrored: bool,
    pub(crate) turn_deg: f64,
    pub(crate) to: Point,
}

impl Motion {
    pub(crate) fn point(&self, p: Point) -> Point {
        let (sin, cos) = self.turn_deg.to_radians().sin_cos();
        let y = if self.mirrored { -p.y } else { p.y };
        Point {
            x: self.to.x + p.x * cos - y * sin,
            y: self.to.y + p.x * sin + y * cos,
        }
    }

    /// The motion of a frame that is turned by `turn_deg` and moved to `first` in this one.
    pub(crate) fn after(&self, first: Point, turn_deg: f64) -> Self {
        let turn = if self.mirrored { -turn_deg } else { turn_deg };
        Self {
            mirrored: self.mirrored,
            turn_deg: (self.turn_deg + turn).rem_euclid(360.0),
            to: self.point(first),
        }
    }

    pub(crate) fn contour(&self, c: &Contour) -> Contour {
        let angle = |deg: f64| self.turn_deg + if self.mirrored { -deg } else { deg };
        let segments = c
            .segments
            .iter()
            .map(|s| match *s {
                Segment::Line { from, to } => Segment::Line {
                    from: self.point(from),
                    to: self.point(to),
                },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise,
                } => Segment::Arc {
                    center: self.point(center),
                    radius,
                    start_deg: angle(start_deg),
                    end_deg: angle(end_deg),
                    clockwise: clockwise != self.mirrored,
                },
            })
            .collect();
        Contour { segments }
    }
}

/// The area a closed contour encloses, positive when it runs counter-clockwise.
pub(crate) fn area(c: &Contour) -> f64 {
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
                let (a, b) = (start_deg.to_radians(), end_deg.to_radians());
                let sweep = s.sweep_deg().unwrap_or(0.0).to_radians();
                (center.x * radius * (b.sin() - a.sin())
                    + center.y * radius * (a.cos() - b.cos())
                    + radius * radius * sweep)
                    / 2.0
            }
        })
        .sum()
}

/// Makes a contour run counter-clockwise, or clockwise.
pub(crate) fn turn(c: &mut Contour, counter_clockwise: bool) {
    if (area(c) > 0.0) != counter_clockwise {
        c.segments.reverse();
        c.segments.iter_mut().for_each(reverse);
    }
}

/// Whether a point lies inside a closed contour. Arcs count as chords of at most 5 degrees.
pub(crate) fn contains(c: &Contour, p: Point) -> bool {
    let mut inside = false;
    let mut edge = |a: Point, b: Point| {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    };
    for s in &c.segments {
        match (s, s.sweep_deg()) {
            (
                &Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                },
                Some(sweep),
            ) => {
                let steps = (sweep.abs() / 5.0).ceil().clamp(1.0, 72.0);
                let mut from = on_circle(center, radius, start_deg);
                let mut step = 1.0;
                while step <= steps {
                    let to = on_circle(center, radius, start_deg + sweep * step / steps);
                    edge(from, to);
                    from = to;
                    step += 1.0;
                }
            }
            (&Segment::Line { from, to }, _) => edge(from, to),
            _ => {}
        }
    }
    inside
}

/// The ends of the pieces that are not used yet, by cell. What is in reach of a point lies in the
/// point's cell or in one beside it.
struct Ends(BTreeMap<(i64, i64), Vec<usize>>);

impl Ends {
    fn cell(p: Point) -> (i64, i64) {
        // Sizes in a file are bounded, so these fit by far; a cast of a float saturates.
        (
            (p.x / (2.0 * JOIN)).floor() as i64,
            (p.y / (2.0 * JOIN)).floor() as i64,
        )
    }

    fn add(&mut self, p: Point, piece: usize) {
        self.0.entry(Self::cell(p)).or_default().push(piece);
    }

    /// Takes the unused piece with an end nearest to `p`, the first one when several are, turned
    /// so that it starts there. Each piece looked at spends one of `work`.
    fn take_next(
        &self,
        pieces: &mut [Option<Segment>],
        p: Point,
        work: &mut Budget,
    ) -> Result<Option<Segment>, ReadError> {
        let (x, y) = Self::cell(p);
        let mut best: Option<(f64, usize, bool)> = None;
        for dx in [-1i64, 0, 1] {
            for dy in [-1i64, 0, 1] {
                let cell = (x.saturating_add(dx), y.saturating_add(dy));
                let Some(list) = self.0.get(&cell) else {
                    continue;
                };
                work.spend(list.len())?;
                for &i in list {
                    let Some(Some(s)) = pieces.get(i) else {
                        continue;
                    };
                    let (a, b) = ends(s);
                    for (end, backward) in [(a, false), (b, true)] {
                        let d = distance(end, p);
                        let nearer = best
                            .is_none_or(|(least, first, _)| d < least || (d == least && i < first));
                        if d < JOIN && nearer {
                            best = Some((d, i, backward));
                        }
                    }
                }
            }
        }
        let Some((_, i, backward)) = best else {
            return Ok(None);
        };
        let mut next = pieces.get_mut(i).and_then(Option::take);
        if backward {
            next.iter_mut().for_each(reverse);
        }
        Ok(next)
    }
}

/// Joins pieces, in any order and direction, into closed contours. Also gives the number of pieces
/// that are left because they close nothing.
pub(crate) fn chain(
    pieces: Vec<Segment>,
    work: &mut Budget,
) -> Result<(Vec<Contour>, usize), ReadError> {
    let mut closed = Vec::new();
    let mut open = 0usize;
    let mut at = Ends(BTreeMap::new());
    let mut left: Vec<Option<Segment>> = pieces.into_iter().map(Some).collect();
    for (i, s) in left.iter().enumerate() {
        if let Some(s) = s {
            let (a, b) = ends(s);
            at.add(a, i);
            at.add(b, i);
        }
    }
    for i in 0..left.len() {
        let Some(first) = left.get_mut(i).and_then(Option::take) else {
            continue;
        };
        let whole_circle = first.sweep_deg().is_some_and(|s| s.abs() >= 360.0);
        let (start, mut end) = ends(&first);
        let mut segments = vec![first];
        // A first piece shorter than the reach is not a contour of its own.
        while !whole_circle && (segments.len() < 2 || distance(start, end) >= JOIN) {
            let Some(next) = at.take_next(&mut left, end, work)? else {
                break;
            };
            end = ends(&next).1;
            segments.push(next);
        }
        if whole_circle || (segments.len() > 1 && distance(start, end) < JOIN) {
            closed.push(Contour { segments });
        } else {
            open = open.saturating_add(segments.len());
        }
    }
    Ok((closed, open))
}

/// The most pieces of one drawing.
const MAX_PIECES: usize = 500_000;

/// Adds a piece to a drawing, within the limit.
pub(crate) fn push(pieces: &mut Vec<Segment>, piece: Segment) -> Result<(), ReadError> {
    if pieces.len() >= MAX_PIECES {
        return Err(bad(format!("a drawing has more than {MAX_PIECES} pieces")));
    }
    pieces.push(piece);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn work() -> Budget {
        Budget::new(1000, "limit")
    }

    #[test]
    fn pieces_join_in_any_order_and_direction() {
        let square = [
            ((0.0, 0.0), (1.0, 0.0)),
            ((0.0, 1.0), (1.0, 1.0)),
            ((1.0, 1.0), (1.0, 0.0)),
            ((0.0, 0.0), (0.0, 1.0)),
        ];
        let mut pieces: Vec<Segment> = square
            .iter()
            .map(|(a, b)| line(p(a.0, a.1), p(b.0, b.1)).unwrap())
            .collect();
        pieces.push(line(p(5.0, 5.0), p(6.0, 5.0)).unwrap());
        let (mut closed, open) = chain(pieces, &mut work()).unwrap();
        assert_eq!((closed.len(), open), (1, 1));
        turn(&mut closed[0], true);
        assert!((area(&closed[0]) - 1.0).abs() < 1e-12);
        turn(&mut closed[0], false);
        assert!((area(&closed[0]) + 1.0).abs() < 1e-12);
        assert!(contains(&closed[0], p(0.5, 0.5)));
        assert!(!contains(&closed[0], p(1.5, 0.5)));
    }

    #[test]
    fn an_arc_runs_counter_clockwise() {
        let quarter = arc(p(5.0, 0.0), p(0.0, 5.0), p(0.0, 0.0)).unwrap();
        assert_eq!(quarter.sweep_deg().map(f64::round), Some(90.0));
        let circle = arc(p(5.0, 0.0), p(5.0, 0.0), p(0.0, 0.0)).unwrap();
        assert_eq!(circle.sweep_deg(), Some(360.0));
        let (closed, open) = chain(vec![circle], &mut work()).unwrap();
        assert_eq!((closed.len(), open), (1, 0));
        assert!((area(&closed[0]) - 25.0 * std::f64::consts::PI).abs() < 1e-9);
        assert!(contains(&closed[0], p(3.0, 3.0)));
        assert!(!contains(&closed[0], p(4.0, 4.0)));
        assert!(arc(p(5.0, 0.0), p(0.0, 4.0), p(0.0, 0.0)).is_none());
    }

    #[test]
    fn a_turned_pad_of_a_mirrored_part_lies_where_both_put_it() {
        let part = Motion {
            mirrored: true,
            turn_deg: 90.0,
            to: p(10.0, 20.0),
        };
        // (1, 2) is mirrored to (1, -2), turned to (2, 1), and moved.
        let at = part.point(p(1.0, 2.0));
        assert!(distance(at, p(12.0, 21.0)) < 1e-12);
        // A pad turned by 30 in the part turns the other way on the board.
        let pad = part.after(p(1.0, 2.0), 30.0);
        assert!(distance(pad.to, at) < 1e-12);
        assert!((pad.turn_deg - 60.0).abs() < 1e-12);
        let quarter = arc(p(5.0, 0.0), p(0.0, 5.0), p(0.0, 0.0)).unwrap();
        let drawn = Contour {
            segments: vec![quarter],
        };
        let moved = pad.contour(&drawn);
        let (from, to) = ends(&moved.segments[0]);
        assert!(distance(from, pad.point(p(5.0, 0.0))) < 1e-12);
        assert!(distance(to, pad.point(p(0.0, 5.0))) < 1e-12);
        assert_eq!(moved.segments[0].sweep_deg().map(f64::round), Some(-90.0));
    }

    #[test]
    fn a_crowd_of_pieces_at_one_point_stops_at_the_limit() {
        let pieces = (1..200)
            .map(|i| line(p(f64::from(i), 1.0), p(0.0, 0.0)).unwrap())
            .collect();
        assert!(chain(pieces, &mut work()).is_err());
    }
}
