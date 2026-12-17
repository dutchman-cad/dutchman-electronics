//! The board outline: lines, arcs and circles on the outline layer, chained into closed
//! contours.
//!
//! Object layouts, as observed in the test boards (`~` separates fields):
//! - `TRACK~width~layer~net~x y x y ...~id~locked`: a chain of lines through the points.
//! - `ARC~width~layer~net~M x y A rx ry rotation large sweep x y~helper~id~locked`: a circular
//!   arc from the first point to the second; `large` and `sweep` are 0 or 1.
//! - `CIRCLE~cx~cy~r~width~layer~id~locked`.
//!
//! The file's Y points down. We flip it, and a `sweep` of 1 is then a clockwise arc: in
//! `scsi` and `hitbox` the corner arcs of a rounded outline have sweep 0 on one board and 1 on
//! the other, and each joins the straight edges around it only with that direction.

use crate::{number, MM_PER_UNIT};
use board_model::{Contour, Note, Point, ReadError, Segment, Severity};
use serde_json::Value;
use std::collections::BTreeMap;

/// Two ends closer than this (mm) are the same point.
const SAME_POINT: f64 = 1e-6;
/// Two ends this close (mm) or closer belong together: boards whose lines and arcs were drawn
/// by hand miss each other by up to 0.03 mm (`scsi`). A line bridges the gap.
const JOIN_WITHIN: f64 = 0.05;
/// The most outline pieces we chain; the chaining compares pieces pairwise.
const MAX_PIECES: usize = 20_000;

/// Where the file's origin is.
#[derive(Clone, Copy)]
pub struct Frame {
    pub ox: f64,
    pub oy: f64,
}

impl Frame {
    fn point(self, x: f64, y: f64) -> Point {
        Point {
            x: (x - self.ox) * MM_PER_UNIT,
            y: -(y - self.oy) * MM_PER_UNIT,
        }
    }
}

/// One line or arc with the points it joins, in drawing order.
#[derive(Clone)]
pub struct Piece {
    segment: Segment,
    from: Point,
    to: Point,
}

impl Piece {
    fn reversed(&self) -> Piece {
        let segment = match &self.segment {
            Segment::Line { from, to } => Segment::Line {
                from: *to,
                to: *from,
            },
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => Segment::Arc {
                center: *center,
                radius: *radius,
                start_deg: *end_deg,
                end_deg: *start_deg,
                clockwise: !clockwise,
            },
        };
        Piece {
            segment,
            from: self.to,
            to: self.from,
        }
    }
}

/// What [`collect`] found.
#[derive(Default)]
pub struct Found {
    pub pieces: Vec<Piece>,
    pub circles: Vec<Contour>,
    /// Outline objects that could not be read.
    pub unreadable: usize,
    /// Objects of other kinds on the outline layer, by the file's kind name.
    pub other_on_outline: BTreeMap<String, usize>,
    /// Everything else in the file, by kind name.
    pub skipped: BTreeMap<String, usize>,
}

/// Sorts the file's shapes into outline pieces and counts of everything else.
pub fn collect(shapes: &[Value], layer: &str, frame: Frame) -> Result<Found, ReadError> {
    let mut found = Found::default();
    for shape in shapes.iter().filter_map(Value::as_str) {
        let fields: Vec<&str> = shape.split('~').collect();
        let kind = fields.first().copied().unwrap_or("");
        let field = |i: usize| fields.get(i).copied().unwrap_or("");
        // The layer field sits at a fixed place in each kind we read or can place.
        let on_layer = match kind {
            "TRACK" | "ARC" => field(2) == layer,
            "CIRCLE" | "RECT" => field(5) == layer,
            _ => false,
        };
        if !on_layer {
            *found.skipped.entry(kind.to_string()).or_default() += 1;
            continue;
        }
        match kind {
            "TRACK" => {
                let values: Vec<Option<f64>> = field(4)
                    .split_whitespace()
                    .map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()))
                    .collect();
                let points: Option<Vec<Point>> = values
                    .chunks(2)
                    .map(|pair| match pair {
                        [Some(x), Some(y)] => Some(frame.point(*x, *y)),
                        _ => None,
                    })
                    .collect();
                match points {
                    Some(points) if points.len() >= 2 => {
                        for pair in points.windows(2) {
                            if let [a, b] = pair {
                                push_line(&mut found.pieces, *a, *b);
                            }
                        }
                    }
                    _ => found.unreadable += 1,
                }
            }
            "ARC" => match arc(field(4), frame) {
                Some(piece) => found.pieces.push(piece),
                None => found.unreadable += 1,
            },
            "CIRCLE" => {
                let value = |i: usize| number(Some(&Value::String(field(i).to_string())));
                match (value(1), value(2), value(3)) {
                    (Some(x), Some(y), Some(r)) if r > 0.0 => {
                        let radius = r * MM_PER_UNIT;
                        found.circles.push(Contour {
                            segments: vec![Segment::Arc {
                                center: frame.point(x, y),
                                radius,
                                start_deg: 0.0,
                                end_deg: 0.0,
                                clockwise: false,
                            }],
                        });
                    }
                    _ => found.unreadable += 1,
                }
            }
            other => {
                *found.other_on_outline.entry(other.to_string()).or_default() += 1;
            }
        }
        if found.pieces.len() > MAX_PIECES {
            return Err(ReadError::Invalid(format!(
                "more than {MAX_PIECES} lines and arcs on the board outline layer"
            )));
        }
    }
    Ok(found)
}

fn push_line(pieces: &mut Vec<Piece>, from: Point, to: Point) {
    if distance(from, to) <= SAME_POINT {
        return;
    }
    pieces.push(Piece {
        segment: Segment::Line { from, to },
        from,
        to,
    });
}

/// `M x y A r r 0 large sweep x y` as a circular arc, or `None`.
fn arc(path: &str, frame: Frame) -> Option<Piece> {
    let tokens: Vec<&str> = path.split_whitespace().collect();
    let [m, x0, y0, a, rx, ry, _rotation, large, sweep, x1, y1] = tokens.as_slice() else {
        return None;
    };
    if *m != "M" || *a != "A" {
        return None;
    }
    let num = |t: &str| t.parse::<f64>().ok().filter(|v| v.is_finite());
    let (rx, ry) = (num(*rx)?, num(*ry)?);
    if rx <= 0.0 || (rx - ry).abs() > 1e-9 * rx.max(1.0) {
        return None;
    }
    let from = frame.point(num(*x0)?, num(*y0)?);
    let to = frame.point(num(*x1)?, num(*y1)?);
    let large = *large == "1";
    let clockwise = *sweep == "1";
    let chord = distance(from, to);
    if chord <= SAME_POINT {
        return None;
    }
    // The center lies on the chord's bisector. For an arc that runs counter-clockwise it is left
    // of the chord when the arc is the short one, right of it when the arc is the long one;
    // clockwise is the mirror.
    let radius = (rx * MM_PER_UNIT).max(chord / 2.0);
    let half = (radius * radius - chord * chord / 4.0).max(0.0).sqrt();
    let (dx, dy) = ((to.x - from.x) / chord, (to.y - from.y) / chord);
    let side = if clockwise == large { 1.0 } else { -1.0 };
    let center = Point {
        x: (from.x + to.x) / 2.0 - dy * half * side,
        y: (from.y + to.y) / 2.0 + dx * half * side,
    };
    // `side` is +1 (left of the chord) for counter-clockwise short and clockwise long arcs.
    let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
    Some(Piece {
        segment: Segment::Arc {
            center,
            radius,
            start_deg: angle(from).rem_euclid(360.0),
            end_deg: angle(to).rem_euclid(360.0),
            clockwise,
        },
        from,
        to,
    })
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The closed contours, outer first.
pub struct Built {
    pub outer: Contour,
    pub cutouts: Vec<Contour>,
}

/// Chains the pieces into closed contours and picks the biggest as the outer one.
pub fn build(
    pieces: Vec<Piece>,
    circles: Vec<Contour>,
    notes: &mut Vec<Note>,
) -> Result<Built, ReadError> {
    let mut left = pieces;
    let mut closed: Vec<Contour> = circles;
    let (mut bridged, mut widest, mut open) = (0usize, 0.0f64, 0usize);
    while let Some(first) = left.pop() {
        let start = first.from;
        let mut end = first.to;
        let mut segments = vec![first.segment];
        loop {
            // The nearest free end of any other piece, in either direction.
            let best = left
                .iter()
                .enumerate()
                .flat_map(|(i, p)| {
                    [
                        (i, distance(end, p.from), false),
                        (i, distance(end, p.to), true),
                    ]
                })
                .filter(|(_, d, _)| *d <= JOIN_WITHIN)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((index, gap, flip)) = best else {
                break;
            };
            let piece = left.swap_remove(index);
            let piece = if flip { piece.reversed() } else { piece };
            if gap > SAME_POINT {
                bridge(&mut segments, end, piece.from, &mut bridged, &mut widest);
            }
            end = piece.to;
            segments.push(piece.segment);
            if distance(end, start) <= JOIN_WITHIN && segments.len() > 2 {
                // Closed: stop unless a piece still hangs on this end (a duplicate).
                break;
            }
        }
        let gap = distance(end, start);
        if gap <= JOIN_WITHIN && segments.len() > 1 {
            if gap > SAME_POINT {
                bridge(&mut segments, end, start, &mut bridged, &mut widest);
            }
            closed.push(Contour { segments });
        } else {
            open += 1;
        }
    }
    if open > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{open} chain(s) of lines and arcs on the board outline layer do not close and were not read"
            ),
        });
    }
    if bridged > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{bridged} gap(s) between outline pieces (the widest {widest:.3} mm) were closed with straight lines"
            ),
        });
    }
    let mut ranked: Vec<(f64, Contour)> =
        closed.into_iter().map(|c| (signed_area(&c), c)).collect();
    ranked.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let mut contours = ranked
        .into_iter()
        .map(|(area, c)| if area < 0.0 { reverse(c) } else { c });
    let outer = contours
        .next()
        .ok_or_else(|| ReadError::Invalid("no closed board outline on the outline layer".into()))?;
    Ok(Built {
        outer,
        cutouts: contours.collect(),
    })
}

fn bridge(
    segments: &mut Vec<Segment>,
    from: Point,
    to: Point,
    count: &mut usize,
    widest: &mut f64,
) {
    *count += 1;
    *widest = widest.max(distance(from, to));
    segments.push(Segment::Line { from, to });
}

fn reverse(contour: Contour) -> Contour {
    let segments = contour
        .segments
        .into_iter()
        .rev()
        .map(|segment| match segment {
            Segment::Line { from, to } => Segment::Line { from: to, to: from },
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => Segment::Arc {
                center,
                radius,
                start_deg: end_deg,
                end_deg: start_deg,
                clockwise: !clockwise,
            },
        })
        .collect();
    Contour { segments }
}

/// The signed area (mm squared), positive when counter-clockwise, of the contour
/// with each arc sampled at 16 points.
fn signed_area(contour: &Contour) -> f64 {
    let mut points: Vec<Point> = Vec::new();
    for segment in &contour.segments {
        match segment {
            Segment::Line { from, .. } => points.push(*from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = segment.sweep_deg().unwrap_or(0.0);
                for i in 0..16 {
                    let a = (start_deg + sweep * f64::from(i) / 16.0).to_radians();
                    points.push(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    let mut sum = 0.0;
    for (i, a) in points.iter().enumerate() {
        let b = points.get((i + 1) % points.len().max(1)).unwrap_or(a);
        sum += a.x * b.y - b.x * a.y;
    }
    sum / 2.0
}
