//! Places, arcs, and outlines.

use board_model::{Contour, Point, Segment};

/// Points closer than this are one point, in millimeters: only rounding keeps them apart.
pub(crate) const SAME_POINT: f64 = 1e-3;

pub(crate) fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Where a part puts what its pattern draws. A part on the bottom is mirrored left to right
/// first; then it is turned counter-clockwise and moved (plan.md, "Parts").
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub at: Point,
    pub turn_deg: f64,
    pub mirrored: bool,
}

impl Place {
    pub const NONE: Self = Self {
        at: Point { x: 0.0, y: 0.0 },
        turn_deg: 0.0,
        mirrored: false,
    };

    pub fn point(&self, p: Point) -> Point {
        let x = if self.mirrored { -p.x } else { p.x };
        let (sin, cos) = self.turn_deg.to_radians().sin_cos();
        Point {
            x: self.at.x + x * cos - p.y * sin,
            y: self.at.y + x * sin + p.y * cos,
        }
    }

    /// The turn on the board of something turned by `deg` in the pattern.
    pub fn turn(&self, deg: f64) -> f64 {
        tidy_turn(if self.mirrored {
            self.turn_deg - deg
        } else {
            self.turn_deg + deg
        })
    }
}

/// A turn in [0, 360), without the rounding that radians bring: DipTrace writes 90 degrees as
/// 1.5708, which is 90.0002.
pub(crate) fn tidy_turn(deg: f64) -> f64 {
    let deg = deg.rem_euclid(360.0);
    let near = (deg * 10.0).round() / 10.0;
    let deg = if (deg - near).abs() < 3e-3 { near } else { deg };
    if deg >= 360.0 {
        0.0
    } else {
        deg
    }
}

/// The arc from `a` through `m` to `b`; `None` when the three lie on a line or on one spot.
pub(crate) fn arc(a: Point, m: Point, b: Point) -> Option<Segment> {
    let (mx, my, bx, by) = (m.x - a.x, m.y - a.y, b.x - a.x, b.y - a.y);
    let cross = mx * by - my * bx;
    let size = mx.hypot(my) * bx.hypot(by);
    if size < SAME_POINT * SAME_POINT || cross.abs() < 1e-6 * size {
        return None;
    }
    let (mm, bb) = (mx * mx + my * my, bx * bx + by * by);
    let center = Point {
        x: a.x + (by * mm - my * bb) / (2.0 * cross),
        y: a.y + (mx * bb - bx * mm) / (2.0 * cross),
    };
    let radius = distance(center, a);
    let angle = |p: Point| {
        (p.y - center.y)
            .atan2(p.x - center.x)
            .to_degrees()
            .rem_euclid(360.0)
    };
    (radius.is_finite() && radius < 1e5).then(|| Segment::Arc {
        center,
        radius,
        start_deg: angle(a),
        end_deg: angle(b),
        clockwise: cross < 0.0,
    })
}

/// A corner of a path, and whether an arc runs through it from the point before to the next one.
pub(crate) type Corner = (Point, bool);

/// The pieces of a path, and the point where each one ends.
pub(crate) fn path(corners: &[Corner], closed: bool) -> Vec<Segment> {
    let mut points: Vec<Corner> = corners.to_vec();
    if closed {
        // Start at a corner that is not the middle of an arc, and come back to it.
        let first = points.iter().position(|(_, middle)| !middle).unwrap_or(0);
        points.rotate_left(first);
        if let Some((p, _)) = points.first().copied() {
            if points
                .last()
                .is_none_or(|(q, _)| distance(p, *q) > SAME_POINT)
            {
                points.push((p, false));
            }
        }
    }
    let mut out = Vec::new();
    let mut rest = points.iter().copied();
    let Some((mut from, _)) = rest.next() else {
        return out;
    };
    while let Some((p, middle)) = rest.next() {
        let to = if middle { rest.next() } else { None };
        if let Some((to, _)) = to {
            match arc(from, p, to) {
                Some(arc) => out.push(arc),
                None => out.extend([line(from, p), line(p, to)].into_iter().flatten()),
            }
            from = to;
        } else if let Some(line) = line(from, p) {
            out.push(line);
            from = p;
        }
    }
    out
}

fn line(from: Point, to: Point) -> Option<Segment> {
    (distance(from, to) > 1e-6).then_some(Segment::Line { from, to })
}

/// A closed outline through these corners.
pub(crate) fn outline(corners: &[Corner]) -> Option<Contour> {
    let segments = path(corners, true);
    let arcs = segments.iter().any(|s| matches!(s, Segment::Arc { .. }));
    (segments.len() >= if arcs { 2 } else { 3 }).then_some(Contour { segments })
}

/// A closed outline of straight sides.
pub(crate) fn polygon(points: &[Point]) -> Option<Contour> {
    outline(&points.iter().map(|p| (*p, false)).collect::<Vec<_>>())
}

/// Two opposite corners as the box they span: its lower left and upper right corners.
pub(crate) fn span(a: Point, b: Point) -> (Point, Point) {
    (
        Point {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
        },
        Point {
            x: a.x.max(b.x),
            y: a.y.max(b.y),
        },
    )
}

/// The start and end of a piece.
pub(crate) fn ends(segment: &Segment) -> (Point, Point) {
    match *segment {
        Segment::Line { from, to } => (from, to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => {
            let at = |deg: f64| {
                let (sin, cos) = deg.to_radians().sin_cos();
                Point {
                    x: center.x + radius * cos,
                    y: center.y + radius * sin,
                }
            };
            (at(start_deg), at(end_deg))
        }
    }
}

fn reversed(segment: Segment) -> Segment {
    match segment {
        Segment::Line { from, to } => Segment::Line { from: to, to: from },
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => Segment::Arc {
            center,
            radius,
            start_deg: end_deg,
            end_deg: start_deg,
            clockwise: !clockwise,
        },
    }
}

/// Joins pieces end to end into closed outlines. Gives back how many pieces close nothing.
pub(crate) fn close(mut pieces: Vec<Segment>) -> (Vec<Contour>, usize) {
    let mut done = Vec::new();
    let mut open = 0usize;
    while let Some(first) = pieces.pop() {
        let (start, mut end) = ends(&first);
        let mut chain = vec![first];
        while distance(start, end) > SAME_POINT {
            let next = pieces.iter().position(|piece| {
                let (a, b) = ends(piece);
                distance(a, end) <= SAME_POINT || distance(b, end) <= SAME_POINT
            });
            let Some(next) = next else { break };
            let mut piece = pieces.swap_remove(next);
            if distance(ends(&piece).0, end) > SAME_POINT {
                piece = reversed(piece);
            }
            end = ends(&piece).1;
            chain.push(piece);
        }
        if chain.len() > 1 && distance(start, end) <= SAME_POINT {
            done.push(Contour { segments: chain });
        } else {
            open = open.saturating_add(chain.len());
        }
    }
    done.reverse();
    (done, open)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn an_arc_goes_through_its_middle_point() {
        let over = arc(p(16.0, 3.0), p(20.0, 7.0), p(24.0, 3.0)).unwrap();
        let Segment::Arc {
            center,
            radius,
            clockwise,
            ..
        } = over
        else {
            panic!("{over:?}")
        };
        assert!(distance(center, p(20.0, 3.0)) < 1e-9 && (radius - 4.0).abs() < 1e-9);
        assert!(clockwise);
        assert!((over.sweep_deg().unwrap() + 180.0).abs() < 1e-9);
        assert!(arc(p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0)).is_none());
        assert!(arc(p(0.0, 0.0), p(0.0, 0.0), p(0.0, 0.0)).is_none());
    }

    #[test]
    fn an_outline_may_start_in_the_middle_of_an_arc() {
        let corners = [
            (p(10.0, 5.0), true),
            (p(5.0, 10.0), false),
            (p(0.0, 10.0), false),
            (p(0.0, 0.0), false),
            (p(5.0, 0.0), false),
        ];
        let c = outline(&corners).unwrap();
        assert_eq!(c.segments.len(), 4);
        let (from, to) = (ends(&c.segments[0]).0, ends(&c.segments[3]).1);
        assert!(distance(from, to) < 1e-9);
    }

    #[test]
    fn loose_pieces_are_joined_whichever_way_they_run() {
        let pieces = vec![
            arc(p(0.0, 0.0), p(4.0, 4.0), p(8.0, 0.0)).unwrap(),
            arc(p(0.0, 0.0), p(4.0, -4.0), p(8.0, 0.0)).unwrap(),
            line(p(20.0, 0.0), p(21.0, 0.0)).unwrap(),
        ];
        let (closed, open) = close(pieces);
        assert_eq!((closed.len(), open), (1, 1));
    }

    #[test]
    fn a_part_on_the_bottom_is_mirrored_and_then_turned() {
        // The numbers of our board 04-bottom: J1 at (35, 20), turned 36.9999 degrees.
        let place = Place {
            at: p(35.0, 20.0),
            turn_deg: 0.64577_f64.to_degrees(),
            mirrored: true,
        };
        assert!(distance(place.point(p(-1.27, 0.0)), p(36.0143, 20.7643)) < 1e-3);
        assert_eq!(
            tidy_turn("1.5708".parse::<f64>().unwrap().to_degrees()),
            90.0
        );
        assert_eq!(tidy_turn(-0.0001), 0.0);
    }
}
