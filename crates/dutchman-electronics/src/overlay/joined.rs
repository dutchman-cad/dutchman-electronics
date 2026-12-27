//! We unite saved outlines by area, regardless of ring direction or self-contact.
use geo::algorithm::bool_ops::FillRule;
use geo::orient::{Direction, Orient};
use geo::winding_order::{Winding, WindingOrder};
use geo::{Area, BooleanOps, MultiPolygon, Polygon};

/// The area, in square millimeters, that the solver's rounding of one outline can change.
const SAME_AREA: f64 = 1e-5;

/// Clean outlines stay exactly as they are. Only one that touches or crosses itself is resolved
/// first, and then all are joined at once. We never join pair by pair: each join rounds on a grid
/// of its own, and the thousands of touching strips of a bitmap then get gaps between them and lose
/// whole parts. The caller has already charged the input to its geometry budget.
pub(super) fn union(polygons: &[Polygon]) -> MultiPolygon {
    let mut validity = super::validity::Validity::default();
    let mut clean = Vec::with_capacity(polygons.len());
    for p in polygons {
        if ordinary(p, &mut validity) {
            clean.push(p.clone());
        } else {
            clean.extend(alone(p));
        }
    }
    at_once(&clean)
}

/// The union of outlines that do not touch themselves. Saved graphics, mirrored glyphs, and solver
/// output may wind in opposite directions. The first outline sets the direction, so outlines that
/// agree stay as they are: the solver picks other corner points on a curve when a ring runs the
/// other way.
fn at_once(clean: &[Polygon]) -> MultiPolygon {
    let direction = match clean.first().and_then(|p| p.exterior().winding_order()) {
        Some(WindingOrder::Clockwise) => Direction::Reversed,
        _ => Direction::Default,
    };
    geo::unary_union(
        &clean
            .iter()
            .map(|p| p.orient(direction))
            .collect::<Vec<_>>(),
    )
}

/// One outline as it is filled: a ring that overlaps itself, as the letters of some fonts do,
/// keeps the overlap, and each hole is cut whatever its direction is.
fn alone(p: &Polygon) -> Vec<Polygon> {
    let empty = MultiPolygon::new(Vec::new());
    let filled = |ring: &geo::LineString| {
        Polygon::new(ring.clone(), Vec::new()).union_with_fill_rule(&empty, FillRule::NonZero)
    };
    let mut found = filled(p.exterior());
    if !p.interiors().is_empty() {
        let holes: Vec<_> = p.interiors().iter().flat_map(filled).collect();
        found = found.difference(&at_once(&holes));
    }
    // An outline that was clean after all keeps its own corners, so that it still meets its
    // neighbors.
    match found.0.as_slice() {
        [one]
            if one.interiors().len() == p.interiors().len()
                && (one.unsigned_area() - p.unsigned_area()).abs() <= SAME_AREA =>
        {
            vec![p.clone()]
        }
        _ => found.0,
    }
}

/// A certificate for the unchanged singleton and unary fast paths.
pub(super) fn ordinary(p: &Polygon, validity: &mut super::validity::Validity) -> bool {
    // The large-ring validator permits edges meeting at repeated vertices. Raw saved
    // contours can use those vertices for doubled bridges, so resolve them separately.
    if p.exterior().0.len() > 256 {
        let mut seen = std::collections::HashSet::new();
        if p.exterior()
            .coords()
            .take(p.exterior().0.len().saturating_sub(1))
            .any(|c| {
                let bits = |v: f64| if v == 0.0 { 0 } else { v.to_bits() };
                !seen.insert((bits(c.x), bits(c.y)))
            })
        {
            return false;
        }
    }
    (p.interiors().is_empty()
        || std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(0usize, |n, r| n.saturating_add(r.0.len()))
            <= 256)
        && validity.valid(p)
}
