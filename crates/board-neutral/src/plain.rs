//! Recognizes a drawn pad shape that has a plain form. The readers give pad copper as contours
//! even when the source names a circle or a rectangle, and a writer needs the name.
use board_model as b;
use dutchman_board_model as n;

/// Millimeters: how far a contour may lie from the plain shape it is taken for.
const SAME: f64 = 1e-6;

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME
}

/// A length without rounding noise, as the decimal number a file would hold. A division gives the
/// nearest number to it, so the same size on two layers is exactly the same.
pub(crate) fn size(value: f64) -> f64 {
    const PER_MILLIMETER: f64 = 1e9;
    (value * PER_MILLIMETER).round() / PER_MILLIMETER
}

/// How far a shape lies from the pad center along one axis: exactly zero when it is not off.
fn off(value: f64) -> f64 {
    if value.abs() <= SAME {
        0.0
    } else {
        size(value)
    }
}

/// The shape of a pad that `contours` draw, in the frame of a pad at `at` that is turned by
/// `angle`, and its offset from the pad center. Every pad shape we make from contours is made
/// here: a named shape when the contour is exactly one, and a drawn one otherwise.
pub(crate) fn drawn(
    contours: &[b::Contour],
    at: b::Point,
    angle: f64,
    flip: bool,
) -> (n::Shape, n::Point) {
    shape(contours, at, angle, flip).unwrap_or_else(|| {
        (
            super::custom(contours, at, angle, flip),
            n::Point::default(),
        )
    })
}

/// The circle, oval, rectangle, or evenly rounded rectangle that one contour is, along the pad's
/// axes, and where its middle is. `None` for anything else.
fn shape(
    contours: &[b::Contour],
    at: b::Point,
    angle: f64,
    flip: bool,
) -> Option<(n::Shape, n::Point)> {
    let [contour] = contours else {
        return None;
    };
    let contour = super::in_frame(contour, at, angle, flip);
    // A piece without a length draws nothing.
    let segments: Vec<b::Segment> = contour
        .segments
        .into_iter()
        .filter(|s| match *s {
            b::Segment::Line { from, to } => !(same(from.x, to.x) && same(from.y, to.y)),
            b::Segment::Arc { radius, .. } => radius.abs() > SAME,
        })
        .collect();
    circle(&segments).or_else(|| boxed(&segments))
}

pub(crate) fn on_circle(center: b::Point, radius: f64, degrees: f64) -> b::Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    b::Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

/// Arcs of one center and radius, each starting where the one before it ends, that make exactly
/// one turn.
fn circle(segments: &[b::Segment]) -> Option<(n::Shape, n::Point)> {
    let Some(&b::Segment::Arc {
        center,
        radius,
        start_deg,
        clockwise,
        ..
    }) = segments.first()
    else {
        return None;
    };
    if !(radius > SAME && radius.is_finite()) {
        return None;
    }
    let slack = (SAME / radius).to_degrees();
    let first = on_circle(center, radius, start_deg);
    let (mut end, mut turned) = (first, 0.0_f64);
    for segment in segments {
        let &b::Segment::Arc {
            center: c,
            radius: r,
            start_deg,
            end_deg,
            clockwise: way,
        } = segment
        else {
            return None;
        };
        let start = on_circle(c, r, start_deg);
        if !same(c.x, center.x)
            || !same(c.y, center.y)
            || !same(r, radius)
            || way != clockwise
            || !same(start.x, end.x)
            || !same(start.y, end.y)
        {
            return None;
        }
        end = on_circle(c, r, end_deg);
        turned += segment.sweep_deg()?.abs();
    }
    let whole = (turned - 360.0).abs() <= slack && same(end.x, first.x) && same(end.y, first.y);
    whole.then(|| {
        (
            n::Shape::Circle {
                diameter: size(2.0 * radius),
            },
            n::Point::new(off(center.x), off(center.y)),
        )
    })
}

/// A rectangle with sharp or evenly rounded corners, or a pill, along the axes.
fn boxed(segments: &[b::Segment]) -> Option<(n::Shape, n::Point)> {
    // A half turn is two corners.
    let mut pieces = Vec::with_capacity(segments.len());
    for segment in segments {
        match *segment {
            b::Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } if same(segment.sweep_deg()?.abs(), 180.0) => {
                let middle = start_deg + segment.sweep_deg()? / 2.0;
                for (start_deg, end_deg) in [(start_deg, middle), (middle, end_deg)] {
                    pieces.push(b::Segment::Arc {
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        clockwise,
                    });
                }
            }
            _ => pieces.push(segment.clone()),
        }
    }
    // The furthest line ends, or corner circles, on either side give the size.
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let mut corner = None;
    for s in &pieces {
        let (points, reach) = match s {
            b::Segment::Line { from, to } => ([*from, *to], 0.0),
            b::Segment::Arc { center, radius, .. } => {
                if !same(*corner.get_or_insert(*radius), *radius) {
                    return None;
                }
                ([*center, *center], *radius)
            }
        };
        for p in points {
            low = [low[0].min(p.x - reach), low[1].min(p.y - reach)];
            high = [high[0].max(p.x + reach), high[1].max(p.y + reach)];
        }
    }
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    let (x, y) = ((high[0] - low[0]) / 2.0, (high[1] - low[1]) / 2.0);
    let radius = corner.unwrap_or(0.0);
    if !(x > SAME && y > SAME && x.is_finite() && y.is_finite() && radius <= x.min(y) + SAME) {
        return None;
    }
    let from_middle = |p: b::Point| b::Point {
        x: p.x - middle[0],
        y: p.y - middle[1],
    };
    let (mut sides, mut corners) = (Sides::default(), Sides::default());
    for s in &pieces {
        match s {
            // Along an edge, between the corner circles.
            b::Segment::Line { from, to } => {
                let (from, to) = (from_middle(*from), from_middle(*to));
                let level = same(from.y, to.y)
                    && same(from.y.abs(), y)
                    && same(from.x, -to.x)
                    && same(from.x.abs(), x - radius);
                let plumb = same(from.x, to.x)
                    && same(from.x.abs(), x)
                    && same(from.y, -to.y)
                    && same(from.y.abs(), y - radius);
                let side = match (level, plumb) {
                    (true, false) => usize::from(from.y > 0.0),
                    (false, true) => 2 + usize::from(from.x > 0.0),
                    _ => return None,
                };
                sides.add(side)?;
            }
            // A quarter turn round the corner it bulges toward.
            b::Segment::Arc {
                center, start_deg, ..
            } => {
                let center = from_middle(*center);
                let sweep = s.sweep_deg()?;
                let (sin, cos) = (start_deg + sweep / 2.0).to_radians().sin_cos();
                let outward = b::Point {
                    x: cos.signum() * (x - radius),
                    y: sin.signum() * (y - radius),
                };
                if !same(sweep.abs(), 90.0)
                    || !same(cos.abs(), sin.abs())
                    || !same(center.x, outward.x)
                    || !same(center.y, outward.y)
                {
                    return None;
                }
                corners.add(usize::from(cos > 0.0) + 2 * usize::from(sin > 0.0))?;
            }
        }
    }
    let straight = [y - radius, x - radius].map(|half| !same(half, 0.0));
    let (width, height) = (size(2.0 * x), size(2.0 * y));
    let middle = n::Point::new(off(middle[0]), off(middle[1]));
    if corner.is_none() {
        return sides
            .are([true; 4])
            .then_some((n::Shape::Rectangle { width, height }, middle));
    }
    // An edge that the corners use up is not drawn.
    let [upright, level] = straight;
    if !corners.are([true; 4]) || !sides.are([level, level, upright, upright]) {
        return None;
    }
    let shape = match (upright, level) {
        (false, false) => n::Shape::Circle { diameter: width },
        (false, true) | (true, false) => n::Shape::Oval { width, height },
        (true, true) => n::Shape::RoundedRectangle {
            width,
            height,
            corner_radius: None,
            corner_radius_ratio: Some(size(radius / width.min(height))),
            corners: None,
        },
    };
    Some((shape, middle))
}

/// Which of four sides or corners were found, each at most once.
#[derive(Default)]
struct Sides([bool; 4]);

impl Sides {
    fn add(&mut self, which: usize) -> Option<()> {
        let found = self.0.get_mut(which)?;
        (!std::mem::replace(found, true)).then_some(())
    }

    fn are(&self, wanted: [bool; 4]) -> bool {
        self.0 == wanted
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unreachable
    )]
    use super::*;

    const AT: b::Point = b::Point {
        x: 125.0,
        y: -112.0,
    };

    fn turned(x: f64, y: f64, angle: f64) -> b::Point {
        let (sin, cos) = angle.to_radians().sin_cos();
        b::Point {
            x: AT.x + x * cos - y * sin,
            y: AT.y + x * sin + y * cos,
        }
    }

    fn arc(x: f64, y: f64, radius: f64, start: f64, sweep: f64, angle: f64) -> b::Segment {
        b::Segment::Arc {
            center: turned(x, y, angle),
            radius,
            start_deg: start + angle,
            end_deg: start + sweep + angle,
            clockwise: false,
        }
    }

    /// A 2.4 by 1.6 box with corners of this radius, turned about the pad's center.
    fn rounded(radius: f64, angle: f64) -> b::Contour {
        let (x, y) = (1.2 - radius, 0.8 - radius);
        let line = |a: (f64, f64), z: (f64, f64)| b::Segment::Line {
            from: turned(a.0, a.1, angle),
            to: turned(z.0, z.1, angle),
        };
        let mut segments = vec![line((-x, -0.8), (x, -0.8))];
        for (edge, corner) in [
            (Some(((1.2, -y), (1.2, y))), (x, -y, 270.0)),
            (Some(((x, 0.8), (-x, 0.8))), (x, y, 0.0)),
            (Some(((-1.2, y), (-1.2, -y))), (-x, y, 90.0)),
            (None, (-x, -y, 180.0)),
        ] {
            if radius > 0.0 {
                segments.push(arc(corner.0, corner.1, radius, corner.2, 90.0, angle));
            }
            // An oval has no straight edge on its short sides.
            if let Some((a, z)) = edge.filter(|(a, z)| (a.0 - z.0).hypot(a.1 - z.1) > 1e-9) {
                segments.push(line(a, z));
            }
        }
        b::Contour { segments }
    }

    fn placed(contour: b::Contour, angle: f64, flip: bool) -> Option<(n::Shape, n::Point)> {
        shape(&[contour], AT, angle, flip)
    }

    /// The shape of a contour that lies about the pad center.
    fn named(contour: b::Contour, angle: f64, flip: bool) -> Option<n::Shape> {
        let (shape, offset) = placed(contour, angle, flip)?;
        assert_eq!(offset, n::Point::default());
        Some(shape)
    }

    fn circle_of(arcs: &[(f64, f64)]) -> b::Contour {
        let piece = |&(start, sweep): &(f64, f64)| arc(0.0, 0.0, 0.6, start, sweep, 0.0);
        b::Contour {
            segments: arcs.iter().map(piece).collect(),
        }
    }

    #[test]
    fn arcs_that_make_one_turn_are_a_circle() {
        let circle = Some(n::Shape::Circle { diameter: 1.2 });
        for arcs in [
            vec![(0.0, 180.0), (180.0, 180.0)],
            vec![(30.0, 120.0), (150.0, 120.0), (270.0, 120.0)],
        ] {
            assert_eq!(named(circle_of(&arcs), 0.0, false), circle);
            assert_eq!(named(circle_of(&arcs), 0.0, true), circle);
        }
        // Two turns, half a turn, a turn that goes back, and arcs that do not meet.
        for arcs in [
            vec![(0.0, 180.0); 4],
            vec![(0.0, 180.0), (180.0, 180.0), (0.0, 180.0), (180.0, 180.0)],
            vec![(0.0, 180.0)],
            vec![(0.0, 180.0), (90.0, 180.0)],
        ] {
            assert_eq!(named(circle_of(&arcs), 0.0, false), None, "{arcs:?}");
        }
        // Another radius by more than the tolerance.
        let mut uneven = circle_of(&[(0.0, 180.0), (180.0, 180.0)]);
        uneven.segments[1] = arc(0.0, 0.0, 0.600_01, 180.0, 180.0, 0.0);
        assert_eq!(named(uneven, 0.0, false), None);
    }

    #[test]
    fn hostile_contours_stay_drawn() {
        let nothing = b::Contour {
            segments: vec![arc(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)],
        };
        assert_eq!(placed(nothing, 0.0, false), None);
        let many = circle_of(&vec![(0.0, 180.0); 100_000]);
        assert_eq!(placed(many, 0.0, false), None);
    }

    #[test]
    fn a_shape_off_the_pad_center_keeps_its_offset() {
        let moved = b::Contour {
            segments: vec![arc(0.1, -0.2, 0.6, 0.0, 0.0, 30.0)],
        };
        assert_eq!(
            placed(moved, 30.0, false),
            Some((n::Shape::Circle { diameter: 1.2 }, n::Point::new(0.1, -0.2)))
        );
        let line = |a: (f64, f64), z: (f64, f64)| b::Segment::Line {
            from: turned(a.0, a.1, 0.0),
            to: turned(z.0, z.1, 0.0),
        };
        // A pill of 2.4 by 1.6 about (0.5, 0.25), drawn as two lines and two half turns.
        let pill = b::Contour {
            segments: vec![
                line((0.1, -0.55), (0.9, -0.55)),
                arc(0.9, 0.25, 0.8, 270.0, 180.0, 0.0),
                line((0.9, 1.05), (0.1, 1.05)),
                arc(0.1, 0.25, 0.8, 90.0, 180.0, 0.0),
            ],
        };
        assert_eq!(
            placed(pill, 0.0, false),
            Some((
                n::Shape::Oval {
                    width: 2.4,
                    height: 1.6
                },
                n::Point::new(0.5, 0.25)
            ))
        );
    }

    #[test]
    fn plain_contours_get_their_name_and_exact_size() {
        let (width, height) = (2.4, 1.6);
        for flip in [false, true] {
            for angle in [0.0, 30.0, 90.0, 180.0] {
                let circle = b::Contour {
                    segments: vec![arc(0.0, 0.0, 0.6, 0.0, 0.0, angle)],
                };
                let diameter = 1.2;
                assert_eq!(
                    named(circle, angle, flip),
                    Some(n::Shape::Circle { diameter })
                );
                assert_eq!(
                    named(rounded(0.0, angle), angle, flip),
                    Some(n::Shape::Rectangle { width, height })
                );
                assert_eq!(
                    named(rounded(0.8, angle), angle, flip),
                    Some(n::Shape::Oval { width, height })
                );
                assert_eq!(
                    named(rounded(0.4, angle), angle, flip),
                    Some(n::Shape::RoundedRectangle {
                        width,
                        height,
                        corner_radius: None,
                        corner_radius_ratio: Some(0.25),
                        corners: None,
                    })
                );
            }
        }
    }

    #[test]
    fn other_contours_stay_drawn() {
        // Turned from the pad, cut at one corner, or in two pieces.
        assert_eq!(named(rounded(0.0, 10.0), 0.0, false), None);
        let mut cut = rounded(0.4, 0.0);
        let Some(b::Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        }) = cut.segments.last().cloned()
        else {
            panic!("the last piece is a corner")
        };
        let on = |deg: f64| {
            let (sin, cos) = deg.to_radians().sin_cos();
            b::Point {
                x: center.x + radius * cos,
                y: center.y + radius * sin,
            }
        };
        *cut.segments.last_mut().unwrap() = b::Segment::Line {
            from: on(start_deg),
            to: on(end_deg),
        };
        assert_eq!(named(cut, 0.0, false), None);
        let twice = [rounded(0.0, 0.0), rounded(0.0, 0.0)];
        assert_eq!(shape(&twice, AT, 0.0, false), None);
    }
}
