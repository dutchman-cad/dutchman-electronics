//! Recognizes a drawn pad shape that has a plain form. The readers give inner copper as contours
//! even when the source names a circle or a rectangle, and a writer needs the name.
use board_model as b;
use dutchman_board_model as n;

/// Millimeters: how far a contour may lie from the plain shape it is taken for. This is only the
/// rounding noise of turning a shape onto the board and back.
const SAME: f64 = 1e-9;

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME
}

/// A size without that rounding noise, as the decimal number a file would hold. A division gives
/// the nearest number to it, so the same size on two layers is exactly the same.
fn size(value: f64) -> f64 {
    const PER_MILLIMETER: f64 = 1e9;
    (value * PER_MILLIMETER).round() / PER_MILLIMETER
}

/// The circle, oval, rectangle, or evenly rounded rectangle that one contour is, centered on the
/// pad and along its axes. `None` for anything else.
pub(crate) fn shape(
    contours: &[b::Contour],
    at: b::Point,
    angle: f64,
    flip: bool,
) -> Option<n::Shape> {
    let [contour] = contours else {
        return None;
    };
    let contour = super::in_frame(contour, at, angle, flip);
    if let [b::Segment::Arc { center, radius, .. }] = contour.segments.as_slice() {
        let whole = same(contour.segments.first()?.sweep_deg()?.abs(), 360.0);
        return (whole && same(center.x, 0.0) && same(center.y, 0.0)).then(|| n::Shape::Circle {
            diameter: size(2.0 * radius),
        });
    }
    // The furthest line ends, or corner circles, on either axis give the size.
    let (mut x, mut y, mut corner) = (0.0_f64, 0.0_f64, None);
    for s in &contour.segments {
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
            x = x.max(p.x.abs() + reach);
            y = y.max(p.y.abs() + reach);
        }
    }
    let radius = corner.unwrap_or(0.0);
    let (mut sides, mut corners) = (Sides::default(), Sides::default());
    for s in &contour.segments {
        match s {
            // Along an edge, between the corner circles.
            b::Segment::Line { from, to } => {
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
    if corner.is_none() {
        return sides
            .are([true; 4])
            .then_some(n::Shape::Rectangle { width, height });
    }
    // An edge that the corners use up is not drawn.
    let [upright, level] = straight;
    if !corners.are([true; 4]) || !sides.are([level, level, upright, upright]) {
        return None;
    }
    Some(match (upright, level) {
        (false, false) => n::Shape::Circle { diameter: width },
        (false, true) | (true, false) => n::Shape::Oval { width, height },
        (true, true) => n::Shape::RoundedRectangle {
            width,
            height,
            corner_radius: None,
            corner_radius_ratio: Some(size(radius / width.min(height))),
            corners: None,
        },
    })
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

    fn named(contour: b::Contour, angle: f64, flip: bool) -> Option<n::Shape> {
        shape(&[contour], AT, angle, flip)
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
        // Turned from the pad, moved off its center, cut at one corner, or in two pieces.
        assert_eq!(named(rounded(0.0, 10.0), 0.0, false), None);
        let moved = b::Contour {
            segments: vec![arc(0.1, 0.0, 0.6, 0.0, 0.0, 0.0)],
        };
        assert_eq!(named(moved, 0.0, false), None);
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
