//! The outlines of a surface pad that no plain shape holds. A `pcb_smtpad` of shape `polygon` is one
//! contour without holes, from the vendored `pcb_smtpad.ts`. So a pad has one outline for each piece
//! of copper, and a gap inside a piece is joined to its edge by a cut without width.
use super::growth::Growth;
use super::shapes::paths;
use super::union::{self, Step};
use super::{contour_points, corners, full_circle};
use dutchman_board_core::{Note, Refusal, RefusalKind, WorkMeter};
use dutchman_board_model::*;

/// Square millimeters: a contour around less than this holds no copper.
pub(super) const NO_AREA: f64 = 1e-9;
/// Millimeters: our chords lie this close to their arcs. A piece or a gap that is thinner lies
/// between two sets of chords for one arc.
const CHORDS: f64 = 0.0001;
/// Millimeters: how far beside the edge of a gap we look for the piece it lies in.
const BESIDE: f64 = 1e-5;

/// The copper of a pad on one layer.
pub(super) struct Drawing {
    /// One closed contour for each piece, in the pad's own frame.
    pub(super) pieces: Vec<Vec<Point>>,
    /// Whether a cut joins a gap to the edge of its piece.
    pub(super) cut: bool,
    /// Says that arcs became chords. One note is enough, however many arcs there are.
    pub(super) chords: Option<Note>,
}

/// The corners of one contour, with chords for its arcs. `None` for another curve, or for more
/// chords than one pad may have.
pub(super) fn contour(
    path: &[CurveUse],
    note_path: &str,
    notes: &mut Vec<Note>,
    (growth, work): (&mut Growth, &mut WorkMeter),
) -> Result<Option<Vec<Point>>, Refusal> {
    let circle = full_circle(path).map(|(center, radius)| {
        vec![CurveUse::new(Curve::Arc {
            center,
            radius,
            start_angle: 0.0,
            sweep: 360.0,
        })]
    });
    let path = circle.as_deref().unwrap_or(path);
    match contour_points(path, note_path, notes, work, growth) {
        Err(e) if e.kind == RefusalKind::Unsupported => Ok(None),
        other => other,
    }
}

/// What a shape draws, step by step, as closed paths. `None` for a shape that we do not write.
fn steps(shape: &Shape) -> Option<Vec<(bool, Vec<Path>)>> {
    match shape {
        Shape::Custom { operations } => operations
            .iter()
            .map(|o| {
                // No test board shows what a fill rule does to a contour that crosses itself.
                if o.region.fill_rule.is_some() {
                    return None;
                }
                let holes = o.region.holes.iter().cloned();
                let contours = std::iter::once(o.region.outer.clone()).chain(holes);
                Some((o.op == ShapeOp::Union, contours.collect()))
            })
            .collect(),
        // Two cuts that meet on one side: no test board shows the copper that is left.
        Shape::ChamferedRectangle {
            width,
            height,
            chamfer,
            ..
        } if *chamfer > width.min(*height) / 2.0 => None,
        Shape::RoundedRectangle {
            corner_radius: None,
            corner_radius_ratio: None,
            ..
        } => None,
        _ => Some(paths(shape).into_iter().map(|p| (true, vec![p])).collect()),
    }
}

/// The outlines of a shape, or `None` when we cannot work them out.
pub(super) fn drawing(
    shape: &Shape,
    path: &str,
    notes: &mut Vec<Note>,
    (growth, work): (&mut Growth, &mut WorkMeter),
) -> Result<Option<Drawing>, Refusal> {
    let whole = |points: Vec<Point>, chords: Option<Note>| Drawing {
        pieces: vec![points],
        cut: false,
        chords,
    };
    if let Some(points) = corners(shape) {
        return Ok(Some(whole(points, None)));
    }
    let Some(steps) = steps(shape) else {
        return Ok(None);
    };
    // The notes of the arcs go on the list only to be counted.
    let before = notes.len();
    let mut drawn = Vec::new();
    for (adds, paths) in steps {
        let mut contours = Vec::new();
        for path_of in &paths {
            let Some(points) = contour(path_of, path, notes, (&mut *growth, &mut *work))? else {
                notes.truncate(before);
                return Ok(None);
            };
            contours.push(points);
        }
        drawn.push(Step { adds, contours });
    }
    let chords = notes.drain(before..).next();
    if let [Step {
        adds: true,
        contours,
    }] = drawn.as_mut_slice()
    {
        if contours.len() == 1 {
            return Ok(contours.pop().map(|points| whole(points, chords)));
        }
    }
    let Some(loops) = union::loops(&drawn, work)? else {
        return Ok(None);
    };
    let real = |points: &Vec<Point>| {
        let thin = if chords.is_some() {
            CHORDS * around(points)
        } else {
            0.0
        };
        signed_area(points).abs() > thin.max(NO_AREA)
    };
    let (mut pieces, gaps): (Vec<_>, Vec<_>) = loops
        .into_iter()
        .filter(real)
        .partition(|points| signed_area(points) > 0.0);
    if pieces.is_empty() {
        return Ok(None);
    }
    let cut = !gaps.is_empty();
    if !join(&mut pieces, gaps, work)? {
        return Ok(None);
    }
    Ok(Some(Drawing {
        pieces,
        cut,
        chords,
    }))
}

/// The length of a closed contour.
fn around(points: &[Point]) -> f64 {
    let ends = points.iter().cycle().skip(1);
    points.iter().zip(ends).map(|(a, b)| a.distance(*b)).sum()
}

/// A place in the copper beside a gap. Copper lies to the left of every edge.
fn beside(gap: &[Point]) -> Option<Point> {
    let [a, b, ..] = gap else {
        return None;
    };
    let length = a.distance(*b);
    let away = BESIDE.min(length / 4.0) / length;
    let p = Point::new(
        (a.x + b.x) / 2.0 - (b.y - a.y) * away,
        (a.y + b.y) / 2.0 + (b.x - a.x) * away,
    );
    (length > 0.0).then_some(p)
}

/// The corner of a contour that is farthest to the right, and its place in the list.
fn rightmost(points: &[Point]) -> Option<(usize, Point)> {
    let numbered = points.iter().copied().enumerate();
    numbered.max_by(|a, b| a.1.x.total_cmp(&b.1.x))
}

/// Joins every gap to the piece it lies in. The gap farthest to the right goes first, so the way
/// from a gap to the right meets no gap that is not yet part of the edge. False when a gap has no
/// piece around it.
fn join(
    pieces: &mut [Vec<Point>],
    gaps: Vec<Vec<Point>>,
    work: &mut WorkMeter,
) -> Result<bool, Refusal> {
    let mut placed = Vec::new();
    for gap in gaps {
        let Some(p) = beside(&gap) else {
            return Ok(false);
        };
        // The smallest piece around it: a piece may lie in a gap of another one.
        let mut home: Option<(f64, usize)> = None;
        for (i, piece) in pieces.iter().enumerate() {
            work.spend(piece.len() as u64)?;
            let area = signed_area(piece);
            if home.is_none_or(|(least, _)| area < least) && point_in_polygon(p, piece) {
                home = Some((area, i));
            }
        }
        let (Some((_, home)), Some((_, right))) = (home, rightmost(&gap)) else {
            return Ok(false);
        };
        placed.push((right.x, home, gap));
    }
    placed.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, home, gap) in placed {
        let Some(piece) = pieces.get_mut(home) else {
            return Ok(false);
        };
        work.spend(piece.len() as u64)?;
        if !cut_in(piece, &gap) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Goes from the edge of a piece straight to the gap, around it, and back the same way.
fn cut_in(piece: &mut Vec<Point>, gap: &[Point]) -> bool {
    let Some((start, from)) = rightmost(gap) else {
        return false;
    };
    let mut nearest: Option<(f64, usize)> = None;
    let ends = piece.iter().cycle().skip(1);
    for (i, (a, b)) in piece.iter().zip(ends).enumerate() {
        if (a.y > from.y) == (b.y > from.y) {
            continue;
        }
        let x = a.x + (b.x - a.x) * (from.y - a.y) / (b.y - a.y);
        if x >= from.x && nearest.is_none_or(|(least, _)| x < least) {
            nearest = Some((x, i));
        }
    }
    let Some((x, edge)) = nearest else {
        return false;
    };
    let on_edge = Point::new(x, from.y);
    let mut way = vec![on_edge];
    way.extend(gap.iter().cycle().skip(start).take(gap.len()));
    way.extend([from, on_edge]);
    // The edge may start right where the way meets it.
    way.dedup();
    let at = edge.saturating_add(1).min(piece.len());
    drop(piece.splice(at..at, way));
    piece.dedup();
    true
}
