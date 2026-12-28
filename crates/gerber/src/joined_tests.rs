#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use geo::Area as _;

#[test]
fn self_touching_region_counters_survive_rendering() {
    let outline = polygon(&[
        pt(0.0, 0.0),
        pt(4.0, 0.0),
        pt(4.0, 4.0),
        pt(0.0, 4.0),
        pt(0.0, 0.0),
        pt(1.0, 1.0),
        pt(3.0, 1.0),
        pt(3.0, 3.0),
        pt(1.0, 3.0),
        pt(1.0, 1.0),
        pt(0.0, 0.0),
    ]);
    let result = resolve_region(&outline, &mut CrossingBudget::default()).unwrap();
    let size: f64 = result
        .areas
        .iter()
        .map(|a| to_polygon(a).unwrap().unsigned_area())
        .sum();
    assert!((size - 12.0).abs() < 1e-6);
    assert_eq!(result.crossed, None);
    let drawn = Area::solid(rectangle(pt(2.0, 2.0), 10.0, 10.0));
    let cut = Area::solid(outline);
    let result = render(&[(true, &drawn), (false, &cut)]).unwrap();
    let size: f64 = result
        .iter()
        .map(|a| to_polygon(a).unwrap().unsigned_area())
        .sum();
    assert!((size - 88.0).abs() < 1e-6);
}

#[test]
fn reflected_overlapping_holes_are_ordered_before_union() {
    let outer = Area::solid(rectangle(pt(5.0, 5.0), 10.0, 10.0));
    let a = Area::solid(rectangle(pt(4.0, 4.0), 4.0, 4.0));
    let mut b = Area::solid(rectangle(pt(6.0, 4.0), 4.0, 4.0));
    b.outer = polygon(&flatten(&b.outer).into_iter().rev().collect::<Vec<_>>());
    let result = subtract(&[outer], &[&a, &b]).unwrap();
    let size: f64 = result
        .iter()
        .map(|a| to_polygon(a).unwrap().unsigned_area())
        .sum();
    assert!((size - 76.0).abs() < 1e-6);
}

#[test]
fn ordinary_areas_keep_the_previous_coordinates_and_order() {
    let a = Area::solid(rectangle(pt(0.0, 0.0), 4.0, 4.0));
    let b = Area::solid(rectangle(pt(2.0, 1.0), 4.0, 4.0));
    let polygons = vec![to_polygon(&a).unwrap(), to_polygon(&b).unwrap()];
    assert_eq!(union_of(&[&a, &b]).unwrap(), geo::unary_union(&polygons));
}
