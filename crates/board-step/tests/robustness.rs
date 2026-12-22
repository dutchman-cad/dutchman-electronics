//! Hostile boards and solids: each must give a `StepError` or valid STEP text, never panic or
//! hang. The checks on the text mirror the ones in `src/tests.rs`: entities parse, every
//! reference resolves, no number is NaN or infinite, and every edge is walked once each way.
// The helpers below fail a case by panicking, as a test does.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing
)]

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use board_model::{Board, Contour, CopperItem, Hole, Outline, PadShape, Point, Segment};
use board_step::{prism, solids, sphere, tubes, write, Axis, BoardStep, Solid, StepError, Tube};

/// A generous bound for any one case.
const LIMIT: Duration = Duration::from_secs(60);

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn polyline(points: &[(f64, f64)]) -> Contour {
    let segments = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| Segment::Line {
            from: p(a.0, a.1),
            to: p(b.0, b.1),
        })
        .collect();
    Contour { segments }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    polyline(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn arc(center: Point, radius: f64, start_deg: f64, end_deg: f64, clockwise: bool) -> Segment {
    Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    }
}

fn board(outer: Contour, cutouts: Vec<Contour>, copper: Vec<CopperItem>) -> Board {
    Board {
        name: "hostile".into(),
        thickness: Some(1.6),
        outline: Outline { outer, cutouts },
        copper,
        ..Board::default()
    }
}

fn drill(x: f64, y: f64, diameter: f64) -> CopperItem {
    CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(x, y),
        shape: PadShape::Round,
        size_x: diameter,
        size_y: diameter,
        rotation_deg: 0.0,
        hole: Some(Hole::Round { diameter }),
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    }
}

fn via(x: f64, y: f64, diameter: f64, drill: f64) -> CopperItem {
    CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(x, y),
        diameter,
        drill,
        tented: [None, None],
        mask_expansion: [None, None],
        layers: None,
    }
}

/// Runs `f` on its own thread: a panic or a run past [`LIMIT`] fails the case.
fn bounded(label: &str, f: impl FnOnce() -> Result<BoardStep, StepError> + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        // A send fails only when the test already gave up waiting.
        let _ = tx.send(f());
    });
    match rx.recv_timeout(LIMIT) {
        Ok(Ok(out)) => check_step(label, &out),
        Ok(Err(_)) => {}
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{label}: no answer within {LIMIT:?}"),
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{label}: the writer panicked"),
    }
}

/// Every entity of a STEP file by number: (name, arguments).
fn entities(label: &str, text: &str) -> HashMap<usize, (String, String)> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let (id, body) = rest
            .split_once('=')
            .unwrap_or_else(|| panic!("{label}: not an entity: {line}"));
        let body = body
            .strip_suffix(';')
            .unwrap_or_else(|| panic!("{label}: entity without ';': {line}"));
        let (name, args) = body
            .split_once('(')
            .unwrap_or_else(|| panic!("{label}: entity without arguments: {line}"));
        let id: usize = id
            .parse()
            .unwrap_or_else(|_| panic!("{label}: bad entity number: {line}"));
        assert!(
            out.insert(id, (name.to_string(), args.to_string()))
                .is_none(),
            "{label}: entity #{id} twice"
        );
    }
    out
}

fn refs(args: &str) -> Vec<usize> {
    args.split(|c: char| !(c.is_ascii_digit() || c == '#'))
        .filter_map(|t| t.strip_prefix('#'))
        .filter_map(|t| t.parse().ok())
        .collect()
}

/// Checks that written text is ISO 10303-21 entities that fit together.
fn check_step(label: &str, out: &BoardStep) {
    let text = &out.text;
    assert!(text.starts_with("ISO-10303-21;"), "{label}: header");
    assert!(text.ends_with("END-ISO-10303-21;\n"), "{label}: trailer");
    assert!(
        text.contains("\nDATA;\n") && text.contains("ENDSEC;"),
        "{label}: sections"
    );
    // A real number never reads "NaN" or "inf" in STEP; names are quoted, so check outside them.
    for line in text.lines().filter(|l| l.starts_with('#')) {
        let unquoted: String = line.split('\'').step_by(2).collect();
        let lower = unquoted.to_ascii_lowercase();
        assert!(
            !lower.contains("nan") && !lower.contains("inf"),
            "{label}: a number is not finite: {line}"
        );
    }
    let all = entities(label, text);
    assert!(
        all.values().any(|(n, _)| n == "MANIFOLD_SOLID_BREP"),
        "{label}: no solid"
    );
    for (id, (_, args)) in &all {
        for r in refs(args) {
            assert!(all.contains_key(&r), "{label}: #{id} names missing #{r}");
        }
    }
    let of = |name: &'static str| all.iter().filter(move |(_, (n, _))| n == name);
    let edges: HashMap<usize, (usize, usize)> = of("EDGE_CURVE")
        .map(|(id, (_, args))| {
            let r = refs(args);
            (*id, (r[0], r[1]))
        })
        .collect();
    let oriented: HashMap<usize, (usize, bool)> = of("ORIENTED_EDGE")
        .map(|(id, (_, args))| (*id, (refs(args)[0], args.ends_with(".T.)"))))
        .collect();
    let mut uses: HashMap<usize, (usize, usize)> = HashMap::new();
    for (edge, forward) in oriented.values() {
        let u = uses.entry(*edge).or_default();
        if *forward {
            u.0 += 1;
        } else {
            u.1 += 1;
        }
    }
    assert_eq!(uses.len(), edges.len(), "{label}: an edge is not used");
    for (edge, u) in &uses {
        assert_eq!(
            *u,
            (1, 1),
            "{label}: edge #{edge} must be used once each way"
        );
    }
    for (id, (_, args)) in of("EDGE_LOOP") {
        let chain: Vec<(usize, usize)> = refs(args)
            .iter()
            .map(|o| {
                let (edge, forward) = oriented[o];
                let (a, b) = edges[&edge];
                if forward {
                    (a, b)
                } else {
                    (b, a)
                }
            })
            .collect();
        for (k, step) in chain.iter().enumerate() {
            let next = chain[(k + 1) % chain.len()];
            assert_eq!(step.1, next.0, "{label}: loop #{id} is not closed");
        }
    }
}

/// Runs the same board with every value in `values` as the thickness.
fn thickness_cases(label: &str, values: &[f64]) {
    for &t in values {
        let mut b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
        b.thickness = Some(t);
        bounded(&format!("{label} {t:e}"), move || write(&b, "t"));
    }
}

#[test]
fn bad_thickness_is_an_error_or_valid() {
    thickness_cases(
        "thickness",
        &[
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            -1.6,
            1e-9,
            1e-6,
            1e5,
            1e300,
            f64::MAX,
            f64::MIN_POSITIVE,
        ],
    );
}

#[test]
fn non_finite_thickness_is_refused() {
    for t in [f64::NAN, f64::INFINITY, 0.0, -1.0, 1e-9] {
        let mut b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
        b.thickness = Some(t);
        assert!(write(&b, "t").is_err(), "{t}");
    }
}

#[test]
fn bad_coordinates_are_an_error_or_valid() {
    let bad = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MAX,
        f64::MIN,
        1e300,
        1e-300,
    ];
    for &v in &bad {
        for corner in 0..4 {
            let mut pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
            if corner % 2 == 0 {
                pts[corner].0 = v;
            } else {
                pts[corner].1 = v;
            }
            let b = board(polyline(&pts), vec![], vec![]);
            bounded(&format!("outline corner {corner} = {v:e}"), move || {
                write(&b, "c")
            });
        }
        // A bad cutout, a bad drill position and a bad drill size.
        let b = board(
            rect(0.0, 0.0, 10.0, 10.0),
            vec![rect(2.0, 2.0, v, 4.0)],
            vec![drill(v, 5.0, 1.0), drill(5.0, v, 1.0), drill(5.0, 5.0, v)],
        );
        bounded(&format!("cutout and drills {v:e}"), move || write(&b, "c"));
        let b = board(
            rect(0.0, 0.0, 10.0, 10.0),
            vec![],
            vec![via(v, 1.0, 1.0, 0.5), via(5.0, 5.0, v, v)],
        );
        bounded(&format!("vias {v:e}"), move || write(&b, "c"));
    }
}

#[test]
fn empty_and_tiny_outlines() {
    let cases: Vec<(&str, Contour)> = vec![
        ("no segments", Contour { segments: vec![] }),
        (
            "one line",
            Contour {
                segments: vec![Segment::Line {
                    from: p(0.0, 0.0),
                    to: p(5.0, 0.0),
                }],
            },
        ),
        ("one point", polyline(&[(1.0, 1.0)])),
        ("two points", polyline(&[(0.0, 0.0), (5.0, 0.0)])),
        (
            "zero-length line",
            Contour {
                segments: vec![Segment::Line {
                    from: p(3.0, 3.0),
                    to: p(3.0, 3.0),
                }],
            },
        ),
        (
            "collinear",
            polyline(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)]),
        ),
        (
            "zero area back and forth",
            polyline(&[(0.0, 0.0), (10.0, 0.0), (5.0, 0.0), (10.0, 0.0)]),
        ),
        (
            "one coincident point",
            polyline(&[(2.0, 2.0), (2.0, 2.0), (2.0, 2.0), (2.0, 2.0)]),
        ),
        (
            "bow tie",
            polyline(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]),
        ),
        (
            "star of David",
            polyline(&[
                (0.0, 0.0),
                (10.0, 0.0),
                (0.0, 8.0),
                (10.0, 8.0),
                (0.0, 0.0),
                (5.0, -6.0),
            ]),
        ),
        (
            "open chain",
            Contour {
                segments: vec![
                    Segment::Line {
                        from: p(0.0, 0.0),
                        to: p(10.0, 0.0),
                    },
                    Segment::Line {
                        from: p(20.0, 0.0),
                        to: p(20.0, 10.0),
                    },
                ],
            },
        ),
        ("1e-9 square", rect(0.0, 0.0, 1e-9, 1e-9)),
        ("1e-6 square", rect(0.0, 0.0, 1e-6, 1e-6)),
        ("1e-4 square", rect(0.0, 0.0, 1e-4, 1e-4)),
        ("huge square", rect(-1e5, -1e5, 1e5, 1e5)),
        ("enormous square", rect(-1e150, -1e150, 1e150, 1e150)),
        ("offset tiny square", rect(1e5, 1e5, 1e5 + 1e-9, 1e5 + 1e-9)),
        ("thin sliver", rect(0.0, 0.0, 1e5, 1e-7)),
    ];
    for (label, outer) in cases {
        let b = board(outer, vec![], vec![]);
        bounded(label, move || write(&b, "o"));
    }
}

#[test]
fn arcs_with_odd_radii_and_sweeps() {
    let c = p(0.0, 0.0);
    let whole = |radius: f64, start: f64, end: f64, cw: bool| Contour {
        segments: vec![arc(c, radius, start, end, cw)],
    };
    let mut cases: Vec<(String, Contour)> = Vec::new();
    for radius in [
        0.0,
        -5.0,
        1e-9,
        1e-6,
        1e5,
        1e300,
        f64::NAN,
        f64::INFINITY,
        10.0,
    ] {
        for (start, end) in [
            (0.0, 0.0),
            (0.0, 360.0),
            (0.0, 720.0),
            (90.0, 90.0),
            (-180.0, 180.0),
            (0.0, 1e9),
            (f64::NAN, 10.0),
            (0.0, f64::INFINITY),
        ] {
            for cw in [false, true] {
                cases.push((
                    format!("arc r={radius:e} {start}..{end} cw={cw}"),
                    whole(radius, start, end, cw),
                ));
            }
        }
    }
    // A half circle closed by its chord, and two arcs that make one circle.
    cases.push((
        "half circle and chord".into(),
        Contour {
            segments: vec![
                arc(c, 5.0, 0.0, 180.0, false),
                Segment::Line {
                    from: p(-5.0, 0.0),
                    to: p(5.0, 0.0),
                },
            ],
        },
    ));
    cases.push((
        "two half circles".into(),
        Contour {
            segments: vec![
                arc(c, 5.0, 0.0, 180.0, false),
                arc(c, 5.0, 180.0, 360.0, false),
            ],
        },
    ));
    cases.push((
        "arc and line with zero radius".into(),
        Contour {
            segments: vec![
                arc(c, 0.0, 0.0, 90.0, false),
                Segment::Line {
                    from: p(0.0, 0.0),
                    to: p(0.0, 0.0),
                },
            ],
        },
    ));
    for (label, outer) in cases {
        let b = board(outer, vec![], vec![]);
        bounded(&label, move || write(&b, "a"));
    }
}

#[test]
fn cutouts_outside_overlapping_or_odd() {
    let outer = rect(0.0, 0.0, 50.0, 30.0);
    let cases: Vec<(&str, Vec<Contour>)> = vec![
        ("outside", vec![rect(100.0, 100.0, 110.0, 110.0)]),
        ("straddling the edge", vec![rect(-5.0, 10.0, 5.0, 20.0)]),
        (
            "bigger than the board",
            vec![rect(-10.0, -10.0, 100.0, 100.0)],
        ),
        ("same as the board", vec![outer.clone()]),
        (
            "two the same",
            vec![rect(10.0, 10.0, 20.0, 20.0), rect(10.0, 10.0, 20.0, 20.0)],
        ),
        (
            "overlapping",
            vec![rect(10.0, 10.0, 20.0, 20.0), rect(15.0, 15.0, 25.0, 25.0)],
        ),
        (
            "nested",
            vec![rect(5.0, 5.0, 40.0, 25.0), rect(10.0, 10.0, 20.0, 20.0)],
        ),
        (
            "touching",
            vec![rect(10.0, 10.0, 20.0, 20.0), rect(20.0, 10.0, 30.0, 20.0)],
        ),
        ("touching the edge", vec![rect(0.0, 0.0, 10.0, 10.0)]),
        ("empty", vec![Contour { segments: vec![] }]),
        ("one point", vec![polyline(&[(5.0, 5.0)])]),
        ("zero area", vec![polyline(&[(5.0, 5.0), (10.0, 5.0)])]),
        (
            "crossing itself",
            vec![polyline(&[
                (5.0, 5.0),
                (15.0, 15.0),
                (15.0, 5.0),
                (5.0, 15.0),
            ])],
        ),
        ("tiny", vec![rect(10.0, 10.0, 10.0 + 1e-9, 10.0 + 1e-9)]),
        (
            "not a number",
            vec![polyline(&[(5.0, 5.0), (f64::NAN, 5.0), (10.0, 10.0)])],
        ),
        (
            "round and outside",
            vec![Contour {
                segments: vec![arc(p(500.0, 500.0), 3.0, 0.0, 0.0, false)],
            }],
        ),
    ];
    for (label, cutouts) in cases {
        let b = board(outer.clone(), cutouts, vec![]);
        bounded(&format!("cutout {label}"), move || write(&b, "c"));
    }
    // Thousands of small cutouts.
    let many: Vec<Contour> = (0..3000)
        .map(|i| {
            let x = 1.0 + f64::from(i % 60) * 0.8;
            let y = 1.0 + f64::from(i / 60) * 0.5;
            rect(x, y, x + 0.4, y + 0.3)
        })
        .collect();
    let b = board(outer, many, vec![]);
    bounded("3000 cutouts", move || write(&b, "c"));
}

#[test]
fn many_touching_and_coincident_drills() {
    let outer = rect(0.0, 0.0, 600.0, 400.0);
    type Make = fn(i32) -> (f64, f64, f64);
    let layouts: Vec<(&str, i32, Make)> = vec![
        ("coincident", 5000, |_| (50.0, 50.0, 1.0)),
        ("touching in a row", 5000, |i| {
            (5.0 + f64::from(i), 20.0, 1.0)
        }),
        ("overlapping in a row", 5000, |i| {
            (5.0 + f64::from(i) * 0.1, 20.0, 1.0)
        }),
        ("grid touching", 4900, |i| {
            (5.0 + f64::from(i % 70), 5.0 + f64::from(i / 70), 1.0)
        }),
        ("grid overlapping", 4900, |i| {
            (
                5.0 + f64::from(i % 70) * 0.5,
                5.0 + f64::from(i / 70) * 0.5,
                1.0,
            )
        }),
        ("all inside one big drill", 3000, |i| {
            if i == 0 {
                (300.0, 200.0, 100.0)
            } else {
                (
                    290.0 + f64::from(i % 50) * 0.4,
                    190.0 + f64::from(i / 50) * 0.1,
                    0.2,
                )
            }
        }),
        ("tiny", 3000, |i| (10.0 + f64::from(i) * 1e-9, 10.0, 1e-9)),
        ("huge", 3000, |i| (300.0 + f64::from(i) * 1e-3, 200.0, 1e5)),
        ("zero and negative", 3000, |i| {
            (
                10.0 + f64::from(i) * 0.1,
                10.0,
                if i % 2 == 0 { 0.0 } else { -1.0 },
            )
        }),
        ("on the corners", 2000, |i| {
            (
                [0.0, 600.0][(i % 2) as usize],
                [0.0, 400.0][((i / 2) % 2) as usize],
                1.0,
            )
        }),
    ];
    for (label, count, at) in layouts {
        let copper: Vec<CopperItem> = (0..count)
            .map(|i| {
                let (x, y, d) = at(i);
                drill(x, y, d)
            })
            .collect();
        let b = board(outer.clone(), vec![], copper);
        bounded(&format!("{count} drills, {label}"), move || write(&b, "d"));
        let copper: Vec<CopperItem> = (0..count)
            .map(|i| {
                let (x, y, d) = at(i);
                via(x, y, d * 2.0, d)
            })
            .collect();
        let b = board(outer.clone(), vec![], copper);
        bounded(&format!("{count} vias, {label}"), move || write(&b, "d"));
    }
}

#[test]
fn drills_of_odd_shapes_and_places() {
    let hole = |h: Hole| CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(5.0, 5.0),
        shape: PadShape::Round,
        size_x: 2.0,
        size_y: 2.0,
        rotation_deg: f64::NAN,
        hole: Some(h),
        plated: true,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let holes = [
        Hole::Square {
            side: 0.0,
            rotation_deg: 0.0,
        },
        Hole::Square {
            side: f64::NAN,
            rotation_deg: f64::INFINITY,
        },
        Hole::Square {
            side: 1e5,
            rotation_deg: 45.0,
        },
        Hole::Slot {
            width: 0.0,
            length: 0.0,
            rotation_deg: 0.0,
        },
        Hole::Slot {
            width: 1.0,
            length: f64::INFINITY,
            rotation_deg: 0.0,
        },
        Hole::Slot {
            width: 1e-9,
            length: 1e5,
            rotation_deg: 30.0,
        },
        Hole::Slot {
            width: -1.0,
            length: 3.0,
            rotation_deg: 0.0,
        },
        Hole::Round { diameter: f64::NAN },
        Hole::Round { diameter: 1e300 },
    ];
    for (k, h) in holes.into_iter().enumerate() {
        let b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![hole(h)]);
        bounded(&format!("odd hole {k}"), move || write(&b, "h"));
    }
    // Blind and buried vias with spans that name no layer.
    for span in [(0, 0), (5, 1), (usize::MAX, 0), (0, usize::MAX), (3, 3)] {
        let item = CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: p(5.0, 5.0),
            diameter: 1.0,
            drill: 0.5,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: Some(span),
        };
        let b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![item]);
        bounded(&format!("via span {span:?}"), move || write(&b, "v"));
    }
}

#[test]
fn very_large_counts() {
    // A contour with more segments than the limit, and one just under it that is a polygon.
    for count in [10_000usize, 250_000] {
        let n = count as f64;
        let points: Vec<(f64, f64)> = (0..count)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / n;
                (100.0 * a.cos(), 100.0 * a.sin())
            })
            .collect();
        let b = board(polyline(&points), vec![], vec![]);
        bounded(&format!("{count}-gon outline"), move || write(&b, "g"));
    }
    let zigzag: Vec<(f64, f64)> = (0..20_000)
        .map(|i| (f64::from(i), if i % 2 == 0 { 0.0 } else { 1.0 }))
        .chain([(20_000.0, -5.0), (0.0, -5.0)])
        .collect();
    let b = board(polyline(&zigzag), vec![], vec![]);
    bounded("20000-point zigzag", move || write(&b, "z"));
    // More drills than the limit.
    let copper: Vec<CopperItem> = (0..250_000)
        .map(|i| {
            drill(
                1.0 + f64::from(i % 500) * 2.0,
                1.0 + f64::from(i / 500) * 2.0,
                0.5,
            )
        })
        .collect();
    let b = board(rect(0.0, 0.0, 1002.0, 1002.0), vec![], copper);
    bounded("250000 drills", move || write(&b, "m"));
}

#[test]
fn other_solid_builders_take_hostile_input() {
    let bad = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -1.0,
        1e-9,
        1e5,
        1e300,
    ];
    for &v in &bad {
        bounded(&format!("sphere {v:e}"), move || sphere(v, "s"));
        let outline = rect(0.0, 0.0, 10.0, 10.0);
        bounded(&format!("prism to {v:e}"), move || {
            prism(&outline, 0.0, v, "p")
        });
        let outline = rect(0.0, 0.0, 10.0, 10.0);
        bounded(&format!("prism from {v:e}"), move || {
            prism(&outline, v, 1.0, "p")
        });
        let outline = rect(0.0, 0.0, v, v);
        bounded(&format!("prism side {v:e}"), move || {
            prism(&outline, 0.0, 1.0, "p")
        });
        let tube = Tube {
            at: p(v, 0.0),
            outer_radius: v,
            inner_radius: v,
            span: Some((v, v)),
            shape: None,
        };
        bounded(&format!("tube {v:e}"), move || {
            tubes(&[tube], 0.0, 1.6, "t")
        });
        let tube = Tube {
            at: p(0.0, 0.0),
            outer_radius: 1.0,
            inner_radius: 0.5,
            span: None,
            shape: None,
        };
        bounded(&format!("tube heights {v:e}"), move || {
            tubes(&[tube], v, 1.6, "t")
        });
        let solid = Solid {
            outline: rect(0.0, 0.0, 5.0, 5.0),
            openings: vec![rect(1.0, 1.0, v, 2.0)],
            axis: Axis::Y,
            from: 0.0,
            to: v,
        };
        bounded(&format!("solid {v:e}"), move || solids(&[solid], "s", "d"));
    }
    // Contours that are empty, one point, crossing or zero area, for a prism and a solid.
    for outline in [
        Contour { segments: vec![] },
        polyline(&[(1.0, 1.0)]),
        polyline(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]),
        polyline(&[(0.0, 0.0), (10.0, 0.0), (5.0, 0.0)]),
        Contour {
            segments: vec![arc(p(0.0, 0.0), 0.0, 0.0, 0.0, false)],
        },
        Contour {
            segments: vec![arc(p(0.0, 0.0), 5.0, 0.0, 720.0, true)],
        },
    ] {
        let o = outline.clone();
        bounded("prism contour", move || prism(&o, 0.0, 1.0, "p"));
        let solid = Solid {
            outline,
            openings: vec![],
            axis: Axis::X,
            from: 0.0,
            to: 1.0,
        };
        bounded("solid contour", move || solids(&[solid], "s", "d"));
    }
    // A prism with many points, tubes by the thousand, and no tubes or solids at all.
    let many: Vec<(f64, f64)> = (0..100_000)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / 100_000.0;
            (10.0 * a.cos(), 10.0 * a.sin())
        })
        .collect();
    let outline = polyline(&many);
    bounded("prism of 100000 points", move || {
        prism(&outline, 0.0, 1.0, "p")
    });
    let tube = Tube {
        at: p(0.0, 0.0),
        outer_radius: 1.0,
        inner_radius: 0.5,
        span: None,
        shape: None,
    };
    let list = vec![tube; 5000];
    bounded("5000 coincident tubes", move || tubes(&list, 0.0, 1.6, "t"));
    bounded("no tubes", || tubes(&[], 0.0, 1.6, "t"));
    bounded("no solids", || solids(&[], "s", "d"));
}
