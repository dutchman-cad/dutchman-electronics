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
            (3.0, 1.0),
            (3.0, 3.0),
            (1.0, 3.0),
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
