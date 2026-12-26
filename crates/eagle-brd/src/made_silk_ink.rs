//! Narrow checks after the sorted boxes: an enclosing ring alone does not cover a part.
use super::*;

fn tick(work: &mut usize, limit: usize) -> Option<()> {
    *work = work.saturating_add(1);
    (*work <= limit).then_some(())
}
fn contains(b: Bounds, p: Point) -> bool {
    p.x >= b.min.x && p.x <= b.max.x && p.y >= b.min.y && p.y <= b.max.y
}
fn arc_has(segment: &Segment, angle: f64) -> bool {
    let Segment::Arc {
        start_deg,
        clockwise,
        ..
    } = *segment
    else {
        return false;
    };
    let along = if clockwise {
        start_deg - angle
    } else {
        angle - start_deg
    };
    along.rem_euclid(360.0) <= segment.sweep_deg().unwrap_or(360.0).abs() + 1e-9
}
fn boundary(segment: &Segment, b: Bounds) -> bool {
    if !segment_bounds(segment).overlaps(b) {
        return false;
    }
    match *segment {
        Segment::Line { from, to } => {
            if contains(b, from) || contains(b, to) {
                return true;
            }
            let dx = to.x - from.x;
            let dy = to.y - from.y;
            for x in [b.min.x, b.max.x] {
                if dx != 0.0 {
                    let t = (x - from.x) / dx;
                    let y = from.y + t * dy;
                    if (0.0..=1.0).contains(&t) && y >= b.min.y && y <= b.max.y {
                        return true;
                    }
                }
            }
            for y in [b.min.y, b.max.y] {
                if dy != 0.0 {
                    let t = (y - from.y) / dy;
                    let x = from.x + t * dx;
                    if (0.0..=1.0).contains(&t) && x >= b.min.x && x <= b.max.x {
                        return true;
                    }
                }
            }
            false
        }
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => {
            let at = |angle: f64| Point {
                x: center.x + radius * angle.to_radians().cos(),
                y: center.y + radius * angle.to_radians().sin(),
            };
            if contains(b, at(start_deg)) || contains(b, at(end_deg)) {
                return true;
            }
            for x in [b.min.x, b.max.x] {
                let q = (x - center.x) / radius;
                if q.abs() <= 1.0 {
                    let angle = q.acos().to_degrees();
                    for a in [angle, -angle] {
                        let y = at(a).y;
                        if y >= b.min.y && y <= b.max.y && arc_has(segment, a) {
                            return true;
                        }
                    }
                }
            }
            for y in [b.min.y, b.max.y] {
                let q = (y - center.y) / radius;
                if q.abs() <= 1.0 {
                    let angle = q.asin().to_degrees();
                    for a in [angle, 180.0 - angle] {
                        let x = at(a).x;
                        if x >= b.min.x && x <= b.max.x && arc_has(segment, a) {
                            return true;
                        }
                    }
                }
            }
            false
        }
    }
}
fn inside(contour: &Contour, p: Point, work: &mut usize, limit: usize) -> Option<bool> {
    let mut crossings = 0usize;
    for segment in &contour.segments {
        tick(work, limit)?;
        match *segment {
            Segment::Line { from: a, to: b } => {
                if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
                {
                    crossings = crossings.saturating_add(1);
                }
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                clockwise,
                ..
            } => {
                let q = (p.y - center.y) / radius;
                if q.abs() >= 1.0 {
                    continue;
                }
                let angle = q.asin().to_degrees();
                for a in [angle, 180.0 - angle] {
                    let along = if clockwise {
                        start_deg - a
                    } else {
                        a - start_deg
                    };
                    if along.rem_euclid(360.0) < segment.sweep_deg().unwrap_or(360.0).abs()
                        && center.x + radius * a.to_radians().cos() > p.x
                    {
                        crossings = crossings.saturating_add(1);
                    }
                }
            }
        }
    }
    Some(crossings % 2 == 1)
}
pub(super) fn overlaps(
    g: &Graphic,
    bounds: Bounds,
    work: &mut usize,
    limit: usize,
) -> Option<bool> {
    match g {
        Graphic::Line {
            from, to, width, ..
        } => {
            tick(work, limit)?;
            Some(boundary(
                &Segment::Line {
                    from: *from,
                    to: *to,
                },
                bounds.expand(*width / 2.0),
            ))
        }
        Graphic::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => {
            tick(work, limit)?;
            Some(boundary(
                &Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                },
                bounds.expand(*width / 2.0),
            ))
        }
        Graphic::Path { contour, width, .. } => {
            for segment in &contour.segments {
                tick(work, limit)?;
                if boundary(segment, bounds.expand(*width / 2.0)) {
                    return Some(true);
                }
            }
            Some(false)
        }
        Graphic::Area { contour, holes, .. } => {
            for outline in std::iter::once(contour).chain(holes) {
                for segment in &outline.segments {
                    tick(work, limit)?;
                    if boundary(segment, bounds) {
                        return Some(true);
                    }
                }
            }
            if !inside(contour, bounds.min, work, limit)? {
                return Some(false);
            }
            for hole in holes {
                if inside(hole, bounds.min, work, limit)? {
                    return Some(false);
                }
            }
            Some(true)
        }
    }
}
