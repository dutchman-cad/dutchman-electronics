//! Copper drawn with a round pen: an outline or lines, widened by half the pen's width.

use std::panic::{catch_unwind, AssertUnwindSafe};

use geo::algorithm::buffer::{BufferStyle, LineCap, LineJoin};
use geo::{unary_union, Buffer, Coord, LineString, MultiLineString, MultiPolygon, Polygon};

use crate::{Contour, Point, Segment};

/// One piece of copper: its outline and its holes.
pub type Piece = (Contour, Vec<Contour>);

/// How far the widened edge of a fill may stray from the true round one, in mm.
const GROW_TOLERANCE: f64 = 0.001;
/// The most we widen a fill by, in mm.
const MAX_GROW: f64 = 5.0;

/// The corners of a contour of straight pieces.
fn ring(contour: &Contour) -> Option<LineString<f64>> {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => Some(Coord {
                x: from.x,
                y: from.y,
            }),
            Segment::Arc { .. } => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(LineString::new)
}

fn contour(ring: &LineString<f64>) -> Contour {
    let at = |c: &Coord<f64>| Point { x: c.x, y: c.y };
    Contour {
        segments: ring
            .0
            .windows(2)
            .filter_map(|w| {
                Some(Segment::Line {
                    from: at(w.first()?),
                    to: at(w.get(1)?),
                })
            })
            .collect(),
    }
}

/// The turn of one straight piece of a round corner of radius `by`, in radians. The engine makes
/// pieces of one to two times that.
fn corner_step(by: f64) -> f64 {
    (1.0 - (GROW_TOLERANCE / by).min(1.0)).acos()
}

/// The most corners that widening the old zone fills of one board may make.
const MAX_GROWN_CORNERS: usize = 10_000_000;
/// The most squares of [`Widening::crowds`] that the edges of one board's fills may pass through.
const MAX_PLACES: usize = 5_000_000;
/// The most work for edges that crowd together, over all fills of a board. The time the engine
/// takes for one crowded place grows with the third power of its edges (measured: 500 spokes that
/// meet at one point count about 100 million here, and take about 5 seconds).
const MAX_CROWD: u64 = 200_000_000;
/// The most edges in one square that are no crowd. The round clearance of a via has about ten
/// edges in a square.
const CROWD: u64 = 50;
/// The most crossings in the fills of one board. A saved fill has none, and the engine gets very
/// slow with a few hundred thousand of them.
const MAX_CROSSINGS: usize = 50_000;
/// The smallest square we look at together, in mm.
const MIN_PLACE: f64 = 0.1;

/// What is left for widening the copper fills of one board. Corners alone are no bound: a fill of
/// 2,000 corners can cross itself half a million times, or have every edge pass one point.
pub struct Widening {
    corners: usize,
    places: usize,
    crowd: u64,
    crossings: usize,
}

impl Default for Widening {
    fn default() -> Self {
        Widening {
            corners: MAX_GROWN_CORNERS,
            places: MAX_PLACES,
            crowd: MAX_CROWD,
            crossings: MAX_CROSSINGS,
        }
    }
}

impl Widening {
    /// Takes what widening this piece by `by` costs. False when that is more than is left, or when
    /// `by` is no width we widen by.
    pub fn allows(&mut self, outer: &Contour, holes: &[Contour], by: f64) -> bool {
        let edges: Vec<(Point, Point)> = std::iter::once(outer)
            .chain(holes)
            .flat_map(|c| &c.segments)
            .filter_map(|s| match s {
                Segment::Line { from, to } => Some((*from, *to)),
                Segment::Arc { .. } => None,
            })
            .collect();
        self.allows_lines(&edges, by)
    }

    /// The same for lines drawn with a pen of width twice `by`.
    pub fn allows_lines(&mut self, edges: &[(Point, Point)], by: f64) -> bool {
        let left = grown_corners(edges.len(), by).and_then(|made| self.corners.checked_sub(made));
        let Some(left) = left else {
            return false;
        };
        self.corners = left;
        self.crowds(edges, (2.0 * by).max(MIN_PLACE)).is_some()
    }

    /// Sorts the edges into squares of `size` and takes what each square costs. Edges whose
    /// widened bands can meet are in the same square or in squares next to each other.
    fn crowds(&mut self, edges: &[(Point, Point)], size: f64) -> Option<()> {
        // A conversion from a float saturates.
        let square = |v: f64| (v / size).floor() as i64;
        let mut places: Vec<(i64, i64, usize)> = Vec::new();
        for (i, &(from, to)) in edges.iter().enumerate() {
            let (a, b) = if from.x <= to.x {
                (from, to)
            } else {
                (to, from)
            };
            let columns = square(a.x)..=square(b.x);
            let rows = square(a.y.min(b.y))..=square(a.y.max(b.y));
            let most = columns
                .end()
                .abs_diff(*columns.start())
                .saturating_add(rows.end().abs_diff(*rows.start()))
                .saturating_add(1);
            self.places = self.places.checked_sub(usize::try_from(most).ok()?)?;
            // The height of the edge where it enters and leaves a column.
            let height = |x: f64| {
                let t = if b.x > a.x {
                    ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                a.y + t * (b.y - a.y)
            };
            for column in columns.clone() {
                let start = if column == *columns.start() {
                    a.y
                } else {
                    height(column as f64 * size)
                };
                let end = if column == *columns.end() {
                    b.y
                } else {
                    height(column.saturating_add(1) as f64 * size)
                };
                for row in square(start.min(end))..=square(start.max(end)) {
                    places.push((column, row, i));
                }
            }
        }
        places.sort_unstable();
        for here in places.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let count = here.len() as u64;
            if count > CROWD {
                let cost = count.saturating_mul(count).saturating_mul(count);
                self.crowd = self.crowd.checked_sub(cost)?;
            }
            for (k, first) in here.iter().enumerate() {
                for second in here.iter().skip(k.saturating_add(1)) {
                    if let (Some(a), Some(b)) = (edges.get(first.2), edges.get(second.2)) {
                        if cross(*a, *b) {
                            self.crossings = self.crossings.checked_sub(1)?;
                        }
                    }
                }
            }
        }
        Some(())
    }
}

/// Whether two edges cross at a point inside both.
fn cross((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// The most corners that [`grow`] makes of an outline with `corners` corners: each becomes a half
/// turn at most. `None` for a width we do not widen by.
fn grown_corners(corners: usize, by: f64) -> Option<usize> {
    if !(by > 0.0 && by <= MAX_GROW) {
        return None;
    }
    let each = (std::f64::consts::PI / corner_step(by)).ceil() as usize;
    corners.checked_mul(each.saturating_add(1))
}

/// An old zone's `filled_polygon` is the middle of the pen that draws its edge: the copper
/// reaches `by` (half the zone's minimum width) further, with round corners, into holes too
/// (`k5-board`, where KiCad 10.0.9 saves the widened outline). `None` when the outline cannot be
/// widened.
pub fn grow(outer: &Contour, holes: &[Contour], by: f64) -> Option<Vec<Piece>> {
    let shape = Polygon::new(ring(outer)?, holes.iter().map(ring).collect::<Option<_>>()?);
    let style = BufferStyle::new(by).line_join(LineJoin::Round(corner_step(by)));
    let grown = catch_unwind(AssertUnwindSafe(|| shape.buffer_with_style(style))).ok()?;
    let pieces = pieces(&grown);
    (!pieces.is_empty()).then_some(pieces)
}

fn pieces(area: &MultiPolygon<f64>) -> Vec<Piece> {
    (area.0.iter())
        .map(|p| {
            (
                contour(p.exterior()),
                p.interiors().iter().map(contour).collect(),
            )
        })
        .collect()
}

/// The copper of runs of lines, each drawn with a round pen of its own width. `None` when the
/// widths are no pens we widen by, or the runs cannot be merged. Ask [`Widening::allows_lines`]
/// first.
pub fn draw(runs: &[(Vec<Point>, f64)]) -> Option<Vec<Piece>> {
    let mut drawn: Vec<MultiPolygon<f64>> = Vec::new();
    // Runs of one width are merged together, which is faster than one by one.
    for same in runs.chunk_by(|a, b| a.1 == b.1) {
        let by = same.first()?.1 / 2.0;
        if !(by > 0.0 && by <= MAX_GROW) {
            return None;
        }
        let lines = MultiLineString::new(
            (same.iter())
                .map(|(points, _)| points.iter().map(|p| Coord { x: p.x, y: p.y }).collect())
                .collect(),
        );
        let style = BufferStyle::new(by)
            .line_join(LineJoin::Round(corner_step(by)))
            .line_cap(LineCap::Round(corner_step(by)));
        let area = catch_unwind(AssertUnwindSafe(|| lines.buffer_with_style(style))).ok()?;
        drawn.push(area);
    }
    let all = match drawn.as_slice() {
        [one] => one.clone(),
        _ => catch_unwind(AssertUnwindSafe(|| {
            unary_union(drawn.iter().flat_map(|area| &area.0))
        }))
        .ok()?,
    };
    let pieces = pieces(&all);
    (!pieces.is_empty()).then_some(pieces)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::{draw, grown_corners, Widening, MAX_CROSSINGS, MAX_CROWD, MAX_PLACES};
    use crate::{Contour, Point, Segment};

    fn ring(points: &[(f64, f64)]) -> Contour {
        let at = |&(x, y): &(f64, f64)| Point { x, y };
        let next = points.iter().cycle().skip(1);
        Contour {
            segments: points
                .iter()
                .zip(next)
                .map(|(a, b)| Segment::Line {
                    from: at(a),
                    to: at(b),
                })
                .collect(),
        }
    }

    /// `count` points around a circle, `step` places on from one to the next.
    fn around(count: usize, step: usize, radius: impl Fn(usize) -> f64) -> Contour {
        let points: Vec<(f64, f64)> = (0..count)
            .map(|i| {
                let place = i * step % count;
                let turn = std::f64::consts::TAU * place as f64 / count as f64;
                (radius(i) * turn.cos(), radius(i) * turn.sin())
            })
            .collect();
        ring(&points)
    }

    #[test]
    fn a_fill_that_crosses_itself_everywhere_is_not_widened() {
        // Each edge of this star crosses 598 others: about 299,000 crossings.
        let star = around(1001, 300, |_| 20.0);
        let mut left = Widening::default();
        assert!(!left.allows(&star, &[], 0.125));
        assert_eq!(left.crossings, 0);
    }

    #[test]
    fn a_fill_whose_edges_all_pass_one_place_is_not_widened() {
        // No edge crosses another, and every second corner is within 0.05 mm of the middle.
        let spokes = around(4000, 1, |i| if i % 2 == 0 { 20.0 } else { 0.05 });
        let mut left = Widening::default();
        assert!(!left.allows(&spokes, &[], 0.125));
        assert_eq!(left.crossings, MAX_CROSSINGS);
    }

    #[test]
    fn a_large_plain_fill_with_many_holes_takes_little_of_the_limits() {
        let outer = ring(&[(-1.0, -1.0), (101.0, -1.0), (101.0, 101.0), (-1.0, 101.0)]);
        // 10,000 round clearances of 32 corners, 0.6 mm wide and 1 mm apart.
        let hole = around(32, 1, |_| 0.3);
        let holes: Vec<Contour> = (0..10_000)
            .map(|i| {
                let (dx, dy) = ((i % 100) as f64, (i / 100) as f64);
                let points: Vec<(f64, f64)> = hole
                    .segments
                    .iter()
                    .filter_map(|s| match s {
                        Segment::Line { from, .. } => Some((from.x + dx, from.y + dy)),
                        Segment::Arc { .. } => None,
                    })
                    .collect();
                ring(&points)
            })
            .collect();
        let mut left = Widening::default();
        assert!(left.allows(&outer, &holes, 0.1));
        assert_eq!(left.crossings, MAX_CROSSINGS);
        assert_eq!(left.crowd, MAX_CROWD);
        assert!(left.places > MAX_PLACES / 10 * 8);
    }

    #[test]
    fn a_width_that_is_no_pen_is_not_widened_by() {
        for by in [0.0, -1.0, 5.1, 1e9, f64::INFINITY, f64::NAN] {
            assert_eq!(grown_corners(4, by), None, "{by}");
        }
        assert_eq!(grown_corners(usize::MAX, 0.1), None);
        assert!(grown_corners(4, 0.1).is_some_and(|n| n < 200));
    }

    #[test]
    fn lines_with_two_pens_become_one_area_with_its_hole() {
        let p = |x, y| Point { x, y };
        let frame = vec![
            p(0.0, 0.0),
            p(4.0, 0.0),
            p(4.0, 4.0),
            p(0.0, 4.0),
            p(0.0, 0.0),
        ];
        let area = draw(&[(frame, 1.0), (vec![p(0.0, 2.0), p(1.0, 2.0)], 0.4)]).unwrap();
        assert_eq!((area.len(), area[0].1.len()), (1, 1));
        let far = (area[0].0.segments.iter()).fold(f64::MIN, |far, s| match s {
            Segment::Line { from, .. } => far.max(from.x),
            Segment::Arc { .. } => far,
        });
        assert!((far - 4.5).abs() < 1e-3, "{far}");
        assert!(draw(&[(vec![p(0.0, 0.0), p(1.0, 0.0)], 0.0)]).is_none());
        assert!(draw(&[]).is_none());
    }
}
