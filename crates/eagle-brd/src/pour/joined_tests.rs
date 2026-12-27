#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
fn solid(low: f64, high: f64) -> Polygon<f64> {
    geo::Rect::new((low, low), (high, high)).to_polygon()
}

#[test]
fn saved_self_touching_obstacles_keep_their_counters() {
    let outline = Polygon::new(
        LineString::from(vec![
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (3.0, 3.0),
            (3.0, 1.0),
            (1.0, 1.0),
            (0.0, 0.0),
        ]),
        vec![],
    );
    for shapes in [vec![outline.clone()], vec![outline, solid(8.0, 10.0)]] {
        let expected = if shapes.len() == 1 { 12.0 } else { 16.0 };
        let actual = batch(shapes).unwrap();
        assert!((actual.unsigned_area() - expected).abs() < 1e-6);
    }
}

#[test]
fn valid_batches_keep_the_same_coordinates_and_order() {
    let shapes = vec![solid(0.0, 4.0), solid(2.0, 6.0)];
    assert_eq!(batch(shapes.clone()).unwrap(), geo::unary_union(&shapes));
}

#[test]
fn an_outline_that_overlaps_itself_keeps_the_overlap() {
    // An 8 x 8 square that runs on around a 4 x 4 corner of its own.
    let twice = Polygon::new(
        LineString::from(vec![
            (0.0, 0.0),
            (8.0, 0.0),
            (8.0, 8.0),
            (0.0, 8.0),
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
        ]),
        vec![],
    );
    for hole in [solid(5.0, 7.0).exterior().clone(), {
        let mut ring = solid(5.0, 7.0).exterior().clone();
        ring.0.reverse();
        ring
    }] {
        let cut = Polygon::new(twice.exterior().clone(), vec![hole]);
        assert!((batch(vec![cut]).unwrap().unsigned_area() - 60.0).abs() < 1e-6);
    }
    assert!((batch(vec![twice]).unwrap().unsigned_area() - 64.0).abs() < 1e-6);
}
