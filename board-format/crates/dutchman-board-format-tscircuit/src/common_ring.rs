//! A common ring for centered pad shapes. The vendored plated-hole definition permits a circle;
//! the surface-pad definition permits each complete outer shape over it, sharing the same port.
use super::plated::ON_EDGE;
use super::{full_circle, rounded};
use dutchman_board_model::{DrillProfile, Point, Shape, ShapeOp};

/// Half extents and corner radius of a convex rounded box, circles included.
fn bounds(shape: &Shape) -> Option<(f64, f64, f64)> {
    let (width, height, radius) = match shape {
        Shape::Circle { diameter } => (*diameter, *diameter, diameter / 2.0),
        Shape::Rectangle { width, height } => (*width, *height, 0.0),
        Shape::Oval { width, height } => (*width, *height, width.min(*height) / 2.0),
        Shape::RoundedRectangle { .. } => rounded(shape)?,
        Shape::Custom { operations } => {
            let [only] = operations.as_slice() else {
                return None;
            };
            if only.op != ShapeOp::Union
                || !only.region.holes.is_empty()
                || only.region.fill_rule.is_some()
            {
                return None;
            }
            let (center, radius) = full_circle(&only.region.outer)?;
            if center != Point::default() {
                return None;
            }
            (radius * 2.0, radius * 2.0, radius)
        }
        _ => return None,
    };
    (width.is_finite() && height.is_finite() && radius.is_finite()).then_some((
        width / 2.0,
        height / 2.0,
        radius,
    ))
}

/// Exact containment for centered convex rounded boxes. A rounded box is the union of disks at
/// the points of its corner-center rectangle. Signed distance to a convex box is convex, so its
/// maximum on that rectangle is at a corner. Only the rounding of the arithmetic is
/// forgiven, so no chord tolerance enlarges the copper.
pub(super) fn contains(outer: &Shape, inner: &Shape) -> Option<bool> {
    let (x, y, radius) = bounds(outer)?;
    let (ix, iy, ir) = bounds(inner)?;
    let (dx, dy) = (ix - ir - (x - radius), iy - ir - (y - radius));
    let distance = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    Some(distance + ir <= ON_EDGE)
}

/// The largest centered circle inside every shape, leaving a positive ring around the drill.
/// This supplies a base when none of the source shapes fits inside all the others. A slot must
/// fit inside the circle too; otherwise the pad gets one shape for all layers, and a note.
pub(super) fn circle<'a>(
    shapes: impl Iterator<Item = &'a Shape>,
    profile: &DrillProfile,
) -> Option<Shape> {
    let mut radius = f64::INFINITY;
    for shape in shapes {
        let (x, y, _) = bounds(shape)?;
        radius = radius.min(x.min(y));
    }
    let reach = match profile {
        DrillProfile::Round { diameter } => diameter / 2.0,
        DrillProfile::Slot { length, .. } => length / 2.0,
        _ => return None,
    };
    let diameter = radius * 2.0;
    (radius > reach && diameter.is_finite()).then_some(Shape::Circle { diameter })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containment_does_not_allow_an_outward_tolerance() {
        let rect = Shape::Rectangle {
            width: 3.0,
            height: 1.5,
        };
        assert_eq!(
            contains(&rect, &Shape::Circle { diameter: 1.5 }),
            Some(true)
        );
        assert_eq!(
            contains(&rect, &Shape::Circle { diameter: 1.5001 }),
            Some(false)
        );
        assert_eq!(
            contains(&Shape::Circle { diameter: 2.0 }, &rect),
            Some(false)
        );
    }

    #[test]
    fn a_common_circle_must_leave_a_ring_around_the_whole_drill() {
        let shapes = [
            Shape::Rectangle {
                width: 3.0,
                height: 1.5,
            },
            Shape::Circle { diameter: 2.0 },
        ];
        assert_eq!(
            circle(shapes.iter(), &DrillProfile::Round { diameter: 0.9 }),
            Some(Shape::Circle { diameter: 1.5 })
        );
        assert_eq!(
            circle(shapes.iter(), &DrillProfile::Round { diameter: 1.5 }),
            None
        );
        assert_eq!(
            circle(
                shapes.iter(),
                &DrillProfile::Slot {
                    width: 0.5,
                    length: 2.0,
                    rotation: 30.0
                }
            ),
            None
        );
    }
}
