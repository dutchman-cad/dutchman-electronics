//! We unite saved outlines by area, regardless of ring direction or self-contact.
use geo::algorithm::bool_ops::FillRule;
use geo::orient::{Direction, Orient};
use geo::winding_order::{Winding, WindingOrder};
use geo::{BooleanOps, MultiPolygon, Polygon};

/// Keep the original solver and coordinate order for ordinary valid outlines. Large single
/// rings use the spatial validator; complicated sets of holes skip quadratic validation.
/// Unverified outlines are resolved alone, then joined in a balanced tree, never an expanding
/// accumulator. The caller has already charged the input to its geometry budget.
pub(super) fn union(polygons: &[Polygon]) -> MultiPolygon {
    let mut validity = super::validity::Validity::default();
    let valid = polygons.iter().all(|p| ordinary(p, &mut validity));
    if valid {
        // Saved graphics, mirrored glyphs, and solver output may wind in opposite directions. The
        // first outline sets the direction, so outlines that agree stay exactly as they are: the
        // solver picks other corner points on a curve when a ring runs the other way.
        let direction = match polygons.first().and_then(|p| p.exterior().winding_order()) {
            Some(WindingOrder::Clockwise) => Direction::Reversed,
            _ => Direction::Default,
        };
        return geo::unary_union(
            &polygons
                .iter()
                .map(|p| p.orient(direction))
                .collect::<Vec<_>>(),
        );
    }
    // Unary union counts directed winding, so it needs clean outlines. We resolve each one first.
    in_pairs(polygons.iter().map(alone).collect())
}

/// One outline as it is filled: a ring that overlaps itself, as the letters of some fonts do,
/// keeps the overlap, and each hole is cut whatever its direction is.
fn alone(p: &Polygon) -> MultiPolygon {
    let empty = MultiPolygon::new(Vec::new());
    let filled = |ring: &geo::LineString| {
        Polygon::new(ring.clone(), Vec::new()).union_with_fill_rule(&empty, FillRule::NonZero)
    };
    let shell = filled(p.exterior());
    if p.interiors().is_empty() {
        return shell;
    }
    shell.difference(&in_pairs(p.interiors().iter().map(filled).collect()))
}

fn in_pairs(mut level: Vec<MultiPolygon>) -> MultiPolygon {
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut iter = level.into_iter();
        while let Some(left) = iter.next() {
            next.push(match iter.next() {
                Some(right) => left.union(&right),
                None => left,
            });
        }
        level = next;
    }
    level.pop().unwrap_or_else(|| MultiPolygon::new(Vec::new()))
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
