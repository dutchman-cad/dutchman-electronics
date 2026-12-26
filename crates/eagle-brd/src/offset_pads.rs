//! An offset pad's copper, measured in exported artwork; see docs/eagle/format-notes.md.
use crate::copper::{paste_contour, transform, Attrs};
use board_model::{Contour, Point};

/// A stadium as high as the pad's diameter, with the hole at the center of one end, that
/// reaches along the pad's own x axis by `psElongationOffset` percent of the diameter. `local`
/// and `turn` are the pad's in its package, `placed` the part's place, turn, and mirror.
/// `None` when the rule asks for no extension, which leaves a round pad.
pub(super) fn outline(
    local: Point,
    turn: f64,
    diameter: f64,
    rules: &Attrs,
    placed: (Point, f64, bool),
) -> Option<Contour> {
    let extension = diameter
        * rules
            .get("psElongationOffset")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| (0.0..=1000.0).contains(v))
            .unwrap_or(100.0)
        / 100.0;
    if extension <= 0.0 {
        return None;
    }
    let (origin, angle, mirror) = placed;
    let along = |distance: f64| {
        let x = Point {
            x: distance,
            y: 0.0,
        };
        transform(transform(x, local, turn, false), origin, angle, mirror)
    };
    let (hole, middle) = (along(0.0), along(extension / 2.0));
    let axis = (middle.y - hole.y).atan2(middle.x - hole.x).to_degrees();
    Some(paste_contour(
        middle,
        diameter + extension,
        diameter,
        diameter / 2.0,
        axis,
    ))
}
