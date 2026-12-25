//! Outlines made of vertices, and where a part puts them.
//!
//! Proof: `docs/librepcb/plan.md`, "Placement" and the `vertex` record. A vertex's `angle` is the
//! arc from it to the next vertex, in degrees, counter-clockwise when positive.

use crate::{bad, sexpr::Node};
use board_model::{Contour, Point, ReadError, Segment};

/// Two points nearer than this are one point. The files give six decimals.
pub const SAME: f64 = 1e-7;
/// An arc of less than this many degrees is a straight line.
const STRAIGHT_DEG: f64 = 1e-4;
/// The most vertices of one outline.
const MAX_VERTICES: usize = 200_000;

/// A point of an outline and the arc from it to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub at: Point,
    pub angle: f64,
}

pub fn vertex(x: f64, y: f64, angle: f64) -> Vertex {
    Vertex {
        at: Point { x, y },
        angle,
    }
}

/// Every `vertex` of a record.
pub fn vertices(node: &Node) -> Result<Vec<Vertex>, ReadError> {
    let mut out = Vec::new();
    for v in node.all("vertex") {
        if out.len() >= MAX_VERTICES {
            return Err(bad(format!("a {} has too many vertices", node.name)));
        }
        let angle = v.number("angle")?;
        if angle.abs() >= 360.0 {
            return Err(bad(format!(
                "a {} has an arc of {angle} degrees",
                node.name
            )));
        }
        out.push(Vertex {
            at: v.pair("position")?,
            angle,
        });
    }
    Ok(out)
}

/// A circle as two half circles, so that everything that takes an outline takes a circle.
pub fn circle(at: Point, diameter: f64) -> Vec<Vertex> {
    let r = diameter / 2.0;
    vec![vertex(at.x + r, at.y, 180.0), vertex(at.x - r, at.y, 180.0)]
}

pub fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Where a part, or a pad of it, stands on the board: `flip` turns x into -x, then `turn` turns
/// counter-clockwise, then `at` is added.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub at: Point,
    pub turn: f64,
    pub flip: bool,
}

impl Frame {
    /// The board itself.
    pub const BOARD: Frame = Frame {
        at: Point { x: 0.0, y: 0.0 },
        turn: 0.0,
        flip: false,
    };

    pub fn point(&self, p: Point) -> Point {
        let x = if self.flip { -p.x } else { p.x };
        let (sin, cos) = turn(self.turn);
        Point {
            x: self.at.x + x * cos - p.y * sin,
            y: self.at.y + x * sin + p.y * cos,
        }
    }

    pub fn path(&self, path: &[Vertex]) -> Vec<Vertex> {
        path.iter()
            .map(|v| Vertex {
                at: self.point(v.at),
                angle: if self.flip { -v.angle } else { v.angle },
            })
            .collect()
    }

    /// The frame of something that this frame holds, such as a pad of a part.
    pub fn inside(&self, at: Point, own_turn: f64) -> Frame {
        let own = if self.flip { -own_turn } else { own_turn };
        Frame {
            at: self.point(at),
            turn: (self.turn + own).rem_euclid(360.0),
            flip: self.flip,
        }
    }
}

/// Sine and cosine, exact at the quarter turns that most parts have.
fn turn(deg: f64) -> (f64, f64) {
    let deg = deg.rem_euclid(360.0);
    if deg == 0.0 {
        (0.0, 1.0)
    } else if deg == 90.0 {
        (1.0, 0.0)
    } else if deg == 180.0 {
        (0.0, -1.0)
    } else if deg == 270.0 {
        (-1.0, 0.0)
    } else {
        deg.to_radians().sin_cos()
    }
}

/// The piece from one point to the next; `None` when both are the same point.
fn segment(from: Point, to: Point, angle: f64) -> Option<Segment> {
    let chord = distance(from, to);
    if chord < SAME {
        return None;
    }
    if angle.abs() < STRAIGHT_DEG {
        return Some(Segment::Line { from, to });
    }
    // The center lies on the left of the way from one end to the other, at this distance from its
    // middle; a clockwise arc gives a negative distance, which is the right.
    let half = (angle / 2.0).to_radians();
    let away = if angle.abs() == 180.0 {
        0.0
    } else {
        chord / 2.0 / half.tan()
    };
    let center = Point {
        x: (from.x + to.x) / 2.0 - (to.y - from.y) / chord * away,
        y: (from.y + to.y) / 2.0 + (to.x - from.x) / chord * away,
    };
    let towards = |p: Point| {
        (p.y - center.y)
            .atan2(p.x - center.x)
            .to_degrees()
            .rem_euclid(360.0)
    };
    Some(Segment::Arc {
        center,
        radius: chord / 2.0 / half.sin().abs(),
        start_deg: towards(from),
        end_deg: towards(to),
        clockwise: angle < 0.0,
    })
}

/// The pieces between the vertices, in order. Points that repeat leave no piece.
pub fn open(path: &[Vertex]) -> Contour {
    let segments = path
        .iter()
        .zip(path.iter().skip(1))
        .filter_map(|(a, b)| segment(a.at, b.at, a.angle))
        .collect();
    Contour { segments }
}

/// Whether the last vertex is the first one again.
pub fn is_closed(path: &[Vertex]) -> bool {
    match (path.first(), path.last()) {
        (Some(a), Some(b)) => path.len() > 2 && distance(a.at, b.at) < SAME,
        _ => false,
    }
}

/// Like [`open`], with the piece from the last vertex back to the first when they differ.
pub fn closed(path: &[Vertex]) -> Contour {
    let mut contour = open(path);
    if let (Some(first), Some(last)) = (path.first(), path.last()) {
        contour
            .segments
            .extend(segment(last.at, first.at, last.angle));
    }
    contour
}

/// The corners of a closed outline, with arcs as short straight steps, to compare outlines by.
pub fn corners(path: &[Vertex]) -> Vec<Point> {
    let mut out = Vec::new();
    for s in closed(path).segments {
        match s {
            Segment::Line { from, .. } => out.push(from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0);
                for i in 0..16_u8 {
                    let a = (start_deg + sweep * f64::from(i) / 16.0).to_radians();
                    out.push(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    out
}

/// The area inside a closed outline of corners, never negative.
pub fn area(corners: &[Point]) -> f64 {
    let next = corners.iter().cycle().skip(1);
    let twice: f64 = corners
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    (twice / 2.0).abs()
}

/// Whether a point lies inside a closed outline of corners.
pub fn contains(corners: &[Point], p: Point) -> bool {
    let next = corners.iter().cycle().skip(1);
    let mut inside = false;
    for (a, b) in corners.iter().zip(next) {
        if (b.y > p.y) != (a.y > p.y) && p.x < (a.x - b.x) * (p.y - b.y) / (a.y - b.y) + b.x {
            inside = !inside;
        }
    }
    inside
}

/// An octagon about the origin. `radius` is the share, from 0 to 1, of half the shorter side.
///
/// Proof: `Gerber Test`. A side of 2.0 by 1.0 has its corners at `(0.707107, 0.5)`, and 2.5 by
/// 1.3 with a radius of 0.5 has arcs of 0.325 mm in each corner.
pub fn octagon(width: f64, height: f64, radius: f64) -> Vec<Vertex> {
    let (x, y) = (width / 2.0, height / 2.0);
    let short = x.min(y);
    let cut = short * (2.0 - std::f64::consts::SQRT_2);
    let points = [
        (x, -y + cut),
        (x, y - cut),
        (x - cut, y),
        (-x + cut, y),
        (-x, y - cut),
        (-x, -y + cut),
        (-x + cut, -y),
        (x - cut, -y),
    ];
    // An arc that touches both sides of a corner of 45 degrees starts this far from the corner.
    let back = short * radius * std::f64::consts::FRAC_PI_8.tan();
    if back < SAME {
        return points.iter().map(|&(x, y)| vertex(x, y, 0.0)).collect();
    }
    // The directions of the sides that leave each corner, starting with the right one, upwards.
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let along = [
        (0.0, 1.0),
        (-half, half),
        (-1.0, 0.0),
        (-half, -half),
        (0.0, -1.0),
        (half, -half),
        (1.0, 0.0),
        (half, half),
    ];
    let before = along.iter().cycle().skip(7);
    let mut out = Vec::new();
    for ((&(x, y), &(ox, oy)), &(ix, iy)) in points.iter().zip(&along).zip(before) {
        out.push(vertex(x - ix * back, y - iy * back, 45.0));
        out.push(vertex(x + ox * back, y + oy * back, 0.0));
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// The end points of a segment, from its own numbers.
    fn ends(s: &Segment) -> (Point, Point) {
        match *s {
            Segment::Line { from, to } => (from, to),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let at = |deg: f64| Point {
                    x: center.x + radius * deg.to_radians().cos(),
                    y: center.y + radius * deg.to_radians().sin(),
                };
                (at(start_deg), at(end_deg))
            }
        }
    }

    #[test]
    fn a_quarter_turn_curves_to_the_left_and_a_negative_one_to_the_right() {
        let from = Point { x: 1.0, y: 0.0 };
        let to = Point { x: 0.0, y: 1.0 };
        let Some(Segment::Arc {
            center,
            radius,
            clockwise,
            ..
        }) = segment(from, to, 90.0)
        else {
            panic!("no arc");
        };
        assert!(near(center.x, 0.0) && near(center.y, 0.0) && near(radius, 1.0) && !clockwise);
        let Some(Segment::Arc {
            center, clockwise, ..
        }) = segment(from, to, -90.0)
        else {
            panic!("no arc");
        };
        assert!(near(center.x, 1.0) && near(center.y, 1.0) && clockwise);
        // More than half a turn puts the center on the other side.
        let Some(arc) = segment(from, to, 270.0) else {
            panic!("no arc");
        };
        assert!(near(arc.sweep_deg().unwrap(), 270.0));
        let (a, b) = ends(&arc);
        assert!(distance(a, from) < 1e-9 && distance(b, to) < 1e-9);
    }

    #[test]
    fn an_octagon_is_closed_with_and_without_a_radius() {
        let sharp = octagon(2.0, 1.0, 0.0);
        assert_eq!(sharp.len(), 8);
        assert!(near(sharp[2].at.x, std::f64::consts::FRAC_1_SQRT_2) && near(sharp[2].at.y, 0.5));
        for radius in [0.0, 0.5, 1.0] {
            let c = closed(&octagon(2.5, 1.3, radius));
            for (a, b) in c.segments.iter().zip(c.segments.iter().cycle().skip(1)) {
                assert!(distance(ends(a).1, ends(b).0) < 1e-6, "{radius}");
            }
            for s in &c.segments {
                if let Segment::Arc { radius: r, .. } = s {
                    assert!(near(*r, 0.65 * radius), "{radius}");
                }
            }
        }
    }

    #[test]
    fn a_flipped_part_mirrors_x_before_it_turns() {
        // The hole of the part at (76, 60) of `Gerber Test`, drilled at X75.070295 Y56.530295.
        let part = Frame {
            at: Point { x: 76.0, y: 60.0 },
            turn: 120.0,
            flip: true,
        };
        let p = part.point(Point { x: 2.54, y: 2.54 });
        assert!(near(p.x, 75.070_295) && near(p.y, 56.530_295), "{p:?}");
        let pad = part.inside(Point { x: 2.54, y: 2.54 }, 20.0);
        assert!(near(pad.turn, 100.0));
    }

    #[test]
    fn areas_and_insides() {
        let square = [
            vertex(0.0, 0.0, 0.0),
            vertex(4.0, 0.0, 0.0),
            vertex(4.0, 4.0, 0.0),
            vertex(0.0, 4.0, 0.0),
        ];
        let c = corners(&square);
        assert!(near(area(&c), 16.0));
        assert!(contains(&c, Point { x: 1.0, y: 1.0 }));
        assert!(!contains(&c, Point { x: 5.0, y: 1.0 }));
        assert!(area(&corners(&circle(Point::default(), 2.0))) > 3.0);
    }
}
