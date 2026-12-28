//! The net of a copper area, from the objects that contribute a corner to it. The corners lie in
//! a grid and an area's edges in bands, so an area is compared only with what is near it.

use std::borrow::Borrow;

use board_model::Point;

use crate::layer::Object;
use crate::shape::{self, Area, Bounds};

/// The most cells along each axis of the grid of corners.
const MAX_CELLS: usize = 1024;
/// The most bands the edges of one area lie in.
const MAX_BANDS: usize = 1024;
/// How far outside an edge a point still touches it, in mm.
const SLACK: f64 = 1e-6;

/// Which of `count` equal parts of `length` from `start` holds `v`: never falls as `v` rises, and
/// the first or last part for a value outside.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn part(v: f64, start: f64, length: f64, count: usize) -> usize {
    let at = (v - start) / length * count as f64;
    if at.is_finite() && at > 0.0 {
        (at as usize).min(count.saturating_sub(1))
    } else {
        0
    }
}

/// The corners of a layer's dark objects, each with the net its object names.
pub(crate) struct Corners<'a> {
    bounds: Bounds,
    side: usize,
    cells: Vec<Vec<(Point, Option<&'a str>)>>,
}

impl<'a> Corners<'a> {
    /// `None` when no dark object names a net, or there is no corner: no area has a net then.
    pub(crate) fn new<O: Borrow<Object>>(objects: &'a [O]) -> Option<Self> {
        let all = || objects.iter().map(Borrow::<Object>::borrow);
        let dark = || all().filter(|o| o.dark);
        if !dark().any(|o| o.net.is_some()) {
            return None;
        }
        let corners = || {
            dark().flat_map(|o| {
                let net = o.net.as_deref();
                o.areas
                    .iter()
                    .flat_map(|a| &a.outer.segments)
                    .map(move |s| (shape::ends(s).0, net))
            })
        };
        let bounds = corners()
            .map(|(p, _)| Bounds { min: p, max: p })
            .reduce(Bounds::join)?;
        let side = corners().count().isqrt().clamp(1, MAX_CELLS);
        let mut index = Corners {
            bounds,
            side,
            cells: vec![Vec::new(); side.saturating_mul(side)],
        };
        for (p, net) in corners() {
            let at = index
                .row(p.y)
                .saturating_mul(side)
                .saturating_add(index.column(p.x));
            if let Some(cell) = index.cells.get_mut(at) {
                cell.push((p, net));
            }
        }
        Some(index)
    }

    fn column(&self, x: f64) -> usize {
        let b = &self.bounds;
        part(x, b.min.x, b.max.x - b.min.x, self.side)
    }

    fn row(&self, y: f64) -> usize {
        let b = &self.bounds;
        part(y, b.min.y, b.max.y - b.min.y, self.side)
    }

    /// The one net named by the dark objects contributing a corner to this area. Missing names,
    /// or contributions from different nets, leave it unspecified. So does `checks_left` reaching
    /// 0: each cell, corner, and edge looked at takes one.
    pub(crate) fn net(&self, area: &Area, checks_left: &mut usize) -> Option<String> {
        let b = area.bounds()?;
        let banded = BandedArea::new(area);
        let mut found: Option<&str> = None;
        for row in self.row(b.min.y - SLACK)..=self.row(b.max.y + SLACK) {
            for column in self.column(b.min.x - SLACK)..=self.column(b.max.x + SLACK) {
                let at = row.saturating_mul(self.side).saturating_add(column);
                *checks_left = checks_left.saturating_sub(1);
                for (p, net) in self.cells.get(at).into_iter().flatten() {
                    *checks_left = checks_left.saturating_sub(1);
                    if *checks_left == 0 {
                        return None;
                    }
                    // Another corner of the net already found changes nothing.
                    if (net.is_some() && *net == found) || !banded.touches(*p, checks_left) {
                        continue;
                    }
                    let name = (*net)?;
                    if found.is_some() {
                        return None;
                    }
                    found = Some(name);
                }
            }
        }
        found.map(str::to_string)
    }
}

/// The edges of some rings, by the bands across y each one passes through.
struct Bands {
    /// Each edge with the number of its ring; the edges of a ring stand together.
    edges: Vec<(Point, Point, usize)>,
    bands: Vec<Vec<usize>>,
    low: f64,
    height: f64,
}

impl Bands {
    fn new<'c>(rings: impl Iterator<Item = &'c board_model::Contour>) -> Self {
        let edges: Vec<(Point, Point, usize)> = rings
            .enumerate()
            .flat_map(|(ring, c)| {
                let points = shape::flatten(c);
                let next = points.iter().copied().cycle().skip(1);
                points
                    .iter()
                    .copied()
                    .zip(next)
                    .map(|(a, b)| (a, b, ring))
                    .collect::<Vec<_>>()
            })
            .collect();
        let low = edges.iter().fold(f64::INFINITY, |y, e| y.min(e.0.y));
        let high = edges.iter().fold(f64::NEG_INFINITY, |y, e| y.max(e.0.y));
        let height = high - low;
        let span = |e: &(Point, Point, usize), count: usize| {
            let (y0, y1) = (e.0.y.min(e.1.y) - SLACK, e.0.y.max(e.1.y) + SLACK);
            part(y0, low, height, count)..=part(y1, low, height, count)
        };
        // Long upright edges pass through many bands: fewer bands keep the lists short.
        let mut count = edges.len().clamp(1, MAX_BANDS);
        while count > 1 {
            let entries = edges.iter().fold(0usize, |n, e| {
                let s = span(e, count);
                n.saturating_add(s.end().saturating_sub(*s.start()).saturating_add(1))
            });
            if entries <= edges.len().saturating_mul(8) {
                break;
            }
            count /= 2;
        }
        let mut bands = vec![Vec::new(); count];
        for (i, e) in edges.iter().enumerate() {
            for band in span(e, count) {
                if let Some(list) = bands.get_mut(band) {
                    list.push(i);
                }
            }
        }
        Bands {
            edges,
            bands,
            low,
            height,
        }
    }

    /// Whether `test` holds for a ring near `p`, given whether `p` is inside it and whether `p`
    /// lies on its edge.
    fn any(&self, p: Point, checks_left: &mut usize, test: impl Fn(bool, bool) -> bool) -> bool {
        let band = part(p.y, self.low, self.height, self.bands.len());
        let Some(list) = self.bands.get(band) else {
            return false;
        };
        *checks_left = checks_left.saturating_sub(list.len());
        let mut current: Option<usize> = None;
        let (mut inside, mut near) = (false, false);
        for &(a, b, ring) in list.iter().filter_map(|&i| self.edges.get(i)) {
            if current != Some(ring) {
                if current.is_some() && test(inside, near) {
                    return true;
                }
                current = Some(ring);
                (inside, near) = (false, false);
            }
            inside ^= shape::crosses(a, b, p);
            near = near || shape::near_line(a, b, p, SLACK);
        }
        current.is_some() && test(inside, near)
    }
}

/// An area for many point tests: [`shape::FlattenedArea::touches`], with the edges in bands.
struct BandedArea {
    outer: Bands,
    holes: Bands,
}

impl BandedArea {
    fn new(area: &Area) -> Self {
        BandedArea {
            outer: Bands::new(std::iter::once(&area.outer)),
            holes: Bands::new(area.holes.iter()),
        }
    }

    fn touches(&self, p: Point, checks_left: &mut usize) -> bool {
        self.outer
            .any(p, checks_left, |inside, near| inside || near)
            && !self
                .holes
                .any(p, checks_left, |inside, near| inside && !near)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{circle, pt, rectangle, FlattenedArea};

    fn square(x: f64, y: f64, net: Option<&str>) -> Object {
        Object {
            dark: true,
            areas: vec![Area::solid(rectangle(pt(x, y), 1.0, 1.0))],
            path: None,
            net: net.map(Into::into),
            pen: None,
            part: None,
        }
    }

    // Original hand-written CC0 geometry: 1 mm squares, 2 mm apart, each with a net of its own.
    #[test]
    fn an_area_is_compared_only_with_the_corners_near_it() {
        let n = 3000usize;
        let objects: Vec<Object> = (0..n)
            .map(|i| {
                let (x, y) = ((i % 60) as f64 * 2.0, (i / 60) as f64 * 2.0);
                square(x, y, Some(&format!("N{i}")))
            })
            .collect();
        let corners = Corners::new(&objects).expect("has nets");
        let mut left = 200 * n;
        for (i, o) in objects.iter().enumerate() {
            let net = corners.net(&o.areas[0], &mut left);
            assert_eq!(net, Some(format!("N{i}")));
        }
        // Every area against every corner would be 4 * n * n comparisons.
        assert!(left > 0);
        let mut none = 3;
        assert_eq!(corners.net(&objects[0].areas[0], &mut none), None);
        assert_eq!(none, 0);
        assert!(Corners::new(&[square(0.0, 0.0, None)]).is_none());
    }

    #[test]
    fn banded_point_tests_match_the_ring_tests() {
        // A ring with a slanted, an upright, and many short edges, and two holes.
        let area = Area {
            outer: circle(pt(0.0, 0.0), 10.0),
            holes: vec![
                rectangle(pt(-4.0, 0.0), 2.0, 9.0),
                circle(pt(4.0, 1.0), 3.0),
            ],
        };
        let (rings, banded) = (FlattenedArea::new(&area), BandedArea::new(&area));
        let mut left = usize::MAX;
        for i in -44..=44 {
            for j in -44..=44 {
                let p = pt(f64::from(i) * 0.25, f64::from(j) * 0.25);
                assert_eq!(banded.touches(p, &mut left), rings.touches(p), "{p:?}");
            }
        }
        for c in std::iter::once(&area.outer).chain(&area.holes) {
            for s in &c.segments {
                let p = shape::ends(s).0;
                for d in [-2e-6, -0.5e-6, 0.0, 0.5e-6, 2e-6] {
                    let p = pt(p.x + d, p.y);
                    assert_eq!(banded.touches(p, &mut left), rings.touches(p), "{p:?}");
                }
            }
        }
    }
}
