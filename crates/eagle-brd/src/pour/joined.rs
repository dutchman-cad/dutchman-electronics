//! We resolve raw package and obstacle rings before uniting their areas.
use super::*;
use geo::Validation;

pub(super) fn batch(shapes: Vec<Polygon<f64>>) -> Result<Area, ReadError> {
    let shapes = MultiPolygon(shapes);
    check(&shapes)?;
    if shapes.0.is_empty() {
        return Ok(shapes);
    }
    // Preserve the original union for small valid rings. Large outlines skip quadratic
    // validation and use balanced pairs; ring direction alone cannot fix self-contact.
    if shapes.iter().all(|p| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(0usize, |n, r| n.saturating_add(r.0.len()))
            <= 256
            && p.is_valid()
    }) {
        let polygons: Vec<_> = shapes
            .iter()
            .map(|p| {
                Polygon::new(
                    oriented(p.exterior(), true),
                    p.interiors().iter().map(|r| oriented(r, false)).collect(),
                )
            })
            .collect();
        return checked(geo::unary_union(&polygons));
    }
    let empty = Area::new(Vec::new());
    let mut level = Vec::with_capacity(shapes.0.len());
    let mut points = 0usize;
    for p in shapes {
        let alone = checked(p.union(&empty))?;
        charge(&alone, &mut points)?;
        level.push(alone);
    }
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut iter = level.into_iter();
        let mut points = 0usize;
        while let Some(left) = iter.next() {
            let both = match iter.next() {
                Some(right) => checked(left.union(&right))?,
                None => left,
            };
            charge(&both, &mut points)?;
            next.push(both);
        }
        level = next;
    }
    checked(level.pop().unwrap_or_else(|| Area::new(Vec::new())))
}

fn charge(area: &Area, points: &mut usize) -> Result<(), ReadError> {
    *points = area
        .iter()
        .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
        .fold(*points, |n, r| n.saturating_add(r.0.len()));
    if *points > VERTICES {
        return Err(invalid("pour vertex limit exceeded"));
    }
    Ok(())
}

// Unary union requires consistent exterior and hole winding, including when
// saved package contours and engine-produced contours share a batch.
fn oriented(ring: &LineString<f64>, counterclockwise: bool) -> LineString<f64> {
    let signed: f64 = ring
        .0
        .windows(2)
        .filter_map(|w| {
            let (a, b) = (w.first()?, w.get(1)?);
            Some(a.x * b.y - b.x * a.y)
        })
        .sum();
    let mut ring = ring.clone();
    if (signed > 0.0) != counterclockwise {
        ring.0.reverse();
    }
    ring
}
