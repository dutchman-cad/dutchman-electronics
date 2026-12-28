//! Silkscreen: the `features` file of each `SILK_SCREEN` layer, as lines, arcs, rings, pads and
//! surfaces drawn on the layer, the way the IPC-2581 reader gives the same board. Text is not a
//! record of its own in our exports: its letters are already stroked into line records that
//! carry a `.string` attribute. See docs/odbpp/format-notes.md.
use super::*;
use crate::copper::{self, Shape};
use board_model::{Contour, Graphic, Layer, LayerKind, PadShape, Point, Segment};

/// The most strokes of text named in a note.
const SHOWN_TEXTS: usize = 5;
/// The most characters of one text shown in a note.
const SHOWN_CHARS: usize = 32;

/// The side a silkscreen layer is on: above the first copper layer is the top, below the last
/// the bottom (the matrix has no side field). Needs two copper layers, as copper does.
pub(super) fn side_of(job: &Job, layer: &MatrixLayer) -> Option<Side> {
    let signals = job.signals();
    if signals.len() < 2 {
        return None;
    }
    let first = signals.first()?.row;
    let last = signals.last()?.row;
    if layer.row < first {
        Some(Side::Top)
    } else if layer.row > last {
        Some(Side::Bottom)
    } else {
        None
    }
}

/// The silkscreen layers of the matrix, in row order.
pub(super) fn layers(job: &Job) -> impl Iterator<Item = &MatrixLayer> {
    job.matrix
        .layers
        .iter()
        .filter(|l| l.kind == "SILK_SCREEN" && l.context == "BOARD")
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// A closed round, rectangular or oval outline at `at`, turned counter-clockwise by `turn` degrees:
/// four corner arcs joined by lines (an arc of radius 0 is left out), as the IPC-2581 reader
/// builds a pad.
fn outline(shape: PadShape, width: f64, height: f64, at: Point, turn: f64) -> Contour {
    let r = match shape {
        PadShape::Round | PadShape::Oval => width.min(height) / 2.0,
        _ => 0.0,
    };
    let (sin, cos) = turn.to_radians().sin_cos();
    let place = |x: f64, y: f64| Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    };
    let (hx, hy) = (width / 2.0, height / 2.0);
    let corners = [
        (hx - r, hy - r, 0.0),
        (-hx + r, hy - r, 90.0),
        (-hx + r, -hy + r, 180.0),
        (hx - r, -hy + r, 270.0),
    ];
    let mut segments = Vec::new();
    for (k, (cx, cy, start)) in corners.iter().enumerate() {
        if r > 0.0 {
            segments.push(Segment::Arc {
                center: place(*cx, *cy),
                radius: r,
                start_deg: start + turn,
                end_deg: start + turn + 90.0,
                clockwise: false,
            });
        }
        // The side after this corner leaves in the direction its arc ended in.
        let (s, c) = (start + 90.0).to_radians().sin_cos();
        let next = corners.get((k + 1) % 4).copied().unwrap_or((*cx, *cy, 0.0));
        let from = place(cx + r * c, cy + r * s);
        let to = place(next.0 + r * c, next.1 + r * s);
        if (from.x - to.x).hypot(from.y - to.y) > 1e-9 {
            segments.push(Segment::Line { from, to });
        }
    }
    Contour { segments }
}

fn contour(points: &[Point]) -> Contour {
    Contour {
        segments: points
            .windows(2)
            .filter_map(|w| w.first().zip(w.get(1)))
            .map(|(a, b)| Segment::Line { from: *a, to: *b })
            .collect(),
    }
}

/// What reading the silkscreen layers left out, over all layers.
#[derive(Default)]
struct Left {
    lost: BTreeMap<&'static str, usize>,
    symbols: BTreeSet<String>,
    /// Strokes that belong to a text, and the texts' strings (bounded).
    strokes: usize,
    texts: BTreeSet<String>,
    unsided: usize,
    /// Layers without a features file.
    missing: usize,
}

/// Reads the silkscreen of every silkscreen layer into `board`: a layer each, then its graphics.
/// Returns the notes for what was left out.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
) -> Result<Vec<Note>, ReadError> {
    let mut left = Left::default();
    let mut indexes: Vec<(usize, Option<Side>)> = Vec::new();
    // Each part's designator and whether it is on top, so that a stroke of text finds its part
    // without a walk over all parts.
    let parts: BTreeSet<(&str, bool)> = board
        .components
        .iter()
        .map(|c| (c.designator.as_str(), c.side == Side::Top))
        .collect();
    let mut names = Budget::new(
        MAX_PART_NAME_BYTES,
        "the silkscreen repeats too many bytes of part names",
    );
    for matrix_layer in layers(job) {
        let side = side_of(job, matrix_layer);
        let bytes = match layer_path(step, &matrix_layer.name, "features") {
            Some(path) => tree.file(&path, MAX_FEATURE_BYTES)?,
            None => None,
        };
        let Some(bytes) = bytes else {
            left.missing = left.missing.saturating_add(1);
            continue;
        };
        let parsed =
            copper::parse_as(&bytes, job.info.units, true, false).map_err(|e| match e {
                ReadError::Invalid(s) => bad(format!("{}: {s}", matrix_layer.name)),
                other => other,
            })?;
        // The records hold copies of all they need from the file.
        drop(bytes);
        let index = board.layers.len();
        board.layers.push(Layer {
            name: matrix_layer.name.clone(),
            kind: LayerKind::Silkscreen,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: Some(parsed.counts),
        });
        indexes.push((index, side));
        if side.is_none() {
            left.unsided = left.unsided.saturating_add(1);
        }
        for (record, shape) in &parsed.found {
            let mut owner = None;
            if let Some(text) = parsed.text_of.get(record) {
                left.strokes = left.strokes.saturating_add(1);
                let string = parsed.strings.get(text).map_or("?", String::as_str);
                if left.texts.len() < MAX_SHOWN_SET {
                    left.texts
                        .insert(string.chars().take(SHOWN_CHARS).collect());
                }
                // A text that spells the designator of a part on this side is that part's.
                if side.is_some_and(|s| parts.contains(&(string, s == Side::Top))) {
                    owner = Some(names.copy(string)?);
                }
            }
            board.graphics.push(graphic(index, shape, owner));
        }
        for (why, n) in parsed.lost {
            let e = left.lost.entry(why).or_default();
            *e = e.saturating_add(n);
        }
        left.symbols.extend(parsed.symbols);
    }
    // The top and bottom silkscreen are each other's pair, as in the IPC-2581 reader.
    let top = indexes
        .iter()
        .find(|(_, s)| *s == Some(Side::Top))
        .map(|(i, _)| *i);
    let bottom = indexes
        .iter()
        .find(|(_, s)| *s == Some(Side::Bottom))
        .map(|(i, _)| *i);
    if let (Some(t), Some(b)) = (top, bottom) {
        if let Some(l) = board.layers.get_mut(t) {
            l.pair = Some(b);
        }
        if let Some(l) = board.layers.get_mut(b) {
            l.pair = Some(t);
        }
    }
    Ok(notes(left))
}

/// A cap on how many distinct texts we keep for a note.
const MAX_SHOWN_SET: usize = 1024;

pub(super) fn graphic(layer: usize, shape: &Shape, owner: Option<String>) -> Graphic {
    match shape {
        Shape::Track { from, to, width } => Graphic::Line {
            layer,
            from: *from,
            to: *to,
            width: *width,
            owner,
        },
        Shape::Arc {
            from,
            to,
            center,
            width,
        } => {
            // The record runs clockwise from its start; our arcs run counter-clockwise.
            let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
            Graphic::Arc {
                layer,
                center: *center,
                radius: (from.x - center.x).hypot(from.y - center.y),
                start_deg: angle(*to),
                end_deg: angle(*from),
                width: *width,
                owner,
            }
        }
        Shape::Pad {
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
        } => Graphic::Area {
            layer,
            contour: outline(*shape, *size_x, *size_y, *at, *rotation_deg),
            holes: Vec::new(),
            owner,
        },
        // A ring is a circle of the mean diameter, drawn with the ring's thickness, as the
        // IPC-2581 reader gives a circle outline.
        Shape::Ring { at, outer, inner } => Graphic::Path {
            layer,
            contour: outline(
                PadShape::Round,
                (outer + inner) / 2.0,
                (outer + inner) / 2.0,
                *at,
                0.0,
            ),
            width: (outer - inner) / 2.0,
            owner,
        },
        Shape::Outline { points, .. } => Graphic::Area {
            layer,
            contour: contour(points),
            holes: Vec::new(),
            owner,
        },
        Shape::Region { outer, holes } => Graphic::Area {
            layer,
            contour: contour(outer),
            holes: holes.iter().map(|h| contour(h)).collect(),
            owner,
        },
    }
}

fn notes(left: Left) -> Vec<Note> {
    let mut out = Vec::new();
    if left.strokes > 0 {
        let texts: Vec<&str> = left
            .texts
            .iter()
            .take(SHOWN_TEXTS)
            .map(String::as_str)
            .collect();
        out.push(note(
            Severity::Dropped,
            format!(
                "ODB++: {} silkscreen stroke(s) spell text ({}); they are kept as strokes, and \
                 the text's font, height, and anchor are omitted",
                left.strokes,
                texts.join(", ")
            ),
        ));
    }
    for (why, n) in left.lost {
        let shown = if why == copper::SYMBOL && !left.symbols.is_empty() {
            let list: Vec<&str> = left
                .symbols
                .iter()
                .take(SHOWN_TEXTS)
                .map(String::as_str)
                .collect();
            format!(" ({})", list.join(", "))
        } else {
            String::new()
        };
        out.push(note(
            Severity::Dropped,
            format!("ODB++: {n} silkscreen record(s) are omitted: {why}{shown}"),
        ));
    }
    if left.missing > 0 {
        out.push(note(
            Severity::Dropped,
            format!(
                "ODB++: {} silkscreen layer(s) have no features file that we \
                 read; any printing on them is omitted",
                left.missing
            ),
        ));
    }
    if left.unsided > 0 {
        out.push(note(
            Severity::Warning,
            format!(
                "ODB++: {} silkscreen layer(s) lie between copper layers or the job has fewer \
                 than two, so they have no side and are not placed on a face",
                left.unsided
            ),
        ));
    }
    out
}

#[cfg(test)]
mod tests;
