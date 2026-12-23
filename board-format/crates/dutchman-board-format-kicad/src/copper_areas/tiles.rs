//! Large filled copper, written as several polygons so that KiCad opens the file fast.
//!
//! KiCad 10.0.9 takes time for each pair of a polygon's points and the items in its box when it
//! opens a board. We cut a large ring along straight lines, parallel to an axis and across few
//! edges, until each piece has few points and so a small box. Neighbors share their edge along the
//! cut, which KiCad 10.0.9 takes as connected. The measurements are in `docs/neutral-format/kicad-writer.md`.
use super::{flatten, Corner, MAX_SAGITTA};
use dutchman_board_core::{Refusal, WorkMeter};
use dutchman_board_model::Point;

/// A ring with more points than this is written in pieces.
const MOST_POINTS: usize = 1000;
/// Millimeters: the chord distance we count the points of an arc with. It only decides whether an
/// area is large.
const COUNT_SAGITTA: f64 = 0.005;
/// Millimeters: a cut runs between two corners this far apart or more, so no corner lies on it.
const CLEAR: f64 = 1e-5;
/// Millimeters: crossings of a cut this close are at the same place.
const SAME_PLACE: f64 = 1e-9;
/// Every cut leaves each part with at most three quarters of the points. All cuts together may
/// make this many points for each point of the ring.
const MOST_WRITTEN: usize = 32;

/// The pieces of one large ring.
pub(super) struct Tiles {
    pub(super) pieces: Vec<Vec<Corner>>,
    /// The largest distance of a chord from its arc, when arcs became chords.
    pub(super) deviation: Option<f64>,
}

/// The pieces of a ring that has too many points. Their union is the ring. `None` for a ring that
/// is written whole: one with few points, or one that we cannot cut.
pub(super) fn split(ring: &[Corner], meter: &mut WorkMeter) -> Result<Option<Tiles>, Refusal> {
    if points_in(ring) <= MOST_POINTS as f64 {
        return Ok(None);
    }
    let mut chords = ring.to_vec();
    let deviation = flatten(&mut chords, MAX_SAGITTA, meter)?;
    let whole: Vec<Point> = chords.iter().map(|corner| corner.at).collect();
    let cap = whole.len().saturating_mul(MOST_WRITTEN);
    let mut written = 0usize;
    let mut todo = vec![whole];
    let mut done = Vec::new();
    while let Some(ring) = todo.pop() {
        if ring.len() <= MOST_POINTS {
            done.push(ring);
            continue;
        }
        match halves(&ring, meter)? {
            Some(parts) => {
                written = written.saturating_add(parts.iter().map(Vec::len).sum());
                if written > cap {
                    return Ok(None);
                }
                todo.extend(parts);
            }
            None => done.push(ring),
        }
    }
    if done.len() < 2 {
        return Ok(None);
    }
    let corners = |ring: Vec<Point>| -> Vec<Corner> {
        ring.into_iter()
            .map(|at| Corner { at, bend: None })
            .collect()
    };
    Ok(Some(Tiles {
        pieces: done.into_iter().map(corners).collect(),
        deviation,
    }))
}

/// About how many points KiCad makes of a ring.
fn points_in(ring: &[Corner]) -> f64 {
    ring.iter()
        .map(|corner| {
            corner.bend.map_or(1.0, |bend| {
                let step = 2.0 * (1.0 - COUNT_SAGITTA / bend.radius).max(0.0).acos();
                (bend.sweep.abs() / step.to_degrees().min(45.0))
                    .ceil()
                    .max(1.0)
            })
        })
        .sum()
}

/// The parts of a ring on both sides of one cut. We try the two directions in the order of the
/// edges they cross, so that a cut goes between rows of holes and not through them.
fn halves(ring: &[Point], meter: &mut WorkMeter) -> Result<Option<Vec<Vec<Point>>>, Refusal> {
    // A few sorts and passes.
    meter.spend((ring.len() as u64).saturating_mul(8))?;
    let extent = |of: fn(&Point) -> f64| {
        let values = ring.iter().map(of);
        values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
    };
    let wide = extent(|p| p.x) >= extent(|p| p.y);
    // The longer side first, which decides between two equal ones.
    let mut lines: Vec<(usize, bool, f64)> = [wide, !wide]
        .into_iter()
        .filter_map(|along_x| {
            line_through(ring, along_x).map(|(crossed, at)| (crossed, along_x, at))
        })
        .collect();
    lines.sort_by_key(|line| line.0);
    for (_, along_x, at) in lines {
        let Some(parts) = cut(ring, along_x, at) else {
            continue;
        };
        let smaller = parts
            .iter()
            .all(|p| p.len().saturating_mul(4) <= ring.len().saturating_mul(3));
        if smaller && same_area(ring, &parts) {
            return Ok(Some(parts));
        }
    }
    Ok(None)
}

/// The coordinate across the cut, and the one along it.
fn across(p: Point, along_x: bool) -> (f64, f64) {
    if along_x {
        (p.x, p.y)
    } else {
        (p.y, p.x)
    }
}

/// Where to cut, and how many edges that crosses: on KiCad's nanometer grid and clear of every
/// corner. Of the places with a third of the corners or more on each side, the one that crosses
/// the fewest edges, then the one nearest the middle corner. Without such a place, the one
/// nearest the middle corner.
fn line_through(ring: &[Point], along_x: bool) -> Option<(usize, f64)> {
    let mut values: Vec<f64> = ring.iter().map(|p| across(*p, along_x).0).collect();
    // The lower and the upper end of every edge, each in order.
    let mut lows = Vec::with_capacity(ring.len());
    let mut highs = Vec::with_capacity(ring.len());
    for (a, b) in values.iter().zip(values.iter().cycle().skip(1)) {
        lows.push(a.min(*b));
        highs.push(a.max(*b));
    }
    values.sort_by(f64::total_cmp);
    lows.sort_by(f64::total_cmp);
    highs.sort_by(f64::total_cmp);
    let count = values.len();
    let (middle, third) = (count / 2, count / 3);
    let (mut below, mut ended) = (0, 0);
    let mut best: Option<((bool, usize, usize), usize, f64)> = None;
    for (i, (low, high)) in values.iter().zip(values.iter().skip(1)).enumerate() {
        if high - low <= CLEAR {
            continue;
        }
        let at = ((low + high) / 2.0 * 1e6).round() / 1e6;
        while lows.get(below).is_some_and(|&v| v < at) {
            below += 1;
        }
        while highs.get(ended).is_some_and(|&v| v < at) {
            ended += 1;
        }
        let crossed = below.saturating_sub(ended);
        let side = i + 1;
        let outside = side < third || side > count - third;
        let key = (
            outside,
            if outside { 0 } else { crossed },
            side.abs_diff(middle),
        );
        if best.is_none_or(|(least, _, _)| key < least) {
            best = Some((key, crossed, at));
        }
    }
    best.map(|(_, crossed, at)| (crossed, at))
}

/// Where the ring crosses the cut.
struct Crossing {
    /// Whether the ring goes from below the line to above it here.
    rising: bool,
    /// The place along the line.
    along: f64,
    at: Point,
    /// The first corner of the ring after the crossing.
    after: usize,
}

/// The closed parts of a ring below and above the line `at`, which no corner lies on. The ring
/// may pass a point twice or run along itself, as bridged holes do. `None` when the crossings do
/// not pair up, as for a ring that crosses itself.
fn cut(ring: &[Point], along_x: bool, at: f64) -> Option<Vec<Vec<Point>>> {
    let count = ring.len();
    let mut crossings = Vec::new();
    for (i, (&a, &b)) in ring.iter().zip(ring.iter().cycle().skip(1)).enumerate() {
        let (from, to) = (across(a, along_x), across(b, along_x));
        if (from.0 < at) == (to.0 < at) {
            continue;
        }
        // From the lower end, so that the two ways of a bridge give the same number.
        let (low, high) = if from.0 < to.0 {
            (from, to)
        } else {
            (to, from)
        };
        let along = low.1 + (high.1 - low.1) * (at - low.0) / (high.0 - low.0);
        crossings.push(Crossing {
            rising: from.0 < at,
            along,
            at: if along_x {
                Point::new(at, along)
            } else {
                Point::new(along, at)
            },
            after: (i + 1) % count,
        });
    }
    let total = crossings.len();
    if total == 0 {
        return None;
    }
    let sorted = |rising: bool| {
        let mut found: Vec<(f64, usize)> = crossings
            .iter()
            .enumerate()
            .filter(|(_, c)| c.rising == rising)
            .map(|(i, c)| (c.along, i))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found
    };
    let (rising, falling) = (sorted(true), sorted(false));
    if rising.len() != falling.len() {
        return None;
    }
    // Along the line, copper lies between a rising and a falling crossing by turns. Which comes
    // first follows from the way round the ring.
    let turned: Vec<Point> = ring
        .iter()
        .map(|p| {
            let (x, y) = across(*p, along_x);
            Point::new(x, y)
        })
        .collect();
    let (first, second) = if signed_area(&turned) > 0.0 {
        (&rising, &falling)
    } else {
        (&falling, &rising)
    };
    let mut last = f64::MIN;
    for (a, b) in first.iter().zip(second) {
        for along in [a.0, b.0] {
            if along < last - SAME_PLACE {
                return None;
            }
            last = along;
        }
    }
    let mut partner = vec![0; total];
    for (&(_, a), &(_, b)) in rising.iter().zip(&falling) {
        *partner.get_mut(a)? = b;
        *partner.get_mut(b)? = a;
    }
    let mut parts = Vec::new();
    for below in [true, false] {
        let mut used = vec![false; total];
        for start in 0..total {
            // The run of corners below the line starts at a falling crossing.
            if crossings.get(start)?.rising == below || *used.get(start)? {
                continue;
            }
            let mut part: Vec<Point> = Vec::new();
            let mut here = start;
            while !*used.get(here)? {
                *used.get_mut(here)? = true;
                let from = crossings.get(here)?;
                let end = (here + 1) % total;
                let to = crossings.get(end)?;
                let corners = (to.after + count - from.after) % count;
                push(&mut part, from.at);
                for &corner in ring.iter().cycle().skip(from.after).take(corners) {
                    push(&mut part, corner);
                }
                push(&mut part, to.at);
                here = *partner.get(end)?;
            }
            if here != start {
                return None;
            }
            if part.len() > 1 && part.first() == part.last() {
                part.pop();
            }
            if part.len() > 2 {
                parts.push(part);
            }
        }
    }
    Some(parts)
}

fn push(ring: &mut Vec<Point>, p: Point) {
    if ring.last() != Some(&p) {
        ring.push(p);
    }
}

/// The area of a ring, positive when counterclockwise.
fn signed_area(ring: &[Point]) -> f64 {
    let origin = ring.first().copied().unwrap_or_default();
    let twice: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| (a.x - origin.x) * (b.y - origin.y) - (b.x - origin.x) * (a.y - origin.y))
        .sum();
    twice / 2.0
}

/// Whether the parts go round the same way as the ring and add up to its area.
fn same_area(ring: &[Point], parts: &[Vec<Point>]) -> bool {
    let whole = signed_area(ring);
    let mut sum = 0.0;
    for part in parts {
        let area = signed_area(part);
        if area * whole < 0.0 && area.abs() > 1e-9 {
            return false;
        }
        sum += area;
    }
    (sum - whole).abs() <= 1e-6 + 1e-10 * whole.abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_core::Budget;

    fn corners(points: &[(f64, f64)]) -> Vec<Corner> {
        points
            .iter()
            .map(|&(x, y)| Corner {
                at: Point::new(x, y),
                bend: None,
            })
            .collect()
    }

    fn area(ring: &[Corner]) -> f64 {
        let points: Vec<Point> = ring.iter().map(|c| c.at).collect();
        signed_area(&points)
    }

    fn check(ring: &[Corner]) -> Vec<Vec<Corner>> {
        let mut meter = WorkMeter::new(&Budget::default());
        let found = split(ring, &mut meter);
        assert!(matches!(found, Ok(Some(_))));
        let pieces = found.ok().flatten().map_or_else(Vec::new, |t| t.pieces);
        let sum: f64 = pieces.iter().map(Vec::as_slice).map(area).sum();
        assert!((sum - area(ring)).abs() < 1e-6, "{sum} {}", area(ring));
        for piece in &pieces {
            assert!(piece.len() <= MOST_POINTS, "{}", piece.len());
            assert!(area(piece) * area(ring) > 0.0);
        }
        pieces
    }

    /// A rectangle with many corners on its lower edge, and square holes in a row, each joined to
    /// the one on its left by a bridge along the same height.
    fn bridged(holes: u32) -> Vec<Corner> {
        let width = f64::from(holes) * 2.0;
        let mut points: Vec<(f64, f64)> = (0..=holes * 100)
            .map(|i| (f64::from(i) * 0.02, 0.0))
            .collect();
        points.extend([(width, 4.0), (0.0, 4.0), (0.0, 2.0)]);
        for i in 0..holes {
            let left = f64::from(i) * 2.0 + 0.5;
            points.extend([(left, 2.0), (left + 0.5, 2.5), (left + 1.0, 2.0)]);
        }
        for i in (0..holes).rev() {
            let left = f64::from(i) * 2.0 + 0.5;
            points.extend([(left + 0.5, 1.5), (left, 2.0)]);
            // Back along the bridge: to the hole on the left, or to the edge.
            points.push((if i == 0 { 0.0 } else { left - 1.0 }, 2.0));
        }
        corners(&points)
    }

    #[test]
    fn a_small_ring_stays_whole() {
        let mut meter = WorkMeter::new(&Budget::default());
        let ring = corners(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]);
        assert!(matches!(split(&ring, &mut meter), Ok(None)));
    }

    #[test]
    fn a_large_ring_with_bridged_holes_is_cut_either_way_round() {
        let mut ring = bridged(60);
        assert!(check(&ring).len() > 1);
        ring.reverse();
        assert!(check(&ring).len() > 1);
    }

    #[test]
    fn long_teeth_across_the_first_cut_are_cut_the_other_way() {
        let mut points = vec![(0.0, 0.0)];
        for i in 0..600 {
            let y = f64::from(i);
            points.extend([
                (1000.0, y),
                (1000.0, y + 0.5),
                (1.0, y + 0.5),
                (1.0, y + 1.0),
            ]);
        }
        points.push((0.0, 600.0));
        check(&corners(&points));
    }

    #[test]
    fn a_cut_runs_between_corners_that_share_their_heights() {
        // Two columns of corners at whole heights, so a cut must pass between two heights.
        let mut points: Vec<(f64, f64)> = (0..800).map(|i| (0.0, -f64::from(i))).collect();
        points.extend((0..800).rev().map(|i| (5.0, -f64::from(i))));
        check(&corners(&points));
    }

    #[test]
    fn a_ring_that_crosses_itself_is_left_whole() {
        // A star polygon goes twice round its middle, so its crossings do not pair up.
        let points: Vec<(f64, f64)> = (0..2001)
            .map(|i| {
                let angle = f64::from(i) * 1000.0 * std::f64::consts::TAU / 2001.0;
                (10.0 * angle.cos(), 10.0 * angle.sin())
            })
            .collect();
        let mut meter = WorkMeter::new(&Budget::default());
        assert!(matches!(split(&corners(&points), &mut meter), Ok(None)));
    }

    #[test]
    fn little_work_is_refused() {
        let budget = Budget {
            max_work_units: 100,
            ..Budget::default()
        };
        let mut meter = WorkMeter::new(&budget);
        assert!(split(&bridged(60), &mut meter).is_err());
    }
}
