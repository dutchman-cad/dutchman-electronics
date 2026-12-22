//! Exact curves, placement order, and the small geometry helpers. Expected numbers are worked
//! out by hand from the formulas in the specification, not read back from the code.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use dutchman_board_core::{Budget, WorkMeter};
use dutchman_board_model::{
    crossing_place, point_in_polygon, polygon_self_intersects, sample_path, signed_area, validate,
    Board, Curve, CurveUse, Document, Placement, Point, Region, Side, Transform3,
};

/// The linear tolerance every geometry check in this repository meets, millimeters.
const TOL: f64 = 0.001;

fn near(a: Point, x: f64, y: f64) {
    assert!(
        (a.x - x).abs() < TOL && (a.y - y).abs() < TOL,
        "({}, {}) is not near ({x}, {y})",
        a.x,
        a.y
    );
}

fn placement(x: f64, y: f64, rotation: f64, side: Side, mirror: Option<bool>) -> Placement {
    Placement {
        position: Point::new(x, y),
        z: 0.0,
        rotation,
        side,
        mirror,
        transform: None,
    }
}

#[test]
fn the_specified_bottom_side_example_lands_where_the_specification_says() {
    // Local (1, 2) at (10, 20), bottom, 90 degrees, no explicit mirror, becomes board (12, 21).
    let p = placement(10.0, 20.0, 90.0, Side::Bottom, Some(false));
    near(p.apply_point(Point::new(1.0, 2.0)), 12.0, 21.0);
    let unknown = placement(10.0, 20.0, 90.0, Side::Bottom, None);
    near(unknown.apply_point(Point::new(1.0, 2.0)), 12.0, 21.0);
}

#[test]
fn mirror_then_side_then_rotation_then_translation() {
    near(
        placement(10.0, 20.0, 0.0, Side::Top, Some(true)).apply_point(Point::new(1.0, 2.0)),
        9.0,
        22.0,
    );
    near(
        placement(10.0, 20.0, 0.0, Side::Bottom, Some(true)).apply_point(Point::new(1.0, 2.0)),
        9.0,
        18.0,
    );
    near(
        placement(0.0, 0.0, 90.0, Side::Top, None).apply_point(Point::new(1.0, 0.0)),
        0.0,
        1.0,
    );
    // Mirror (-1, 2), bottom (-1, -2), rotate 90 degrees (2, -1), translate by (5, 5).
    near(
        placement(5.0, 5.0, 90.0, Side::Bottom, Some(true)).apply_point(Point::new(1.0, 2.0)),
        7.0,
        4.0,
    );
}

#[test]
fn the_bottom_side_flips_local_y_and_z() {
    let mut p = placement(0.0, 0.0, 0.0, Side::Bottom, None);
    p.z = 0.5;
    let out = p.derived_transform().apply([1.0, 2.0, 3.0]);
    assert!((out[0] - 1.0).abs() < 1e-12);
    assert!((out[1] + 2.0).abs() < 1e-12);
    assert!((out[2] - (-3.0 + 0.5)).abs() < 1e-12);
    // A proper rotation, not a reflection, unless the explicit mirror is set.
    assert!((p.derived_transform().determinant() - 1.0).abs() < 1e-12);
    let mut mirrored = p.clone();
    mirrored.mirror = Some(true);
    assert!((mirrored.derived_transform().determinant() + 1.0).abs() < 1e-12);
}

#[test]
fn identity_and_determinant() {
    let t = Transform3::IDENTITY;
    assert_eq!(t.apply([1.5, -2.5, 3.5]), [1.5, -2.5, 3.5]);
    assert_eq!(t.determinant(), 1.0);
    let scale = Transform3 {
        matrix: [2.0, 0.0, 0.0, 1.0, 0.0, 3.0, 0.0, 2.0, 0.0, 0.0, 4.0, 3.0],
    };
    assert_eq!(scale.determinant(), 24.0);
    assert_eq!(scale.apply([1.0, 1.0, 1.0]), [3.0, 5.0, 7.0]);
}

#[test]
fn lines_circles_and_arcs_evaluate_exactly() {
    let line = Curve::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 4.0),
    };
    near(line.point_at(0.5).unwrap(), 5.0, 2.0);
    let circle = Curve::Circle {
        center: Point::new(1.0, 1.0),
        radius: 2.0,
    };
    near(circle.point_at(0.0).unwrap(), 3.0, 1.0);
    near(circle.point_at(0.25).unwrap(), 1.0, 3.0);
    near(circle.point_at(0.5).unwrap(), -1.0, 1.0);
    near(circle.point_at(1.0).unwrap(), 3.0, 1.0);
    let arc = Curve::Arc {
        center: Point::new(0.0, 0.0),
        radius: 1.0,
        start_angle: 90.0,
        sweep: -90.0,
    };
    near(arc.point_at(0.0).unwrap(), 0.0, 1.0);
    near(arc.point_at(1.0).unwrap(), 1.0, 0.0);
    let half = std::f64::consts::FRAC_1_SQRT_2;
    near(arc.point_at(0.5).unwrap(), half, half);
    assert!(circle.is_full());
    assert!(!arc.is_full());
    assert_eq!(arc.domain(), Some((0.0, 1.0)));
}

#[test]
fn ellipses_follow_their_rotation() {
    let ellipse = Curve::Ellipse {
        center: Point::new(1.0, 1.0),
        rx: 2.0,
        ry: 1.0,
        rotation: 90.0,
    };
    near(ellipse.point_at(0.0).unwrap(), 1.0, 3.0);
    near(ellipse.point_at(0.25).unwrap(), 0.0, 1.0);
    let arc = Curve::EllipticalArc {
        center: Point::new(0.0, 0.0),
        rx: 2.0,
        ry: 1.0,
        rotation: 0.0,
        start_angle: 90.0,
        sweep: 90.0,
    };
    near(arc.point_at(0.0).unwrap(), 0.0, 1.0);
    near(arc.point_at(1.0).unwrap(), -2.0, 0.0);
}

#[test]
fn beziers_evaluate_exactly() {
    let quad = Curve::QuadraticBezier {
        p0: Point::new(0.0, 0.0),
        p1: Point::new(1.0, 2.0),
        p2: Point::new(2.0, 0.0),
    };
    near(quad.point_at(0.5).unwrap(), 1.0, 1.0);
    near(quad.point_at(1.0).unwrap(), 2.0, 0.0);
    let cubic = Curve::CubicBezier {
        p0: Point::new(0.0, 0.0),
        p1: Point::new(0.0, 1.0),
        p2: Point::new(1.0, 1.0),
        p3: Point::new(1.0, 0.0),
    };
    near(cubic.point_at(0.5).unwrap(), 0.5, 0.75);
    near(cubic.point_at(0.0).unwrap(), 0.0, 0.0);
    near(cubic.point_at(1.0).unwrap(), 1.0, 0.0);
}

fn spline(points: &[(f64, f64)], weights: Option<Vec<f64>>, knots: &[f64], degree: u32) -> Curve {
    Curve::Spline {
        degree,
        control_points: points.iter().map(|(x, y)| Point::new(*x, *y)).collect(),
        weights,
        knots: knots.to_vec(),
        interval: None,
    }
}

#[test]
fn a_clamped_quadratic_spline_is_the_quadratic_bezier() {
    let s = spline(
        &[(0.0, 0.0), (1.0, 2.0), (2.0, 0.0)],
        None,
        &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        2,
    );
    assert_eq!(s.domain(), Some((0.0, 1.0)));
    near(s.point_at(0.0).unwrap(), 0.0, 0.0);
    near(s.point_at(0.5).unwrap(), 1.0, 1.0);
    near(s.point_at(1.0).unwrap(), 2.0, 0.0);
}

#[test]
fn a_rational_spline_is_an_exact_quarter_circle() {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let s = spline(
        &[(1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        Some(vec![1.0, half, 1.0]),
        &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        2,
    );
    for t in [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
        let p = s.point_at(t).unwrap();
        assert!(
            (p.x.hypot(p.y) - 1.0).abs() < 1e-9,
            "t = {t}: radius {}",
            p.x.hypot(p.y)
        );
    }
    near(s.point_at(0.5).unwrap(), half, half);
}

#[test]
fn a_cubic_spline_with_an_interior_knot_passes_through_its_ends() {
    let s = spline(
        &[(0.0, 0.0), (1.0, 2.0), (2.0, -1.0), (3.0, 2.0), (4.0, 0.0)],
        None,
        &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
        3,
    );
    near(s.point_at(0.0).unwrap(), 0.0, 0.0);
    near(s.point_at(1.0).unwrap(), 4.0, 0.0);
    // Symmetric control points give a symmetric curve.
    near(s.point_at(0.5).unwrap(), 2.0, s.point_at(0.5).unwrap().y);
}

#[test]
fn a_malformed_spline_has_no_domain_and_no_points() {
    let too_few = spline(
        &[(0.0, 0.0), (1.0, 1.0)],
        None,
        &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        2,
    );
    assert_eq!(too_few.domain(), None);
    assert!(too_few.point_at(0.5).is_none());
    let wrong_knots = spline(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)], None, &[0.0, 1.0], 2);
    assert_eq!(wrong_knots.domain(), None);
    let wrong_weights = spline(
        &[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)],
        Some(vec![1.0]),
        &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        2,
    );
    assert!(wrong_weights.point_at(0.5).is_none());
    let zero_degree = spline(&[(0.0, 0.0), (1.0, 1.0)], None, &[0.0, 1.0, 2.0], 0);
    assert_eq!(zero_degree.domain(), None);
}

#[test]
fn curve_uses_apply_direction_and_trimming() {
    let arc = Curve::Arc {
        center: Point::new(0.0, 0.0),
        radius: 1.0,
        start_angle: 0.0,
        sweep: 90.0,
    };
    let whole = CurveUse::new(arc.clone());
    let (s, e) = whole.endpoints().unwrap();
    near(s, 1.0, 0.0);
    near(e, 0.0, 1.0);
    let reversed = CurveUse {
        reversed: true,
        ..whole.clone()
    };
    let (s, e) = reversed.endpoints().unwrap();
    near(s, 0.0, 1.0);
    near(e, 1.0, 0.0);
    let trimmed = CurveUse {
        curve: arc,
        reversed: false,
        interval: Some([0.5, 1.0]),
    };
    let (s, e) = trimmed.endpoints().unwrap();
    let half = std::f64::consts::FRAC_1_SQRT_2;
    near(s, half, half);
    near(e, 0.0, 1.0);
}

#[test]
fn sampling_stays_on_the_curve() {
    let arc = CurveUse::new(Curve::Arc {
        center: Point::new(3.0, 4.0),
        radius: 2.0,
        start_angle: 10.0,
        sweep: 200.0,
    });
    let points = arc.sample(32);
    assert_eq!(points.len(), 33);
    for p in &points {
        assert!((p.distance(Point::new(3.0, 4.0)) - 2.0).abs() < 1e-9);
    }
    let line = CurveUse::new(Curve::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 1.0),
    });
    assert_eq!(line.sample(32).len(), 2, "a line needs only its two ends");
    let bad = CurveUse::new(spline(&[(0.0, 0.0)], None, &[0.0], 2));
    assert!(bad.sample(8).is_empty());
}

#[test]
fn a_joined_path_does_not_repeat_the_shared_points() {
    let l = |a: (f64, f64), b: (f64, f64)| {
        CurveUse::new(Curve::Line {
            start: Point::new(a.0, a.1),
            end: Point::new(b.0, b.1),
        })
    };
    let path = vec![
        l((0.0, 0.0), (1.0, 0.0)),
        l((1.0, 0.0), (1.0, 1.0)),
        l((1.0, 1.0), (0.0, 1.0)),
    ];
    let points = sample_path(&path, 8);
    assert_eq!(points.len(), 4);
    assert!(sample_path(&[], 8).is_empty());
}

#[test]
fn area_containment_and_crossing() {
    let square = [
        Point::new(0.0, 0.0),
        Point::new(4.0, 0.0),
        Point::new(4.0, 4.0),
        Point::new(0.0, 4.0),
    ];
    assert!((signed_area(&square) - 16.0).abs() < 1e-12);
    let clockwise: Vec<Point> = square.iter().rev().copied().collect();
    assert!((signed_area(&clockwise) + 16.0).abs() < 1e-12);
    assert_eq!(signed_area(&[]), 0.0);
    assert!(point_in_polygon(Point::new(2.0, 2.0), &square));
    assert!(!point_in_polygon(Point::new(5.0, 2.0), &square));
    assert!(!point_in_polygon(Point::new(-0.1, 2.0), &square));
    assert!(!polygon_self_intersects(&square));
    let bow_tie = [
        Point::new(0.0, 0.0),
        Point::new(4.0, 4.0),
        Point::new(4.0, 0.0),
        Point::new(0.0, 4.0),
    ];
    assert!(polygon_self_intersects(&bow_tie));
    // A concave contour whose edges only meet at shared vertices does not cross itself.
    let touching = [
        Point::new(0.0, 0.0),
        Point::new(2.0, 0.0),
        Point::new(1.0, 1.0),
        Point::new(2.0, 2.0),
        Point::new(0.0, 2.0),
    ];
    assert!(!polygon_self_intersects(&touching));
    assert!(!polygon_self_intersects(&[]));
}

#[test]
fn the_place_of_a_crossing_is_where_the_edges_meet() {
    let place = |corners: &[(f64, f64)]| {
        let points: Vec<Point> = corners.iter().map(|(x, y)| Point::new(*x, *y)).collect();
        crossing_place(&points, &mut WorkMeter::new(&Budget::default())).unwrap()
    };
    // The lines y = x and y = 3 - x / 2 meet at (2, 2).
    let found = place(&[(0.0, 0.0), (4.0, 4.0), (4.0, 1.0), (0.0, 3.0)]);
    near(found.unwrap(), 2.0, 2.0);
    assert_eq!(
        place(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]),
        None
    );
}

/// The findings about self-crossing of a boundary with these corners, joined by lines.
fn crossings(corners: &[(f64, f64)]) -> usize {
    let line = |pair: &[(f64, f64)]| {
        CurveUse::new(Curve::Line {
            start: Point::new(pair[0].0, pair[0].1),
            end: Point::new(pair[1].0, pair[1].1),
        })
    };
    let mut doc = Document::new("project");
    doc.tolerances.linear = TOL;
    let board = Board {
        boundary: vec![Region {
            outer: corners.windows(2).map(line).collect(),
            holes: Vec::new(),
            fill_rule: None,
        }],
        ..Board::default()
    };
    doc.boards.insert("board".into(), board);
    let findings = validate(&doc, &Budget::default()).unwrap();
    let crossing = findings
        .iter()
        .filter(|f| f.code == "region.self_intersecting");
    crossing.count()
}

#[test]
fn an_end_that_overshoots_the_start_within_the_tolerance_is_not_a_crossing() {
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    let closed = |last: (f64, f64)| [&square[..], &[last]].concat();
    assert_eq!(crossings(&closed((0.0, 0.0))), 0);
    // The last edge runs 0.0001 mm past the first one.
    assert_eq!(crossings(&closed((0.0001, -0.0001))), 0);
    // Past the tolerance it is one.
    assert_eq!(crossings(&closed((0.1, -0.1))), 1);
    // A contour that really crosses itself is named, however it ends.
    let bow_tie = [(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)];
    for last in [(0.0, 0.0), (0.0001, -0.0001)] {
        assert_eq!(crossings(&[&bow_tie[..], &[last]].concat()), 1);
    }
}

#[test]
fn a_rectangle_region_is_counterclockwise_and_closed() {
    let r = Region::rectangle(1.0, 2.0, 5.0, 4.0);
    assert_eq!(r.outer.len(), 4);
    assert!(r.holes.is_empty());
    let points = sample_path(&r.outer, 8);
    assert!((signed_area(&points) - 8.0).abs() < 1e-12);
    let (first, _) = r.outer.first().unwrap().endpoints().unwrap();
    let (_, last) = r.outer.last().unwrap().endpoints().unwrap();
    near(first, last.x, last.y);
}
