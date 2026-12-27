//! We resolve raw package and obstacle rings before uniting their areas.
use super::*;
use geo::algorithm::bool_ops::FillRule;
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
    in_pairs(shapes.iter().map(alone))
}

/// One outline as it is filled: a ring that overlaps itself keeps the overlap, and each hole is
/// cut whatever its direction is.
fn alone(p: &Polygon<f64>) -> Result<Area, ReadError> {
    let empty = Area::new(Vec::new());
    let filled = |ring: &LineString<f64>| {
        checked(
            Polygon::new(ring.clone(), Vec::new()).union_with_fill_rule(&empty, FillRule::NonZero),
        )
    };
    let shell = filled(p.exterior())?;
    if p.interiors().is_empty() {
        return Ok(shell);
    }
    checked(shell.difference(&in_pairs(p.interiors().iter().map(filled))?))
}

fn in_pairs(areas: impl Iterator<Item = Result<Area, ReadError>>) -> Result<Area, ReadError> {
    let mut level = Vec::new();
    let mut points = 0usize;
    for area in areas {
        let area = area?;
        charge(&area, &mut points)?;
        level.push(area);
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
