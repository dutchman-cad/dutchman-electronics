//! We join areas after ordering ordinary rings and resolving self-contact independently.
use super::*;
use geo::{Area as _, Validation};

/// The area, in square millimeters, that the solver's rounding of one outline can change.
const SAME_AREA: f64 = 1e-5;

/// Clean outlines stay as they are. Only one that touches itself is resolved first, and then all
/// are joined at once: joining pair by pair rounds each time on another grid, which leaves gaps
/// between shapes that touch.
pub(super) fn union(polygons: Vec<Polygon<f64>>) -> Result<MultiPolygon<f64>, BooleanFailed> {
    let empty = MultiPolygon::<f64>::new(Vec::new());
    let mut clean = Vec::with_capacity(polygons.len());
    let mut points = 0usize;
    for p in polygons {
        // Validation compares every edge with every other, so a large outline is resolved instead.
        let small = std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(0usize, |n, r| n.saturating_add(r.0.len()))
            <= 256;
        let found = if small && p.is_valid() {
            MultiPolygon::new(vec![p])
        } else {
            let found = guarded(|| p.union(&empty))?;
            // An outline that was clean after all keeps its own corners, so that it still meets
            // its neighbors.
            let same = matches!(found.0.as_slice(), [one]
                if one.interiors().len() == p.interiors().len()
                    && (one.unsigned_area() - p.unsigned_area()).abs() <= SAME_AREA);
            if same {
                MultiPolygon::new(vec![p])
            } else {
                found
            }
        };
        charge(&found, &mut points)?;
        clean.extend(found);
    }
    // `to_polygon` gives every outer ring one direction and every hole the other. The solver's own
    // output runs the same way.
    let result = guarded(|| geo::unary_union(&clean))?;
    check_multi(&result)?;
    Ok(result)
}

fn charge(area: &MultiPolygon<f64>, points: &mut usize) -> Result<(), BooleanFailed> {
    *points = points.saturating_add(points_of(area));
    if *points > MAX_BOOLEAN_POINTS {
        return Err(BooleanFailed);
    }
    Ok(())
}
