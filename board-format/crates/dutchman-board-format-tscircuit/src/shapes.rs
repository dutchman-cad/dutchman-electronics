//! The edge of every pad shape, as closed contours around the pad's own middle.
use super::SAME_POINT;
use dutchman_board_model::*;
use std::collections::BTreeSet;

/// The pad's one plated through hole, when it lies off the pad's middle.
fn hole_off_middle(pad: &Pad) -> Option<Point> {
    let [drill] = pad.drills.as_slice() else {
        return None;
    };
    let plated = drill.plating == Plating::Plated
        && drill.span == DrillSpan::Through
        && drill.backdrill.is_none();
    (plated && drill.offset != Point::default()).then_some(drill.offset)
}

/// Where the element of a pad goes, in the footprint: the pad's position, or its plated through
/// hole when that lies off it.
pub(super) fn middle(pad: &Pad) -> Point {
    let Some(by) = hole_off_middle(pad) else {
        return pad.position;
    };
    let (sn, cs) = (pad.rotation % 360.0).to_radians().sin_cos();
    Point::new(
        pad.position.x + by.x * cs - by.y * sn,
        pad.position.y + by.x * sn + by.y * cs,
    )
}

/// `pad` with its position on its one plated through hole, when that lies off it: every shape
/// moves back by as much, so the board is the same. `None` for any other pad.
pub(super) fn on_hole(pad: &Pad) -> Option<Pad> {
    let by = hole_off_middle(pad)?;
    let mut moved = pad.clone();
    moved.position = middle(pad);
    for drill in &mut moved.drills {
        drill.offset = Point::default();
    }
    for drawn in moved.padstack.layers.values_mut() {
        if let LayerShape::Shape { offset, .. } = drawn {
            *offset = Point::new(offset.x - by.x, offset.y - by.y);
        }
    }
    Some(moved)
}

/// `pad` with the copper that is offset or turned drawn about its own middle, as custom shapes
/// of the same copper. `None` when no copper needs it, so the writers that place a shape at the
/// middle of the pad can take `pad` as it is. A curve we cannot move leaves its layer unchanged.
pub(super) fn centered(pad: &Pad, is_copper: impl Fn(&str) -> bool) -> Option<Pad> {
    let mut changed = None;
    for (id, drawn) in &pad.padstack.layers {
        let LayerShape::Shape {
            shape,
            offset,
            rotation,
        } = drawn
        else {
            continue;
        };
        if (*offset == Point::default() && *rotation == 0.0) || !is_copper(id) {
            continue;
        }
        let shape = if *offset == Point::default() && matches!(shape, Shape::Circle { .. }) {
            shape.clone()
        } else if let Some(moved) = moved(shape, *offset, *rotation) {
            moved
        } else {
            continue;
        };
        let out = changed.get_or_insert_with(|| pad.clone());
        out.padstack.layers.insert(
            id.clone(),
            LayerShape::Shape {
                shape,
                offset: Point::default(),
                rotation: 0.0,
            },
        );
    }
    changed
}

/// The same copper as a custom shape, turned by `rotation` and then moved by `offset`.
fn moved(shape: &Shape, offset: Point, rotation: f64) -> Option<Shape> {
    let operations = match shape {
        Shape::Custom { operations } => operations.clone(),
        shape => paths(shape)
            .into_iter()
            .map(|outer| CustomOperation {
                op: ShapeOp::Union,
                region: Region {
                    outer,
                    holes: Vec::new(),
                    fill_rule: None,
                },
            })
            .collect(),
    };
    let (sn, cs) = (rotation % 360.0).to_radians().sin_cos();
    let at = |p: Point| {
        Point::new(
            p.x * cs - p.y * sn + offset.x,
            p.x * sn + p.y * cs + offset.y,
        )
    };
    let curve = |used: &mut CurveUse| {
        used.curve = match &used.curve {
            Curve::Line { start, end } => Curve::Line {
                start: at(*start),
                end: at(*end),
            },
            Curve::Circle { center, radius } => Curve::Circle {
                center: at(*center),
                radius: *radius,
            },
            Curve::Arc {
                center,
                radius,
                start_angle,
                sweep,
            } => Curve::Arc {
                center: at(*center),
                radius: *radius,
                start_angle: start_angle + rotation,
                sweep: *sweep,
            },
            _ => return None,
        };
        Some(())
    };
    let mut operations = operations;
    for operation in &mut operations {
        let region = &mut operation.region;
        let holes = region.holes.iter_mut().flatten();
        region.outer.iter_mut().chain(holes).try_for_each(curve)?;
    }
    Some(Shape::Custom { operations })
}

/// How far the chords of [`sampled`] may lie from a circular arc, millimeters. We use them to find
/// out what lies near a pad, never as output.
pub(super) const ROUGH: f64 = 0.005;

fn line(start: Point, end: Point) -> CurveUse {
    CurveUse::new(Curve::Line { start, end })
}

/// A rectangle with these corners rounded, or cut straight, `size` from where the sides meet.
fn rectangle(
    (width, height): (f64, f64),
    size: f64,
    round: bool,
    corners: Option<&BTreeSet<Corner>>,
) -> Path {
    let (x, y) = (width / 2.0, height / 2.0);
    // Counterclockwise: each corner, the way of the side that ends there, and the angle where its
    // arc starts.
    let turns = [
        (Corner::BottomRight, Point::new(x, -y), (1.0, 0.0), 270.0),
        (Corner::TopRight, Point::new(x, y), (0.0, 1.0), 0.0),
        (Corner::TopLeft, Point::new(-x, y), (-1.0, 0.0), 90.0),
        (Corner::BottomLeft, Point::new(-x, -y), (0.0, -1.0), 180.0),
    ];
    let pieces = turns.map(|(corner, at, (dx, dy), start_angle)| {
        let cut = corners.is_none_or(|c| c.contains(&corner));
        let size = if cut { size } else { 0.0 };
        // The next side goes a quarter turn to the left.
        let entry = Point::new(at.x - dx * size, at.y - dy * size);
        let exit = Point::new(at.x - dy * size, at.y + dx * size);
        let center = Point::new(entry.x - dy * size, entry.y + dx * size);
        (entry, exit, center, size, start_angle)
    });
    let mut path = Path::new();
    let mut from = pieces.last().map(|piece| piece.1);
    for (entry, exit, center, size, start_angle) in pieces {
        if let Some(from) = from.filter(|p| p.distance(entry) > SAME_POINT) {
            path.push(line(from, entry));
        }
        if size > SAME_POINT {
            path.push(if round {
                CurveUse::new(Curve::Arc {
                    center,
                    radius: size,
                    start_angle,
                    sweep: 90.0,
                })
            } else {
                line(entry, exit)
            });
        }
        from = Some(exit);
    }
    path
}

fn joined(points: &[Point]) -> Path {
    let ends = points.iter().cycle().skip(1);
    points.iter().zip(ends).map(|(a, b)| line(*a, *b)).collect()
}

/// The contours whose areas together are the shape. For a custom shape these are the outer
/// contours of what it adds, so they may cover more than the shape does.
pub(super) fn paths(shape: &Shape) -> Vec<Path> {
    match shape {
        Shape::Circle { diameter } => vec![vec![CurveUse::new(Curve::Circle {
            center: Point::default(),
            radius: diameter / 2.0,
        })]],
        Shape::Oval { width, height } => {
            let radius = width.min(*height) / 2.0;
            vec![rectangle((*width, *height), radius, true, None)]
        }
        Shape::Rectangle { width, height } => {
            vec![rectangle((*width, *height), 0.0, false, None)]
        }
        Shape::RoundedRectangle {
            width,
            height,
            corner_radius,
            corner_radius_ratio,
            corners,
        } => {
            let shorter = width.min(*height);
            let radius = corner_radius
                .or_else(|| corner_radius_ratio.map(|r| r * shorter))
                .unwrap_or(0.0);
            let radius = radius.min(shorter / 2.0);
            let size = (*width, *height);
            vec![rectangle(size, radius, true, corners.as_ref())]
        }
        Shape::ChamferedRectangle {
            width,
            height,
            chamfer,
            corners,
        } => vec![rectangle(
            (*width, *height),
            *chamfer,
            false,
            corners.as_ref(),
        )],
        Shape::Trapezoid {
            width,
            top_width,
            height,
        } => {
            let (low, high, y) = (width / 2.0, top_width / 2.0, height / 2.0);
            vec![joined(&[
                Point::new(-low, -y),
                Point::new(low, -y),
                Point::new(high, y),
                Point::new(-high, y),
            ])]
        }
        Shape::Polygon { points } => vec![joined(points)],
        Shape::Custom { operations } => operations
            .iter()
            .filter(|o| o.op == ShapeOp::Union)
            .map(|o| o.region.outer.clone())
            .collect(),
    }
}

/// Into how many pieces we cut a curve to find out what lies near it.
pub(super) fn chords(curve: &Curve) -> usize {
    chords_within(curve, ROUGH, 256)
}

/// The pieces for chords that lie within `error` of the curve, but never more than `most`.
pub(super) fn chords_within(curve: &Curve, error: f64, most: usize) -> usize {
    let (radius, turn) = match curve {
        Curve::Line { .. } => return 1,
        Curve::Circle { radius, .. } => (*radius, 360.0),
        Curve::Arc { radius, sweep, .. } => (*radius, sweep.abs()),
        _ => return 32,
    };
    let step = 2.0 * (1.0 - error / radius).clamp(-1.0, 1.0).acos();
    (turn.to_radians() / step).ceil().clamp(4.0, most as f64) as usize
}

/// The contours of a shape as corners, close enough to find out what lies near them.
pub(super) fn sampled(shape: &Shape) -> Vec<Vec<Point>> {
    corners_of(shape, chords)
}

/// [`sampled`] with chords within `error` of each arc, for a test against a small tolerance.
pub(super) fn sampled_within(shape: &Shape, error: f64) -> Vec<Vec<Point>> {
    corners_of(shape, |curve| chords_within(curve, error, 1024))
}

fn corners_of(shape: &Shape, pieces: impl Fn(&Curve) -> usize) -> Vec<Vec<Point>> {
    let corners = |path: Path| {
        let mut points = Vec::new();
        for piece in &path {
            let mut part = piece.sample(pieces(&piece.curve));
            // The next piece starts where this one ends.
            part.pop();
            points.extend(part);
        }
        points
    };
    paths(shape).into_iter().map(corners).collect()
}
