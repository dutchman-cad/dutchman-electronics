//! Reference strokes derived from k10-dims-tables' saved points and styles.
//! Arrowhead wings are omitted with a note: the CC0 board does not record
//! their default angle. We retain the shaft endpoints at the arrow tips.

use crate::sexpr::{Node, MAX_COORDINATE, MAX_SIZE};

type Point = (f64, f64);
type Line = (Point, Point, f64);

fn add(a: Point, b: Point, scale: f64) -> Point {
    (a.0 + scale * b.0, a.1 + scale * b.1)
}

fn size(n: &Node, key: &str) -> Option<f64> {
    n.child(key)?
        .num(0)
        .filter(|v| (0.0..=MAX_SIZE).contains(v))
}

/// The lines a dimension of KiCad 4 or 5 saved: its extension lines, its crossbar, and its
/// arrowheads, each drawn with the dimension's width. KiCad 10.0.9 plots exactly these for our
/// hand-written `k5-text`. `None` when one is missing or unreadable.
pub(crate) fn saved_lines(node: &Node) -> Option<Vec<Line>> {
    let width = size(node, "width")?;
    [
        "feature1", "feature2", "crossbar", "arrow1a", "arrow1b", "arrow2a", "arrow2b",
    ]
    .iter()
    .map(|name| {
        let mut points = node.child(name)?.child("pts")?.children("xy");
        let a = points.next()?.pair()?;
        let b = points.next()?.pair()?;
        [a.0, a.1, b.0, b.1]
            .iter()
            .all(|v| v.abs() <= MAX_COORDINATE)
            .then_some((a, b, width))
    })
    .collect()
}

/// Returns no strokes for unknown kinds, unsupported orientation, or invalid numbers.
/// The output is bounded to three strokes per dimension.
pub(crate) fn lines(node: &Node) -> Option<Vec<Line>> {
    let kind = node.child("type")?.str_at(0)?;
    let pts = node.child("pts")?;
    let mut points = pts.children("xy");
    let a = points.next()?.pair()?;
    let b = points.next()?.pair()?;
    if points.next().is_some() {
        return None;
    }
    let delta = (b.0 - a.0, b.1 - a.1);
    let length = delta.0.hypot(delta.1);
    if length < 1e-9 {
        return None;
    }
    let u = (delta.0 / length, delta.1 / length);
    let n = (-u.1, u.0);
    let style = node.child("style")?;
    let width = size(style, "thickness")?;
    size(style, "arrow_length")?;
    let offset = size(style, "extension_offset")?;
    let mut lines = Vec::new();
    match kind {
        "aligned" | "orthogonal" => {
            let height = node.child("height")?.num(0)?;
            if height.abs() > MAX_SIZE {
                return None;
            }
            let extension = size(style, "extension_height")?;
            let (p, q, normal) = if kind == "aligned" {
                (add(a, n, height), add(b, n, height), n)
            } else {
                match node.child("orientation")?.num(0)? {
                    0.0 => ((a.0, a.1 + height), (b.0, a.1 + height), (0.0, 1.0)),
                    1.0 => ((a.0 + height, a.1), (a.0 + height, b.1), (1.0, 0.0)),
                    _ => return None,
                }
            };
            for (start, end) in [(a, p), (b, q)] {
                let sign = ((end.0 - start.0) * normal.0 + (end.1 - start.1) * normal.1).signum();
                lines.push((
                    add(start, normal, sign * offset),
                    add(end, normal, sign * extension),
                    width,
                ));
            }
            lines.push((p, q, width));
        }
        "radial" => {
            let leader = size(node, "leader_length")?;
            lines.push((a, b, width));
            lines.push((b, add(b, u, leader), width));
        }
        "leader" => {
            lines.push((add(a, u, offset), b, width));
        }
        "center" => {
            lines.push((add(a, delta, -1.0), b, width));
            let perpendicular = (-delta.1, delta.0);
            lines.push((
                add(a, perpendicular, -1.0),
                add(a, perpendicular, 1.0),
                width,
            ));
        }
        _ => return None,
    }
    lines
        .iter()
        .all(|(a, b, _)| {
            [a.0, a.1, b.0, b.1]
                .iter()
                .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
        })
        .then_some(lines)
}
