//! The closed rings of a region whose contours touch, overlap, or lie in one another: one ring
//! for each piece of copper, with its holes bridged.
use super::{
    bridges, contour, contours_meet, flatten, larger, near, opens_toward, ring, start_leftmost,
    Arcs, Corner, Ring, MAX_SAGITTA, SAME_POINT,
};
use dutchman_board_core::{Budget, Refusal, WorkMeter};
use dutchman_board_model::{
    holes_leave_outline, merge_contours, FillRule, MergedPiece, MergedRing, Point, Region,
};

/// The most work to join the contours of one region. More ends in a note.
const MOST_WORK: u64 = 40_000_000;
/// The most chords of one region that we join.
const MOST_CHORDS: f64 = 1_000_000.0;
/// Square millimeters: how much the chords of one contour may change its area.
const AREA_ERROR: f64 = 0.0008;
/// Square millimeters: a larger difference between two areas is not rounding.
const SAME_AREA: f64 = 1e-6;

/// The rings of one region.
pub(crate) struct Rings {
    pub(crate) rings: Vec<Ring>,
    /// Whether contours were joined, so that the rings do not follow them one by one.
    pub(crate) joined: bool,
}

impl Rings {
    /// The largest distance of a chord from its arc.
    pub(crate) fn deviation(&self) -> Option<f64> {
        self.rings.iter().fold(None, |a, r| larger(a, r.deviation))
    }
}

/// The region as closed rings: one with the holes bridged, when its contours are apart, and else
/// the pieces of its copper. `None` when a contour has a curve other than a line or a circular
/// arc, when there is too much to join, or when no copper is left.
pub(crate) fn rings(
    region: &Region,
    arcs: Arcs,
    meter: &mut WorkMeter,
) -> Result<Option<Rings>, Refusal> {
    let single = ring(region, arcs, meter)?;
    // Lines that only touch can overlap without crossing. The bridged ring is then too small.
    let doubtful = single.as_ref().is_none_or(|one| one.contact);
    if doubtful {
        let mut local = WorkMeter::new(&Budget {
            max_work_units: MOST_WORK,
            ..Budget::default()
        });
        let found = join(region, arcs, &mut local);
        meter.spend(local.used().min(MOST_WORK))?;
        if let Some(found) = found {
            let differs = single.as_ref().is_none_or(|one| {
                let joined: f64 = found.rings.iter().map(|r| area(&r.corners)).sum();
                (joined - area(&one.corners)).abs() > SAME_AREA
            });
            if differs {
                return Ok(Some(found));
            }
        }
    }
    // Holes that take all the copper away leave no ring.
    let single =
        single.filter(|one| region.holes.is_empty() || curved_area(&one.corners) > SAME_AREA);
    Ok(single.map(|one| Rings {
        rings: vec![one],
        joined: false,
    }))
}

/// The area of a ring with its arcs. The corners alone of a ring of circles can enclose nothing.
fn curved_area(ring: &[Corner]) -> f64 {
    let bulges: f64 = ring
        .iter()
        .filter_map(|c| c.bend)
        .map(|bend| {
            let angle = bend.sweep.to_radians();
            bend.radius * bend.radius * (angle - angle.sin()) / 2.0
        })
        .sum();
    (signed_area(ring) + bulges).abs()
}

/// Millimeters: a cut-out this far past the outline is cut into it.
const PAST_OUTLINE: f64 = 0.001;

/// A board outline and its cut-outs, drawn anew because they cannot be drawn one by one.
pub(crate) struct Cut {
    /// The loops around the board that is left: a contour of the region by its place, the outline
    /// first, or a new one of straight edges. None when nothing is left.
    pub(crate) loops: Vec<MergedRing>,
    /// The largest distance of a chord of a new loop from its arc.
    pub(crate) deviation: Option<f64>,
}

/// The loops of an outline with a cut-out that crosses an edge or another cut-out, leaves the
/// outline, or lies wholly on it. `None` when each contour can be drawn as it is, or when the
/// contours are not lines and circular arcs that we can join.
pub(crate) fn cut(region: &Region, meter: &mut WorkMeter) -> Result<Option<Cut>, Refusal> {
    if region.holes.is_empty() || region.fill_rule.is_some() {
        return Ok(None);
    }
    let Some(contours) = contours(region, meter) else {
        return Ok(None);
    };
    let points: Vec<Vec<Point>> = contours
        .chords
        .iter()
        .map(|c| c.iter().map(|corner| corner.at).collect())
        .collect();
    let crosses = match contours.chords.split_first() {
        Some((outer, holes)) => contours_meet(outer, holes, false, &mut false, meter)?,
        None => false,
    };
    if !crosses && !holes_leave_outline(&points, PAST_OUTLINE, meter)? {
        return Ok(None);
    }
    let Some(pieces) = merge_contours(&points, None, meter)? else {
        return Ok(None);
    };
    let loops: Vec<MergedRing> = pieces
        .into_iter()
        .flat_map(|p| std::iter::once(p.outer).chain(p.holes))
        .collect();
    let traced = loops.iter().any(|l| matches!(l, MergedRing::Traced(_)));
    let deviation = contours.deviations.iter().copied().fold(None, larger);
    Ok(Some(Cut {
        loops,
        deviation: deviation.filter(|_| traced),
    }))
}

/// The pieces of several regions taken together.
pub(crate) struct Union {
    /// One ring for each piece.
    pub(crate) rings: Rings,
    /// Whether contours of one region, or regions, were joined.
    pub(crate) joined: bool,
    /// Whether joining regions made a piece with a hole that had to be bridged.
    pub(crate) holed: bool,
}

/// The copper of several regions: each region as [`rings`] writes it, and those that overlap or
/// share an edge joined, so that no two rings cover the same area. Regions that are apart, lie in
/// a hole of one another, or touch in a point keep their own rings. `None` when there is no
/// region, when one of them cannot be written, or when there is too much to join.
pub(crate) fn union(
    regions: &[Region],
    arcs: Arcs,
    meter: &mut WorkMeter,
) -> Result<Option<Union>, Refusal> {
    let mut own = Vec::new();
    let mut joined = false;
    for region in regions {
        let Some(found) = rings(region, arcs, meter)? else {
            return Ok(None);
        };
        joined |= found.joined;
        own.extend(found.rings);
    }
    if own.is_empty() {
        return Ok(None);
    }
    let separate = |own: Vec<Ring>, joined| {
        Some(Union {
            rings: Rings { rings: own, joined },
            joined,
            holed: false,
        })
    };
    if regions.len() < 2 {
        return Ok(separate(own, joined));
    }
    let mut local = WorkMeter::new(&Budget {
        max_work_units: MOST_WORK,
        ..Budget::default()
    });
    let found = join_rings(&own, &mut local);
    meter.spend(local.used().min(MOST_WORK))?;
    let Some((merged, holed)) = found else {
        return Ok(None);
    };
    let total = |rings: &[Ring]| rings.iter().map(|r| area(&r.corners)).sum::<f64>();
    if merged.len() == own.len() && (total(&merged) - total(&own)).abs() <= SAME_AREA {
        return Ok(separate(own, joined));
    }
    Ok(Some(Union {
        rings: Rings {
            rings: merged,
            joined: true,
        },
        joined: true,
        holed,
    }))
}

/// The union of rings of straight edges, and whether one of its pieces has a hole. A bridged ring
/// winds once around its copper and not around its holes, so with all rings counterclockwise the
/// copper of any of them is where the winding number is not zero.
fn join_rings(own: &[Ring], meter: &mut WorkMeter) -> Option<(Vec<Ring>, bool)> {
    let mut corners = Vec::with_capacity(own.len());
    for ring in own {
        // Rings with arcs would need their chords first.
        if ring.corners.iter().any(|c| c.bend.is_some()) {
            return None;
        }
        let mut one = ring.corners.clone();
        if signed_area(&one) < 0.0 {
            one.reverse();
        }
        corners.push(one);
    }
    let points: Vec<Vec<Point>> = corners
        .iter()
        .map(|c| c.iter().map(|corner| corner.at).collect())
        .collect();
    let pieces = merge_contours(&points, Some(FillRule::NonZero), meter).ok()??;
    if pieces.is_empty() {
        return None;
    }
    let holed = pieces.iter().any(|p| !p.holes.is_empty());
    let deviation = own.iter().fold(None, |a, r| larger(a, r.deviation));
    let contours = Contours {
        exact: corners.clone(),
        deviations: vec![deviation; corners.len()],
        chords: corners,
    };
    Some((bridge(&pieces, &contours, false, meter)?, holed))
}

/// Whether two rings of straight edges share an area, and not only an edge or a point. `None`
/// when there is too much to join.
pub(super) fn overlap(a: &Ring, b: &Ring, meter: &mut WorkMeter) -> Option<bool> {
    let apart = area(&a.corners) + area(&b.corners);
    let (joined, _) = join_rings(&[a.clone(), b.clone()], meter)?;
    let together: f64 = joined.iter().map(|r| area(&r.corners)).sum();
    Some(apart - together > SAME_AREA)
}

/// The area of a ring of straight edges.
fn area(ring: &[Corner]) -> f64 {
    signed_area(ring).abs()
}

/// The area of a ring of straight edges, positive when counterclockwise, from its first corner so
/// that no digits are lost.
fn signed_area(ring: &[Corner]) -> f64 {
    let origin = ring.first().map_or(Point::default(), |c| c.at);
    let ends = ring.iter().cycle().skip(1);
    let twice: f64 = ring
        .iter()
        .zip(ends)
        .map(|(a, b)| {
            (a.at.x - origin.x) * (b.at.y - origin.y) - (b.at.x - origin.x) * (a.at.y - origin.y)
        })
        .sum();
    twice / 2.0
}

/// How far the chords of one contour may lie from its arcs, and how many chords that takes.
fn chord_limit(corners: &[Corner]) -> (f64, f64) {
    let length: f64 = corners
        .iter()
        .filter_map(|c| c.bend)
        .map(|b| b.radius * b.sweep.abs().to_radians())
        .sum();
    // Chords take away about two thirds of the arc length times their distance.
    let sagitta = (1.5 * AREA_ERROR / length.max(SAME_POINT)).clamp(1e-7, MAX_SAGITTA);
    let chords = corners
        .iter()
        .map(|c| {
            c.bend.map_or(1.0, |b| {
                let step = 2.0 * (1.0 - sagitta / b.radius).max(0.0).acos();
                (b.sweep.abs() / step.to_degrees().min(45.0))
                    .ceil()
                    .max(1.0)
            })
        })
        .sum();
    (sagitta, chords)
}

/// The contours as they are and as chords.
struct Contours {
    exact: Vec<Vec<Corner>>,
    chords: Vec<Vec<Corner>>,
    deviations: Vec<Option<f64>>,
}

fn contours(region: &Region, meter: &mut WorkMeter) -> Option<Contours> {
    let mut exact = Vec::with_capacity(region.holes.len() + 1);
    for path in std::iter::once(&region.outer).chain(&region.holes) {
        exact.push(contour(path, meter).ok()??);
    }
    let limits: Vec<(f64, f64)> = exact.iter().map(|c| chord_limit(c)).collect();
    let total: f64 = limits.iter().map(|l| l.1).sum();
    if !total.is_finite() || total > MOST_CHORDS {
        return None;
    }
    let mut chords = exact.clone();
    let mut deviations = Vec::with_capacity(exact.len());
    for (contour, (sagitta, _)) in chords.iter_mut().zip(limits) {
        deviations.push(flatten(contour, sagitta, meter).ok()?);
    }
    Some(Contours {
        exact,
        chords,
        deviations,
    })
}

fn join(region: &Region, arcs: Arcs, meter: &mut WorkMeter) -> Option<Rings> {
    let contours = contours(region, meter)?;
    let points: Vec<Vec<Point>> = contours
        .chords
        .iter()
        .map(|c| c.iter().map(|corner| corner.at).collect())
        .collect();
    let pieces = merge_contours(&points, region.fill_rule, meter).ok()??;
    if pieces.is_empty() {
        return None;
    }
    // Contours that meet no other one keep their arcs. Where that does not give one ring for
    // each piece, everything is chords.
    let exact = arcs == Arcs::Exact;
    let rings = exact
        .then(|| bridge(&pieces, &contours, true, meter))
        .flatten()
        .or_else(|| bridge(&pieces, &contours, false, meter))?;
    Some(Rings {
        rings,
        joined: true,
    })
}

/// Bridges the holes of each piece.
fn bridge(
    pieces: &[MergedPiece],
    contours: &Contours,
    exact: bool,
    meter: &mut WorkMeter,
) -> Option<Vec<Ring>> {
    let mut rings = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let mut deviation = None;
        let mut corners = |ring: &MergedRing| -> Vec<Corner> {
            match ring {
                MergedRing::Input(i) if exact => {
                    contours.exact.get(*i).cloned().unwrap_or_default()
                }
                MergedRing::Input(i) => {
                    deviation = larger(deviation, contours.deviations.get(*i).copied().flatten());
                    contours.chords.get(*i).cloned().unwrap_or_default()
                }
                MergedRing::Traced(points) => {
                    // Its chords come from any of the contours.
                    let worst = contours.deviations.iter().copied().fold(None, larger);
                    deviation = larger(deviation, worst);
                    points
                        .iter()
                        .map(|p| Corner { at: *p, bend: None })
                        .collect()
                }
            }
        };
        let mut outer = corners(&piece.outer);
        let mut holes: Vec<Vec<Corner>> = piece.holes.iter().map(&mut corners).collect();
        holes.iter_mut().for_each(|hole| {
            start_leftmost(hole);
            open_to_the_left(hole);
        });
        let curved = std::iter::once(&outer)
            .chain(&holes)
            .flatten()
            .any(|c| c.bend.is_some());
        if curved
            && !holes.is_empty()
            && contours_meet(&outer, &holes, true, &mut false, meter).ok()?
        {
            return None;
        }
        let key = |h: &Vec<Corner>| h.first().map_or(Point::default(), |c| c.at);
        holes.sort_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
        });
        if !holes.is_empty() {
            outer = bridges::join(&outer, &holes, meter).ok()??;
        } else if outer.len() < 3 {
            outer = halved(&outer);
        }
        meter.spend(outer.len() as u64).ok()?;
        rings.push(Ring {
            corners: outer,
            deviation,
            contact: false,
        });
    }
    Some(rings)
}

/// A hole that passes its leftmost corner twice starts at the pass that has copper on the left.
fn open_to_the_left(hole: &mut [Corner]) {
    let Some(first) = hole.first().map(|c| c.at) else {
        return;
    };
    let count = hole.len();
    let west = Point::new(first.x - 1.0, first.y);
    let found = (0..count).find(|&i| {
        let previous = hole.get((i + count - 1) % count);
        let next = hole.get((i + 1) % count);
        match (previous, hole.get(i), next) {
            (Some(previous), Some(own), Some(next)) => {
                near(own.at, first, SAME_POINT) && opens_toward(previous, own, next.at, west)
            }
            _ => false,
        }
    });
    if let Some(found) = found {
        hole.rotate_left(found);
    }
}

/// A full circle of two arcs, as four.
fn halved(ring: &[Corner]) -> Vec<Corner> {
    ring.iter()
        .flat_map(|corner| match corner.bend {
            Some(bend) => {
                let (first, second) = bend.split(bend.sweep / 2.0);
                vec![
                    Corner {
                        at: corner.at,
                        bend: Some(first),
                    },
                    Corner {
                        at: second.point(second.start),
                        bend: Some(second),
                    },
                ]
            }
            None => vec![*corner],
        })
        .collect()
}
