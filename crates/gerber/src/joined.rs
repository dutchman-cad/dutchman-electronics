//! We join areas after ordering ordinary rings and resolving self-contact independently.
use super::*;
use geo::Validation;

pub(super) fn union(polygons: Vec<Polygon<f64>>) -> Result<MultiPolygon<f64>, BooleanFailed> {
    // `to_polygon` orders exterior and hole directions, including reflected apertures.
    // Regions and macro outlines can still touch themselves; direction is not enough there.
    if polygons.iter().all(|p| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(0usize, |n, r| n.saturating_add(r.0.len()))
            <= 256
            && p.is_valid()
    }) {
        let result = guarded(|| geo::unary_union(&polygons))?;
        check_multi(&result)?;
        return Ok(result);
    }
    let empty = MultiPolygon::<f64>::new(Vec::new());
    let mut level = Vec::with_capacity(polygons.len());
    let mut points = 0usize;
    for p in polygons {
        let alone = guarded(|| p.union(&empty))?;
        charge(&alone, &mut points)?;
        level.push(alone);
    }
    // Halving bounds the depth even for a batch of many separate small outlines. We never
    // validate a large ring by comparing every edge with every other edge.
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut iter = level.into_iter();
        let mut points = 0usize;
        while let Some(left) = iter.next() {
            let both = match iter.next() {
                Some(right) => guarded(|| left.union(&right))?,
                None => left,
            };
            charge(&both, &mut points)?;
            next.push(both);
        }
        level = next;
    }
    Ok(level.pop().unwrap_or_else(|| MultiPolygon::new(Vec::new())))
}

fn charge(area: &MultiPolygon<f64>, points: &mut usize) -> Result<(), BooleanFailed> {
    *points = points.saturating_add(points_of(area));
    if *points > MAX_BOOLEAN_POINTS {
        return Err(BooleanFailed);
    }
    Ok(())
}
