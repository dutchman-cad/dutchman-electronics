//! Rectangle frames measured in exported mask artwork; see docs/eagle/format-notes.md.
use crate::copper::{rot, transform, Attrs};
use board_model::{Point, ReadError};

pub(super) fn corners(p: Point, q: Point, attrs: &Attrs) -> Result<[Point; 4], ReadError> {
    let points = [p, Point { x: q.x, y: p.y }, q, Point { x: p.x, y: q.y }];
    if !attrs.contains_key("rot") {
        return Ok(points);
    }
    let (mirror, angle) = rot(attrs)?;
    if mirror {
        return Err(crate::invalid("unmeasured mirrored rectangle rotation"));
    }
    let center = Point {
        x: (p.x + q.x) / 2.0,
        y: (p.y + q.y) / 2.0,
    };
    Ok(points.map(|point| {
        transform(
            Point {
                x: point.x - center.x,
                y: point.y - center.y,
            },
            center,
            angle,
            false,
        )
    }))
}
