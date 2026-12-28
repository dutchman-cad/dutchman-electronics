//! How far a closed contour goes around a point, without a look at each of its edges.
//!
//! Seen from a point outside the box around some edges in a row, those edges together cover the
//! same angle as the straight line from the first start to the last end: they cannot go around
//! the point. So we halve the contour again and again and look into a half only where the point
//! lies in its box. The sum is the one over all edges, up to rounding.
use super::*;

/// The most edges of a stretch that is not halved.
const LEAF: usize = 8;
/// Millimeters: how far outside its box a point has to lie to be outside of a stretch. It keeps
/// the gaps at the joints, which are no longer than [`MEET`], small as seen from the point.
const OUTSIDE: f64 = 1e-3;

/// The box around an edge and its ends. The one of [`Edge::bounds`] is that of an arc's whole
/// circle, and the circle of a pour's rounded corner can hold much that the corner does not.
fn reach(edge: &Edge) -> n::Bounds {
    let ends = n::Bounds::around([edge.at(0.0), edge.at(1.0)].map(crate::point));
    match *edge {
        Edge::Line { .. } => ends,
        Edge::Arc {
            center,
            radius,
            start,
            sweep,
        } if sweep.abs() <= 180.0 => {
            let tops = [0.0, 90.0, 180.0, 270.0].into_iter().filter(|top| {
                let ahead = (top - start) * sweep.signum();
                ahead.rem_euclid(360.0) <= sweep.abs()
            });
            let tops = tops.map(|top| crate::point(on_circle(center, radius, top)));
            ends.with(&n::Bounds::around(tops))
        }
        Edge::Arc { .. } => ends.with(&boxed(edge.bounds())),
    }
}

/// Some edges of a contour in a row, each with the joint after it.
struct Stretch {
    first: usize,
    count: usize,
    around: n::Bounds,
    /// Where its first edge starts, and where the edge after it does.
    from: Point,
    to: Point,
    /// Its two halves; empty in a short one.
    halves: Vec<Stretch>,
}

impl Stretch {
    /// `next` is where the edge after these starts. The recursion is as deep as the logarithm of
    /// their number.
    fn new(edges: &[Edge], first: usize, next: Point) -> Stretch {
        let from = edges.first().map_or(next, |e| e.at(0.0));
        let mut stretch = Stretch {
            first,
            count: edges.len(),
            around: n::Bounds::around([crate::point(from), crate::point(next)]),
            from,
            to: next,
            halves: Vec::new(),
        };
        if edges.len() <= LEAF {
            for edge in edges {
                stretch.around = stretch.around.with(&reach(edge));
            }
            return stretch;
        }
        let (left, right) = edges.split_at(edges.len() / 2);
        let middle = right.first().map_or(next, |e| e.at(0.0));
        stretch.halves = vec![
            Stretch::new(left, first, middle),
            Stretch::new(right, first.saturating_add(left.len()), next),
        ];
        for half in &stretch.halves {
            stretch.around = stretch.around.with(&half.around);
        }
        stretch
    }
}

/// The stretches of one closed contour. It does not keep the edges: each call gets the same ones.
pub(super) struct Course(Stretch);

impl Course {
    pub(super) fn new(edges: &[Edge]) -> Course {
        let start = edges.first().map(|e| e.at(0.0)).unwrap_or_default();
        Course(Stretch::new(edges, 0, start))
    }

    /// The box around the contour, a little larger, outside of which it goes around no point.
    pub(super) fn bounds(&self) -> n::Bounds {
        self.0.around.grown(OUTSIDE)
    }

    /// The signed angle, in radians, that the contour covers seen from `p`, its joints included,
    /// without the edge number `skip`.
    pub(super) fn angle_from(
        &self,
        edges: &[Edge],
        p: Point,
        skip: Option<usize>,
        work: &mut WorkMeter,
    ) -> Result<f64, BudgetExceeded> {
        let place = n::Bounds::around([crate::point(p)]);
        let mut angle = 0.0;
        let mut open = vec![&self.0];
        while let Some(stretch) = open.pop() {
            work.spend(1)?;
            let end = stretch.first.saturating_add(stretch.count);
            let whole = !skip.is_some_and(|i| (stretch.first..end).contains(&i));
            if whole && !stretch.around.grown(OUTSIDE).touches(&place) {
                let line = Edge::Line {
                    from: stretch.from,
                    to: stretch.to,
                };
                angle += line.angle_from(p);
                continue;
            }
            if !stretch.halves.is_empty() {
                open.extend(&stretch.halves);
                continue;
            }
            work.spend(stretch.count as u64)?;
            let own = edges.get(stretch.first..end).unwrap_or_default();
            let next = own.iter().skip(1).map(|e| e.at(0.0)).chain([stretch.to]);
            for ((i, edge), next) in (stretch.first..end).zip(own).zip(next) {
                if skip != Some(i) {
                    angle += edge.angle_from(p);
                }
                let joint = Edge::Line {
                    from: edge.at(1.0),
                    to: next,
                };
                if joint.length() > 0.0 {
                    angle += joint.angle_from(p);
                }
            }
        }
        Ok(angle)
    }

    /// Whether the contour goes around `p`, as [`goes_around`] tells it.
    pub(super) fn goes_around(
        &self,
        edges: &[Edge],
        p: Point,
        work: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        let turned = self.angle_from(edges, p, None, work)?.abs();
        // Seen from a point on the contour it is half a turn, and rounding decides. Then all edges
        // are added up in their order, so that the answer does not depend on the stretches.
        if (turned - PI).abs() < 0.5 {
            work.spend(edges.len() as u64)?;
            return Ok(goes_around(edges, p));
        }
        Ok(turned > PI)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meter() -> WorkMeter {
        WorkMeter::new(&dutchman_board_core::Budget::default())
    }

    /// A gear of `teeth` teeth around (0, 0), its tips joined by arcs.
    fn gear(teeth: u32) -> Vec<Edge> {
        let step = 360.0 / f64::from(teeth);
        (0..teeth)
            .flat_map(|i| {
                let at = |radius: f64, part: f64| {
                    on_circle(
                        Point { x: 0.0, y: 0.0 },
                        radius,
                        (f64::from(i) + part) * step,
                    )
                };
                [
                    Edge::Line {
                        from: at(8.0, 0.0),
                        to: at(10.0, 0.25),
                    },
                    Edge::Arc {
                        center: Point { x: 0.0, y: 0.0 },
                        radius: 10.0,
                        start: (f64::from(i) + 0.25) * step,
                        sweep: 0.5 * step,
                    },
                    Edge::Line {
                        from: at(10.0, 0.75),
                        to: at(8.0, 1.0),
                    },
                ]
            })
            .collect()
    }

    #[test]
    fn the_angle_is_the_sum_over_all_edges() {
        let edges = gear(100);
        let course = Course::new(&edges);
        for i in 0..400u32 {
            let p = Point {
                x: f64::from(i % 20) * 1.13 - 10.9,
                y: f64::from(i / 20) * 1.17 - 11.1,
            };
            let sum: f64 = edges.iter().map(|e| e.angle_from(p)).sum();
            let quick = course.angle_from(&edges, p, None, &mut meter()).unwrap();
            assert!((sum - quick).abs() < 1e-6, "{p:?}: {sum} {quick}");
            let around = course.goes_around(&edges, p, &mut meter()).unwrap();
            assert_eq!(around, goes_around(&edges, p), "{p:?}");
        }
    }

    #[test]
    fn an_edge_can_be_left_out() {
        let edges = gear(100);
        let course = Course::new(&edges);
        for (i, edge) in edges.iter().enumerate().step_by(37) {
            let p = edge.at(0.5);
            let others = edges.iter().enumerate().filter(|(k, _)| *k != i);
            let sum: f64 = others.map(|(_, e)| e.angle_from(p)).sum();
            let quick = course.angle_from(&edges, p, Some(i), &mut meter()).unwrap();
            assert!((sum - quick).abs() < 1e-6, "{i}: {sum} {quick}");
        }
    }

    #[test]
    fn a_point_costs_little_beside_a_long_contour() {
        let edges = gear(20_000);
        let course = Course::new(&edges);
        let mut work = meter();
        for p in [(9.0, 0.5), (-3.0, 7.5), (20.0, 0.0)] {
            let p = Point { x: p.0, y: p.1 };
            course.goes_around(&edges, p, &mut work).unwrap();
        }
        assert!(work.used() < 10_000, "{}", work.used());
    }

    #[test]
    fn nothing_goes_around_nothing() {
        let course = Course::new(&[]);
        let p = Point { x: 1.0, y: 1.0 };
        assert!(!course.goes_around(&[], p, &mut meter()).unwrap());
    }
}
