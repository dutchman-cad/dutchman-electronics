//! The board outline: the pieces drawn on `Edge.Cuts`, joined into closed contours.

use board_model::{Contour, Outline, Point, Segment};

use crate::geom::{contour_bounds, dist, ends, reversed, JOIN_TOLERANCE};

/// The most loose pieces joined up one by one. More than this is refused as hostile.
pub const MAX_PIECES: usize = 5_000;

/// What joining the pieces gave.
#[derive(Debug, Default)]
pub struct Joined {
    pub outline: Outline,
    /// The line width of each segment of the outline: the outer contour's, then each cutout's.
    pub widths: Vec<Vec<f64>>,
    /// Chains of pieces that never came back to their start, and so were left out.
    pub open_chains: usize,
    /// Closed contours left out of the outline because they lie outside the biggest one.
    pub outside: usize,
    /// The box of the biggest of those, as `(x0, y0, x1, y1)`.
    pub outside_box: Option<(f64, f64, f64, f64)>,
    /// Pieces that join to nothing longer than a point, and so were left out.
    pub points: usize,
    /// Pieces left unjoined because there were too many.
    pub over_limit: usize,
}

/// Joins `open` pieces end to end, adds the `closed` contours (circles, rectangles, polygons),
/// and takes the biggest contour as the outer one and the rest as cutouts. Each piece and closed
/// contour comes with its line width, which follows its segments.
pub fn join(open: Vec<(Segment, f64)>, closed: Vec<(Contour, f64)>) -> Joined {
    let mut out = Joined::default();
    let mut contours: Vec<(Contour, Vec<f64>)> = closed
        .into_iter()
        .map(|(c, width)| {
            let widths = vec![width; c.segments.len()];
            (c, widths)
        })
        .collect();
    let mut pieces = open;
    if pieces.len() > MAX_PIECES {
        out.over_limit = pieces.len() - MAX_PIECES;
        pieces.truncate(MAX_PIECES);
    }
    let mut used = vec![false; pieces.len()];
    for i in 0..pieces.len() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        if let Some(flag) = used.get_mut(i) {
            *flag = true;
        }
        let Some((first, first_width)) = pieces.get(i) else {
            continue;
        };
        let mut chain = vec![first.clone()];
        let mut widths = vec![*first_width];
        let start = ends(first).0;
        let mut tail = ends(first).1;
        loop {
            // The nearest free end within the tolerance, so that a piece shorter than the
            // tolerance is neither skipped nor closed into a contour of its own.
            let mut next: Option<(usize, Segment, f64)> = None;
            let mut nearest = f64::INFINITY;
            for (j, (p, width)) in pieces.iter().enumerate() {
                if used.get(j).copied().unwrap_or(true) {
                    continue;
                }
                let (a, b) = ends(p);
                let (from_a, from_b) = (dist(a, tail), dist(b, tail));
                if from_a <= JOIN_TOLERANCE && from_a < nearest {
                    nearest = from_a;
                    next = Some((j, p.clone(), *width));
                }
                if from_b <= JOIN_TOLERANCE && from_b < nearest {
                    nearest = from_b;
                    next = Some((j, reversed(p), *width));
                }
                if nearest == 0.0 {
                    break;
                }
            }
            // The chain is closed when its start is at least as near as any other end.
            let gap = dist(start, tail);
            if gap <= JOIN_TOLERANCE && gap <= nearest {
                break;
            }
            let Some((j, seg, width)) = next else { break };
            if let Some(flag) = used.get_mut(j) {
                *flag = true;
            }
            tail = ends(&seg).1;
            chain.push(seg);
            widths.push(width);
        }
        let point = |c: &Contour| {
            contour_bounds(c)
                .is_some_and(|(x0, y0, x1, y1)| (x1 - x0).max(y1 - y0) <= JOIN_TOLERANCE)
        };
        let chain_is_point = point(&Contour {
            segments: chain.clone(),
        });
        if chain_is_point {
            out.points = out.points.saturating_add(chain.len());
        } else if dist(start, tail) <= JOIN_TOLERANCE {
            contours.push((Contour { segments: chain }, widths));
        } else {
            out.open_chains += 1;
        }
    }
    let area =
        |c: &Contour| contour_bounds(c).map_or(0.0, |(x0, y0, x1, y1)| (x1 - x0) * (y1 - y0));
    let Some(biggest) = contours
        .iter()
        .enumerate()
        .max_by(|a, b| area(&a.1 .0).total_cmp(&area(&b.1 .0)))
        .map(|(i, _)| i)
    else {
        return out;
    };
    let (outer, outer_widths) = contours.swap_remove(biggest);
    out.widths.push(outer_widths);
    let bounds = contour_bounds(&outer);
    let eps = JOIN_TOLERANCE;
    for (c, widths) in contours {
        let inside = match (contour_bounds(&c), bounds) {
            (Some(b), Some(o)) => {
                b.0 >= o.0 - eps && b.1 >= o.1 - eps && b.2 <= o.2 + eps && b.3 <= o.3 + eps
            }
            _ => false,
        };
        if inside {
            out.outline.cutouts.push(c);
            out.widths.push(widths);
        } else {
            out.outside += 1;
            if let Some(b) = contour_bounds(&c) {
                let size = |b: (f64, f64, f64, f64)| (b.2 - b.0) * (b.3 - b.1);
                if out.outside_box.is_none_or(|most| size(b) > size(most)) {
                    out.outside_box = Some(b);
                }
            }
        }
    }
    out.outline.outer = outer;
    out
}

/// A closed contour of straight lines through these points.
pub fn polygon(points: &[Point]) -> Contour {
    let mut segments = Vec::new();
    for (i, a) in points.iter().enumerate() {
        let b = points.get((i + 1) % points.len()).unwrap_or(a);
        segments.push(Segment::Line { from: *a, to: *b });
    }
    Contour { segments }
}
