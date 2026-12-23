//! The strokes of a dimension, from its saved points and styles. KiCad 10.0.9 plots these for a
//! board of ours (`k10-dimension-arrows`): arrowheads with two wings at 27.5 degrees to the
//! line, each `arrow_length` long, a tail of twice that length behind an inward arrow, and for a
//! radius a cross at the center instead of a line from it. The line from a leader's or a radius
//! dimension's end to its text, and the frame around that text, follow the text's extent in
//! KiCad's font and are left out.

use crate::sexpr::{Node, MAX_COORDINATE, MAX_SIZE};
use board_model::{Dimension, DimensionFormat, DimensionKind, Point as BoardPoint};

type Point = (f64, f64);
type Line = (Point, Point, f64);

/// The angle between an arrowhead wing and its line.
const WING_DEG: f64 = 27.5;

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

/// The two wings of an arrowhead at `tip` that opens toward `toward`, a unit vector; an inward
/// arrow has a tail behind its wings too.
fn arrow(lines: &mut Vec<Line>, tip: Point, toward: Point, length: f64, width: f64, tail: bool) {
    if length <= 0.0 {
        return;
    }
    let (sin, cos) = WING_DEG.to_radians().sin_cos();
    for turn in [sin, -sin] {
        let wing = (
            toward.0 * cos - toward.1 * turn,
            toward.0 * turn + toward.1 * cos,
        );
        lines.push((tip, add(tip, wing, length), width));
    }
    if tail {
        lines.push((tip, add(tip, toward, 2.0 * length), width));
    }
}

/// Returns no strokes for unknown kinds, unsupported orientation, or invalid numbers.
/// The output is bounded to nine strokes per dimension.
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
    let head = size(style, "arrow_length")?;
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
            let span = (q.0 - p.0).hypot(q.1 - p.1);
            if span >= 1e-9 {
                let along = ((q.0 - p.0) / span, (q.1 - p.1) / span);
                let inward =
                    style.child("arrow_direction").and_then(|d| d.str_at(0)) == Some("inward");
                let sign = if inward { -1.0 } else { 1.0 };
                let from_p = (sign * along.0, sign * along.1);
                arrow(&mut lines, p, from_p, head, width, inward);
                arrow(&mut lines, q, (-from_p.0, -from_p.1), head, width, inward);
            }
        }
        "radial" => {
            let leader = size(node, "leader_length")?;
            lines.push((add(a, (1.0, 0.0), -head), add(a, (1.0, 0.0), head), width));
            lines.push((add(a, (0.0, 1.0), -head), add(a, (0.0, 1.0), head), width));
            lines.push((b, add(b, u, leader), width));
            arrow(&mut lines, b, u, head, width, false);
        }
        "leader" => {
            let tip = add(a, u, offset);
            lines.push((tip, b, width));
            arrow(&mut lines, tip, u, head, width, false);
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

/// The longest prefix, suffix, or override value that is kept.
const MAX_WORDS: usize = 1_000;

fn words(n: &Node, key: &str) -> Option<String> {
    n.child(key)?
        .str_at(0)
        .filter(|s| s.len() <= MAX_WORDS)
        .map(str::to_string)
}

fn code(n: &Node, key: &str) -> Option<u8> {
    let v = n.child(key)?.num(0)?;
    (v.fract() == 0.0 && (0.0..=255.0).contains(&v)).then_some(v as u8)
}

fn set(n: &Node, key: &str) -> bool {
    n.is_yes(key) || n.has_flag(key)
}

fn format(n: &Node) -> Option<DimensionFormat> {
    Some(DimensionFormat {
        prefix: words(n, "prefix").unwrap_or_default(),
        suffix: words(n, "suffix").unwrap_or_default(),
        units: code(n, "units")?,
        units_format: code(n, "units_format")?,
        precision: code(n, "precision")?,
        suppress_zeroes: set(n, "suppress_zeroes"),
        override_value: match n.child("override_value") {
            Some(_) => Some(words(n, "override_value")?),
            None => None,
        },
    })
}

/// What a dimension that [`lines`] draws says, apart from its layer, strokes, and text; `None`
/// when something that KiCad would need to compute it again is missing. `place` turns a point of
/// the file into the board's.
pub(crate) fn record(node: &Node, place: impl Fn(f64, f64) -> BoardPoint) -> Option<Dimension> {
    let kind = match node.child("type")?.str_at(0)? {
        "aligned" => DimensionKind::Aligned,
        "orthogonal" => DimensionKind::Orthogonal,
        "leader" => DimensionKind::Leader,
        "center" => DimensionKind::Center,
        "radial" => DimensionKind::Radial,
        _ => return None,
    };
    let mut points = node.child("pts")?.children("xy");
    let a = points.next()?.pair()?;
    let b = points.next()?.pair()?;
    let style = node.child("style")?;
    let format = match node.child("format") {
        Some(n) => Some(format(n)?),
        None if kind == DimensionKind::Center => None,
        None => return None,
    };
    let across = matches!(kind, DimensionKind::Aligned | DimensionKind::Orthogonal);
    Some(Dimension {
        kind,
        layer: 0,
        from: place(a.0, a.1),
        to: place(b.0, b.1),
        height: if across {
            node.child("height")?.num(0)?
        } else {
            0.0
        },
        vertical: kind == DimensionKind::Orthogonal && node.child("orientation")?.num(0)? == 1.0,
        leader_length: if kind == DimensionKind::Radial {
            size(node, "leader_length")?
        } else {
            0.0
        },
        line_width: size(style, "thickness")?,
        arrow_length: size(style, "arrow_length")?,
        arrows_inward: style.child("arrow_direction").and_then(|d| d.str_at(0)) == Some("inward"),
        extension_offset: size(style, "extension_offset")?,
        extension_height: if across {
            size(style, "extension_height")?
        } else {
            0.0
        },
        keep_text_aligned: set(style, "keep_text_aligned"),
        text_position_mode: code(style, "text_position_mode").unwrap_or(0),
        text_frame: code(style, "text_frame").unwrap_or(0),
        format,
        graphics: Vec::new(),
        text: None,
    })
}
