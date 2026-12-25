//! Steps in a board outline that nobody drew: a design program can leave a line of a micrometer
//! that goes out and back, or that runs a little way along the next line. The outline then crosses
//! itself, though its shape is plain to see.
use dutchman_board_model::{Curve, CurveUse, Point};

/// The longest step that is taken for such a slip, in mm. No tool cuts a board that finely.
pub(super) const LONGEST: f64 = 0.01;
/// How far apart two points may be that are one, in mm: the tolerance of the document.
const SAME: f64 = 0.001;

/// Whether the whole curve is a slip, and not only its ends close to each other.
fn is_step(u: &CurveUse) -> bool {
    let length = match &u.curve {
        Curve::Line { start, end } => start.distance(*end),
        Curve::Arc { radius, sweep, .. } => radius.abs() * sweep.to_radians().abs(),
        _ => return false,
    };
    u.interval.is_none() && length <= LONGEST
}

/// Moves the end of a line (its start with `first`) to `to`. False when it is no plain line, or
/// too short to be moved.
fn move_end(u: &mut CurveUse, first: bool, to: Point) -> bool {
    let first = first != u.reversed;
    match &mut u.curve {
        Curve::Line { start, end }
            if u.interval.is_none() && start.distance(*end) > 2.0 * LONGEST =>
        {
            *(if first { start } else { end }) = to;
            true
        }
        _ => false,
    }
}

/// The contour without its steps, or `None` when it has none that can be taken out. The other
/// curves stay as they are, except that a line's end moves by at most [`LONGEST`].
pub(super) fn without(contour: &[CurveUse]) -> Option<Vec<CurveUse>> {
    let mut out = contour.to_vec();
    out.retain(|u| u.endpoints().is_some());
    if out.len() != contour.len() {
        return None;
    }
    // Two steps in a row that end where they began go together. This comes first, because no
    // other curve has to move for it.
    let mut i = 0_usize;
    while i < out.len() && out.len() > 3 {
        let next = if i.saturating_add(1) == out.len() {
            0
        } else {
            i.saturating_add(1)
        };
        let back = match (out.get(i), out.get(next)) {
            (Some(a), Some(b)) if is_step(a) && is_step(b) => a
                .endpoints()
                .zip(b.endpoints())
                .is_some_and(|((start, _), (_, end))| start.distance(end) <= SAME / 10.0),
            _ => false,
        };
        if back {
            out.remove(i.max(next));
            out.remove(i.min(next));
        } else {
            i = i.saturating_add(1);
        }
    }
    // A single step goes when a line beside it can take over its other end.
    let mut i = 0_usize;
    while i < out.len() && out.len() > 3 {
        let ends = out
            .get(i)
            .filter(|u| is_step(u))
            .and_then(|u| u.endpoints());
        let Some((from, to)) = ends else {
            i = i.saturating_add(1);
            continue;
        };
        let last = out.len().saturating_sub(1);
        let next = if i == last { 0 } else { i.saturating_add(1) };
        let before = if i == 0 { last } else { i.saturating_sub(1) };
        let taken = out.get_mut(next).is_some_and(|u| move_end(u, true, from))
            || out.get_mut(before).is_some_and(|u| move_end(u, false, to));
        if taken {
            out.remove(i);
        } else {
            i = i.saturating_add(1);
        }
    }
    (out.len() < contour.len()).then_some(out)
}
