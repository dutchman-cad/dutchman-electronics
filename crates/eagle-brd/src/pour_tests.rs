//! The checks of overlapping pours: each pair of fills is compared once, and each shape that
//! pours take out is made once.
use super::*;

fn square(low: f64, high: f64) -> LineString<f64> {
    LineString::from(vec![
        (low, low),
        (high, low),
        (high, high),
        (low, high),
        (low, low),
    ])
}
fn solid(low: f64, high: f64) -> Polygon<f64> {
    Polygon::new(square(low, high), vec![])
}

#[test]
fn polygons_meet_when_they_cross_touch_or_lie_in_one_another() {
    let framed = Polygon::new(square(0.0, 10.0), vec![square(2.0, 8.0)]);
    for (what, a, b, meet) in [
        ("crossing", solid(0.0, 2.0), solid(1.0, 3.0), true),
        ("touching", solid(0.0, 2.0), solid(2.0, 3.0), true),
        ("inside", solid(0.0, 9.0), solid(1.0, 2.0), true),
        ("equal", solid(0.0, 9.0), solid(0.0, 9.0), true),
        ("apart", solid(0.0, 2.0), solid(2.5, 3.0), false),
        ("in the hole", framed.clone(), solid(3.0, 7.0), false),
        ("around the hole", framed, solid(1.0, 9.0), true),
    ] {
        for (a, b) in [(&a, &b), (&b, &a)] {
            let piece = Piece::new(a).unwrap();
            assert_eq!(piece.meets(b, &Work::new()).unwrap(), meet, "{what}");
        }
    }
}

#[test]
fn a_pair_of_fills_is_compared_once() {
    let work = Work::new();
    let contacts = Contacts::new(&Board::default(), "N", &work).unwrap();
    let (first, second) = (
        MultiPolygon(vec![solid(0.0, 2.0), solid(5.0, 6.0)]),
        MultiPolygon(vec![solid(10.0, 11.0), solid(1.0, 3.0)]),
    );
    let a = Filled::new(&contacts, 0, &first).unwrap();
    let b = Filled::new(&contacts, 0, &second).unwrap();
    contacts.compare(&a, &[&b]).unwrap();
    let met = BTreeMap::from([((a.id, b.id), vec![(0, 1)])]);
    assert_eq!(*contacts.met.borrow(), met);
    // Asked again, in either order, only the question itself is counted.
    for (a, b) in [(&a, &b), (&b, &a)] {
        let left = work.overlaps.get();
        contacts.compare(a, &[b]).unwrap();
        assert_eq!(work.overlaps.get(), left - 1);
    }
    assert_eq!(*contacts.met.borrow(), met);
}

#[test]
fn comparing_fills_ends_at_its_limit() {
    let work = Work::new();
    let (a, b) = (solid(0.0, 9.0), solid(1.0, 2.0));
    let piece = Piece::new(&a).unwrap();
    work.overlaps.set(3);
    assert!(piece.meets(&b, &work).is_err());
    work.overlaps.set(OVERLAPS);
    assert!(piece.meets(&b, &work).unwrap());
}

#[test]
fn a_grown_shape_is_made_once_for_each_distance() {
    let mut grown = Grown::default();
    let mut made = 0;
    for grow in [0.2, 0.2, 0.3, 0.2] {
        let shape = grown
            .get((Source::Graphic, 7, 0, grow), || {
                made += 1;
                Ok(Some(MultiPolygon(vec![solid(0.0, grow)])))
            })
            .unwrap();
        assert_eq!(shape, Some(MultiPolygon(vec![solid(0.0, grow)])));
    }
    assert_eq!(made, 2);
    // Past the limit a shape is still made, but not kept.
    grown.vertices = VERTICES;
    for _ in 0..2 {
        let shape = grown.get((Source::Fill, 7, 0, 0.2), || {
            made += 1;
            Ok(Some(MultiPolygon(vec![solid(0.0, 1.0)])))
        });
        assert!(shape.unwrap().is_some());
    }
    assert_eq!(made, 4);
}

#[test]
fn looking_for_necks_ends_at_its_limit() {
    // Two 4 mm squares joined by a neck 2 mm long and 0.2 mm wide.
    let dumbbell = MultiPolygon(vec![Polygon::new(
        LineString::from(vec![
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.9),
            (6.0, 1.9),
            (6.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (6.0, 4.0),
            (6.0, 2.1),
            (4.0, 2.1),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
        ]),
        vec![],
    )]);
    let work = Work::new();
    // 0.01 mm under the neck of 0.2 mm.
    let least = zone_width(&dumbbell, 1.0, 0.1, &work).unwrap();
    assert!((0.18..=0.19).contains(&least), "{least}");
    // Two wide parts and one piece are two comparisons.
    work.comparisons.set(1);
    assert!(zone_width(&dumbbell, 1.0, 0.1, &work).is_err());
}

#[test]
fn a_grid_stays_in_proportion_to_its_edges() {
    // A comb whose 400 long edges all run from one corner of the piece to the other.
    let mut points = Vec::new();
    for i in 0..200 {
        let low = f64::from(i);
        points.push((low, 0.0));
        points.push((low + 1000.0, 1000.0));
    }
    points.push((2000.0, 0.0));
    let comb = Polygon::new(LineString::from(points), vec![]);
    let edges = comb.exterior().lines().count();
    let piece = Piece::new(&comb).unwrap();
    let entries: usize = piece.edges.values().map(Vec::len).sum();
    assert!(entries >= edges);
    assert!(entries <= edges * CELLS_PER_EDGE, "{entries} of {edges}");
    // The larger cells change no answer.
    let far = Polygon::new(square(-9.0, -5.0), vec![]);
    assert!(!piece.meets(&far, &Work::new()).unwrap());
    let on = Polygon::new(square(499.0, 501.0), vec![]);
    assert!(piece.meets(&on, &Work::new()).unwrap());
}

#[test]
fn pens_that_take_too_long_to_compare_count_as_meeting() {
    let area = |low, high| MultiPolygon(vec![solid(low, high)]);
    assert!(pens_meet(&area(0.0, 2.0), &area(1.0, 3.0), &Work::new()));
    assert!(!pens_meet(&area(0.0, 2.0), &area(5.0, 6.0), &Work::new()));
    let spent = Work::new();
    spent.overlaps.set(0);
    assert!(pens_meet(&area(0.0, 2.0), &area(5.0, 6.0), &spent));
    assert!(any_meets(&area(0.0, 2.0), &[area(5.0, 6.0)], &spent));
    assert!(!any_meets(&area(0.0, 2.0), &[], &spent));
}
