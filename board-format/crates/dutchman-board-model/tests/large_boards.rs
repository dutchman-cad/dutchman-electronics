//! Validation of large boards, and the index it stands on. The expected answers come from
//! simple tests of everything against everything; the limits are far below what those take.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, BudgetExceeded, WorkMeter};
use dutchman_board_model::{
    check, contours_meet, point_in_polygon, polygon_self_intersects, Bounds, BoxIndex, Document,
    Point,
};
use serde_json::{json, Value};

/// Numbers from 0 to 1 that are the same in every run.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f64 / f64::from(1u32 << 24)
    }

    fn bounds(&mut self, size: f64) -> Bounds {
        let (left, bottom) = (self.next() * 100.0, self.next() * 100.0);
        Bounds {
            left,
            bottom,
            right: left + self.next() * size,
            top: bottom + self.next() * size,
        }
    }
}

fn units(max_work_units: u64) -> Budget {
    Budget {
        max_work_units,
        ..Budget::default()
    }
}

#[test]
fn the_index_finds_what_a_search_of_every_box_finds() {
    let mut numbers = Numbers(1);
    let boxes: Vec<Bounds> = (0..2000).map(|_| numbers.bounds(3.0)).collect();
    let index = BoxIndex::new(boxes.iter().copied());
    let mut meter = WorkMeter::new(&Budget::default());
    for _ in 0..200 {
        let place = numbers.bounds(10.0);
        let mut found = index.near(&place, &mut meter).unwrap();
        found.sort_unstable();
        let expected: Vec<usize> = (0..boxes.len())
            .filter(|i| boxes[*i].touches(&place))
            .collect();
        assert_eq!(found, expected);
    }
    // Two hundred searches of every box would take 400,000.
    assert!(meter.used() < 100_000, "{}", meter.used());
    assert!(BoxIndex::new([])
        .near(&boxes[0], &mut meter)
        .unwrap()
        .is_empty());
}

#[test]
fn equal_boxes_do_not_make_the_index_deep() {
    let one = Bounds::around([Point::new(1.0, 1.0)]);
    let index = BoxIndex::new(vec![one; 50_000]);
    let mut meter = WorkMeter::new(&Budget::default());
    assert_eq!(index.near(&one, &mut meter).unwrap().len(), 50_000);
    let far = Bounds::around([Point::new(9.0, 9.0)]);
    let before = meter.used();
    assert!(index.near(&far, &mut meter).unwrap().is_empty());
    assert_eq!(meter.used() - before, 1);
}

#[test]
fn a_spent_meter_stops_a_search() {
    let mut numbers = Numbers(2);
    let index = BoxIndex::new((0..1000).map(|_| numbers.bounds(3.0)));
    let everywhere = Bounds::EMPTY.with(&Bounds {
        left: 0.0,
        bottom: 0.0,
        right: 200.0,
        top: 200.0,
    });
    let error: BudgetExceeded = index
        .near(&everywhere, &mut WorkMeter::new(&units(100)))
        .unwrap_err();
    assert_eq!(error.limit, "max_work_units");
}

#[test]
fn edges_of_two_contours_are_paired_once_and_edges_of_one_never() {
    let mut numbers = Numbers(3);
    let edges: Vec<(usize, Bounds)> = (0..600).map(|i| (i / 4, numbers.bounds(8.0))).collect();
    let mut asked = Vec::new();
    let mut meter = WorkMeter::new(&Budget::default());
    let met = contours_meet(&edges, &mut meter, |a, b| {
        asked.push((a.min(b), a.max(b)));
        false
    });
    assert!(!met.unwrap());
    asked.sort_unstable();
    let mut expected = Vec::new();
    for (i, (contour, one)) in edges.iter().enumerate() {
        for (j, (other, two)) in edges.iter().enumerate().skip(i + 1) {
            if contour != other && one.touches(two) {
                expected.push((i, j));
            }
        }
    }
    assert!(!expected.is_empty());
    assert_eq!(asked, expected);
}

/// A star with `points` corners between two radii; a circle when they are the same.
fn star(points: u32, inner: f64) -> Vec<Point> {
    (0..points)
        .map(|i| {
            let angle = f64::from(i) * std::f64::consts::TAU / f64::from(points);
            let radius = if i % 2 == 0 { 50.0 } else { inner };
            Point::new(radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// The answer from every pair of edges that are not neighbors.
fn any_two_edges_cross(points: &[Point]) -> bool {
    let n = points.len();
    let side = |a: Point, b: Point, c: Point| {
        let turn = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        turn.partial_cmp(&0.0).unwrap()
    };
    let edge = |i: usize| (points[i], points[(i + 1) % n]);
    (0..n).any(|i| {
        (i + 2..n).filter(|j| (j + 1) % n != i).any(|j| {
            let ((a, b), (c, d)) = (edge(i), edge(j));
            side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
        })
    })
}

#[test]
fn crossing_polygons_are_found_as_by_testing_every_pair() {
    let mut numbers = Numbers(4);
    let mut crossing = 0;
    for i in 0..600 {
        let mut points = star(24, 45.0);
        // Moving a few corners makes some of the stars cross themselves.
        for _ in 0..i % 4 {
            let corner = (numbers.next() * 23.0) as usize;
            points[corner].x += numbers.next() * 120.0 - 60.0;
        }
        let expected = any_two_edges_cross(&points);
        assert_eq!(polygon_self_intersects(&points), expected, "{points:?}");
        crossing += usize::from(expected);
    }
    assert!((30..570).contains(&crossing), "{crossing}");
}

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

/// A rectangle, counterclockwise for an outer contour and clockwise for a hole.
fn rectangle(x: f64, y: f64, width: f64, height: f64, hole: bool) -> Value {
    let mut corners = [
        [x, y],
        [x + width, y],
        [x + width, y + height],
        [x, y + height],
    ];
    if hole {
        corners.reverse();
    }
    let edges = (0..4).map(|i| line(corners[i], corners[(i + 1) % 4]));
    Value::Array(edges.collect())
}

fn document(board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":board}
    }))
    .unwrap()
}

/// A plane with `count` holes of 0.4 mm by 0.4 mm, 1 mm apart, 100 in a row.
fn plane(count: usize) -> Value {
    let holes: Vec<Value> = (0..count)
        .map(|i| {
            let (x, y) = ((i % 100) as f64 + 1.0, (i / 100) as f64 + 1.0);
            rectangle(x, y, 0.4, 0.4, true)
        })
        .collect();
    let height = (count / 100) as f64 + 2.0;
    json!({
        "layers":{"c":{"kind":"copper","side":"top"}},
        "copper_regions":{"r":{"net":{"state":"unconnected"},"layer":"c","regions":[
            {"outer":rectangle(0.0, 0.0, 102.0, height, false),"holes":holes}]}}
    })
}

#[test]
fn thousands_of_holes_stay_far_below_a_test_of_every_pair() {
    // Every hole against every other one would be 12,500,000 pairs of contours.
    let report = check(&document(plane(5000)), &units(3_000_000)).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings.first());
    let error = check(&document(plane(5000)), &units(5000)).unwrap_err();
    assert_eq!(error.limit, "max_work_units");
}

#[test]
fn a_hole_outside_its_region_is_still_found_among_thousands() {
    let mut board = plane(3000);
    board["copper_regions"]["r"]["regions"][0]["holes"][1234] =
        rectangle(200.0, 5.0, 0.4, 0.4, true);
    let doc = document(board);
    let report = check(&doc, &Budget::default()).unwrap();
    assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
}

#[test]
fn a_long_polygon_costs_what_its_edges_near_each_other_cost() {
    let points = star(20_000, 50.0);
    assert!(!polygon_self_intersects(&points));
    assert!(point_in_polygon(Point::default(), &points));
    let doc = document(json!({
        "layers":{"c":{"kind":"copper","side":"top"}},
        "footprints":{"f":{"pads":{"p":{"number":"1","position":{"x":0,"y":0},
            "padstack":{"layers":{"c":{"state":"shape",
                "shape":{"type":"polygon","points":points}}}}}}}}
    }));
    // Every pair of its edges would be 200 million.
    let report = check(&doc, &units(2_000_000)).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings.first());
}

/// A document whose one graphic is a path of `count` lines, each 1 mm long, end to end. With
/// `intervals`, every line states its whole domain, which takes validation the long way.
fn polyline(count: usize, intervals: bool) -> Value {
    let lines: Vec<Value> = (0..count)
        .map(|i| {
            let mut line = json!({"curve":{"type":"line",
                "start":{"x":i as f64,"y":0.0},"end":{"x":(i + 1) as f64,"y":0.0}}});
            if intervals {
                line["interval"] = json!([0.0, 1.0]);
            }
            line
        })
        .collect();
    json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},
        "boards":{"b":{
            "layers":{"art":{"kind":"silkscreen","side":"top"}},
            "graphics":{"g/1":{"layer":"art","geometry":{"type":"path","path":lines}}}
        }}
    })
}

/// The smallest work limit under which the document is checked.
fn work_needed(document: &Document) -> u64 {
    let (mut low, mut high) = (0, Budget::default().max_work_units);
    while low < high {
        let middle = low + (high - low) / 2;
        if check(document, &units(middle)).is_ok() {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

#[test]
fn a_sound_line_costs_the_work_of_the_full_check() {
    let short: Document = serde_json::from_value(polyline(10, false)).unwrap();
    let long: Document = serde_json::from_value(polyline(5_010, false)).unwrap();
    let whole: Document = serde_json::from_value(polyline(5_010, true)).unwrap();
    assert!(check(&long, &Budget::default())
        .unwrap()
        .findings
        .is_empty());
    assert_eq!(work_needed(&long), work_needed(&whole));
    // One unit for each line.
    assert_eq!(work_needed(&long) - work_needed(&short), 5_000);
}

#[test]
fn findings_deep_in_a_long_path_keep_their_places() {
    let mut value = polyline(5_000, false);
    let path = &mut value["boards"]["b"]["graphics"]["g/1"]["geometry"]["path"];
    path[4_000]["curve"]["start"]["y"] = json!(200_000.0);
    path[4_500]["curve"]["end"] = path[4_500]["curve"]["start"].clone();
    let document: Document = serde_json::from_value(value).unwrap();
    let found: Vec<(String, String)> = check(&document, &Budget::default())
        .unwrap()
        .findings
        .into_iter()
        .map(|f| (f.code, f.path))
        .collect();
    let base = "/boards/b/graphics/g~11/geometry/path";
    for (code, at) in [
        ("coordinate.range", "4000/curve/start/y"),
        ("path.not_continuous", "4000"),
        ("curve.invalid", "4500/curve"),
        ("path.not_continuous", "4501"),
    ] {
        let expected = (code.to_string(), format!("{base}/{at}"));
        assert!(
            found.contains(&expected),
            "{expected:?} is not in {found:?}"
        );
    }
    assert_eq!(found.len(), 4, "{found:?}");
}
