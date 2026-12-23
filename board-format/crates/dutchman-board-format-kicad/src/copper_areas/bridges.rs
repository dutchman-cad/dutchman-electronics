//! Joining the holes of a region to its outer contour.
//!
//! A plane on a large board has thousands of holes. Looking through the whole ring, and copying
//! it, for each of them would grow with the square of their number. We keep the ring as a linked
//! list and find the contour on a hole's left through an index of the edges.
use super::{contour_edges, near, opens_toward, ray_hit, Bend, Corner, SAME_POINT};
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::{Bounds, BoxIndex, Point};
use std::collections::BTreeMap;

/// Millimeters: how much farther than a place we look, so that rounding hides nothing.
const SLACK: f64 = 2.0 * SAME_POINT;
/// Millimeters: the size of one cell of the corner table.
const CELL: f64 = 4.0 * SAME_POINT;

/// A corner of the ring with its neighbors.
struct Link {
    corner: Corner,
    previous: usize,
    next: usize,
    /// The contour edge that leaves this corner, or a part of it. `None` for a bridge.
    edge: Option<usize>,
}

/// Where a bridge leaves the ring.
struct Landing {
    /// The link the bridge starts from, or whose edge it divides.
    at: usize,
    to: Point,
    split: bool,
    /// The arc before the bridge and the arc after it.
    before: Option<Bend>,
    after: Option<Bend>,
}

struct Chain {
    links: Vec<Link>,
    /// The boxes of all contour edges, those of holes that are not joined yet included.
    edges: BoxIndex,
    /// For each contour edge, the links that its parts leave from; none before it is joined.
    parts: Vec<Vec<usize>>,
    /// The links by place, in cells of [`CELL`].
    places: BTreeMap<(i64, i64), Vec<usize>>,
}

/// The ring with every hole joined to the nearest contour on its left. The holes come in order
/// of their leftmost points, where each one starts. `None` when a hole touches the ring or lies
/// outside the copper.
pub(super) fn join(
    ring: &[Corner],
    holes: &[Vec<Corner>],
    meter: &mut WorkMeter,
) -> Result<Option<Vec<Corner>>, BudgetExceeded> {
    let contours = std::iter::once(ring).chain(holes.iter().map(Vec::as_slice));
    let edges = contour_edges(contours);
    meter.spend(edges.len() as u64)?;
    let mut chain = Chain {
        links: Vec::with_capacity(edges.len()),
        edges: BoxIndex::new(edges.iter().map(|e| e.bounds)),
        parts: vec![Vec::new(); edges.len()],
        places: BTreeMap::new(),
    };
    for (i, corner) in ring.iter().enumerate() {
        chain.add(*corner, Some(i));
    }
    chain.close(0, ring.len());
    let mut first = ring.len();
    for hole in holes {
        if !chain.bridge(hole, first, meter)? {
            return Ok(None);
        }
        first += hole.len();
    }
    Ok(Some(chain.corners()))
}

fn cell(p: Point) -> (i64, i64) {
    ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64)
}

impl Chain {
    /// Adds a link that has no neighbors yet, and returns its number.
    fn add(&mut self, corner: Corner, edge: Option<usize>) -> usize {
        let number = self.links.len();
        self.links.push(Link {
            corner,
            previous: number,
            next: number,
            edge,
        });
        if let Some(parts) = edge.and_then(|e| self.parts.get_mut(e)) {
            parts.push(number);
        }
        self.places.entry(cell(corner.at)).or_default().push(number);
        number
    }

    fn connect(&mut self, a: usize, b: usize) {
        if let Some(link) = self.links.get_mut(a) {
            link.next = b;
        }
        if let Some(link) = self.links.get_mut(b) {
            link.previous = a;
        }
    }

    /// Connects the links from `first` up to `end` into a circle.
    fn close(&mut self, first: usize, end: usize) {
        for i in first..end {
            self.connect(i, if i + 1 < end { i + 1 } else { first });
        }
    }

    fn corner(&self, link: usize) -> Option<&Corner> {
        self.links.get(link).map(|l| &l.corner)
    }

    fn next(&self, link: usize) -> Option<Point> {
        Some(self.corner(self.links.get(link)?.next)?.at)
    }

    /// The nearest contour straight to the left of `from`: its X, and every link whose edge is
    /// met there, with the place along its arc.
    #[allow(clippy::type_complexity)]
    fn left_of(
        &self,
        from: Point,
        meter: &mut WorkMeter,
    ) -> Result<(f64, Vec<(usize, Option<f64>)>), BudgetExceeded> {
        let mut nearest = f64::NEG_INFINITY;
        let mut met = Vec::new();
        let mut place = Bounds {
            left: f64::NEG_INFINITY,
            ..Bounds::around([from]).grown(SLACK)
        };
        self.edges
            .visit(&mut place, meter, &mut |edge, place, meter| {
                for &link in self.parts.get(edge).into_iter().flatten() {
                    meter.spend(1)?;
                    let ends = self.corner(link).zip(self.next(link));
                    let Some((x, along)) = ends.and_then(|(a, b)| ray_hit(a, b, from)) else {
                        continue;
                    };
                    if x > nearest {
                        nearest = x;
                        met.clear();
                        // What lies farther left does not matter any more.
                        place.left = x - SLACK;
                    }
                    if x == nearest {
                        met.push((link, along));
                    }
                }
                Ok(())
            })?;
        Ok((nearest, met))
    }

    /// The links at a point.
    fn at(&self, p: Point) -> Vec<usize> {
        let (x, y) = cell(p);
        let mut found = Vec::new();
        for i in x.saturating_sub(1)..=x.saturating_add(1) {
            for j in y.saturating_sub(1)..=y.saturating_add(1) {
                let links = self.places.get(&(i, j)).into_iter().flatten();
                found.extend(
                    links.filter(|l| self.corner(**l).is_some_and(|c| near(c.at, p, SAME_POINT))),
                );
            }
        }
        found
    }

    /// Which of the links comes first on the way around the ring.
    fn first(&self, of: &[usize], meter: &mut WorkMeter) -> Result<Option<usize>, BudgetExceeded> {
        if of.len() < 2 {
            return Ok(of.first().copied());
        }
        let mut at = 0;
        for _ in 0..self.links.len() {
            meter.spend(1)?;
            if of.contains(&at) {
                return Ok(Some(at));
            }
            at = self.links.get(at).map_or(0, |l| l.next);
        }
        Ok(None)
    }

    fn opens(&self, link: usize, target: Point) -> bool {
        let Some(own) = self.links.get(link) else {
            return false;
        };
        match (self.corner(own.previous), self.next(link)) {
            (Some(previous), Some(next)) => opens_toward(previous, &own.corner, next, target),
            _ => false,
        }
    }

    /// The place where the ray to the left from `from` meets the ring, when copper lies between
    /// them. `x` and `met` come from [`Chain::left_of`].
    fn landing(
        &self,
        from: Point,
        x: f64,
        met: &[(usize, Option<f64>)],
        meter: &mut WorkMeter,
    ) -> Result<Option<Landing>, BudgetExceeded> {
        let to = Point::new(x, from.y);
        let corners = self.at(to);
        meter.spend(corners.len() as u64)?;
        if !corners.is_empty() {
            return self.corner_landing(corners, from, meter);
        }
        let links: Vec<usize> = met.iter().map(|(link, _)| *link).collect();
        let at = self.first(&links, meter)?;
        let Some((at, corner)) = at.and_then(|at| Some((at, self.corner(at)?))) else {
            return Ok(None);
        };
        // Copper is on the left of the ring's direction, so the edge must run down here.
        // Where the ray only grazes an arc, the copper must be outside its circle.
        let along = met.iter().find(|(l, _)| *l == at).and_then(|(_, a)| *a);
        let (before, after) = match (corner.bend, along) {
            (Some(bend), Some(along)) => {
                if (x >= bend.center.x) != (bend.sweep < 0.0) {
                    return Ok(None);
                }
                let (before, after) = bend.split(along);
                (Some(before), Some(after))
            }
            _ if self.next(at).is_none_or(|next| next.y >= corner.at.y) => return Ok(None),
            _ => (None, None),
        };
        Ok(Some(Landing {
            at,
            to,
            split: true,
            before,
            after,
        }))
    }

    /// A bridge from one of the links at a corner. Bridges pass a corner more than once; we take
    /// the pass that opens toward the hole.
    fn corner_landing(
        &self,
        corners: Vec<usize>,
        from: Point,
        meter: &mut WorkMeter,
    ) -> Result<Option<Landing>, BudgetExceeded> {
        let open: Vec<usize> = corners
            .into_iter()
            .filter(|l| self.opens(*l, from))
            .collect();
        let at = self.first(&open, meter)?;
        Ok(at.and_then(|at| {
            let corner = self.corner(at)?;
            Some(Landing {
                at,
                to: corner.at,
                split: false,
                before: None,
                after: corner.bend,
            })
        }))
    }

    /// The nearest corner that the ray to the left from `from` passes by within [`SAME_POINT`],
    /// not farther than `x`. Beside an edge that is almost level, the ray can miss the near end by
    /// less than that and meet the far one. A bridge must end at such a corner: one that ran on
    /// past it would lie along the bridge or the edge that leaves the corner, and the ring could
    /// cross itself there.
    fn passed(
        &self,
        from: Point,
        x: f64,
        meter: &mut WorkMeter,
    ) -> Result<Option<Point>, BudgetExceeded> {
        let mut nearest: Option<Point> = None;
        let mut place = Bounds {
            left: x - SLACK,
            ..Bounds::around([from]).grown(SLACK)
        };
        self.edges.visit(&mut place, meter, &mut |edge, _, meter| {
            for &link in self.parts.get(edge).into_iter().flatten() {
                meter.spend(1)?;
                let ends = [self.corner(link).map(|c| c.at), self.next(link)];
                for p in ends.into_iter().flatten() {
                    if (p.y - from.y).abs() <= SAME_POINT
                        && p.x <= from.x
                        && p.x >= x - SAME_POINT
                        && nearest.is_none_or(|n| p.x > n.x)
                    {
                        nearest = Some(p);
                    }
                }
            }
            Ok(())
        })?;
        Ok(nearest.filter(|p| !near(*p, from, SAME_POINT)))
    }

    /// Joins one hole, whose edges are numbered from `first`. False when the hole touches the
    /// ring or lies outside the copper.
    fn bridge(
        &mut self,
        hole: &[Corner],
        first: usize,
        meter: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        let Some(from) = hole.first().map(|c| c.at) else {
            return Ok(false);
        };
        let (x, met) = self.left_of(from, meter)?;
        if met.is_empty() || near(Point::new(x, from.y), from, SAME_POINT) {
            return Ok(false);
        }
        let passed = self.passed(from, x, meter)?;
        let mut landing = None;
        if let Some(corner) = passed {
            let corners = self.at(corner);
            meter.spend(corners.len() as u64)?;
            landing = self.corner_landing(corners, from, meter)?;
        }
        if landing.is_none() {
            landing = self.landing(from, x, &met, meter)?;
        }
        let Some(Landing {
            at,
            to,
            split,
            before,
            after,
        }) = landing
        else {
            return Ok(false);
        };
        let Some((edge, end)) = self.links.get(at).map(|own| (own.edge, own.next)) else {
            return Ok(false);
        };
        if let Some(link) = self.links.get_mut(at) {
            link.corner.bend = before;
            if !split {
                // The bridge leaves from here now, and the edge from the end of the way back.
                link.edge = None;
                if let Some(parts) = edge.and_then(|e| self.parts.get_mut(e)) {
                    parts.retain(|l| *l != at);
                }
            }
        }
        let straight = |at: Point| Corner { at, bend: None };
        let mut last = at;
        if split {
            let link = self.add(straight(to), None);
            self.connect(last, link);
            last = link;
        }
        for (i, corner) in hole.iter().enumerate() {
            let link = self.add(*corner, Some(first + i));
            self.connect(last, link);
            last = link;
        }
        for (corner, edge) in [
            (straight(from), None),
            (
                Corner {
                    at: to,
                    bend: after,
                },
                edge,
            ),
        ] {
            let link = self.add(corner, edge);
            self.connect(last, link);
            last = link;
        }
        self.connect(last, end);
        Ok(true)
    }

    /// The corners in order, from the first corner of the outer contour.
    fn corners(&self) -> Vec<Corner> {
        let mut out = Vec::with_capacity(self.links.len());
        let mut at = 0;
        for _ in 0..self.links.len() {
            let Some(link) = self.links.get(at) else {
                break;
            };
            out.push(link.corner);
            at = link.next;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::{start_leftmost, Bend};
    use super::*;
    use dutchman_board_core::Budget;

    fn line(x: f64, y: f64) -> Corner {
        Corner {
            at: Point::new(x, y),
            bend: None,
        }
    }

    /// A clockwise rectangle, the way holes run.
    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Vec<Corner> {
        vec![
            line(x, y),
            line(x, y + height),
            line(x + width, y + height),
            line(x + width, y),
        ]
    }

    /// A clockwise circle of two half turns.
    fn circle(x: f64, y: f64, radius: f64) -> Vec<Corner> {
        let half = |start: f64, x: f64| Corner {
            at: Point::new(x, y),
            bend: Some(Bend {
                center: Point::new(x + if start == 0.0 { -radius } else { radius }, y),
                radius,
                start,
                sweep: -180.0,
            }),
        };
        vec![half(180.0, x - radius), half(0.0, x + radius)]
    }

    fn sorted(mut holes: Vec<Vec<Corner>>) -> Vec<Vec<Corner>> {
        holes.iter_mut().for_each(start_leftmost);
        holes.sort_by(|a, b| {
            let (a, b) = (a[0].at, b[0].at);
            a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
        });
        holes
    }

    /// Joins one hole by looking at every edge of the ring. This is the reference for the order
    /// of the corners: a file must not change because the search became faster.
    fn joined_simply(ring: &[Corner], hole: &[Corner]) -> Option<Vec<Corner>> {
        let from = hole[0].at;
        let next = |i: usize| ring[(i + 1) % ring.len()].at;
        let mut best: Option<(usize, f64, Option<f64>)> = None;
        for (i, a) in ring.iter().enumerate() {
            if let Some((x, along)) = ray_hit(a, next(i), from) {
                if best.is_none_or(|(_, found, _)| x > found) {
                    best = Some((i, x, along));
                }
            }
        }
        let (mut at, x, along) = best?;
        let mut to = Point::new(x, from.y);
        if near(to, from, SAME_POINT) {
            return None;
        }
        let straight = |at: Point| Corner { at, bend: None };
        let (mut out, after) = if ring.iter().any(|c| near(c.at, to, SAME_POINT)) {
            at = (0..ring.len()).find(|&i| {
                let previous = &ring[(i + ring.len() - 1) % ring.len()];
                near(ring[i].at, to, SAME_POINT) && opens_toward(previous, &ring[i], next(i), from)
            })?;
            to = ring[at].at;
            (ring[..at].to_vec(), ring[at].bend)
        } else {
            let corner = ring[at];
            let (before, after) = match (corner.bend, along) {
                (Some(bend), Some(along)) => {
                    if (x >= bend.center.x) != (bend.sweep < 0.0) {
                        return None;
                    }
                    let (before, after) = bend.split(along);
                    (Some(before), Some(after))
                }
                _ if next(at).y >= corner.at.y => return None,
                _ => (None, None),
            };
            let mut out = ring[..at].to_vec();
            out.push(Corner {
                at: corner.at,
                bend: before,
            });
            (out, after)
        };
        out.push(straight(to));
        out.extend_from_slice(hole);
        out.push(straight(from));
        out.push(Corner {
            at: to,
            bend: after,
        });
        out.extend_from_slice(&ring[at + 1..]);
        Some(out)
    }

    fn compare(ring: &[Corner], holes: Vec<Vec<Corner>>) -> Option<Vec<Corner>> {
        let holes = sorted(holes);
        let expected = holes
            .iter()
            .try_fold(ring.to_vec(), |ring, hole| joined_simply(&ring, hole));
        let mut meter = WorkMeter::new(&Budget::default());
        let found = join(ring, &holes, &mut meter);
        assert!(found.is_ok(), "the work limit is far away");
        let found = found.ok().flatten();
        assert_eq!(found, expected);
        found
    }

    fn outer() -> Vec<Corner> {
        vec![
            line(0.0, 0.0),
            line(40.0, 0.0),
            line(40.0, 40.0),
            line(0.0, 40.0),
        ]
    }

    #[test]
    fn holes_in_rows_and_columns_join_in_the_same_order() {
        let grid = |shape: fn(f64, f64) -> Vec<Corner>| -> Vec<Vec<Corner>> {
            (0..225)
                .map(|i| shape(f64::from(i % 15) * 2.0 + 2.0, f64::from(i / 15) * 2.0 + 2.0))
                .collect()
        };
        for shape in [
            (|x, y| rectangle(x, y, 1.0, 1.0)) as fn(f64, f64) -> Vec<Corner>,
            |x, y| circle(x, y, 0.5),
        ] {
            let ring = compare(&outer(), grid(shape)).unwrap_or_default();
            assert!(ring.len() > 225 * 4);
        }
    }

    #[test]
    fn scattered_holes_of_all_shapes_join_in_the_same_order() {
        // Each cell of a grid gets a hole of its own place, size, and shape.
        let mut seed = 7u32;
        let mut number = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f64::from(seed >> 16) / 65_536.0
        };
        for _ in 0..20 {
            let holes = (0..150)
                .map(|i| {
                    let x = f64::from(i % 15) * 2.5 + 1.0 + number();
                    let y = f64::from(i / 15) * 2.5 + 1.0 + number();
                    let size = 0.2 + number() * 0.3;
                    match i % 3 {
                        0 => rectangle(x, y, size, size * 2.0),
                        1 => circle(x, y, size),
                        _ => vec![line(x, y), line(x + size, y + size), line(x + size, y)],
                    }
                })
                .collect();
            assert!(compare(&outer(), holes).is_some());
        }
    }

    #[test]
    fn bridges_to_corners_join_in_the_same_order() {
        // The notch gives the outer contour a corner that points at the holes in one row.
        let ring = vec![
            line(0.0, 0.0),
            line(40.0, 0.0),
            line(40.0, 40.0),
            line(0.0, 40.0),
            line(0.0, 21.0),
            line(5.0, 20.0),
            line(0.0, 19.0),
        ];
        let holes = vec![
            rectangle(10.0, 20.0, 2.0, 2.0),
            rectangle(14.0, 20.0, 2.0, 2.0),
            rectangle(14.0, 14.0, 2.0, 5.0),
            circle(20.0, 20.0, 1.0),
            circle(24.0, 20.0, 1.0),
        ];
        assert!(compare(&ring, holes).is_some());
    }

    #[test]
    fn a_hole_level_with_an_almost_level_edge_joins_its_near_end() {
        // A notch 10 wide whose edges fall 0.000000002 mm away from level. Each hole starts
        // 0.0000000005 mm past the near end of one of them, so its ray meets the far end.
        let ring = vec![
            line(0.0, 0.0),
            line(40.0, 0.0),
            line(40.0, 30.0),
            line(0.0, 30.0),
            line(0.0, 20.0),
            line(10.0, 20.000_000_002),
            line(10.0, 9.999_999_998),
            line(0.0, 10.0),
        ];
        let below = vec![
            line(15.0, 9.999_999_997_5),
            line(18.0, 9.0),
            line(18.0, 7.0),
        ];
        let above = rectangle(15.0, 20.000_000_002_5, 3.0, 3.0);
        let mut meter = WorkMeter::new(&Budget::default());
        let found = join(&ring, &[below.clone(), above.clone()], &mut meter);
        let found = found.ok().flatten().unwrap_or_default();
        let mut expected = ring[..6].to_vec();
        expected.extend_from_slice(&above);
        expected.extend([above[0], ring[5], ring[6]]);
        expected.extend_from_slice(&below);
        expected.extend([below[0], ring[6], ring[7]]);
        assert_eq!(found, expected);
    }

    #[test]
    fn a_bridge_ends_at_a_corner_that_it_would_run_past() {
        // The bottom edge of the left hole rises by 0.00000007 mm, and the right hole starts
        // level with its left end. A straight bridge would run under its right end and on to the
        // left one, along the edge.
        let near_end = Point::new(6.0, 5.000_000_07);
        let left = vec![
            line(5.0, 5.0),
            line(5.0, 8.0),
            line(6.0, 8.0),
            line(near_end.x, near_end.y),
        ];
        let right = rectangle(10.0, 5.0, 1.0, 1.0);
        let mut meter = WorkMeter::new(&Budget::default());
        let found = join(&outer(), &[left, right], &mut meter);
        let found = found.ok().flatten().unwrap_or_default();
        let bridged = found
            .windows(2)
            .any(|pair| pair[0].at == near_end && pair[1].at == Point::new(10.0, 5.0));
        assert!(bridged, "{found:?}");
    }

    #[test]
    fn holes_that_cannot_be_joined_are_refused_alike() {
        // One hole starts on the outer contour, and one lies outside it.
        assert!(compare(&outer(), vec![rectangle(0.0, 5.0, 1.0, 1.0)]).is_none());
        assert!(compare(&outer(), vec![rectangle(50.0, 5.0, 1.0, 1.0)]).is_none());
        assert!(compare(&outer(), vec![rectangle(-5.0, 5.0, 1.0, 1.0)]).is_none());
    }
}
