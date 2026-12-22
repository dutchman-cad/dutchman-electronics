//! The closed area of a keepout (`keepouts` test board).
//!
//! A fill and a region are closed as stored. A track and an arc have a width and round ends, and
//! their area is the outline of that stroke, given only where it is exact.

use board_model::{Contour, MaskOpening, Point, Segment, Side};

/// An outline and the holes in it.
pub(crate) type Area = (Contour, Vec<Contour>);

/// The area a straight track covers.
pub(crate) fn track(from: Point, to: Point, width: f64) -> Option<Area> {
    // The stroke of a line is one outline, the same as that of an opening in the solder mask.
    let stroke = MaskOpening::stroke(Side::Top, Segment::Line { from, to }, width).ok()?;
    stroke.into_iter().next().map(|s| (s.contour, s.holes))
}

/// The area an arc covers, counter-clockwise from `start_deg` to `end_deg` (equal angles make a
/// whole circle). `None` when the area is not one outline: the width reaches the center, or the
/// two round ends meet.
pub(crate) fn arc(
    center: Point,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    width: f64,
) -> Option<Area> {
    let half = width / 2.0;
    let outer = radius + half;
    let inner = radius - half;
    let usable = [center.x, center.y, start_deg, end_deg, outer, inner]
        .iter()
        .all(|v| v.is_finite());
    if !usable || half <= 0.0 || radius <= 0.0 {
        return None;
    }
    let turn = |center, radius, start_deg, end_deg, clockwise| Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    };
    let sweep = turn(center, radius, start_deg, end_deg, false).sweep_deg()?;
    if sweep >= 360.0 {
        let circle = |radius| Contour {
            segments: vec![turn(center, radius, 0.0, 0.0, false)],
        };
        let holes = if inner > 0.0 {
            vec![circle(inner)]
        } else {
            Vec::new()
        };
        return Some((circle(outer), holes));
    }
    let gap = (360.0 - sweep).to_radians();
    if inner <= 0.0 || (sweep > 180.0 && 2.0 * radius * (gap / 2.0).sin() <= width) {
        return None;
    }
    let at = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Point {
            x: center.x + radius * cos,
            y: center.y + radius * sin,
        }
    };
    let segments = vec![
        turn(center, outer, start_deg, end_deg, false),
        turn(at(end_deg), half, end_deg, end_deg + 180.0, false),
        turn(center, inner, end_deg, start_deg, true),
        turn(
            at(start_deg),
            half,
            start_deg + 180.0,
            start_deg + 360.0,
            false,
        ),
    ];
    Some((Contour { segments }, Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Point = Point { x: 0.0, y: 0.0 };

    #[test]
    fn a_whole_circle_is_a_ring() {
        // Radius 2 and width 0.3: circles of radius 2.15 and 1.85.
        let radii = |width| {
            arc(ORIGIN, 2.0, 0.0, 0.0, width).map(|(outer, holes)| {
                std::iter::once(outer)
                    .chain(holes)
                    .flat_map(|c| c.segments)
                    .filter_map(|s| match s {
                        Segment::Arc { radius, .. } => Some(radius),
                        Segment::Line { .. } => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        assert!(matches!(
            radii(0.3).as_deref(),
            Some([outer, inner])
                if (outer - 2.15).abs() < 0.001 && (inner - 1.85).abs() < 0.001
        ));
        // A stroke wider than the circle leaves no hole.
        assert_eq!(radii(5.0).map(|r| r.len()), Some(1));
    }

    #[test]
    fn an_arc_without_an_exact_outline_has_no_area() {
        // The width reaches the center.
        assert!(arc(ORIGIN, 0.1, 0.0, 180.0, 0.3).is_none());
        // The round ends meet: a gap of 1 degree at radius 2 is 0.035 long.
        assert!(arc(ORIGIN, 2.0, 0.0, 359.0, 0.3).is_none());
        assert!(arc(ORIGIN, 2.0, 0.0, 270.0, 0.3).is_some());
        for (radius, width) in [
            (f64::NAN, 0.3),
            (f64::INFINITY, 0.3),
            (f64::MAX, f64::MAX),
            (2.0, 0.0),
            (-2.0, 0.3),
        ] {
            assert!(arc(ORIGIN, radius, 0.0, 90.0, width).is_none());
        }
        let far = Point {
            x: f64::MAX,
            y: 0.0,
        };
        assert!(track(ORIGIN, far, f64::MAX).is_none());
        assert!(track(ORIGIN, ORIGIN, -1.0).is_none());
    }
}
