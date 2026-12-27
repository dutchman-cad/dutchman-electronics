//! We resolve raw package and obstacle rings before uniting their areas.
use super::*;
use geo::algorithm::bool_ops::FillRule;
use geo::Validation;

/// The area, in square millimeters, that the solver's rounding of one outline can change.
const SAME_AREA: f64 = 1e-5;

/// Clean outlines stay as they are. Only one that touches or crosses itself is resolved first, and
/// then all are joined at once: joining pair by pair rounds each time on another grid, which leaves
/// gaps between shapes that touch.
pub(super) fn batch(shapes: Vec<Polygon<f64>>) -> Result<Area, ReadError> {
    let shapes = MultiPolygon(shapes);
    check(&shapes)?;
    if shapes.0.is_empty() {
        return Ok(shapes);
    }
    let mut clean = Vec::with_capacity(shapes.0.len());
    let mut points = 0usize;
    for p in shapes {
        // Validation compares every edge with every other, so a large outline is resolved instead.
        let small = std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(0usize, |n, r| n.saturating_add(r.0.len()))
            <= 256;
        let found = if small && p.is_valid() {
            Area::new(vec![p])
        } else {
            alone(p)?
        };
        charge(&found, &mut points)?;
        clean.extend(found);
    }
    at_once(&clean)
}

/// The union of outlines that do not touch themselves.
fn at_once(clean: &[Polygon<f64>]) -> Result<Area, ReadError> {
    let polygons: Vec<_> = clean
        .iter()
        .map(|p| {
            Polygon::new(
                oriented(p.exterior(), true),
                p.interiors().iter().map(|r| oriented(r, false)).collect(),
            )
        })
        .collect();
    checked(geo::unary_union(&polygons))
}

/// One outline as it is filled: a ring that overlaps itself keeps the overlap, and each hole is
/// cut whatever its direction is.
fn alone(p: Polygon<f64>) -> Result<Area, ReadError> {
    let empty = Area::new(Vec::new());
    let filled = |ring: &LineString<f64>| {
        checked(
            Polygon::new(ring.clone(), Vec::new()).union_with_fill_rule(&empty, FillRule::NonZero),
        )
    };
    let mut found = filled(p.exterior())?;
    if !p.interiors().is_empty() {
        let mut holes = Vec::new();
        for ring in p.interiors() {
            holes.extend(filled(ring)?);
        }
        found = checked(found.difference(&at_once(&holes)?))?;
    }
    // An outline that was clean after all keeps its own corners, so that it still meets its
    // neighbors.
    let same = matches!(found.0.as_slice(), [one]
        if one.interiors().len() == p.interiors().len()
            && (one.unsigned_area() - p.unsigned_area()).abs() <= SAME_AREA);
    Ok(if same { Area::new(vec![p]) } else { found })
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
