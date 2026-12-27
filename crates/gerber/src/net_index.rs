//! A grid over the copper objects of a set, so a drill hit finds the objects it touches without
//! being compared to every object.

use std::sync::Arc;

use board_model::Point;

use crate::shape::{Area, Bounds, FlattenedArea};

/// Cells along each axis. The grid never has more than `(CELLS + 1)` squared cells.
const CELLS: f64 = 128.0;
/// An object that would fill more cells than this goes in a list every query checks instead.
const MAX_SPAN: usize = 4096;
/// The slack of [`FlattenedArea::touches`], in mm.
const SLACK: f64 = 1e-6;
/// The most object references all cells hold together; an object past it goes in the list every
/// query checks, so a hostile set costs time, bounded by the caller's check budget, not memory.
const MAX_CELL_ENTRIES: usize = 4_000_000;

struct Entry {
    area: FlattenedArea,
    net: Option<Arc<str>>,
}

/// What the objects at a point say about its net.
#[derive(Debug, PartialEq)]
pub(crate) struct Hit<'a> {
    /// The one net every touching object names, when there is one.
    pub net: Option<&'a str>,
    /// True when a touching object names no net, or two name different nets, or the check
    /// budget ran out before every candidate was tested.
    pub ambiguous: bool,
}

pub(crate) struct NetIndex {
    min: Point,
    cell: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<usize>>,
    large: Vec<usize>,
    entries: Vec<Entry>,
}

impl NetIndex {
    /// Indexes each area of `objects` (an area's holes are ignored, as a solid is tested).
    pub(crate) fn new<'a>(
        objects: impl IntoIterator<Item = (&'a Area, Option<&'a Arc<str>>)>,
    ) -> Self {
        let mut found = Vec::new();
        for (area, net) in objects {
            let solid = Area::solid(area.outer.clone());
            let Some(bounds) = solid.bounds() else {
                continue;
            };
            found.push((FlattenedArea::new(&solid), net, bounds));
        }
        Self::build(found)
    }

    /// Indexes each area of `objects`; a point in a hole of an area does not touch it.
    pub(crate) fn with_holes<'a>(
        objects: impl IntoIterator<Item = (&'a Area, Option<&'a Arc<str>>)>,
    ) -> Self {
        let found = objects
            .into_iter()
            .filter_map(|(area, net)| Some((FlattenedArea::new(area), net, area.bounds()?)))
            .collect();
        Self::build(found)
    }

    fn build(found: Vec<(FlattenedArea, Option<&Arc<str>>, Bounds)>) -> Self {
        let mut entries = Vec::new();
        let mut boxes: Vec<Bounds> = Vec::new();
        for (area, net, bounds) in found {
            entries.push(Entry {
                area,
                net: net.cloned(),
            });
            boxes.push(bounds);
        }
        let all = boxes.iter().copied().reduce(Bounds::join);
        let (min, max) = match all {
            Some(b) => (b.min, b.max),
            None => (Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 0.0 }),
        };
        let extent = (max.x - min.x).max(max.y - min.y);
        let cell = if extent.is_finite() && extent > 0.0 {
            (extent / CELLS).max(1e-6)
        } else {
            1.0
        };
        let cols = Self::count(max.x - min.x, cell);
        let rows = Self::count(max.y - min.y, cell);
        let mut index = NetIndex {
            min,
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols.saturating_mul(rows)],
            large: Vec::new(),
            entries,
        };
        let mut placed = 0usize;
        for (id, b) in boxes.iter().enumerate() {
            let (c0, c1) = (index.col(b.min.x - SLACK), index.col(b.max.x + SLACK));
            let (r0, r1) = (index.row(b.min.y - SLACK), index.row(b.max.y + SLACK));
            let span = c1
                .saturating_sub(c0)
                .saturating_add(1)
                .saturating_mul(r1.saturating_sub(r0).saturating_add(1));
            if span > MAX_SPAN || placed.saturating_add(span) > MAX_CELL_ENTRIES {
                index.large.push(id);
                continue;
            }
            placed = placed.saturating_add(span);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    let at = r.saturating_mul(cols).saturating_add(c);
                    if let Some(list) = index.cells.get_mut(at) {
                        list.push(id);
                    }
                }
            }
        }
        index
    }

    fn count(length: f64, cell: f64) -> usize {
        let n = (length / cell).ceil();
        if (0.0..CELLS * 2.0).contains(&n) {
            (n as usize).saturating_add(1)
        } else {
            1
        }
    }

    fn col(&self, x: f64) -> usize {
        Self::clamp((x - self.min.x) / self.cell, self.cols)
    }

    fn row(&self, y: f64) -> usize {
        Self::clamp((y - self.min.y) / self.cell, self.rows)
    }

    fn clamp(position: f64, count: usize) -> usize {
        let last = count.saturating_sub(1);
        if position.is_finite() && position > 0.0 {
            (position.floor() as usize).min(last)
        } else {
            0
        }
    }

    /// The net the objects touching `p` agree on, and whether they disagree. Each candidate
    /// tested spends one of `checks_left`; when none are left the hit is ambiguous.
    pub(crate) fn at(&self, p: Point, checks_left: &mut usize) -> Hit<'_> {
        let mut hit = Hit {
            net: None,
            ambiguous: false,
        };
        // A point outside the grid touches nothing except a large object.
        let inside = p.x >= self.min.x - SLACK
            && p.y >= self.min.y - SLACK
            && p.x.is_finite()
            && p.y.is_finite();
        let cell = if inside {
            self.cells
                .get(
                    self.row(p.y)
                        .saturating_mul(self.cols)
                        .saturating_add(self.col(p.x)),
                )
                .map(Vec::as_slice)
        } else {
            None
        };
        for &id in cell.unwrap_or_default().iter().chain(&self.large) {
            if *checks_left == 0 {
                hit.ambiguous = true;
                break;
            }
            *checks_left -= 1;
            let Some(entry) = self.entries.get(id) else {
                continue;
            };
            if !entry.area.touches(p) {
                continue;
            }
            match (hit.net, entry.net.as_deref()) {
                (None, Some(n)) => hit.net = Some(n),
                (Some(a), Some(b)) if a == b => (),
                _ => hit.ambiguous = true,
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::{Contour, Segment};

    fn square(x: f64, y: f64, side: f64) -> Area {
        let corners = [
            Point { x, y },
            Point { x: x + side, y },
            Point {
                x: x + side,
                y: y + side,
            },
            Point { x, y: y + side },
        ];
        Area::solid(Contour {
            segments: corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        })
    }

    #[test]
    fn a_point_takes_the_net_of_the_object_it_touches() {
        let a: Arc<str> = "A".into();
        let b: Arc<str> = "B".into();
        let one = square(0.0, 0.0, 1.0);
        let two = square(5.0, 5.0, 1.0);
        let big = square(-10.0, -10.0, 100.0);
        let index = NetIndex::new([(&one, Some(&a)), (&two, Some(&b))]);
        let at = |x, y| index.at(Point { x, y }, &mut usize::MAX.clone());
        assert_eq!(
            at(0.5, 0.5),
            Hit {
                net: Some("A"),
                ambiguous: false
            }
        );
        assert_eq!(
            at(5.5, 5.5),
            Hit {
                net: Some("B"),
                ambiguous: false
            }
        );
        assert_eq!(
            at(3.0, 3.0),
            Hit {
                net: None,
                ambiguous: false
            }
        );
        assert_eq!(
            at(-50.0, 70.0),
            Hit {
                net: None,
                ambiguous: false
            }
        );
        // Objects that agree, disagree, or name no net.
        let index = NetIndex::new([(&one, Some(&a)), (&big, Some(&a))]);
        assert_eq!(
            index
                .at(Point { x: 0.5, y: 0.5 }, &mut usize::MAX.clone())
                .net,
            Some("A")
        );
        assert!(
            !index
                .at(Point { x: 0.5, y: 0.5 }, &mut usize::MAX.clone())
                .ambiguous
        );
        let index = NetIndex::new([(&one, Some(&a)), (&big, Some(&b))]);
        assert!(
            index
                .at(Point { x: 0.5, y: 0.5 }, &mut usize::MAX.clone())
                .ambiguous
        );
        let index = NetIndex::new([(&one, None)]);
        assert!(
            index
                .at(Point { x: 0.5, y: 0.5 }, &mut usize::MAX.clone())
                .ambiguous
        );
    }

    #[test]
    fn twenty_thousand_objects_and_drills_match_in_under_two_seconds() {
        let nets: Vec<Arc<str>> = (0..20_000).map(|i| format!("N{i}").into()).collect();
        let squares: Vec<Area> = (0..20_000)
            .map(|i| square((i % 150) as f64 * 2.0, (i / 150) as f64 * 2.0, 1.0))
            .collect();
        let start = std::time::Instant::now();
        let index = NetIndex::new(squares.iter().zip(nets.iter().map(Some)));
        let mut matched = 0usize;
        for i in 0..20_000 {
            let hit = index.at(
                Point {
                    x: (i % 150) as f64 * 2.0 + 0.5,
                    y: (i / 150) as f64 * 2.0 + 0.5,
                },
                &mut usize::MAX.clone(),
            );
            if hit.net == Some(format!("N{i}").as_str()) && !hit.ambiguous {
                matched += 1;
            }
        }
        assert_eq!(matched, 20_000);
        let limit = if cfg!(debug_assertions) { 20 } else { 2 };
        assert!(start.elapsed() < std::time::Duration::from_secs(limit));
    }

    #[test]
    fn a_spent_check_budget_leaves_the_net_unspecified() {
        let a: Arc<str> = "A".into();
        let one = square(0.0, 0.0, 1.0);
        let index = NetIndex::new([(&one, Some(&a))]);
        let mut left = 1;
        let first = index.at(Point { x: 0.5, y: 0.5 }, &mut left);
        assert_eq!(
            first,
            Hit {
                net: Some("A"),
                ambiguous: false
            }
        );
        assert_eq!(left, 0);
        let second = index.at(Point { x: 0.5, y: 0.5 }, &mut left);
        assert!(second.ambiguous);
    }
}
