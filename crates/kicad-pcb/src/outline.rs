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
}

/// The most boards read beside the biggest one.
pub const MAX_MORE: usize = 63;

/// The widest gap between the ends of two pieces that still counts as a slip of the pen, in mm:
/// when nothing on `Edge.Cuts` closes otherwise, or only what lies inside the joined pieces, we
/// join across it, and say so.
const SLIP: f64 = 0.1;

/// The widest gap that later steps take as no gap at all, in mm.
const CLOSED: f64 = 0.001;

/// Joins `open` pieces end to end, adds the `closed` contours (circles, rectangles, polygons),
/// and takes the biggest contour as the outer one and the rest as cutouts. Each piece and closed
/// contour comes with its line width, which follows its segments.
pub fn join(open: Vec<(Segment, f64)>, closed: Vec<(Contour, f64)>) -> Joined {
    let exact = chains(open, closed, JOIN_TOLERANCE);
    if exact.open_chains == 0 {
        return sorted(exact);
    }
    let loose = chains(exact.open.clone(), Vec::new(), SLIP);
    // With nothing closed, the board has no shape at all without the join. With something
    // closed, such as a round hole beside an edge with a gap, the joined pieces are the outline
    // only when they go around all of it.
    let rescues = if exact.contours.is_empty() {
        !loose.contours.is_empty()
    } else {
        biggest(&loose.contours)
            .and_then(|i| loose.contours.get(i))
            .is_some_and(|(outer, _)| encloses(outer, &exact.contours))
    };
    if !rescues {
        return sorted(exact);
    }
    let mut contours = loose.contours;
    contours.extend(exact.contours);
    sorted(Chains {
        contours,
        open: loose.open,
        open_chains: loose.open_chains,
        points: exact.points.saturating_add(loose.points),
        over_limit: exact.over_limit,
        widest_gap: exact.widest_gap.max(loose.widest_gap),
    })
}

/// The most comparisons of points to tell whether one contour goes around others.
const MOST_AROUND: usize = 20_000_000;

/// Points along a contour: the start of each line, and eight on each arc.
fn along(c: &Contour) -> Vec<Point> {
    let mut out = Vec::new();
    for segment in &c.segments {
        match segment {
            Segment::Line { from, .. } => out.push(*from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let mut sweep = end_deg - start_deg;
                // The same angle twice is a full circle.
                if sweep == 0.0 {
                    sweep = 360.0;
                } else if *clockwise && sweep > 0.0 {
                    sweep -= 360.0;
                } else if !*clockwise && sweep < 0.0 {
                    sweep += 360.0;
                }
                out.extend((0..8).map(|k| {
                    let a = (start_deg + sweep * f64::from(k) / 8.0).to_radians();
                    Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    }
                }));
            }
        }
    }
    out
}

/// Whether every contour of `inner` lies inside `outer`. False when that takes too long to tell.
fn encloses(outer: &Contour, inner: &[(Contour, Vec<f64>)]) -> bool {
    let ring = along(outer);
    let points: Vec<Point> = inner.iter().flat_map(|(c, _)| along(c)).collect();
    if ring.len().saturating_mul(points.len()) > MOST_AROUND {
        return false;
    }
    points.iter().all(|p| {
        let next = ring.iter().cycle().skip(1);
        let crossed = ring.iter().zip(next).filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        });
        crossed.count() % 2 == 1
    })
}

/// Moves the ends of a closed chain together where they are farther apart than [`CLOSED`]: the
/// end of a line moves, and two arcs get a short line between them. Returns the widest gap.
fn meet(chain: &mut Vec<Segment>, widths: &mut Vec<f64>) -> f64 {
    let mut widest = 0.0_f64;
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
        widest = widest.max(gap);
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
    widest
}

/// The closed contours that pieces make, before we tell which one is the board's edge.
#[derive(Default)]
struct Chains {
    /// Each closed contour with the line width of each of its segments.
    contours: Vec<(Contour, Vec<f64>)>,
    /// The pieces of the chains that never came back to their start.
    open: Vec<(Segment, f64)>,
    open_chains: usize,
    points: usize,
    over_limit: usize,
    widest_gap: f64,
}

/// Joins pieces end to end, with ends that are at most `tolerance` apart taken as one point.
fn chains(open: Vec<(Segment, f64)>, closed: Vec<(Contour, f64)>, tolerance: f64) -> Chains {
    let mut out = Chains::default();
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
            let gap = meet(&mut chain, &mut widths);
            contours.push((Contour { segments: chain }, widths));
            out.widest_gap = out.widest_gap.max(gap);
        } else {
            out.open_chains += 1;
            out.open.extend(chain.into_iter().zip(widths));
        }
    }
    out.contours = contours;
    out
}

/// The contour with the biggest box.
fn biggest(contours: &[(Contour, Vec<f64>)]) -> Option<usize> {
    let area =
        |c: &Contour| contour_bounds(c).map_or(0.0, |(x0, y0, x1, y1)| (x1 - x0) * (y1 - y0));
    contours
        .iter()
        .enumerate()
        .max_by(|a, b| area(&a.1 .0).total_cmp(&area(&b.1 .0)))
        .map(|(i, _)| i)
}

/// Takes the biggest contour as the outer one and the others inside its box as cutouts.
fn sorted(joined: Chains) -> Joined {
    let mut out = Joined {
        open_chains: joined.open_chains,
        points: joined.points,
        over_limit: joined.over_limit,
        widest_gap: joined.widest_gap,
        ..Joined::default()
    };
    let mut contours = joined.contours;
    let Some(biggest) = biggest(&contours) else {
        return out;
    };
    let (outer, outer_widths) = contours.swap_remove(biggest);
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
    for (c, widths) in contours {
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
    fn a_gap_in_the_edge_around_a_hole_is_closed() {
        let edge = |gap: f64| {
            vec![
                line(0.0, 0.0, 10.0, 0.0),
                line(10.0, gap, 10.0, 8.0),
                line(10.0, 8.0, 0.0, 8.0),
                line(0.0, 8.0, 0.0, 0.0),
            ]
        };
        let hole = |x: f64| {
            let circle = Contour {
                segments: vec![crate::geom::circle_segment(Point { x, y: 4.0 }, 1.0)],
            };
            (circle, 0.1)
        };
        let joined = join(edge(0.02), vec![hole(5.0)]);
        assert_eq!(joined.outline.outer.segments.len(), 4);
        assert_eq!(joined.outline.cutouts.len(), 1);
        assert_eq!((joined.open_chains, joined.outside), (0, 0));
        assert!((joined.widest_gap - 0.02).abs() < 1e-9);
        // A wider gap stays, and so does a join that does not go around all that closes.
        for (gap, at) in [(0.2, 5.0), (0.02, 20.0), (0.02, 10.0)] {
            let joined = join(edge(gap), vec![hole(at)]);
            assert_eq!(joined.outline.outer.segments.len(), 1, "{gap} {at}");
            assert!(joined.open_chains > 0, "{gap} {at}");
            assert!(joined.widest_gap == 0.0, "{gap} {at}");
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
        let joined = join(vec![arc(0.0, 0.0), arc(0.004, 180.0)], Vec::new());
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
        let joined = join(vec![line(1.0, 1.0, 2.0, 1.0)], vec![(square, 0.1)]);
        assert_eq!((joined.open_chains, joined.widest_gap), (1, 0.0));
        assert_eq!(joined.outline.outer.segments.len(), 3);
    }
}
