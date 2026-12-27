//! The board outline: the pieces drawn on `Edge.Cuts`, joined into closed contours.

use board_model::{Contour, Outline, Point, Segment};

use crate::geom::{contour_bounds, dist, ends, reversed, JOIN_TOLERANCE};

/// The most loose pieces joined up one by one. More than this is refused as hostile.
pub const MAX_PIECES: usize = 5_000;

/// What joining the pieces gave.
#[derive(Debug, Default)]
pub struct Joined {
    pub outline: Outline,
    /// The outlines of further boards beside the biggest one, largest first.
    pub more: Vec<Outline>,
    /// The line width of each segment of the outline: the outer contour's, then each cutout's.
    pub widths: Vec<Vec<f64>>,
    /// Chains of pieces that never came back to their start, and so were left out.
    pub open_chains: usize,
    /// Closed contours left out: they reach over the edge of a board's box, or are past the most
    /// boards we read.
    pub outside: usize,
    /// The box of the biggest of those, as `(x0, y0, x1, y1)`.
    pub outside_box: Option<(f64, f64, f64, f64)>,
    /// Pieces that join to nothing longer than a point, and so were left out.
    pub points: usize,
    /// Pieces left unjoined because there were too many.
    pub over_limit: usize,
    /// The widest gap between two pieces that was closed, in mm.
    pub widest_gap: f64,
    /// The bounded repair checks ran out of work; the ordinary result was kept.
    pub repair_limit: bool,
    /// A wider repair added an outer edge beside contours that already closed.
    pub repaired_with_closed: bool,
    pub gap_at: Option<Point>,
}

/// A closed drawing and its place among the open edge pieces.
#[derive(Debug)]
pub struct Closed {
    pub contour: Contour,
    pub width: f64,
    pub after: usize,
}

/// The tuple form used by geometry tests.
#[cfg(test)]
pub fn join(open: Vec<(Segment, f64)>, closed: Vec<(Contour, f64)>, pads: &[Point]) -> Joined {
    let closed = closed
        .into_iter()
        .map(|(contour, width)| Closed {
            contour,
            width,
            after: 0,
        })
        .collect();
    join_ordered(open, closed, pads)
}

/// The most boards read beside the biggest one.
pub const MAX_MORE: usize = 63;

/// The widest gap between the ends of two pieces that still counts as a slip of the pen, in mm:
/// we join across it, and say so. Beside a contour that closes by itself, the pad and crossing
/// checks in `outline_repair` decide first.
const SLIP: f64 = 0.1;

/// The widest gap that later steps take as no gap at all, in mm.
const CLOSED: f64 = 0.001;

/// Joins `open` pieces end to end, adds the `closed` contours (circles, rectangles, polygons),
/// and takes the biggest contour as the outer one and the rest as cutouts. Each piece and closed
/// contour comes with its line width, which follows its segments.
pub fn join_ordered(open: Vec<(Segment, f64)>, closed: Vec<Closed>, pads: &[Point]) -> Joined {
    let mut exact = chains(open.clone(), closed, JOIN_TOLERANCE);
    if exact.open_chains == 0 {
        return sorted(exact);
    }
    if exact.contours.is_empty() {
        // Nothing closes, so the board has no shape at all: any contour is better than none.
        let loose = chains(open, Vec::new(), SLIP);
        return sorted(if loose.contours.is_empty() {
            exact
        } else {
            loose
        });
    }
    let loose = chains(exact.open.clone(), Vec::new(), SLIP);
    let accepted = crate::outline_repair::accept(&exact.contours, &loose, pads);
    match accepted {
        Ok(true) => {
            exact.repaired_with_closed = true;
            exact.contours.extend(loose.contours);
            exact.places.extend(loose.places);
            exact.open_chains = loose.open_chains;
            exact.points = exact.points.saturating_add(loose.points);
            if loose.widest_gap > exact.widest_gap {
                exact.widest_gap = loose.widest_gap;
                exact.gap_at = loose.gap_at;
            }
        }
        Ok(false) => {}
        Err(()) => exact.repair_limit = true,
    }
    sorted(exact)
}

/// Closed contours and leftover pieces before choosing the board outlines.
#[derive(Default)]
pub(crate) struct Chains {
    pub contours: Vec<(Contour, Vec<f64>)>,
    /// File order, separate from the geometry used by the repair checks.
    places: Vec<(usize, bool)>,
    pub open: Vec<(Segment, f64)>,
    open_chains: usize,
    points: usize,
    over_limit: usize,
    widest_gap: f64,
    repair_limit: bool,
    repaired_with_closed: bool,
    gap_at: Option<Point>,
}

/// Moves the ends of a closed chain together where they are farther apart than [`CLOSED`]: the
/// end of a line moves, and two arcs get a short line between them. Returns the widest gap
/// and one of its endpoints.
fn meet(chain: &mut Vec<Segment>, widths: &mut Vec<f64>) -> (f64, Option<Point>) {
    let mut widest = 0.0_f64;
    let mut at = None;
    let count = chain.len();
    // Backward, so that a piece put in moves none that is still to come.
    for i in (0..count).rev() {
        let next = if i.saturating_add(1) == count {
            0
        } else {
            i + 1
        };
        let (Some(this), Some(that)) = (chain.get(i).map(ends), chain.get(next).map(ends)) else {
            continue;
        };
        let (from, to) = (this.1, that.0);
        let gap = dist(from, to);
        if gap <= CLOSED || count < 2 {
            continue;
        }
        if gap > widest {
            widest = gap;
            at = Some(from);
        }
        // A line shorter than the gap could turn around, so it stays as it is.
        let long = |ends: (Point, Point)| dist(ends.0, ends.1) > 2.0 * gap;
        if let (true, Some(Segment::Line { from: start, .. })) = (long(that), chain.get_mut(next)) {
            *start = from;
        } else if let (true, Some(Segment::Line { to: end, .. })) = (long(this), chain.get_mut(i)) {
            *end = to;
        } else {
            let at = i.saturating_add(1);
            let width = widths.get(i).copied().unwrap_or_default();
            chain.insert(at, Segment::Line { from, to });
            widths.insert(at, width);
        }
    }
    (widest, at)
}

/// [`join_ordered`], with ends that are at most `tolerance` apart taken as one point.
fn chains(open: Vec<(Segment, f64)>, closed: Vec<Closed>, tolerance: f64) -> Chains {
    let mut out = Chains {
        places: closed.iter().map(|c| (c.after, false)).collect(),
        ..Chains::default()
    };
    let mut contours: Vec<(Contour, Vec<f64>)> = closed
        .into_iter()
        .map(|c| {
            let widths = vec![c.width; c.contour.segments.len()];
            (c.contour, widths)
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
                if from_a <= tolerance && from_a < nearest {
                    nearest = from_a;
                    next = Some((j, p.clone(), *width));
                }
                if from_b <= tolerance && from_b < nearest {
                    nearest = from_b;
                    next = Some((j, reversed(p), *width));
                }
                if nearest == 0.0 {
                    break;
                }
            }
            // The chain is closed when its start is at least as near as any other end.
            let gap = dist(start, tail);
            if gap <= tolerance && gap <= nearest {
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
            contour_bounds(c).is_some_and(|(x0, y0, x1, y1)| (x1 - x0).max(y1 - y0) <= tolerance)
        };
        let chain_is_point = point(&Contour {
            segments: chain.clone(),
        });
        if chain_is_point {
            out.points = out.points.saturating_add(chain.len());
        } else if dist(start, tail) <= tolerance {
            let (gap, at) = meet(&mut chain, &mut widths);
            contours.push((Contour { segments: chain }, widths));
            out.places.push((i, true));
            if gap > out.widest_gap {
                out.widest_gap = gap;
                out.gap_at = at;
            }
        } else {
            out.open_chains += 1;
            out.open.extend(chain.into_iter().zip(widths));
        }
    }
    out.contours = contours;
    out
}

/// The existing choice of boards and cutouts, unchanged by the repair checks.
fn sorted(chains: Chains) -> Joined {
    let mut out = Joined {
        open_chains: chains.open_chains,
        points: chains.points,
        over_limit: chains.over_limit,
        widest_gap: chains.widest_gap,
        repair_limit: chains.repair_limit,
        repaired_with_closed: chains.repaired_with_closed,
        gap_at: chains.gap_at,
        ..Joined::default()
    };
    let mut contours: Vec<_> = chains.places.into_iter().zip(chains.contours).collect();
    contours.sort_by_key(|(place, _)| *place);
    let area =
        |c: &Contour| contour_bounds(c).map_or(0.0, |(x0, y0, x1, y1)| (x1 - x0) * (y1 - y0));
    let Some(biggest) = contours
        .iter()
        .enumerate()
        .max_by(|a, b| area(&a.1 .1 .0).total_cmp(&area(&b.1 .1 .0)))
        .map(|(i, _)| i)
    else {
        return out;
    };
    let (_, (outer, outer_widths)) = contours.remove(biggest);
    out.widths.push(outer_widths);
    let bounds = contour_bounds(&outer);
    let eps = JOIN_TOLERANCE;
    type Bounds = Option<(f64, f64, f64, f64)>;
    let within = |b: Bounds, o: Bounds| match (b, o) {
        (Some(b), Some(o)) => {
            b.0 >= o.0 - eps && b.1 >= o.1 - eps && b.2 <= o.2 + eps && b.3 <= o.3 + eps
        }
        _ => false,
    };
    let apart = |b: Bounds, o: Bounds| match (b, o) {
        (Some(b), Some(o)) => {
            b.0 > o.2 + eps || b.2 < o.0 - eps || b.1 > o.3 + eps || b.3 < o.1 - eps
        }
        _ => false,
    };
    let mut beside: Vec<Contour> = Vec::new();
    for (_, (c, widths)) in contours {
        if within(contour_bounds(&c), bounds) {
            out.outline.cutouts.push(c);
            out.widths.push(widths);
        } else {
            beside.push(c);
        }
    }
    // What lies beside the biggest shape is a board of its own when its box touches no other
    // board's box. The biggest come first, so that a board's cutouts find it.
    beside.sort_by(|a, b| area(b).total_cmp(&area(a)));
    let mut boxes: Vec<Bounds> = Vec::new();
    for c in beside {
        let here = contour_bounds(&c);
        let holder = boxes.iter().position(|b| within(here, *b));
        if let Some(board) = holder.and_then(|i| out.more.get_mut(i)) {
            board.cutouts.push(c);
        } else if out.more.len() < MAX_MORE
            && apart(here, bounds)
            && boxes.iter().all(|b| apart(here, *b))
        {
            boxes.push(here);
            out.more.push(Outline {
                outer: c,
                cutouts: Vec::new(),
            });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x0: f64, y0: f64, x1: f64, y1: f64) -> (Segment, f64) {
        let (from, to) = (Point { x: x0, y: y0 }, Point { x: x1, y: y1 });
        (Segment::Line { from, to }, 0.05)
    }

    fn gaps(c: &Contour) -> f64 {
        let next = c.segments.iter().cycle().skip(1);
        let gap = |(a, b)| dist(ends(a).1, ends(b).0);
        c.segments.iter().zip(next).map(gap).fold(0.0, f64::max)
    }

    #[test]
    fn a_small_gap_is_closed_and_a_wide_one_is_not() {
        for (gap, closes) in [
            (0.0, true),
            (0.0009, true),
            (0.0042, true),
            (0.095, true),
            (0.11, false),
        ] {
            let joined = join(
                vec![
                    line(0.0, 0.0, 10.0, 0.0),
                    line(10.0, gap, 10.0, 8.0),
                    line(10.0, 8.0, 0.0, 8.0),
                    line(0.0, 8.0, 0.0, 0.0),
                ],
                Vec::new(),
                &[],
            );
            let outer = &joined.outline.outer;
            assert_eq!(outer.segments.len(), if closes { 4 } else { 0 }, "{gap}");
            assert_eq!(joined.open_chains == 0, closes, "{gap}");
            assert!(gaps(outer) <= CLOSED, "{gap}");
            let told = if closes && gap > CLOSED { gap } else { 0.0 };
            assert!((joined.widest_gap - told).abs() < 1e-9, "{gap}");
        }
    }

    #[test]
    fn a_stub_at_a_corner_leaves_no_gap() {
        // A line of 0.0042 mm stands at the corner that three other lines meet.
        let joined = join(
            vec![
                line(0.0, 0.0, 0.0, 0.0042),
                line(0.0, 0.0, 100.0, 0.03),
                line(0.0, -53.35, 0.0, 0.0),
                line(0.0, -53.35, 101.76, -53.3458),
                line(101.76, -53.35, 100.0, 0.03),
            ],
            Vec::new(),
            &[],
        );
        assert!(joined.outline.outer.segments.len() >= 4);
        assert!(gaps(&joined.outline.outer) <= CLOSED);
        assert_eq!(joined.open_chains, 0);
    }

    #[test]
    fn two_arcs_with_a_gap_get_a_line_between_them() {
        let arc = |x: f64, start_deg: f64| {
            let arc = Segment::Arc {
                center: Point { x, y: 0.0 },
                radius: 5.0,
                start_deg,
                end_deg: start_deg + 180.0,
                clockwise: false,
            };
            (arc, 0.1)
        };
        let joined = join(vec![arc(0.0, 0.0), arc(0.004, 180.0)], Vec::new(), &[]);
        assert_eq!(joined.outline.outer.segments.len(), 4);
        assert_eq!(joined.widths[0].len(), 4);
        assert!(gaps(&joined.outline.outer) <= CLOSED);
    }

    #[test]
    fn a_board_that_closes_keeps_its_loose_ends_out() {
        let square = polygon(&[
            Point { x: 0.0, y: 0.0 },
            Point { x: 9.0, y: 0.0 },
            Point { x: 9.0, y: 9.0 },
        ]);
        let joined = join(vec![line(1.0, 1.0, 2.0, 1.0)], vec![(square, 0.1)], &[]);
        assert_eq!((joined.open_chains, joined.widest_gap), (1, 0.0));
        assert_eq!(joined.outline.outer.segments.len(), 3);
    }
}
