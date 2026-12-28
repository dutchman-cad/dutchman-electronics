//! A contour that crosses itself, as the simple contours it is made of.
//!
//! We cut the contour at every place it meets itself and close a loop each time it comes back to
//! such a place. The loops follow the same curves in the same direction, so together they go
//! around every point as often as the contour did. A loop that encloses nothing, like the step
//! back of a few micrometers that rounding leaves at a corner, is left out.
//!
//! What a contour that crosses itself encloses depends on a fill rule, and the source gives none.
//! Where the contour goes around no point more than once, the even-odd rule and the nonzero rule
//! enclose the same area, so the answer is known without one: a figure eight is two areas. Where
//! it goes around a point twice, the two rules differ, and we do not choose. Where all that it goes
//! around twice is a sliver, the rules agree but for that sliver, and the caller may have it count
//! once: a sliver is no reason to lose an area.
use super::*;

/// The most places at which one contour may meet itself. Beyond it we do not take it apart.
const MAX_PLACES: usize = 1000;
/// The equal parts an arc is cut into where only its sampled points cross.
const ARC_PARTS: u32 = 8;
/// The widest piece, on average and in mm, that is a sliver. No tool cuts a board that finely.
pub(crate) const SLIVER: f64 = 0.01;

pub(crate) enum Untangled {
    /// What the contour encloses under either fill rule.
    Areas {
        /// Outer contours, which run counterclockwise, each with its holes, which run clockwise.
        areas: Vec<(n::Path, Vec<n::Path>)>,
        /// How many loops and edges that enclose nothing were left out.
        left_out: usize,
        /// How many slivers that the contour goes around twice count once, and their area in all.
        overlaps: (usize, f64),
        /// The first place where the contour crosses itself. `None` when only the points
        /// sampled along its arcs do.
        place: Option<Point>,
    },
    /// The contour goes around some of its area more than once; it crosses itself here.
    Unclear(Point),
}

/// The edges of a path of whole lines and arcs. `None` for any other curve.
fn edges_of(path: &[n::CurveUse]) -> Option<Vec<Edge>> {
    let here = |p: n::Point| Point { x: p.x, y: p.y };
    path.iter()
        .map(|part| {
            let edge = match part.curve {
                n::Curve::Line { start, end } => Edge::Line {
                    from: here(start),
                    to: here(end),
                },
                n::Curve::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep,
                } => Edge::Arc {
                    center: here(center),
                    radius,
                    start: start_angle,
                    sweep,
                },
                _ => return None,
            };
            if part.interval.is_some() || !edge.length().is_finite() {
                return None;
            }
            Some(if part.reversed { edge.reversed() } else { edge })
        })
        .collect()
}

/// A path of lines and arcs as a reader's contour. `None` for any other curve.
pub(crate) fn contour_of(path: &[n::CurveUse]) -> Option<Contour> {
    edges_of(path).map(|edges| drawn(&edges))
}

fn path_of(edges: &[Edge]) -> n::Path {
    edges
        .iter()
        .map(|edge| {
            n::CurveUse::new(match *edge {
                Edge::Line { from, to } => n::Curve::Line {
                    start: crate::point(from),
                    end: crate::point(to),
                },
                Edge::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => n::Curve::Arc {
                    center: crate::point(center),
                    radius,
                    start_angle: start,
                    sweep,
                },
            })
        })
        .collect()
}

fn turned(edges: &[Edge]) -> Vec<Edge> {
    edges.iter().rev().map(Edge::reversed).collect()
}

/// Twice the area of a loop, measured from its first point. A gap at a joint, which the readers
/// allow up to their tolerance, then counts for next to nothing.
fn loop_area(edges: &[Edge]) -> f64 {
    let origin = edges.first().map(|e| e.at(0.0));
    origin.map_or(0.0, |o| edges.iter().map(|e| e.twice_area_from(o)).sum())
}

/// Whether a loop encloses nothing: it is no wider than [`MEET`] on average. That is four steps
/// of the finest grid our readers know, 1/10000 mil.
fn encloses_nothing(edges: &[Edge]) -> bool {
    loop_area(edges).abs() <= MEET * edges.iter().map(Edge::length).sum::<f64>()
}

/// The places where a contour meets itself, found by their cells.
#[derive(Default)]
struct Places {
    points: Vec<Point>,
    cells: BTreeMap<(i64, i64), Vec<usize>>,
}

impl Places {
    /// The first place that is no farther than [`MEET`] from `p`. Places lie farther apart than
    /// that, so a cell holds only a few.
    fn at(&self, p: Point) -> Option<usize> {
        let near = cells_near(p).filter_map(|cell| self.cells.get(&cell));
        near.flatten()
            .copied()
            .filter(|i| self.points.get(*i).is_some_and(|q| gap(*q, p) <= MEET))
            .min()
    }

    fn add(&mut self, p: Point) {
        self.cells
            .entry(cell(p))
            .or_default()
            .push(self.points.len());
        self.points.push(p);
    }
}

/// What a search among the [`Places`] costs: one look into each cell.
const SEARCH: u64 = 9;

/// Whether a loop is a sliver: no wider than [`SLIVER`] on average.
fn is_sliver(edges: &[Edge]) -> bool {
    loop_area(edges).abs() <= SLIVER * edges.iter().map(Edge::length).sum::<f64>()
}

/// Whether the area of a loop is on one side of its edge and nothing is on the other.
fn is_clear(turns: Option<f64>) -> bool {
    turns == Some(1.0) || turns == Some(0.0)
}

/// How often the loops go around the points left of each loop ([`Turns::left_of`]).
fn turns_of(loops: &[Vec<Edge>], work: &mut WorkMeter) -> Result<Vec<Option<f64>>, BudgetExceeded> {
    let turns = Turns::new(loops, work)?;
    (0..loops.len()).map(|i| turns.left_of(i, work)).collect()
}

/// The places where the edges of a contour meet, besides the joints between neighbors, and where
/// each edge is cut. `None` when there are too many of them.
#[allow(clippy::type_complexity)]
fn places_of(
    edges: &[Edge],
    work: &mut WorkMeter,
) -> Result<Option<(Places, Vec<Vec<f64>>)>, BudgetExceeded> {
    let index = BoxIndex::new(edges.iter().map(|e| boxed(e.bounds())));
    let mut places = Places::default();
    let mut cuts: Vec<Vec<f64>> = vec![Vec::new(); edges.len()];
    for (i, e) in edges.iter().enumerate() {
        for j in index.near(&boxed(e.bounds()), work)? {
            let Some(f) = edges.get(j).filter(|_| j > i) else {
                continue;
            };
            let joints = [
                (j == i + 1).then(|| e.at(1.0)),
                (i == 0 && j + 1 == edges.len()).then(|| e.at(0.0)),
            ];
            for p in meeting_points(e, f) {
                if joints.iter().flatten().any(|q| gap(*q, p) <= MEET) {
                    continue;
                }
                work.spend(SEARCH)?;
                if places.at(p).is_none() {
                    if places.points.len() >= MAX_PLACES {
                        return Ok(None);
                    }
                    places.add(p);
                }
                for (which, edge) in [(i, e), (j, f)] {
                    if let (Some(t), Some(list)) = (edge.locate(p), cuts.get_mut(which)) {
                        list.push(t);
                    }
                }
            }
        }
    }
    Ok(Some((places, cuts)))
}

/// The loops of a contour, each closed at the place where it comes back to itself.
fn loops_of(
    pieces: Vec<Edge>,
    places: &Places,
    work: &mut WorkMeter,
) -> Result<Vec<Vec<Edge>>, BudgetExceeded> {
    let mut loops: Vec<Vec<Edge>> = Vec::new();
    // The way since the start, and the place each piece starts at, if it is one.
    let mut open: Vec<(Option<usize>, Edge)> = Vec::new();
    // For each place on that way, which piece starts there. It is one at most: coming back to a
    // place closes a loop.
    let mut on_way: Vec<Option<usize>> = vec![None; places.points.len()];
    for piece in pieces {
        work.spend(SEARCH)?;
        let place = places.at(piece.at(0.0));
        if let Some(back) = place.and_then(|i| on_way.get(i).copied().flatten()) {
            let closed = open.split_off(back);
            for i in closed.iter().filter_map(|(i, _)| *i) {
                if let Some(slot) = on_way.get_mut(i) {
                    *slot = None;
                }
            }
            loops.push(closed.into_iter().map(|(_, e)| e).collect());
        }
        if let Some(slot) = place.and_then(|i| on_way.get_mut(i)) {
            *slot = Some(open.len());
        }
        open.push((place, piece));
    }
    loops.push(open.into_iter().map(|(_, e)| e).collect());
    Ok(loops)
}

/// The loops of a contour, with what tells quickly how they go around a point.
struct Turns<'a> {
    loops: &'a [Vec<Edge>],
    courses: Vec<Course>,
    index: BoxIndex,
}

impl<'a> Turns<'a> {
    fn new(loops: &'a [Vec<Edge>], work: &mut WorkMeter) -> Result<Self, BudgetExceeded> {
        let edges = loops.iter().map(|edges| edges.len() as u64);
        work.spend(edges.fold(0, u64::saturating_add))?;
        let courses: Vec<Course> = loops.iter().map(|edges| Course::new(edges)).collect();
        Ok(Turns {
            loops,
            index: BoxIndex::new(courses.iter().map(Course::bounds)),
            courses,
        })
    }

    /// How often all loops together go around the points just left of the longest edge of loop
    /// `own`, counterclockwise positive. On its right it is one less.
    fn left_of(&self, own: usize, work: &mut WorkMeter) -> Result<Option<f64>, BudgetExceeded> {
        let edges = self.loops.get(own).map_or(&[][..], Vec::as_slice);
        work.spend(edges.len() as u64)?;
        let sized = edges.iter().enumerate();
        let longest = sized.max_by(|a, b| a.1.length().total_cmp(&b.1.length()));
        let Some((which, edge)) = longest else {
            return Ok(None);
        };
        let middle = edge.at(0.5);
        // Seen from its left side, the edge itself runs counterclockwise.
        let mut angle = edge.angle_from(middle).rem_euclid(TAU);
        // A loop goes around no point outside its box. The own one is near: the edge is in it.
        let place = boxed((middle.x, middle.y, middle.x, middle.y));
        for i in self.index.near(&place, work)? {
            if let (Some(edges), Some(course)) = (self.loops.get(i), self.courses.get(i)) {
                let skip = (i == own).then_some(which);
                angle += course.angle_from(edges, middle, skip, work)?;
            }
        }
        Ok(Some((angle / TAU).round()))
    }
}

/// Takes a closed contour that crosses itself apart. `None` when we cannot: it has other curves
/// than lines and arcs, a number that is not finite, only edges that are too short, or too many
/// crossings. With `slivers`, a sliver that the contour goes around twice counts once, and does
/// not make the answer [`Untangled::Unclear`].
pub(crate) fn untangle(
    path: &[n::CurveUse],
    slivers: bool,
    work: &mut WorkMeter,
) -> Result<Option<Untangled>, BudgetExceeded> {
    let Some(mut edges) = edges_of(path) else {
        return Ok(None);
    };
    let all = edges.len();
    edges.retain(|e| e.length() > MEET);
    let mut left_out = all.saturating_sub(edges.len());
    let Some(start) = edges.first().map(|e| e.at(0.0)) else {
        return Ok(None);
    };
    let Some((places, mut cuts)) = places_of(&edges, work)? else {
        return Ok(None);
    };
    if places.points.is_empty() {
        // The curves do not cross. Validation compares sampled points, and the straight lines
        // between those of a long arc can cross a curve close by. More points settle that.
        let mut finer: Vec<Edge> = Vec::new();
        for edge in &edges {
            match edge {
                Edge::Line { .. } => finer.push(*edge),
                Edge::Arc { .. } => finer.extend((0..ARC_PARTS).map(|i| {
                    let part = |i: u32| f64::from(i) / f64::from(ARC_PARTS);
                    edge.part(part(i), part(i + 1))
                })),
            }
        }
        if loop_area(&finer) < 0.0 {
            finer = turned(&finer);
        }
        return Ok(Some(Untangled::Areas {
            areas: vec![(path_of(&finer), Vec::new())],
            left_out,
            overlaps: (0, 0.0),
            place: None,
        }));
    }
    let mut pieces = Vec::new();
    for (edge, cuts) in edges.iter().zip(&mut cuts) {
        pieces.extend(parts(edge, cuts));
    }
    let mut loops = loops_of(pieces, &places, work)?;
    // The first loop to close did so at a crossing.
    let first = loops.first().and_then(|edges| edges.first());
    let place = first.map_or(start, |e| e.at(0.0));
    let all = loops.len();
    loops.retain(|edges| !encloses_nothing(edges));
    left_out = left_out.saturating_add(all.saturating_sub(loops.len()));
    let mut turns = turns_of(&loops, work)?;
    let mut overlaps = (0_usize, 0.0);
    if slivers {
        let all = loops.len();
        let mut kept = Vec::new();
        for (edges, turns) in loops.into_iter().zip(&turns) {
            if !is_clear(*turns) && is_sliver(&edges) {
                overlaps.1 += loop_area(&edges).abs() / 2.0;
            } else {
                kept.push(edges);
            }
        }
        loops = kept;
        overlaps.0 = all.saturating_sub(loops.len());
        if overlaps.0 > 0 {
            turns = turns_of(&loops, work)?;
        }
    }
    let mut sized = Vec::new();
    for (edges, turns) in loops.iter().zip(turns) {
        // The area is on the left of an edge or on its right, and nothing on the other side.
        let edges = match turns {
            Some(1.0) => edges.clone(),
            Some(0.0) => turned(edges),
            _ => return Ok(Some(Untangled::Unclear(place))),
        };
        sized.push((loop_area(&edges), edges));
    }
    Ok(nested(sized, work)?.map(|areas| Untangled::Areas {
        areas: areas
            .iter()
            .map(|(outer, holes)| (path_of(outer), holes.iter().map(|h| path_of(h)).collect()))
            .collect(),
        left_out,
        overlaps,
        place: Some(place),
    }))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unreachable
    )]
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn closed(corners: &[(f64, f64)]) -> n::Path {
        let next = corners.iter().cycle().skip(1);
        let edges: Vec<Edge> = corners
            .iter()
            .zip(next)
            .map(|(a, b)| Edge::Line {
                from: p(a.0, a.1),
                to: p(b.0, b.1),
            })
            .collect();
        path_of(&edges)
    }

    fn apart(path: &[n::CurveUse]) -> Option<Untangled> {
        let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
        untangle(path, true, &mut work).unwrap()
    }

    fn area(path: &[n::CurveUse]) -> f64 {
        loop_area(&edges_of(path).unwrap()) / 2.0
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-6, "{a} != {b}");
    }

    #[test]
    fn a_figure_eight_is_two_areas() {
        let eight = closed(&[(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 4.0)]);
        let Some(Untangled::Areas {
            areas,
            left_out,
            place,
            ..
        }) = apart(&eight)
        else {
            panic!("no areas");
        };
        assert_eq!((areas.len(), left_out), (2, 0));
        for (outer, holes) in &areas {
            near(area(outer), 4.0);
            assert!(holes.is_empty());
        }
        assert!(place.is_some_and(|at| gap(at, p(2.0, 2.0)) <= 1e-6));
    }

    #[test]
    fn a_contour_that_goes_around_twice_is_unclear() {
        // The square from (2, 2) to (3, 3) is inside both turns.
        let twice = closed(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 3.0),
            (2.0, 3.0),
            (2.0, 2.0),
            (3.0, 2.0),
            (3.0, 4.0),
            (0.0, 4.0),
        ]);
        let Some(Untangled::Unclear(place)) = apart(&twice) else {
            panic!("not unclear");
        };
        assert!(gap(place, p(3.0, 3.0)) <= 1e-6, "{place:?}");
    }

    #[test]
    fn a_sliver_that_it_goes_around_twice_counts_once() {
        // The square from (2, 2.996) to (3, 3) is inside both turns: 0.004 mm². The contour goes
        // around 12 mm² below y = 3 and 3 mm² above it, and the sliver lies in the first of them.
        let twice = closed(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 3.0),
            (2.0, 3.0),
            (2.0, 2.996),
            (3.0, 2.996),
            (3.0, 4.0),
            (0.0, 4.0),
        ]);
        let Some(Untangled::Areas {
            areas,
            overlaps: (count, lost),
            ..
        }) = apart(&twice)
        else {
            panic!("no areas");
        };
        assert_eq!((areas.len(), count), (1, 1));
        near(lost, 0.004);
        // What was filled before: all of it, the sliver once.
        near(area(&areas[0].0), 15.0);
        assert!(areas[0].1.is_empty());
        // Without the leave to drop it, the answer stays open.
        let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
        let strict = untangle(&twice, false, &mut work).unwrap();
        assert!(matches!(strict, Some(Untangled::Unclear(_))));
    }

    #[test]
    fn a_step_back_at_a_corner_is_left_out() {
        // The bottom edge overshoots its corner by 0.004 mm and steps back.
        let step = closed(&[
            (0.0, 0.0),
            (10.004, 0.0),
            (10.0, 0.000004),
            (10.0, -0.000001),
            (10.0, 5.0),
            (0.0, 5.0),
        ]);
        let Some(Untangled::Areas {
            areas, left_out, ..
        }) = apart(&step)
        else {
            panic!("no areas");
        };
        assert_eq!(areas.len(), 1);
        assert!(left_out > 0);
        assert!((area(&areas[0].0) - 50.0).abs() <= 1e-4);
    }

    #[test]
    fn a_loop_that_runs_the_other_way_inside_is_a_hole() {
        // A square with a smaller one inside, joined along one line that runs in and out.
        let bridge = closed(&[
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 6.0),
            (0.0, 6.0),
            (0.0, 0.0),
            (2.0, 2.0),
            (2.0, 4.0),
            (4.0, 4.0),
            (4.0, 2.0),
            (2.0, 2.0),
        ]);
        let Some(Untangled::Areas { areas, .. }) = apart(&bridge) else {
            panic!("no areas");
        };
        assert_eq!(areas.len(), 1);
        near(area(&areas[0].0), 36.0);
        assert_eq!(areas[0].1.len(), 1);
        near(area(&areas[0].1[0]), -4.0);
    }

    #[test]
    fn arcs_stay_exact() {
        // Two half circles of radius 1 about (0, 0) and (2, 0), joined into an eight.
        let half = |x: f64, start: f64, sweep: f64| Edge::Arc {
            center: p(x, 0.0),
            radius: 1.0,
            start,
            sweep,
        };
        let eight = path_of(&[
            half(0.0, 0.0, 180.0),
            half(0.0, 180.0, 180.0),
            half(2.0, 180.0, -180.0),
            half(2.0, 0.0, -180.0),
        ]);
        let Some(Untangled::Areas { areas, .. }) = apart(&eight) else {
            panic!("no areas");
        };
        assert_eq!(areas.len(), 2);
        for (outer, _) in &areas {
            near(area(outer), PI);
            for part in outer {
                assert!(matches!(part.curve, n::Curve::Arc { radius, .. } if radius == 1.0));
            }
        }
    }

    /// How often all loops go around the left side of the longest edge of loop `own`, edge by edge.
    fn slow_turns(loops: &[Vec<Edge>], own: usize) -> f64 {
        let sized = loops[own].iter().enumerate();
        let (which, edge) = sized
            .max_by(|a, b| a.1.length().total_cmp(&b.1.length()))
            .unwrap();
        let middle = edge.at(0.5);
        let mut angle = edge.angle_from(middle).rem_euclid(TAU);
        for (i, edges) in loops.iter().enumerate() {
            for (k, e) in edges.iter().enumerate() {
                if (i, k) != (own, which) {
                    angle += e.angle_from(middle);
                }
                let joint = Edge::Line {
                    from: e.at(1.0),
                    to: edges[(k + 1) % edges.len()].at(0.0),
                };
                if joint.length() > 0.0 {
                    angle += joint.angle_from(middle);
                }
            }
        }
        (angle / TAU).round()
    }

    #[test]
    fn loops_and_turns_are_those_of_a_search_edge_by_edge() {
        // Corners from a simple generator of numbers: contours that cross themselves at random.
        let mut seed = 7_u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f64::from((seed >> 16) % 1_000) / 50.0
        };
        for corners in [5, 12, 30] {
            for _ in 0..10 {
                let corners: Vec<(f64, f64)> = (0..corners).map(|_| (next(), next())).collect();
                let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
                let edges = edges_of(&closed(&corners)).unwrap();
                let (places, mut cuts) = places_of(&edges, &mut work).unwrap().unwrap();
                for (i, a) in places.points.iter().enumerate() {
                    assert!(places.points[..i].iter().all(|b| gap(*a, *b) > MEET));
                }
                let mut pieces = Vec::new();
                for (edge, cuts) in edges.iter().zip(&mut cuts) {
                    pieces.extend(parts(edge, cuts));
                }
                let first = |p: Point| places.points.iter().position(|q| gap(*q, p) <= MEET);
                for piece in &pieces {
                    assert_eq!(places.at(piece.at(0.0)), first(piece.at(0.0)));
                }
                let count = pieces.len();
                let loops = loops_of(pieces, &places, &mut work).unwrap();
                assert_eq!(loops.iter().map(Vec::len).sum::<usize>(), count);
                // Within a loop no place comes twice.
                for edges in &loops {
                    let mut seen: Vec<_> = edges.iter().filter_map(|e| first(e.at(0.0))).collect();
                    let all = seen.len();
                    seen.sort_unstable();
                    seen.dedup();
                    assert_eq!(seen.len(), all);
                }
                let turns = Turns::new(&loops, &mut work).unwrap();
                for i in (0..loops.len()).filter(|i| !loops[*i].is_empty()) {
                    let quick = turns.left_of(i, &mut work).unwrap();
                    assert_eq!(quick, Some(slow_turns(&loops, i)), "{corners:?} {i}");
                }
            }
        }
    }

    #[test]
    fn a_long_contour_with_many_crossings_takes_little_work() {
        // Two zigzag lines that cross 900 times, joined at their ends: 899 diamonds and half a
        // diamond at each end, in 70,000 edges. A search edge by edge takes over 100 million steps.
        const CROSSINGS: i32 = 900;
        const PIECES: i32 = 39;
        let height = |i: i32| if i % 2 == 0 { 1.0 } else { -1.0 };
        let mut there = Vec::new();
        for i in 0..CROSSINGS {
            for k in 0..PIECES {
                let along = f64::from(k) / f64::from(PIECES);
                let y = height(i) * (1.0 - along) + height(i + 1) * along;
                there.push((f64::from(i) + along, y));
            }
        }
        there.push((f64::from(CROSSINGS), height(CROSSINGS)));
        let back: Vec<(f64, f64)> = there.iter().rev().map(|(x, y)| (*x, -y)).collect();
        there.extend(back);
        let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
        let found = untangle(&closed(&there), true, &mut work).unwrap();
        let Some(Untangled::Areas {
            areas, left_out, ..
        }) = found
        else {
            panic!("no areas");
        };
        assert_eq!((areas.len(), left_out), (901, 0));
        near(areas.iter().map(|(outer, _)| area(outer)).sum(), 900.0);
        assert!(work.used() < 40_000_000, "{}", work.used());
    }

    #[test]
    fn what_cannot_be_taken_apart_is_left_alone() {
        assert!(apart(&[]).is_none());
        assert!(apart(&closed(&[(0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0)])).is_none());
        let circle = n::Curve::Circle {
            center: n::Point::default(),
            radius: 1.0,
        };
        assert!(apart(&[n::CurveUse::new(circle)]).is_none());
    }
}
