//! Which drawn areas and mask openings fit in their drawing budget, chosen before any is drawn.
//!
//! An area's points are the points of its chords ([`points`]). While all areas of a board fit in
//! the budget for copper holes ([`PointBudgets::holes`]), we draw each as before. Past that, we
//! draw hairlines with fewer sides, give the areas [`PointBudgets::areas`] points, and keep the
//! largest first, so an outline drawn with a thin border never takes the place of its fill. The
//! higher budget is only for artwork whose edges do not pile up ([`crowded`]): the time to unite
//! polygons grows with the number of places where their edges meet, not only with their points.

use super::{Geometry, MAX_COORDINATE, MAX_REGION_HOLES};
use board_model::{Contour, Segment};
use rstar::{primitives::Rectangle, RTree, AABB};
use std::collections::BTreeMap;

/// The most points of drawn areas and mask openings on one board.
pub(super) const MAX_AREA_POINTS: usize = 2_000_000;
/// The most pairs of edges whose bounding boxes touch (each pair counted from both of its edges,
/// and each edge with itself) that areas may have when they use more points than
/// [`PointBudgets::holes`]. An outline that does not cross itself has about 3 per edge, and a
/// border of short strokes about 7.
const MAX_AREA_CROWDING: usize = 20_000_000;
/// An area whose arcs all have at most this radius, in mm (the round ends of a line up to
/// 0.02 mm wide), needs no [`super::MIN_CIRCLE_SIDES`]: the chord tolerance holds with few sides.
const HAIRLINE_RADIUS: f64 = 0.01;
/// The fewest sides of a whole circle that small. 8 sides stray at most 0.0008 mm from it.
const HAIRLINE_SIDES: f64 = 8.0;

/// The point budgets of one board.
#[derive(Clone, Copy)]
pub(super) struct PointBudgets {
    /// For copper-region holes. Stroked paths get an independent counter of the same size.
    pub(super) holes: usize,
    /// For drawn areas and mask openings.
    pub(super) areas: usize,
}

/// One drawn area or mask opening.
pub(super) struct Area<'a> {
    pub(super) outline: &'a Contour,
    pub(super) holes: &'a [Contour],
    /// The name of its layer, for the note.
    pub(super) layer: String,
}

/// What [`plan`] chose.
pub(super) struct Plan {
    /// For each area, in the given order, whether it is drawn.
    pub(super) keep: Vec<bool>,
    /// Hairlines are drawn with fewer sides.
    coarse: bool,
    /// The budget that was applied.
    pub(super) budget: usize,
    /// The higher budget was not given: the edges pile up.
    pub(super) crowded: bool,
    /// Areas left out, by layer name.
    pub(super) left_out: BTreeMap<String, usize>,
}

impl Plan {
    /// The geometry to draw `outline` with.
    pub(super) fn geometry(&self, geometry: &Geometry, outline: &Contour) -> Geometry {
        if self.coarse {
            hairline(geometry, outline)
        } else {
            *geometry
        }
    }

    /// The note's message, if any area was left out.
    pub(super) fn message(&self) -> Option<String> {
        let count = self
            .left_out
            .values()
            .fold(0usize, |n, c| n.saturating_add(*c));
        if count == 0 {
            return None;
        }
        let mut layers: Vec<String> = self
            .left_out
            .iter()
            .take(8)
            .map(|(name, n)| format!("{n} on {name:?}"))
            .collect();
        if self.left_out.len() > 8 {
            layers.push(format!("more on {} other layers", self.left_out.len() - 8));
        }
        let layers = layers.join(", ");
        let budget = self.budget;
        Some(if self.crowded {
            format!("{count} drawn area(s) left out, the smallest first: their edges cross or crowd too much to draw more than {budget} points ({layers})")
        } else {
            format!("{count} drawn area(s) left out, the smallest first: the drawing budget of {budget} points is used up ({layers})")
        })
    }
}

fn hairline(geometry: &Geometry, outline: &Contour) -> Geometry {
    let thin = outline.segments.iter().all(|s| match s {
        Segment::Line { .. } => true,
        Segment::Arc { radius, .. } => *radius <= HAIRLINE_RADIUS,
    });
    Geometry {
        min_sides: if thin {
            geometry.min_sides.min(HAIRLINE_SIDES)
        } else {
            geometry.min_sides
        },
        ..*geometry
    }
}

/// The points one contour is flattened to: those [`Geometry::arc_points`] emits.
fn contour_points(geometry: &Geometry, c: &Contour) -> usize {
    c.segments.iter().fold(0usize, |n, s| {
        n.saturating_add(match s {
            Segment::Line { .. } => 1,
            Segment::Arc { radius, .. } => geometry
                .arc_steps(*radius, s.sweep_deg().unwrap_or(360.0))
                .saturating_add(1),
        })
    })
}

/// The points an area is charged.
pub(super) fn points(geometry: &Geometry, outline: &Contour, holes: &[Contour]) -> usize {
    holes
        .iter()
        .take(MAX_REGION_HOLES)
        .fold(contour_points(geometry, outline), |n, c| {
            n.saturating_add(contour_points(geometry, c))
        })
}

/// The area a contour encloses, from its segments alone: the polygon through their ends, plus
/// the piece between each arc and its chord.
fn enclosed(c: &Contour) -> f64 {
    let mut ends = Vec::with_capacity(c.segments.len());
    let mut bulges = 0.0;
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => ends.push((from, to)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(360.0).to_radians();
                let at = |a: f64| board_model::Point {
                    x: center.x + radius * a.cos(),
                    y: center.y + radius * a.sin(),
                };
                let start = start_deg.to_radians();
                ends.push((at(start), at(start + sweep)));
                bulges += radius * radius * (sweep - sweep.sin()) / 2.0;
            }
        }
    }
    // Measured from the first point, so a small shape far from the origin keeps its digits.
    let Some(&(o, _)) = ends.first() else {
        return 0.0;
    };
    let chords: f64 = ends
        .iter()
        .map(|(a, b)| ((a.x - o.x) * (b.y - o.y) - (b.x - o.x) * (a.y - o.y)) / 2.0)
        .sum();
    (chords + bulges).abs()
}

/// How large an area is: what its outline encloses less its holes.
fn size(area: &Area) -> f64 {
    let size = area
        .holes
        .iter()
        .take(MAX_REGION_HOLES)
        .fold(enclosed(area.outline), |n, c| n - enclosed(c));
    if size.is_finite() {
        size.max(0.0)
    } else {
        0.0
    }
}

/// The bounding box of every edge of the flattened contour.
fn edges(geometry: &Geometry, c: &Contour, out: &mut Vec<Rectangle<[f64; 2]>>) {
    let mut ring = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, .. } => ring.push([from.x, from.y]),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(360.0);
                let steps = geometry.arc_steps(radius, sweep);
                for k in 0..=steps {
                    let a = (start_deg + sweep * k as f64 / steps as f64).to_radians();
                    ring.push([center.x + radius * a.cos(), center.y + radius * a.sin()]);
                }
            }
        }
    }
    let usable = |p: &[f64; 2]| p.iter().all(|v| v.abs() <= MAX_COORDINATE);
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if usable(a) && usable(b) && a != b {
            out.push(Rectangle::from_corners(*a, *b));
        }
    }
}

/// Whether more than `limit` pairs of edges have touching bounding boxes. It stops counting
/// there, so its own time is bounded too.
fn crowded(edges: Vec<Rectangle<[f64; 2]>>, limit: usize) -> bool {
    let tree = RTree::bulk_load(edges);
    let mut left = limit;
    for edge in tree.iter() {
        let bounds = AABB::from_corners(edge.lower(), edge.upper());
        let found = tree
            .locate_in_envelope_intersecting(&bounds)
            .take(left.saturating_add(1))
            .count();
        match left.checked_sub(found) {
            Some(rest) => left = rest,
            None => return true,
        }
    }
    false
}

/// Keeps the areas in `order` while their costs fit in `budget`; an area too large for what is
/// left is skipped, and smaller ones after it can still fit.
fn fill(order: &[usize], costs: &[usize], budget: usize) -> (Vec<bool>, usize) {
    let mut keep = vec![false; costs.len()];
    let mut left = budget;
    for &i in order {
        if let (Some(k), Some(&cost)) = (keep.get_mut(i), costs.get(i)) {
            if let Some(rest) = left.checked_sub(cost) {
                *k = true;
                left = rest;
            }
        }
    }
    (keep, budget - left)
}

/// Chooses which of `areas` are drawn.
pub(super) fn plan(geometry: &Geometry, areas: &[Area], budgets: PointBudgets) -> Plan {
    plan_within(geometry, areas, budgets, MAX_AREA_CROWDING)
}

fn plan_within(
    geometry: &Geometry,
    areas: &[Area],
    budgets: PointBudgets,
    crowding: usize,
) -> Plan {
    let mut plan = Plan {
        keep: vec![true; areas.len()],
        coarse: false,
        budget: budgets.holes,
        crowded: false,
        left_out: BTreeMap::new(),
    };
    let fine = areas.iter().fold(0usize, |n, a| {
        n.saturating_add(points(geometry, a.outline, a.holes))
    });
    if fine <= budgets.holes {
        return plan;
    }
    plan.coarse = true;
    plan.budget = budgets.areas;
    let costs: Vec<usize> = areas
        .iter()
        .map(|a| points(&hairline(geometry, a.outline), a.outline, a.holes))
        .collect();
    let sizes: Vec<f64> = areas.iter().map(size).collect();
    let mut order: Vec<usize> = (0..areas.len()).collect();
    // A stable sort: areas of one size stay in the file's order.
    order.sort_by(|&a, &b| {
        let of = |i: usize| sizes.get(i).copied().unwrap_or(0.0);
        of(b).total_cmp(&of(a))
    });
    let (keep, used) = fill(&order, &costs, budgets.areas);
    plan.keep = keep;
    if used > budgets.holes {
        let mut boxes = Vec::new();
        for (area, _) in areas.iter().zip(&plan.keep).filter(|(_, k)| **k) {
            let geometry = hairline(geometry, area.outline);
            for c in std::iter::once(area.outline).chain(area.holes.iter().take(MAX_REGION_HOLES)) {
                edges(&geometry, c, &mut boxes);
            }
        }
        if crowded(boxes, crowding) {
            plan.crowded = true;
            plan.budget = budgets.holes;
            plan.keep = fill(&order, &costs, budgets.holes).0;
        }
    }
    for (area, _) in areas.iter().zip(&plan.keep).filter(|(_, k)| !**k) {
        let n = plan.left_out.entry(area.layer.clone()).or_default();
        *n = n.saturating_add(1);
    }
    plan
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use board_model::Point;

    fn ring(points: &[(f64, f64)]) -> Contour {
        Contour {
            segments: points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(&(x, y), &(u, v))| Segment::Line {
                    from: Point { x, y },
                    to: Point { x: u, y: v },
                })
                .collect(),
        }
    }

    fn geometry() -> Geometry {
        Geometry::for_format(true, false)
    }

    #[test]
    fn edges_that_pile_up_keep_the_lower_budget() {
        // Twenty identical squares: every edge meets 20 of its own copies and 40 neighbors.
        let square = ring(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        let areas: Vec<Area> = (0..20)
            .map(|_| Area {
                outline: &square,
                holes: &[],
                layer: "F.Mask".into(),
            })
            .collect();
        let budgets = PointBudgets {
            holes: 40,
            areas: 1000,
        };
        let free = plan_within(&geometry(), &areas, budgets, 4800);
        assert!(!free.crowded && free.keep.iter().all(|k| *k));
        let piled = plan_within(&geometry(), &areas, budgets, 4799);
        assert!(piled.crowded);
        assert_eq!(piled.keep.iter().filter(|k| **k).count(), 10);
        assert_eq!(
            piled.message().unwrap(),
            "10 drawn area(s) left out, the smallest first: their edges cross or crowd too much to draw more than 40 points (10 on \"F.Mask\")"
        );
    }

    #[test]
    fn a_circle_and_its_ring_are_ranked_by_what_they_enclose() {
        let circle = |radius| Contour {
            segments: vec![Segment::Arc {
                center: Point { x: 100.0, y: 100.0 },
                radius,
                start_deg: 0.0,
                end_deg: 0.0,
                clockwise: false,
            }],
        };
        let hole = [circle(1.0)];
        let area = Area {
            outline: &circle(2.0),
            holes: &hole,
            layer: String::new(),
        };
        assert!((size(&area) - 3.0 * std::f64::consts::PI).abs() < 1e-9);
    }
}
