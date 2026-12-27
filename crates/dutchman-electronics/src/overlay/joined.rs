//! We unite saved outlines by area, regardless of ring direction or self-contact.
use geo::orient::{Direction, Orient};
use geo::{BooleanOps, MultiPolygon, Polygon};

/// Keep the original solver and coordinate order for ordinary valid outlines. Large single
/// rings use the spatial validator; complicated sets of holes skip quadratic validation.
/// Unverified outlines are resolved alone, then joined in a balanced tree, never an expanding
/// accumulator. The caller has already charged the input to its geometry budget.
pub(super) fn union(polygons: &[Polygon]) -> MultiPolygon {
    let mut validity = super::validity::Validity::default();
    let valid = polygons.iter().all(|p| ordinary(p, &mut validity));
    if valid {
        // Saved graphics, mirrored glyphs, and solver output may wind in opposite directions.
        return geo::unary_union(
            &polygons
                .iter()
                .map(|p| p.orient(Direction::Default))
                .collect::<Vec<_>>(),
        );
    }
    let empty = MultiPolygon::new(Vec::new());
    let mut level: Vec<_> = polygons.iter().map(|p| p.union(&empty)).collect();
    // Unary union counts directed winding; pairwise union counts crossings, including the
    // counters of self-touching rings whose direction cannot be repaired by reversing them.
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
