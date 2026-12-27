use std::collections::HashMap;

use board_model::{
    Board, Contour, CopperItem, Layer, LayerKind, Outline, PadShape, Point, Segment, Severity,
    Side, StackPosition,
};

use super::*;

/// We optionally retain the exact test solids for checks by independent CAD readers.
pub(super) fn export_step(name: &str, text: &str) {
    if let Some(dir) = std::env::var_os("DUTCHMAN_HOLE_STEP_DIR") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(format!("{name}.step")), text).unwrap();
    }
}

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

pub(super) fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    polyline(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

fn board(outer: Contour, cutouts: Vec<Contour>, copper: Vec<CopperItem>) -> Board {
    Board {
        name: "test".into(),
        thickness: Some(1.6),
        outline: Outline { outer, cutouts },
        copper,
        ..Board::default()
    }
}

fn hole(x: f64, y: f64, drill: f64) -> CopperItem {
    CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(x, y),
        shape: PadShape::Round,
        size_x: drill,
        size_y: drill,
        rotation_deg: 0.0,
        hole: Some(board_model::Hole::Round { diameter: drill }),
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    }
}

/// The entities of a STEP file by number: (name, arguments).
fn entities(text: &str) -> HashMap<usize, (String, String)> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let (id, body) = rest.split_once('=').unwrap();
        let body = body.trim_end_matches(';');
        let (name, args) = body.split_once('(').unwrap();
        out.insert(id.parse().unwrap(), (name.to_string(), args.to_string()));
    }
    out
}

fn refs(args: &str) -> Vec<usize> {
    args.split(|c: char| !(c.is_ascii_digit() || c == '#'))
        .filter_map(|t| t.strip_prefix('#'))
        .filter_map(|t| t.parse().ok())
        .collect()
}

/// Checks the solid's topology from the STEP text alone: every edge is used exactly twice, in
/// opposite directions; every loop is closed head to tail; V - E + F = 2.
pub(super) fn check_topology(text: &str) {
    let (v, e, f) = check_edges(text);
    // Two for each closed shell: a file may hold several solids.
    let shells = entities(text)
        .values()
        .filter(|(n, _)| n == "CLOSED_SHELL")
        .count() as i64;
    assert_eq!(v - e + f, 2 * shells, "Euler: V={v} E={e} F={f}");
}

/// As [`check_topology`] for a solid with blind holes: V - E + F - L = 2 for each shell, where L
/// counts the faces' inner loops (a blind pocket's rim is one; a hole right through has two).
fn check_topology_blind(text: &str, inner_loops: i64) {
    let (v, e, f) = check_edges(text);
    let shells = entities(text)
        .values()
        .filter(|(n, _)| n == "CLOSED_SHELL")
        .count() as i64;
    assert_eq!(
        v - e + f - inner_loops,
        2 * shells,
        "Euler: V={v} E={e} F={f} L={inner_loops}"
    );
}

/// Checks every edge and loop, and returns the vertex, edge and face counts.
fn check_edges(text: &str) -> (i64, i64, i64) {
    let all = entities(text);
    let of = |name: &'static str| all.iter().filter(move |(_, (n, _))| n == name);
    let vertices = of("VERTEX_POINT").count();
    let edges: HashMap<usize, (usize, usize)> = of("EDGE_CURVE")
        .map(|(id, (_, args))| {
            let r = refs(args);
            (*id, (r[0], r[1]))
        })
        .collect();
    let faces = of("ADVANCED_FACE").count();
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
    assert_eq!(uses.len(), edges.len(), "every edge is used");
    for (edge, u) in &uses {
        assert_eq!(*u, (1, 1), "edge #{edge} must be used once each way");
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
            assert_eq!(step.1, next.0, "loop #{id} is not closed head to tail");
        }
    }

    (vertices as i64, edges.len() as i64, faces as i64)
}

#[test]
fn a_plain_rectangle_is_a_box() {
    let out = write(
        &board(rect(0.0, 0.0, 50.0, 30.0), vec![], vec![]),
        "empty-outline",
    )
    .unwrap();
    assert_eq!(
        out.stats,
        Stats {
            vertices: 8,
            edges: 12,
            faces: 6,
            openings: 0
        }
    );
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert!(out.text.starts_with("ISO-10303-21;"));
    assert!(out.text.ends_with("END-ISO-10303-21;\n"));
    assert!(out.text.contains("MANIFOLD_SOLID_BREP('empty-outline',"));
    assert!(out.text.contains("CARTESIAN_POINT('',(50.,30.,1.6))"));
    assert!(out.text.contains("SI_UNIT(.MILLI.,.METRE.)"));
    check_topology(&out.text);
}

#[test]
fn a_hole_and_a_cutout_go_through() {
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![rect(30.0, 10.0, 40.0, 20.0)],
        vec![hole(10.0, 15.0, 3.0)],
    );
    let out = write(&b, "outline-with-hole").unwrap();
    assert_eq!(out.stats.openings, 2);
    // Box (8, 12, 6) + square cutout (8, 12, 4) + round hole as two half cylinders (4, 6, 2).
    assert_eq!(
        (out.stats.vertices, out.stats.edges, out.stats.faces),
        (20, 30, 12)
    );
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 2);
    assert!(out.text.contains("CYLINDRICAL_SURFACE('',#"));
    assert!(out.text.contains(",1.5)"), "radius 1.5");
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    check_topology(&out.text);
}

#[test]
fn a_clockwise_outline_gives_the_same_solid() {
    let mut cw = rect(0.0, 0.0, 50.0, 30.0);
    cw.segments.reverse();
    for s in &mut cw.segments {
        if let Segment::Line { from, to } = s {
            std::mem::swap(from, to);
        }
    }
    let out = write(&board(cw, vec![], vec![hole(25.0, 15.0, 2.0)]), "cw").unwrap();
    assert_eq!(out.stats.faces, 8);
    check_topology(&out.text);
}

#[test]
fn arcs_become_cylinders() {
    // A 40 x 20 slot: two straight sides and two half-circle ends.
    let outer = Contour {
        segments: vec![
            Segment::Line {
                from: p(10.0, 0.0),
                to: p(30.0, 0.0),
            },
            Segment::Arc {
                center: p(30.0, 10.0),
                radius: 10.0,
                start_deg: -90.0,
                end_deg: 90.0,
                clockwise: false,
            },
            Segment::Line {
                from: p(30.0, 20.0),
                to: p(10.0, 20.0),
            },
            Segment::Arc {
                center: p(10.0, 10.0),
                radius: 10.0,
                start_deg: 90.0,
                end_deg: 270.0,
                clockwise: false,
            },
        ],
    };
    let out = write(&board(outer, vec![], vec![]), "slot").unwrap();
    assert_eq!(out.stats.faces, 6);
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 2);
    check_topology(&out.text);
}

#[test]
fn a_round_board_from_one_full_circle() {
    let outer = Contour {
        segments: vec![Segment::Arc {
            center: p(0.0, 0.0),
            radius: 25.0,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    let out = write(&board(outer, vec![], vec![]), "round").unwrap();
    assert_eq!(
        (out.stats.vertices, out.stats.edges, out.stats.faces),
        (4, 6, 4)
    );
    check_topology(&out.text);
}

#[test]
fn holes_that_cannot_be_cut_are_reported() {
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![rect(30.0, 10.0, 40.0, 20.0)],
        vec![
            hole(10.0, 15.0, 3.0),
            hole(11.0, 15.0, 3.0), // overlaps the first: both are cut as one opening
            hole(0.5, 15.0, 3.0),  // crosses the board edge
            hole(35.0, 15.0, 2.0), // inside the cutout
            hole(90.0, 90.0, 1.0), // off the board
            hole(20.0, 15.0, -1.0), // unusable size
        ],
    );
    let out = write(&b, "messy").unwrap();
    assert_eq!(out.stats.openings, 2, "the cutout and the merged pair");
    let messages: Vec<&str> = out.notes.iter().map(|n| n.message.as_str()).collect();
    assert!(out
        .notes
        .iter()
        .all(|n| n.severity == Severity::Dropped || n.severity == Severity::Info));
    assert!(messages
        .iter()
        .any(|m| m.starts_with("1 drilled hole(s) lie wholly outside the board")));
    assert!(messages
        .iter()
        .any(|m| m.starts_with("1 drilled hole(s) touch or fall inside a cutout")));
    assert!(messages.contains(&"2 overlapping drilled hole(s) were cut as 1 merged opening(s)"));
    assert!(messages
        .iter()
        .any(|m| m.starts_with("1 drilled hole(s) with an unusable size")));
    check_topology(&out.text);
}

#[test]
fn vias_are_drilled_too() {
    let via = CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(5.0, 5.0),
        diameter: 0.6,
        drill: 0.3,
        tented: [None, None],
        mask_expansion: [None, None],
        layers: None,
    };
    let out = write(&board(rect(0.0, 0.0, 50.0, 30.0), vec![], vec![via]), "via").unwrap();
    assert_eq!(out.stats.openings, 1);
    check_topology(&out.text);
}

#[test]
fn a_bad_cutout_is_dropped_not_fatal() {
    let open = Contour {
        segments: vec![Segment::Line {
            from: p(5.0, 5.0),
            to: p(10.0, 5.0),
        }],
    };
    let crossing = rect(45.0, 10.0, 55.0, 20.0);
    let b = board(rect(0.0, 0.0, 50.0, 30.0), vec![open, crossing], vec![]);
    let out = write(&b, "bad-cutouts").unwrap();
    assert_eq!(out.stats.openings, 0);
    assert_eq!(out.notes.len(), 2, "{:?}", out.notes);
    check_topology(&out.text);
}

#[test]
fn outline_problems_are_errors() {
    let empty = Board::default();
    assert!(matches!(write(&empty, "x"), Err(StepError::Outline(_))));

    let gap = Contour {
        segments: vec![
            Segment::Line {
                from: p(0.0, 0.0),
                to: p(10.0, 0.0),
            },
            Segment::Line {
                from: p(10.0, 0.0),
                to: p(10.0, 10.0),
            },
            Segment::Line {
                from: p(10.0, 10.0),
                to: p(0.0, 5.0),
            },
        ],
    };
    let err = write(&board(gap, vec![], vec![]), "gap").unwrap_err();
    assert!(err.to_string().contains("not closed"), "{err}");

    let nan = polyline(&[(0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0)]);
    assert!(write(&board(nan, vec![], vec![]), "nan").is_err());

    let mut flat = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    flat.thickness = Some(f64::NAN);
    assert!(write(&flat, "flat").is_err());
}

#[test]
fn unknown_thickness_uses_the_default_with_a_warning() {
    let mut b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    b.thickness = None;
    let out = write(&b, "no-thickness").unwrap();
    assert_eq!(out.notes.len(), 1);
    assert_eq!(out.notes[0].severity, Severity::Warning);
    assert!(out.text.contains("CARTESIAN_POINT('',(10.,10.,1.6))"));
}

#[test]
fn the_same_board_gives_the_same_file() {
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![rect(30.0, 10.0, 40.0, 20.0)],
        vec![hole(10.0, 15.0, 3.0)],
    );
    assert_eq!(
        write(&b, "same").unwrap().text,
        write(&b, "same").unwrap().text
    );
}

#[test]
fn a_prism_is_a_box_between_its_heights() {
    // The 0603 body of `one-resistor`: 1.6 x 0.8, from the standoff (0.1 here) to 0.45.
    let out = prism(&rect(-0.8, -0.4, 0.8, 0.4), 0.1, 0.45, "R1 body").unwrap();
    assert_eq!(
        out.stats,
        Stats {
            vertices: 8,
            edges: 12,
            faces: 6,
            openings: 0
        }
    );
    assert!(out.text.contains("MANIFOLD_SOLID_BREP('R1 body',"));
    assert!(out.text.contains("FILE_DESCRIPTION(('Extruded body'),"));
    assert!(out.text.contains("CARTESIAN_POINT('',(0.8,0.4,0.45))"));
    assert!(out.text.contains("CARTESIAN_POINT('',(-0.8,-0.4,0.1))"));
    check_topology(&out.text);
    // Every point of the solid (vertices, line starts, plane origins) is at one of its two
    // heights; only the representation's own origin is at z = 0.
    let heights = point_heights(&out.text);
    assert_eq!(
        heights.iter().filter(|z| **z == 0.0).count(),
        1,
        "{heights:?}"
    );
    assert!(
        heights.iter().all(|z| [0.0, 0.1, 0.45].contains(z)),
        "{heights:?}"
    );
}

/// The z of every CARTESIAN_POINT in a STEP file.
fn point_heights(text: &str) -> Vec<f64> {
    entities(text)
        .values()
        .filter(|(name, _)| name == "CARTESIAN_POINT")
        .map(|(_, args)| {
            let inner = args.rsplit_once('(').unwrap().1;
            let z = inner.trim_end_matches(')').rsplit(',').next().unwrap();
            z.parse::<f64>().unwrap()
        })
        .collect()
}

#[test]
fn a_round_prism_has_its_cylinder_between_its_heights() {
    let circle = Contour {
        segments: vec![Segment::Arc {
            center: p(1.0, 2.0),
            radius: 0.5,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    let out = prism(&circle, 0.2, 1.2, "pin").unwrap();
    assert!(out.text.contains("CYLINDRICAL_SURFACE('',"));
    assert!(out.text.contains("CARTESIAN_POINT('',(1.,2.,0.2))"));
    check_topology(&out.text);
    let heights = point_heights(&out.text);
    assert!(
        heights.iter().all(|z| [0.0, 0.2, 1.2].contains(z)),
        "{heights:?}"
    );
}

#[test]
fn a_prism_outline_that_crosses_itself_is_an_error() {
    // A bow tie whose two lobes differ, so its signed area is not zero.
    let bow = polyline(&[(0.0, 0.0), (3.0, 3.0), (3.0, 0.0), (0.0, 2.0)]);
    assert_eq!(
        prism(&bow, 0.0, 1.0, "b"),
        Err(StepError::Outline("the outline crosses itself".into()))
    );
    // A plain L shape is fine.
    let l = polyline(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ]);
    check_topology(&prism(&l, 0.0, 1.0, "l").unwrap().text);
}

#[test]
fn a_clockwise_prism_outline_gives_the_same_solid() {
    let mut cw = rect(-0.8, -0.4, 0.8, 0.4);
    cw.segments.reverse();
    for s in &mut cw.segments {
        if let Segment::Line { from, to } = s {
            std::mem::swap(from, to);
        }
    }
    let a = prism(&rect(-0.8, -0.4, 0.8, 0.4), 0.0, 0.45, "b").unwrap();
    let b = prism(&cw, 0.0, 0.45, "b").unwrap();
    assert_eq!(a.stats, b.stats);
    check_topology(&b.text);
}

#[test]
fn a_prism_with_no_height_or_no_outline_is_an_error() {
    let r = rect(0.0, 0.0, 1.0, 1.0);
    assert!(prism(&r, 0.45, 0.45, "b").is_err());
    assert!(prism(&r, 0.45, 0.1, "b").is_err());
    assert!(prism(&r, 0.0, f64::NAN, "b").is_err());
    assert!(prism(&Contour::default(), 0.0, 1.0, "b").is_err());
}

#[test]
fn the_board_solid_says_its_thickness() {
    let b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    assert_eq!(write(&b, "t").unwrap().thickness, 1.6);
    let mut unknown = b;
    unknown.thickness = None;
    assert_eq!(write(&unknown, "t").unwrap().thickness, DEFAULT_THICKNESS);
}

#[test]
fn step_reals_and_strings() {
    assert_eq!(real(50.0), "50.");
    assert_eq!(real(-0.0), "0.");
    assert_eq!(real(1e-13), "0.");
    assert_eq!(real(1.6), "1.6");
    assert_eq!(real(-2.5), "-2.5");
    assert_eq!(text("it's"), "'it''s'");
    assert_eq!(text("Ü-1"), "'\\X2\\00DC\\X0\\-1'");
}

/// A 40 x 20 board, counter-clockwise, whose top right corner is a concave quarter circle of
/// radius 5 around (40, 20): the arc runs clockwise from (40, 15) to (35, 20). Its area is
/// 800 - 25π/4.
fn notched() -> Contour {
    Contour {
        segments: vec![
            Segment::Line {
                from: p(0.0, 0.0),
                to: p(40.0, 0.0),
            },
            Segment::Line {
                from: p(40.0, 0.0),
                to: p(40.0, 15.0),
            },
            Segment::Arc {
                center: p(40.0, 20.0),
                radius: 5.0,
                start_deg: 270.0,
                end_deg: 180.0,
                clockwise: true,
            },
            Segment::Line {
                from: p(35.0, 20.0),
                to: p(0.0, 20.0),
            },
            Segment::Line {
                from: p(0.0, 20.0),
                to: p(0.0, 0.0),
            },
        ],
    }
}

#[test]
fn a_clockwise_arc_is_a_concave_corner() {
    let edges = contour_edges(&notched()).unwrap();
    // The arc is one quarter circle, so one edge: five in all.
    assert_eq!(edges.len(), 5);
    let area = signed_area2(&polygon(&edges)) / 2.0;
    let exact = 800.0 - 25.0 * PI / 4.0;
    assert!((area - exact).abs() < 0.05, "{area} vs {exact}");
    let out = write(&board(notched(), vec![], vec![]), "notched").unwrap();
    assert_eq!(out.stats.faces, 7);
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 1);
    check_topology(&out.text);
}

#[test]
fn a_clockwise_circle_is_a_round_board() {
    // Listed clockwise, so the writer turns it round: two half arcs, as for the round board.
    let outer = Contour {
        segments: vec![Segment::Arc {
            center: p(0.0, 0.0),
            radius: 25.0,
            start_deg: 90.0,
            end_deg: 90.0,
            clockwise: true,
        }],
    };
    let edges = contour_edges(&outer).unwrap();
    assert_eq!(edges.len(), 2);
    // Sampled every 5 degrees, the inscribed 72-gon is short of the circle by
    // 625π (1 - sin 5° / 5°), about 2.49.
    let area = signed_area2(&polygon(&edges)) / 2.0;
    assert!(area < 0.0 && (area + PI * 625.0).abs() < 3.0, "{area}");
    let out = write(&board(outer, vec![], vec![]), "round").unwrap();
    assert_eq!(
        (out.stats.vertices, out.stats.edges, out.stats.faces),
        (4, 6, 4)
    );
    check_topology(&out.text);
}

#[test]
fn a_clockwise_arc_past_a_half_circle_is_split() {
    // A 40 x 20 board with a round cutout of radius 3 at (20, 10), listed clockwise as a 270
    // degree arc and a 90 degree one. Its inscribed 72-gon is short by about 0.04.
    let hole = Contour {
        segments: vec![
            Segment::Arc {
                center: p(20.0, 10.0),
                radius: 3.0,
                start_deg: 0.0,
                end_deg: 90.0,
                clockwise: true,
            },
            Segment::Arc {
                center: p(20.0, 10.0),
                radius: 3.0,
                start_deg: 90.0,
                end_deg: 0.0,
                clockwise: true,
            },
        ],
    };
    let edges = contour_edges(&hole).unwrap();
    // 270 degrees in two pieces, then 90 in one.
    assert_eq!(edges.len(), 3);
    let area = signed_area2(&polygon(&edges)) / 2.0;
    assert!(area < 0.0 && (area + PI * 9.0).abs() < 0.1, "{area}");
    let out = write(
        &board(rect(0.0, 0.0, 40.0, 20.0), vec![hole], vec![]),
        "bite",
    )
    .unwrap();
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 3);
    check_topology(&out.text);
}

fn tube(x: f64, y: f64, outer: f64, inner: f64) -> Tube {
    Tube {
        at: p(x, y),
        outer_radius: outer,
        inner_radius: inner,
        span: None,
        shape: None,
    }
}

#[test]
fn tubes_are_one_closed_solid_each_in_one_file() {
    // Two tubes. Each is a ring extruded: its outer circle is 2 vertices at the bottom and 2 at
    // the top (4), 6 edges (2 bottom, 2 top, 2 up) and 2 half-cylinder faces; its inner circle is
    // the same; plus a top and a bottom face. So 8 vertices, 12 edges and 6 faces each, and
    // 16 / 24 / 12 for the pair.
    let list = [tube(1.0, 2.0, 0.5, 0.475), tube(5.0, 2.0, 0.3, 0.275)];
    let out = tubes(&list, 0.0, 1.6, "plating").unwrap();
    assert_eq!(
        (out.stats.vertices, out.stats.edges, out.stats.faces),
        (16, 24, 12)
    );
    assert_eq!(out.thickness, 1.6);
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    assert_eq!(out.text.matches("CLOSED_SHELL(").count(), 2);
    // Four circles of two half cylinders each, two circles per tube.
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 8);
    for radius in ["0.5", "0.475", "0.3", "0.275"] {
        let found = out
            .text
            .lines()
            .filter(|l| l.contains("CYLINDRICAL_SURFACE(") && l.ends_with(&format!(",{radius});")))
            .count();
        assert_eq!(found, 2, "two half cylinders of radius {radius}");
    }
    assert!(out.text.contains("CARTESIAN_POINT('',(1.5,2.,1.6))"));
    check_topology(&out.text);
}

#[test]
fn tubes_refuse_unusable_sizes() {
    let ok = tube(0.0, 0.0, 0.5, 0.475);
    assert!(tubes(&[ok], 0.0, 1.6, "t").is_ok());
    // A filled barrel is a round tube with no bore: a solid cylinder.
    assert!(tubes(&[tube(0.0, 0.0, 0.5, 0.0)], 0.0, 1.6, "t").is_ok());
    for bad in [
        tube(0.0, 0.0, 0.5, -0.1),
        tube(0.0, 0.0, 0.5, 0.5),
        tube(0.0, 0.0, 0.5, 0.7),
        tube(0.0, 0.0, f64::NAN, 0.1),
        tube(0.0, 0.0, 0.5, f64::INFINITY),
        tube(f64::NAN, 0.0, 0.5, 0.4),
    ] {
        let result = tubes(&[ok, bad], 0.0, 1.6, "t");
        assert!(matches!(result, Err(StepError::Size(_))), "{bad:?}");
    }
    assert!(matches!(tubes(&[], 0.0, 1.6, "t"), Err(StepError::Size(_))));
    assert!(tubes(&[ok], 1.6, 1.6, "t").is_err());
    assert!(tubes(&[ok], 0.0, f64::NAN, "t").is_err());
}

#[test]
fn a_tube_whose_extent_is_not_finite_is_refused() {
    // 1e308 + 1e308 overflows to infinity, which would print as "inf" in the STEP text.
    let huge = tube(1e308, 0.0, 1e308, 1.0);
    assert!(matches!(
        tubes(&[huge], 0.0, 1.6, "t"),
        Err(StepError::Size(_))
    ));
    let huge = tube(0.0, -1e308, 1e308, 1.0);
    assert!(matches!(
        tubes(&[huge], 0.0, 1.6, "t"),
        Err(StepError::Size(_))
    ));
}

#[test]
fn the_board_says_which_holes_it_cut() {
    // A 20 x 10 board: a plated via in the clear, an unplated pad hole in the clear, and a via
    // that touches the edge (not cut).
    let mut b = board(
        rect(0.0, 0.0, 20.0, 10.0),
        vec![],
        vec![
            CopperItem::Via {
                protection: Default::default(),
                net: None,
                at: p(5.0, 5.0),
                diameter: 1.0,
                drill: 0.5,
                tented: [None, None],
                mask_expansion: [None, None],
                layers: None,
            },
            hole(10.0, 5.0, 1.0),
            CopperItem::Via {
                protection: Default::default(),
                net: None,
                at: p(0.1, 5.0),
                diameter: 1.0,
                drill: 0.5,
                tented: [None, None],
                mask_expansion: [None, None],
                layers: None,
            },
        ],
    );
    let out = write(&b, "t").unwrap();
    let want = [(p(5.0, 5.0), 0.25, true), (p(10.0, 5.0), 0.5, false)];
    assert_eq!(out.holes.len(), 2);
    for (got, (at, radius, plated)) in out.holes.iter().zip(want) {
        assert_eq!((got.at, got.radius, got.plated), (at, radius, plated));
    }
    // A pad whose drill is marked plated is a plated hole.
    if let Some(CopperItem::Pad { plated, .. }) = b.copper.get_mut(1) {
        *plated = true;
    }
    assert!(write(&b, "t").unwrap().holes.iter().all(|h| h.plated));
}

#[test]
fn too_many_tubes_are_refused() {
    let many = vec![tube(0.0, 0.0, 0.5, 0.4); MAX_TUBES + 1];
    assert!(matches!(
        tubes(&many, 0.0, 1.6, "t"),
        Err(StepError::TooLarge(_))
    ));
}

#[test]
fn arc_ends_sit_on_their_circle_when_the_input_is_one_altium_step_off() {
    // One Altium coordinate step: 1e-4 mil in mm.
    let step = 2.54e-6;
    // A 40 x 20 slot whose line ends are a step off the circles of the half-round ends.
    let outer = Contour {
        segments: vec![
            Segment::Line {
                from: p(10.0, 0.0),
                to: p(30.0, -step),
            },
            Segment::Arc {
                center: p(30.0, 10.0),
                radius: 10.0,
                start_deg: -90.0,
                end_deg: 90.0,
                clockwise: false,
            },
            Segment::Line {
                from: p(30.0 + step, 20.0),
                to: p(10.0, 20.0 + step),
            },
            Segment::Arc {
                center: p(10.0, 10.0),
                radius: 10.0,
                start_deg: 90.0,
                end_deg: 270.0,
                clockwise: false,
            },
        ],
    };
    let edges = contour_edges(&outer).unwrap();
    for e in &edges {
        if let Kind2::Arc { center, radius, .. } = e.kind {
            for v in [e.start, e.end] {
                let off = (distance(center, v) - radius).abs();
                assert!(off < 1e-9, "{off}");
            }
        }
    }
    for i in 0..edges.len() {
        let prev = edges[(i + edges.len() - 1) % edges.len()];
        assert_eq!(prev.end, edges[i].start);
    }
    let out = write(&board(outer, vec![], vec![]), "slot").unwrap();
    check_topology(&out.text);
}

#[test]
fn two_arcs_of_different_circles_meet_on_both_circles() {
    // Two circles of radius 5 centered at (0, 0) and (6, 0) cross at (3, 4). The second is
    // written one Altium step off its place, so the joint cannot be on both as given.
    let step = 2.54e-6;
    let a = 4f64.atan2(3.0).to_degrees();
    let b = 4f64.atan2(-3.0).to_degrees();
    let outer = Contour {
        segments: vec![
            Segment::Arc {
                center: p(0.0, 0.0),
                radius: 5.0,
                start_deg: 90.0,
                end_deg: a,
                clockwise: true,
            },
            Segment::Arc {
                center: p(6.0 + step, 0.0),
                radius: 5.0,
                start_deg: b,
                end_deg: 90.0,
                clockwise: true,
            },
            Segment::Line {
                from: p(6.0, 5.0),
                to: p(0.0, 5.0),
            },
        ],
    };
    let edges = contour_edges(&outer).unwrap();
    for e in &edges {
        if let Kind2::Arc { center, radius, .. } = e.kind {
            for v in [e.start, e.end] {
                let off = (distance(center, v) - radius).abs();
                assert!(off < 1e-9, "{off}");
            }
        }
    }
    for i in 0..edges.len() {
        let prev = edges[(i + edges.len() - 1) % edges.len()];
        assert_eq!(prev.end, edges[i].start);
    }
}

/// A 1.6 mm board with four copper layers: top (index 0, depth 0), two inner ones at depths 0.5
/// and 1.0, and bottom (index 3, depth 1.565), each 0.035 mm thick.
fn four_layer(copper: Vec<CopperItem>) -> Board {
    let layer = |name: &str, side: Option<Side>, depth: f64| Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: Some(StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    let mut b = board(rect(0.0, 0.0, 50.0, 30.0), vec![], copper);
    b.layers = vec![
        layer("F.Cu", Some(Side::Top), 0.0),
        layer("In1.Cu", None, 0.5),
        layer("In2.Cu", None, 1.0),
        layer("B.Cu", Some(Side::Bottom), 1.565),
    ];
    b
}

fn via_on(x: f64, layers: Option<(usize, usize)>) -> CopperItem {
    CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(x, 5.0),
        diameter: 0.8,
        drill: 0.4,
        tented: [None, None],
        mask_expansion: [None, None],
        layers,
    }
}

#[test]
fn overlapping_holes_with_different_depths_report_the_omitted_drill() {
    // Radius 0.2 mm, centers 0.3 mm apart: finite overlap, but different depths.
    // The earlier through drill remains; the top-to-inner blind drill is omitted.
    let b = four_layer(vec![via_on(10.0, None), via_on(10.3, Some((0, 1)))]);
    let out = write(&b, "different-depth-overlap").unwrap();
    assert_eq!(out.holes.len(), 1);
    assert_eq!(out.holes[0].at, p(10.0, 5.0));
    assert_eq!(out.holes[0].span, None);
    assert!(out.merged.is_empty());
    assert_eq!(out.plated_holes_cut(), 1);
    assert_eq!(out.notes.len(), 1);
    assert_eq!(out.notes[0].severity, Severity::Dropped);
    assert_eq!(
        out.notes[0].message,
        "1 drilled hole(s) overlap a hole with a different layer span and were not cut"
    );
    check_topology(&out.text);
}

#[test]
fn a_blind_via_is_a_pocket_open_on_one_face() {
    // Top to In1: a pocket from the top face down to the lower face of In1 (1.6 - 0.535).
    let out = write(&four_layer(vec![via_on(10.0, Some((0, 1)))]), "blind").unwrap();
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert_eq!(out.holes.len(), 1);
    let (low, high) = out.holes[0].span.unwrap();
    assert!(
        (low - 1.065).abs() < 1e-9 && (high - 1.6).abs() < 1e-9,
        "{low} {high}"
    );
    // The top face has the rim as an inner loop; the pocket adds a floor and a wall (2 faces)
    // to the 6 faces of the box.
    assert_eq!(out.stats.openings, 1);
    assert_eq!(out.stats.faces, 6 + 2 + 1);
    check_topology_blind(&out.text, 1);

    // The same from the bottom (In2 to bottom): a pocket open on the bottom face, up to the
    // upper face of In2 (1.6 - 1.0 = 0.6).
    let out = write(&four_layer(vec![via_on(10.0, Some((3, 2)))]), "blind").unwrap();
    let (low, high) = out.holes[0].span.unwrap();
    assert!(
        low.abs() < 1e-9 && (high - 0.6).abs() < 1e-9,
        "{low} {high}"
    );
    assert_eq!(out.stats.openings, 0);
    check_topology_blind(&out.text, 1);
}

#[test]
fn a_buried_via_leaves_the_body_solid_and_keeps_its_span_for_the_plating() {
    // In1 to In2: from the lower face of In2 (1.6 - 1.035 = 0.565) up to the upper face of In1
    // (1.6 - 0.5 = 1.1).
    let out = write(&four_layer(vec![via_on(10.0, Some((1, 2)))]), "buried").unwrap();
    let (low, high) = out.holes[0].span.unwrap();
    assert!(
        (low - 0.565).abs() < 1e-9 && (high - 1.1).abs() < 1e-9,
        "{low} {high}"
    );
    // The body is the plain box: 6 faces, no opening, no void.
    assert_eq!(out.stats.openings, 0);
    assert_eq!(out.stats.faces, 6);
    assert!(!out.text.contains("BREP_WITH_VOIDS"));
    let note = "1 buried via(s) not drilled into the board body; they lie fully inside it";
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Info && n.message == note));
    check_topology(&out.text);
}

#[test]
fn a_span_over_every_layer_or_one_the_board_cannot_place_is_drilled_through() {
    let out = write(&four_layer(vec![via_on(10.0, Some((0, 3)))]), "through").unwrap();
    assert_eq!(out.holes[0].span, None);
    assert_eq!(out.stats.openings, 1);
    assert!(out.notes.is_empty(), "{:?}", out.notes);

    let out = write(&four_layer(vec![via_on(10.0, Some((0, 9)))]), "unknown").unwrap();
    assert_eq!(out.holes[0].span, None);
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains("cannot place")));
    check_topology(&out.text);
}

#[test]
fn tubes_can_cover_only_a_span() {
    let mut t = tube(5.0, 5.0, 0.2, 0.17);
    t.span = Some((1.0, 1.6));
    let out = tubes(&[t], 0.0, 1.6, "plating").unwrap();
    assert!(out.text.contains("1.6") && !out.text.contains("CARTESIAN_POINT('',(5.,5.,0.))"));
    t.span = Some((1.0, 1.0));
    assert!(tubes(&[t], 0.0, 1.6, "plating").is_err());
}

#[test]
fn a_span_that_names_one_layer_twice_is_drilled_through_with_a_warning() {
    let out = write(&four_layer(vec![via_on(10.0, Some((1, 1)))]), "same").unwrap();
    assert_eq!(out.holes[0].span, None);
    assert_eq!(out.stats.openings, 1);
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.starts_with("1 blind or buried")));
}

#[test]
fn only_the_vias_actually_drilled_count_as_unplaced() {
    // One via with an unknown span is drilled; another with one sits on the board edge (x = 0,
    // its ring crosses the edge), is dropped, and so must not be counted.
    let out = write(
        &four_layer(vec![via_on(10.0, Some((0, 9))), via_on(0.0, Some((0, 9)))]),
        "count",
    )
    .unwrap();
    assert_eq!(out.holes.len(), 1);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.starts_with("1 blind or buried via(s)")));
    assert!(out.notes.iter().any(|n| n
        .message
        .starts_with("the drilled hole at (0, 5) was not cut")));
}

/// The (min, max) of the vertices of a STEP file, per axis.
fn vertex_box(text: &str) -> ([f64; 3], [f64; 3]) {
    let all = entities(text);
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for (_, (name, args)) in all.iter().filter(|(_, (n, _))| n == "VERTEX_POINT") {
        let _ = name;
        let point = refs(args)[0];
        let coords: Vec<f64> = all[&point]
            .1
            .split(['(', ')', ','])
            .filter_map(|s| s.parse().ok())
            .collect();
        for k in 0..3 {
            lo[k] = lo[k].min(coords[k]);
            hi[k] = hi[k].max(coords[k]);
        }
    }
    (lo, hi)
}

fn solid_of(outline: Contour, axis: Axis, from: f64, to: f64) -> Solid {
    Solid {
        outline,
        openings: Vec::new(),
        axis,
        from,
        to,
    }
}

#[test]
fn solids_along_each_axis_are_closed_and_end_where_asked() {
    // A box sketched 2 x 3 and extruded 5 along each axis.
    for (axis, lo, hi) in [
        (Axis::Z, [0.0, 0.0, 1.0], [2.0, 3.0, 6.0]),
        // Sketch (y, z) = (s, t), extruded along x.
        (Axis::X, [1.0, 0.0, 0.0], [6.0, 2.0, 3.0]),
        // Sketch (z, x) = (s, t), extruded along y.
        (Axis::Y, [0.0, 1.0, 0.0], [3.0, 6.0, 2.0]),
    ] {
        let out = solids(
            &[solid_of(rect(0.0, 0.0, 2.0, 3.0), axis, 1.0, 6.0)],
            "box",
            "test",
        )
        .unwrap();
        check_topology(&out.text);
        let (found_lo, found_hi) = vertex_box(&out.text);
        assert_eq!((found_lo, found_hi), (lo, hi), "{axis:?}");
    }
}

#[test]
fn solids_gives_one_closed_brep_each_and_cuts_openings() {
    let mut strip = solid_of(rect(0.0, 0.0, 6.0, 2.0), Axis::Z, 0.0, 2.5);
    strip.openings = vec![rect(0.5, 0.5, 1.5, 1.5), rect(3.0, 0.5, 4.0, 1.5)];
    // A gull-wing lead profile, sketched in (z, x) and extruded along y.
    let lead = solid_of(
        polyline(&[
            (0.9, 1.0),
            (0.9, 1.9),
            (0.15, 1.9),
            (0.15, 2.4),
            (0.0, 2.4),
            (0.0, 1.75),
            (0.75, 1.75),
            (0.75, 1.0),
        ]),
        Axis::Y,
        -0.2,
        0.2,
    );
    let out = solids(&[strip, lead], "part", "test").unwrap();
    check_topology(&out.text);
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP").count(), 2);
    assert_eq!(out.stats.openings, 2);
    // 6 side faces + 2 caps, and 4 more sides for each opening; the lead has 8 + 2.
    assert_eq!(out.stats.faces, 6 + 8 + 10);
}

#[test]
fn solids_refuse_what_cannot_be_a_solid() {
    let good = solid_of(rect(0.0, 0.0, 2.0, 3.0), Axis::Z, 0.0, 1.0);
    assert!(solids(&[], "x", "y").is_err());
    let mut flat = good.clone();
    flat.to = 0.0;
    assert!(solids(&[flat], "x", "y").is_err());
    let mut outside = good.clone();
    outside.openings = vec![rect(1.5, 1.0, 3.0, 2.0)];
    assert!(solids(&[outside], "x", "y").is_err());
    let mut bowtie = good.clone();
    bowtie.outline = polyline(&[(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)]);
    assert!(solids(&[bowtie], "x", "y").is_err());
    let mut empty = good;
    empty.outline = Contour::default();
    assert!(solids(&[empty], "x", "y").is_err());
}

#[test]
fn a_sphere_is_one_closed_shell_of_two_hemispheres() {
    // Two vertices (the ends of the equator on the X axis), two edges (the equator as two half
    // circles) and two faces (north and south): V - E + F = 2, and each edge is used once each
    // way. The one spherical surface has the radius we asked for.
    let out = sphere(1.25, "ball").unwrap();
    assert_eq!(
        (out.stats.vertices, out.stats.edges, out.stats.faces),
        (2, 2, 2)
    );
    assert_eq!(out.thickness, 2.5);
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
    assert_eq!(out.text.matches("CLOSED_SHELL(").count(), 1);
    assert_eq!(out.text.matches("ADVANCED_FACE(").count(), 2);
    assert_eq!(out.text.matches("SPHERICAL_SURFACE('',#").count(), 1);
    assert!(out
        .text
        .lines()
        .any(|l| l.contains("SPHERICAL_SURFACE(") && l.ends_with(",1.25);")));
    // The poles are not vertices; the equator's ends are (+r, 0, 0) and (-r, 0, 0).
    assert!(out.text.contains("CARTESIAN_POINT('',(1.25,0.,0.))"));
    assert!(out.text.contains("CARTESIAN_POINT('',(-1.25,0.,0.))"));
    check_topology(&out.text);
}

#[test]
fn a_sphere_refuses_a_radius_that_is_not_a_size() {
    for radius in [
        f64::NAN,
        f64::INFINITY,
        -1.0,
        0.0,
        1e-9,
        MAX_SPHERE_RADIUS * 2.0,
    ] {
        assert!(
            matches!(sphere(radius, "ball"), Err(StepError::Size(_))),
            "{radius}"
        );
    }
    assert!(sphere(MAX_SPHERE_RADIUS, "ball").is_ok());
}

#[test]
fn the_same_sphere_gives_the_same_file() {
    assert_eq!(
        sphere(0.5, "b").unwrap().text,
        sphere(0.5, "b").unwrap().text
    );
}

// ---------------------------------------------------------------------------------------------
// Overlapping holes
// ---------------------------------------------------------------------------------------------

fn plated_hole(x: f64, y: f64, drill: f64) -> CopperItem {
    match hole(x, y, drill) {
        CopperItem::Pad {
            layer,
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole,
            owner,
            tented,
            mask_expansion,
            ..
        } => CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer,
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole,
            plated: true,
            owner,
            tented,
            mask_expansion,
        },
        other => other,
    }
}

/// The signed area of a closed loop of lines and arcs, exactly (Green's theorem): counter-
/// clockwise is positive.
pub(super) fn exact_area(edges: &[Edge2]) -> f64 {
    let mut twice = 0.0;
    for e in edges {
        twice += match e.kind {
            Kind2::Line => e.start.x * e.end.y - e.end.x * e.start.y,
            Kind2::Arc {
                center,
                radius,
                ccw,
            } => {
                let a0 = (e.start.y - center.y).atan2(e.start.x - center.x);
                let delta = if ccw { sweep(e) } else { -sweep(e) };
                let a1 = a0 + delta;
                radius * radius * delta
                    + radius * (center.x * (a1.sin() - a0.sin()) - center.y * (a1.cos() - a0.cos()))
            }
        };
    }
    twice / 2.0
}

fn two_circles() -> Vec<(Point, f64)> {
    vec![(p(24.6, 15.0), 0.5), (p(25.4, 15.0), 0.5)]
}

#[test]
fn two_overlapping_holes_are_cut_as_one_opening() {
    // Two 1.000 holes (radius 0.5) at x = 24.6 and 25.4, y = 15: centers 0.8 apart. The circles
    // cross where x = 25.0 (half way) and (y - 15)^2 = 0.5^2 - 0.4^2 = 0.09: at (25.0, 15.3) and
    // (25.0, 14.7).
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![hole(24.6, 15.0, 1.0), hole(25.4, 15.0, 1.0)],
    );
    let out = write(&b, "overlapping-holes").unwrap();
    assert_eq!(out.stats.openings, 1);
    assert!(out.holes.is_empty());
    assert_eq!(out.merged.len(), 1);
    assert_eq!(out.merged[0].circles, two_circles());
    assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
    assert_eq!(out.notes[0].severity, Severity::Info);
    assert_eq!(
        out.notes[0].message,
        "2 overlapping drilled hole(s) were cut as 1 merged opening(s)"
    );
    // Each circle keeps the arc outside the other: 2 pi - 2 acos(0.4 / 0.5) = 4.996 rad, past a
    // half circle, so two edges each: four cylinder faces.
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 4);
    check_topology(&out.text);

    let pieces = union_outline(&two_circles()).unwrap();
    assert_eq!(pieces.len(), 4);
    let corners: Vec<Point> = pieces.iter().map(|(e, _)| e.start).collect();
    for want in [p(25.0, 15.3), p(25.0, 14.7)] {
        assert!(
            corners.iter().any(|c| distance(*c, want) < 1e-9),
            "{want:?} in {corners:?}"
        );
    }
    // The union's area is two disks less their lens: the lens is
    // 2 r^2 acos(d / 2r) - (d / 2) sqrt(4 r^2 - d^2) = 0.5 * acos(0.8) - 0.4 * 0.6 = 0.0817505545,
    // and 2 pi 0.25 = 1.5707963268, so 1.4890457723 mm2.
    let outline: Vec<Edge2> = pieces.iter().map(|(e, _)| *e).collect();
    assert!((exact_area(&outline) - 1.489_045_772_3).abs() < 1e-9);
}

#[test]
fn the_plating_of_a_merged_opening_is_one_closed_tube() {
    let wall = 0.025;
    let pieces = union_outline(&two_circles()).unwrap();
    let inner = inset_outline(&pieces, &two_circles(), wall).unwrap();
    // The band is each wall arc's annular sector, theta t (r - t / 2) with theta = 2 pi - 2
    // acos(0.8) = 4.9961832 rad, plus a sector of radius t at each of the two corners, over the
    // angle between the normals there, 2 atan(0.4 / 0.3) = 1.8545904 rad: half of it times t^2.
    // 2 * 4.9961832 * 0.025 * 0.4875 + 2 * 0.5 * 1.8545904 * 0.025^2 = 0.1217818 + 0.0011591.
    let theta = 2.0 * PI - 2.0 * 0.8f64.acos();
    let phi = 2.0 * (0.4f64 / 0.3).atan();
    let band = 2.0 * theta * wall * (0.5 - wall / 2.0) + phi * wall * wall;
    assert!((band - 0.122_941).abs() < 1e-6, "{band}");
    let outer: Vec<Edge2> = pieces.iter().map(|(e, _)| *e).collect();
    let ring = exact_area(&outer) - exact_area(&inner);
    assert!((ring - band).abs() < 1e-9, "{ring} against {band}");
    // Every vertex of the inner wall is the wall's thickness from the outer one.
    for e in &inner {
        let near = outer
            .iter()
            .map(|o| distance_to_edge(o, e.start))
            .fold(f64::MAX, f64::min);
        assert!((near - wall).abs() < 1e-9, "{near}");
    }
    let union = UnionTube {
        outline: None,
        islands: vec![],
        circles: two_circles(),
        wall,
        span: None,
    };
    let out = tubes_and_unions(&[], std::slice::from_ref(&union), 0.0, 1.6, "plating").unwrap();
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
    // Four outer and four inner arcs, and two bends.
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 10);
    check_topology(&out.text);
    // The span of a blind hole, and a lining that does not fit, as for round tubes.
    let blind = UnionTube {
        span: Some((0.0, 0.8)),
        ..union.clone()
    };
    assert!(tubes_and_unions(&[], &[blind], 0.0, 1.6, "t").is_ok());
    for bad in [
        UnionTube {
            wall: 0.5,
            ..union.clone()
        },
        UnionTube {
            wall: f64::NAN,
            ..union.clone()
        },
        UnionTube {
            outline: None,
            islands: vec![],
            circles: vec![(p(0.0, 0.0), 0.5), (p(5.0, 0.0), 0.5)],
            ..union
        },
    ] {
        assert!(matches!(
            tubes_and_unions(&[], &[bad], 0.0, 1.6, "t"),
            Err(StepError::Size(_))
        ));
    }
}

#[test]
fn three_holes_in_a_chain_are_one_opening() {
    // Holes of radius 0.5 at x = 24.6, 25.4 and 26.2: neighbors 0.8 apart overlap, the outer two
    // (1.6 apart) do not. Area: three disks (3 pi / 4 = 2.3561944902) less two lenses of
    // 0.0817505545 each (they lie at x 24.9 to 25.1 and 25.7 to 25.9: apart): 2.1926933812.
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![
            hole(26.2, 15.0, 1.0),
            hole(24.6, 15.0, 1.0),
            hole(25.4, 15.0, 1.0),
        ],
    );
    let out = write(&b, "chain").unwrap();
    assert_eq!(out.stats.openings, 1);
    assert_eq!(out.merged.len(), 1);
    assert_eq!(out.merged[0].circles.len(), 3);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "3 overlapping drilled hole(s) were cut as 1 merged opening(s)"));
    check_topology(&out.text);
    let circles: Vec<(Point, f64)> = out.merged[0].circles.clone();
    let pieces = union_outline(&circles).unwrap();
    // The end circles one arc each, the middle one a top and a bottom arc (each under a half
    // circle), the left and right ones past it (split in two).
    assert_eq!(pieces.len(), 6);
    let outline: Vec<Edge2> = pieces.iter().map(|(e, _)| *e).collect();
    assert!((exact_area(&outline) - 2.192_693_381_2).abs() < 1e-9);
    let union = UnionTube {
        outline: None,
        islands: vec![],
        circles,
        wall: 0.025,
        span: None,
    };
    let tube = tubes_and_unions(&[], &[union], 0.0, 1.6, "plating").unwrap();
    check_topology(&tube.text);
}

#[test]
fn a_hole_wholly_inside_another_is_redundant() {
    // A hole of radius 0.2 whose center is 0.2 from that of a hole of radius 1: it reaches 0.4
    // out of the other's 1.
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![hole(25.2, 15.0, 0.4), hole(25.0, 15.0, 2.0)],
    );
    let out = write(&b, "inside").unwrap();
    assert_eq!(out.stats.openings, 1);
    assert!(out.merged.is_empty());
    assert_eq!(out.holes.len(), 1);
    assert_eq!((out.holes[0].radius, out.holes[0].also), (1.0, 1));
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 2);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "2 overlapping drilled hole(s) were cut as 1 merged opening(s)"));
    check_topology(&out.text);
    // The same hole twice leaves one.
    let twice = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![hole(25.0, 15.0, 1.0), hole(25.0, 15.0, 1.0)],
    );
    let out = write(&twice, "twice").unwrap();
    assert_eq!((out.holes.len(), out.holes[0].also), (1, 1));
    check_topology(&out.text);
}

#[test]
fn holes_touching_at_a_point_keep_separated_loops() {
    // Radius 0.5 at 24.5 and 25.5: 1.0 apart, tangent at (25, 15). Two openings meeting at a
    // point has a pinched boundary. We separate the loops and report the adjustment.
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![hole(24.5, 15.0, 1.0), hole(25.5, 15.0, 1.0)],
    );
    let out = write(&b, "tangent").unwrap();
    export_step("round-point-board", &out.text);
    assert_eq!(out.stats.openings, 2);
    assert!(out.merged.is_empty());
    assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
    assert_eq!(out.notes[0].severity, Severity::Warning);
    assert_eq!(
        out.notes[0].message,
        "1 drilled hole(s) meet another at a point; we inset the later hole wall by up to 0.0001 mm to keep separate manifold boundaries"
    );
    check_topology(&out.text);
    // A hair apart (1.001 between centers) they are two clean openings.
    let apart = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![hole(24.5, 15.0, 1.0), hole(25.501, 15.0, 1.0)],
    );
    let out = write(&apart, "apart").unwrap();
    assert_eq!(out.stats.openings, 2);
    assert!(out.notes.is_empty(), "{:?}", out.notes);
}

#[test]
fn mixed_plating_lines_the_entire_merged_boundary_with_a_warning() {
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![plated_hole(24.6, 15.0, 1.0), hole(25.4, 15.0, 1.0)],
    );
    let out = write(&b, "mixed plating").unwrap();
    assert_eq!(out.stats.openings, 1);
    assert_eq!(out.merged.len(), 1);
    assert_eq!(out.plated_holes_cut(), 1);
    assert!(out.merged[0].plated);
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains("plated and unplated")));
    assert!(out.notes.iter().all(|n| n.severity != Severity::Dropped));
    // Spans are compared the same way.
    let drill = |plated, span| Drill {
        at: p(0.0, 0.0),
        radius: 0.5,
        shape: None,
        plated,
        span,
        unplaced: false,
    };
    assert!(same_kind(drill(true, None), drill(true, None)));
    assert!(same_kind(
        drill(true, Some((0.0, 0.8))),
        drill(true, Some((0.0, 0.8)))
    ));
    assert!(!same_kind(drill(true, None), drill(true, Some((0.0, 0.8)))));
    assert!(!same_kind(
        drill(true, Some((0.0, 0.8))),
        drill(true, Some((0.8, 1.6)))
    ));
    assert!(same_kind(drill(true, None), drill(false, None)));
}

#[test]
fn a_group_too_large_or_tangled_to_merge_reports_dropped_holes() {
    // 70 holes of radius 0.5, 0.8 apart in a row: each overlaps the next, one group of 70, past
    // the bound of 64. Hole 0 is kept, 1 overlaps it and is not, 2 is clear of 0, and so on.
    let row: Vec<CopperItem> = (0..70)
        .map(|i| hole(5.0 + 0.8 * f64::from(i), 15.0, 1.0))
        .collect();
    let b = board(rect(0.0, 0.0, 100.0, 30.0), vec![], row);
    let out = write(&b, "row").unwrap();
    assert!(out.merged.is_empty());
    assert_eq!(out.holes.len(), 35);
    assert_eq!(out.stats.openings, 35);
    let warning = out
        .notes
        .iter()
        .find(|n| n.severity == Severity::Dropped)
        .unwrap();
    assert!(
        warning
            .message
            .starts_with("35 drilled hole(s) in groups of overlapping holes"),
        "{}",
        warning.message
    );
    check_topology(&out.text);

    // Three circles of radius 0.5 round a triangle of side 0.9 leave an island of material in the
    // middle (its circumradius 0.5196 is more than 0.5): the union has two loops, so no outline.
    let side = 0.9;
    let height = side * 3f64.sqrt() / 2.0;
    let triangle = vec![
        (p(0.0, 0.0), 0.5),
        (p(side, 0.0), 0.5),
        (p(side / 2.0, height), 0.5),
    ];
    assert!(union_outline(&triangle).is_none());
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        triangle
            .iter()
            .map(|(c, _)| hole(20.0 + c.x, 15.0 + c.y, 1.0))
            .collect(),
    );
    let out = write(&b, "island").unwrap();
    assert_eq!((out.holes.len(), out.merged.len()), (0, 1));
    assert_eq!(out.merged[0].islands.len(), 1);
    assert!(out.notes.iter().all(|n| n.severity == Severity::Info));
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    export_step("round-island-board", &out.text);
    // Three radius-0.5 circles, less three pair lenses; no triple overlap.
    let lens = 0.5 * side.acos() - 0.5 * side * (1.0 - side * side).sqrt();
    let loops = union::boundaries(
        &triangle
            .iter()
            .map(|&(at, radius)| Drill {
                at,
                radius,
                shape: None,
                plated: false,
                span: None,
                unplaced: false,
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(
        (loops.iter().map(|e| exact_area(e)).sum::<f64>() - (3.0 * PI / 4.0 - 3.0 * lens)).abs()
            < 1e-9
    );
    check_topology(&out.text);
    // Circles that barely cross (their crossings 0.0063 apart) leave a neck too thin for any
    // lining: no outline either.
    assert!(union_outline(&[(p(0.0, 0.0), 0.5), (p(0.999_99, 0.0), 0.5)]).is_none());
    assert!(union_outline(&[(p(0.0, 0.0), 0.5)]).is_none());
}

#[test]
fn hostile_dense_and_chained_drills_have_bounded_work() {
    for spacing in [0.0, 0.8] {
        let holes = (0..5000)
            .map(|i| hole(5.0 + f64::from(i) * spacing, 15.0, 1.0))
            .collect();
        let b = board(rect(0.0, 0.0, 4010.0, 30.0), vec![], holes);
        let start = std::time::Instant::now();
        let out = write(&b, "bounded").unwrap();
        // A generous wall-clock limit: debug builds on the slowest CI runner took over 10 s.
        // The counts below are the exact check that the work stays bounded.
        assert!(start.elapsed() < std::time::Duration::from_secs(60));
        assert!(out.holes.len() <= MAX_MERGED_HOLES);
        assert!(out.notes.iter().any(|n| n.severity == Severity::Dropped));
        assert_eq!(out.holes.len(), if spacing == 0.0 { 1 } else { 64 });
    }
}

#[test]
fn merged_group_limit_includes_64_but_excludes_65() {
    for count in [64, 65] {
        let holes = (0..count)
            .map(|i| hole(5.0 + 0.8 * f64::from(i), 15.0, 1.0))
            .collect();
        let b = board(rect(0.0, 0.0, 100.0, 30.0), vec![], holes);
        let out = write(&b, "cap").unwrap();
        if count == 64 {
            assert_eq!(out.merged.len(), 1);
            assert_eq!(out.merged[0].circles.len(), 64);
            assert!(out.notes.iter().all(|n| n.severity == Severity::Info));
        } else {
            assert!(out.merged.is_empty());
            assert_eq!(out.holes.len(), 33);
            assert!(out.notes.iter().any(|n| n.severity == Severity::Dropped));
        }
    }
}

#[test]
fn holes_half_a_micrometer_apart_share_one_round_opening() {
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![
            plated_hole(25.0, 15.0, 1.0),
            plated_hole(25.0005, 15.0, 1.0),
        ],
    );
    let out = write(&b, "near-duplicate").unwrap();
    assert!(out.merged.is_empty());
    assert_eq!(out.holes.len(), 1);
    assert_eq!(out.holes[0].also, 1);
    assert_eq!(out.plated_holes_cut(), 2);
    assert_eq!(out.notes[0].severity, Severity::Info);
    check_topology(&out.text);
}

#[test]
fn contained_and_merged_via_notes_count_drills_instead_of_openings() {
    for spacing in [0.0, 0.3] {
        let unknown = four_layer(vec![
            via_on(10.0, Some((0, 99))),
            via_on(10.0 + spacing, Some((0, 99))),
        ]);
        let out = write(&unknown, "unplaced").unwrap();
        assert!(out
            .notes
            .iter()
            .any(|n| n.message.starts_with("2 blind or buried via(s)")));
        let buried = four_layer(vec![
            via_on(10.0, Some((1, 2))),
            via_on(10.0 + spacing, Some((1, 2))),
        ]);
        let out = write(&buried, "buried").unwrap();
        assert!(out
            .notes
            .iter()
            .any(|n| n.message.starts_with("2 buried via(s)")));
    }
}

#[test]
fn unequal_drills_form_a_closed_union_with_clockwise_hole_loops() {
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![plated_hole(24.6, 15.0, 1.2), plated_hole(25.4, 15.0, 1.0)],
    );
    let out = write(&b, "unequal").unwrap();
    assert_eq!(out.merged.len(), 1);
    let mut notes = Vec::new();
    let profile = profile(&b, 1.6, &mut notes).unwrap();
    assert!(profile.openings.iter().all(|e| exact_area(e) < 0.0));
    let tube = UnionTube {
        outline: None,
        islands: vec![],
        circles: out.merged[0].circles.clone(),
        wall: 0.025,
        span: None,
    };
    let plating = tubes_and_unions(&[], &[tube], 0.0, 1.6, "unequal").unwrap();
    check_topology(&out.text);
    check_topology(&plating.text);
}

#[test]
fn three_circles_through_one_point_are_cut_as_one_exact_opening() {
    // Three unit circles through (0, 0), centered 120 degrees apart. The origin
    // is inside their union; only the three other pairwise crossings are on its
    // boundary. The general union routine handles what the circle-only one declines.
    let height = 3f64.sqrt() / 2.0;
    let circles = [
        (p(1.0, 0.0), 1.0),
        (p(-0.5, height), 1.0),
        (p(-0.5, -height), 1.0),
    ];
    assert!(union_outline(&circles).is_none());
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        circles
            .iter()
            .map(|(c, r)| hole(25.0 + c.x, 15.0 + c.y, 2.0 * r))
            .collect(),
    );
    let out = write(&b, "triple").unwrap();
    assert!(out.holes.is_empty());
    assert_eq!(out.merged.len(), 1);
    assert_eq!(out.merged[0].circles.len(), 3);
    assert_eq!(out.merged[0].also, 0);
    assert!(out.merged[0].outline.is_some());
    assert!(out.merged[0].islands.is_empty());
    assert_eq!(out.stats.openings, 1);
    assert!(out.notes.iter().all(|n| n.severity == Severity::Info));

    let mut notes = Vec::new();
    let profile = profile(&b, 1.6, &mut notes).unwrap();
    assert_eq!(profile.openings.len(), 1);
    assert!(profile.islands.is_empty());
    // Centers are sqrt(3) apart. Each pair overlaps by pi/3 - sqrt(3)/2;
    // the triple intersection is just the origin, with zero area. Subtracting
    // the three lenses from 3*pi gives 2*pi + 3*sqrt(3)/2 square millimeters.
    let expected_area = 2.0 * PI + 3.0 * height;
    assert!((exact_area(&profile.openings[0]) + expected_area).abs() < 1e-9);
    check_topology(&out.text);
}

#[test]
fn merged_blind_drills_keep_their_plating_height_after_write() {
    let b = four_layer(vec![via_on(10.0, Some((0, 1))), via_on(10.3, Some((0, 1)))]);
    let out = write(&b, "blind-union").unwrap();
    assert_eq!(out.merged.len(), 1);
    assert_eq!(out.merged[0].span, Some((1.065, 1.6)));
    check_topology_blind(&out.text, 1);
    let mut notes = Vec::new();
    let profile = profile(&b, 1.6, &mut notes).unwrap();
    assert!(profile.pockets.iter().all(|p| exact_area(&p.edges) < 0.0));
    let tube = UnionTube {
        outline: None,
        islands: vec![],
        circles: out.merged[0].circles.clone(),
        wall: 0.025,
        span: out.merged[0].span,
    };
    let plating = tubes_and_unions(&[], &[tube], 0.0, 1.6, "blind").unwrap();
    let all = entities(&plating.text);
    let heights: Vec<f64> = all
        .values()
        .filter(|(name, _)| name == "VERTEX_POINT")
        .map(|(_, args)| {
            let point = &all[&refs(args)[0]].1;
            point
                .trim_end_matches(')')
                .rsplit(',')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    assert!((heights.iter().copied().fold(f64::INFINITY, f64::min) - 1.065).abs() < 1e-9);
    assert!((heights.iter().copied().fold(f64::NEG_INFINITY, f64::max) - 1.6).abs() < 1e-9);
    check_topology(&plating.text);
}

#[test]
fn bounded_hole_filter_preserves_step_bytes_and_notes() {
    // We compare complete STEP output with an independent all-pairs filter. Columns, negative
    // coordinates, duplicate and overlapping drills, mixed radii, and cutouts exercise the bounded filter.
    let mut copper = Vec::new();
    for i in 0..1600 {
        let x = -35.0 + f64::from(i % 40) * 1.7;
        let y = -35.0 + f64::from(i / 40) * 1.7;
        copper.push(hole(x, y, if i % 31 == 0 { 2.0 } else { 0.3 }));
        if i % 47 == 0 {
            copper.push(hole(x + 0.1, y, 0.3));
        }
    }
    copper.push(hole(-38.0, -38.0, 0.3));
    copper.push(hole(-37.7 - TOLERANCE, -38.0, 0.3));
    let b = board(
        rect(-40.0, -40.0, 40.0, 40.0),
        vec![rect(-5.0, -5.0, 5.0, 5.0)],
        copper,
    );
    let actual = write(&b, "comparison").unwrap();
    let mut notes = Vec::new();
    let reference = profile_with_filter(&b, 1.6, &mut notes, |hole, kept| {
        let mut touching = false;
        let mut mixed = false;
        for &k in kept {
            match relation(k, hole) {
                Relation::Clear => {}
                Relation::Touching => touching = true,
                Relation::Overlapping => mixed |= !same_kind(k, hole),
            }
        }
        (touching, mixed)
    })
    .unwrap();
    let mut stats = Stats {
        openings: reference.openings.len(),
        ..Stats::default()
    };
    let text = solid(
        reference.outer,
        reference.openings,
        reference.pockets,
        (0.0, 1.6),
        "comparison",
        "Board substrate",
        &mut stats,
    );
    assert_eq!(actual.text, text);
    assert_eq!(actual.notes, notes);
    assert_eq!(actual.holes, reference.holes);
    assert_eq!(actual.merged, reference.merged);
    assert_eq!(actual.stats, stats);
}

#[test]
fn spatial_filter_keeps_disjoint_columns() {
    let b = board(
        rect(0.0, 0.0, 10.0, 202.0),
        vec![],
        (0..100)
            .map(|i| hole(5.0, 1.0 + f64::from(i) * 2.0, 0.3))
            .collect(),
    );
    let step = write(&b, "column").unwrap();
    assert_eq!(step.holes.len(), 100);
    assert!(step.notes.is_empty());
}

#[test]
fn spatial_merge_finds_overlap_beyond_64_disjoint_neighbors() {
    let mut copper: Vec<_> = (0..100)
        .map(|i| hole(5.0, 1.0 + f64::from(i), 0.3))
        .collect();
    copper.push(hole(5.0, 1.1, 0.3));
    let b = board(rect(0.0, 0.0, 10.0, 102.0), vec![], copper);
    let step = write(&b, "overlap").unwrap();
    assert_eq!(step.holes.len(), 99);
    assert_eq!(step.merged.len(), 1);
    assert!(step
        .notes
        .iter()
        .all(|note| note.severity == Severity::Info));
}

#[test]
fn dense_grid_cuts_all_3000_vias() {
    // Original synthetic geometry, released under CC0 1.0.
    // We use 60 by 50 through vias, 1 mm pitch, and 0.3 mm drills.
    let copper = (0..3000)
        .map(|i| CopperItem::Via {
            net: None,
            at: p(1.0 + f64::from(i % 60), 1.0 + f64::from(i / 60)),
            diameter: 0.6,
            drill: 0.3,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: None,
            protection: Default::default(),
        })
        .collect();
    let b = board(rect(0.0, 0.0, 61.0, 51.0), vec![], copper);
    let step = write(&b, "grid").unwrap();
    assert_eq!(step.holes.len(), 3000);
    assert_eq!(step.plated_holes_cut(), 3000);
    // Each round hole is two half cylinders.
    assert_eq!(step.text.matches("CYLINDRICAL_SURFACE(").count(), 6000);
    assert!(step.notes.is_empty());
}

// ---------------------------------------------------------------------------------------------
// Square and slot holes
// ---------------------------------------------------------------------------------------------

/// A plated pad at (x, y) turned `turn`, with the given hole.
fn shaped(x: f64, y: f64, turn: f64, hole: board_model::Hole) -> CopperItem {
    CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(x, y),
        shape: PadShape::Round,
        size_x: 3.0,
        size_y: 3.0,
        rotation_deg: turn,
        hole: Some(hole),
        plated: true,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    }
}

/// A slot 0.8 wide and 2.2 long, along the hole's own x axis, turned `turn`.
fn slot(turn: f64) -> board_model::Hole {
    board_model::Hole::Slot {
        width: 0.8,
        length: 2.2,
        rotation_deg: turn,
    }
}

fn square(turn: f64) -> board_model::Hole {
    board_model::Hole::Square {
        side: 1.0,
        rotation_deg: turn,
    }
}

/// Every vertex of a STEP file, (x, y, z).
fn vertices(text: &str) -> Vec<[f64; 3]> {
    let all = entities(text);
    all.values()
        .filter(|(n, _)| n == "VERTEX_POINT")
        .map(|(_, args)| {
            let point = refs(args)[0];
            let c: Vec<f64> = all[&point]
                .1
                .split(['(', ')', ','])
                .filter_map(|s| s.parse().ok())
                .collect();
            [c[0], c[1], c[2]]
        })
        .collect()
}

fn has_vertex(text: &str, x: f64, y: f64) -> bool {
    vertices(text)
        .iter()
        .any(|v| (v[0] - x).abs() < 1e-6 && (v[1] - y).abs() < 1e-6)
}

#[test]
fn a_slot_and_a_square_hole_are_cut_with_their_own_outline() {
    // The slot lies along the hole's x, turned 30 in a pad turned 60: along y on the board, its
    // straight sides at x 9.6 and 10.4 from y 14.3 to 15.7 and its half circles about (10, 15.7)
    // and (10, 14.3). The square has side 1, turned 45 by its pad: corners 0.7071 from (20, 15)
    // on the axes.
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![
            shaped(10.0, 15.0, 60.0, slot(30.0)),
            shaped(20.0, 15.0, 45.0, square(0.0)),
        ],
    );
    let out = write(&b, "shaped-holes").unwrap();
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert_eq!(out.stats.openings, 2);
    assert_eq!(out.holes.len(), 2);
    let slot_cut = out.holes.iter().find(|h| h.at.x < 15.0).unwrap();
    let Some(board_model::Hole::Slot {
        width,
        length,
        rotation_deg,
    }) = slot_cut.shape
    else {
        panic!("{slot_cut:?}");
    };
    assert!((width - 0.8).abs() < 1e-9 && (length - 2.2).abs() < 1e-9);
    assert!((rotation_deg - 90.0).abs() < 1e-9 && (slot_cut.radius - 1.1).abs() < 1e-9);
    assert!(slot_cut.plated);
    // The slot's two half circles are the only cylinders; its sides and the square's are planes,
    // with the box's six.
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 2);
    assert_eq!(out.text.matches("PLANE(").count(), 6 + 2 + 4);
    for (x, y) in [(10.4, 14.3), (10.4, 15.7), (9.6, 15.7), (9.6, 14.3)] {
        assert!(has_vertex(&out.text, x, y), "no slot corner ({x}, {y})");
    }
    let h = std::f64::consts::FRAC_1_SQRT_2;
    for (x, y) in [
        (20.0, 15.0 - h),
        (20.0 + h, 15.0),
        (20.0, 15.0 + h),
        (20.0 - h, 15.0),
    ] {
        assert!(has_vertex(&out.text, x, y), "no square corner ({x}, {y})");
    }
    check_topology(&out.text);
    // A polygon pad's hole turns by its own turn only.
    let polygon = CopperItem::PolygonPad {
        number: None,
        net: None,
        inner: Vec::new(),
        layer: 0,
        at: p(10.0, 15.0),
        shapes: vec![rect(8.0, 13.0, 12.0, 17.0)],
        bottom: None,
        hole: Some(slot(90.0)),
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let out = write(
        &board(rect(0.0, 0.0, 50.0, 30.0), vec![], vec![polygon]),
        "p",
    )
    .unwrap();
    assert!(has_vertex(&out.text, 10.4, 14.3) && has_vertex(&out.text, 9.6, 15.7));
    assert!(!out.holes[0].plated);
}

#[test]
fn a_slot_is_kept_clear_of_the_edge_and_cutouts_by_its_own_outline() {
    // Along x at y 1: its bounding circle (radius 1.1) crosses the edge y = 0, but its sides are
    // 0.6 from it, so it is cut. At y 0.3 it crosses the edge and is not. The same for a square
    // cutout (38, 10) to (44, 14): a slot at (40, 15.0) along x is 0.6 above it and cut, one at
    // (42.5, 13.9) reaches into it.
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![rect(38.0, 10.0, 44.0, 14.0)],
        vec![
            shaped(5.0, 1.0, 0.0, slot(0.0)),
            shaped(15.0, 0.3, 0.0, slot(0.0)),
            shaped(40.0, 15.0, 0.0, slot(0.0)),
            shaped(42.5, 13.9, 0.0, slot(0.0)),
        ],
    );
    let out = write(&b, "slot-edges").unwrap();
    let cut: Vec<(f64, f64)> = out.holes.iter().map(|h| (h.at.x, h.at.y)).collect();
    assert_eq!(cut.len(), 2, "{cut:?}");
    for want in [(5.0, 1.0), (40.0, 15.0)] {
        assert!(cut.contains(&want), "{cut:?}");
    }
    let messages: Vec<&str> = out.notes.iter().map(|n| n.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the drilled hole at (15, 0.3) was not cut: square and slotted edge drills are not supported",
            "1 drilled hole(s) touch or fall inside a cutout and were not cut",
        ]
    );
    check_topology(&out.text);
}

#[test]
fn holes_beside_the_board_have_one_note() {
    // Twenty holes in a row 10 mm above the board, one slot across the edge, and one hole inside.
    let mut copper: Vec<CopperItem> = (0..20)
        .map(|i| hole(f64::from(i) * 2.0, 40.0, 1.0))
        .collect();
    copper.push(shaped(15.0, 0.3, 0.0, slot(0.0)));
    copper.push(hole(25.0, 15.0, 1.0));
    let cutouts = vec![rect(60.0, 0.0, 61.0, 1.0), rect(60.0, 5.0, 61.0, 6.0)];
    let out = write(
        &board(rect(0.0, 0.0, 50.0, 30.0), cutouts, copper),
        "beside",
    )
    .unwrap();
    assert_eq!(out.holes.len(), 1);
    let messages: Vec<&str> = out.notes.iter().map(|n| n.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "2 cutouts lie outside the board and were not cut",
            "the drilled hole at (15, 0.3) was not cut: square and slotted edge drills are not supported",
            "20 drilled hole(s) lie wholly outside the board, between (0, 40) and (38, 40), and were not cut",
        ]
    );
}

#[test]
fn each_board_of_a_file_is_a_solid_with_its_own_holes() {
    // A 50 by 30 board with a cutout, and a 20 by 10 one beside it with a cutout of its own. The
    // second board's hole at x 60 runs across its edge, and the one at x 57 lies between the two.
    let mut b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![rect(5.0, 5.0, 10.0, 10.0)],
        vec![
            hole(20.0, 20.0, 1.0),
            hole(70.0, 5.0, 1.0),
            hole(60.0, 5.0, 1.0),
            hole(57.0, 5.0, 1.0),
        ],
    );
    let alone = write(&b, "pair").unwrap();
    assert_eq!(alone.text.matches("MANIFOLD_SOLID_BREP").count(), 1);
    b.more_outlines = vec![Outline {
        outer: rect(60.0, 0.0, 80.0, 10.0),
        cutouts: vec![rect(74.0, 4.0, 76.0, 6.0)],
    }];
    let out = write(&b, "pair").unwrap();
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP").count(), 2);
    assert!(out.text.contains("'pair 2'"));
    let cut: Vec<f64> = out.holes.iter().map(|h| h.at.x).collect();
    assert_eq!(cut, [20.0, 70.0]);
    assert_eq!(out.edge_holes.len(), 1);
    let messages: Vec<&str> = out.notes.iter().map(|n| n.message.as_str()).collect();
    assert!(
        messages
            .iter()
            .all(|m| m.starts_with("board 2 of the file: ")),
        "{messages:?}"
    );
    check_topology(&out.text);

    // A further board that encloses nothing costs only itself.
    b.more_outlines[0].outer = rect(60.0, 0.0, 80.0, 0.0);
    b.more_outlines[0].cutouts.clear();
    let out = write(&b, "pair").unwrap();
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP").count(), 1);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.starts_with("board 2 of the file has no solid")));
}

#[test]
fn overlapping_slots_and_squares_are_cut_as_exact_unions() {
    // The formerly omitted slot/round pair and square pair each add one opening.
    // The isolated slot and round hole stay separate, as does the existing round union.
    let round = |x: f64, y: f64, d: f64| {
        let mut h = hole(x, y, d);
        if let CopperItem::Pad { plated, .. } = &mut h {
            *plated = true;
        }
        h
    };
    let b = board(
        rect(0.0, 0.0, 50.0, 30.0),
        vec![],
        vec![
            shaped(10.0, 15.0, 0.0, slot(0.0)),
            round(11.0, 15.0, 0.6),
            shaped(20.0, 15.0, 0.0, slot(0.0)),
            round(20.0, 15.8, 0.6),
            shaped(30.0, 15.0, 0.0, square(0.0)),
            shaped(30.8, 15.0, 0.0, square(0.0)),
            round(40.0, 15.0, 1.0),
            round(40.8, 15.0, 1.0),
        ],
    );
    let out = write(&b, "slot-overlaps").unwrap();
    let cut: Vec<(f64, f64, bool)> = out
        .holes
        .iter()
        .map(|h| (h.at.x, h.at.y, h.shape.is_some()))
        .collect();
    assert_eq!(cut.len(), 2, "{cut:?}");
    assert!(cut.contains(&(20.0, 15.0, true)));
    assert!(cut.contains(&(20.0, 15.8, false)));
    assert_eq!(out.merged.len(), 3);
    assert!(out.notes.iter().all(|n| n.severity == Severity::Info));
    assert_eq!(out.plated_holes_cut(), 8);
    for (index, merged) in out.merged.iter().enumerate() {
        let tube = UnionTube {
            outline: merged.outline.clone(),
            islands: merged.islands.clone(),
            circles: merged.circles.clone(),
            wall: 0.025,
            span: None,
        };
        let lining = tubes_and_unions(&[], &[tube], 0.0, 1.6, "lining").unwrap();
        export_step(&format!("mixed-union-lining-{index}"), &lining.text);
        check_topology(&lining.text);
    }
    check_topology(&out.text);
}

/// The slot's lining: 0.8 x 2.2 outside and 0.75 x 2.15 inside (0.025 of plating), 1.6 high. Its
/// volume by hand: the two straight walls, 2 x 1.4 long, 0.025 thick, and the two half-circle
/// walls, one ring of radii 0.4 and 0.375: (2 * 1.4 * 0.025 + pi (0.4^2 - 0.375^2)) * 1.6 =
/// (0.07 + 0.0608684) * 1.6 = 0.2093894 mm3. The square's: (1 - 0.95^2) * 1.6 = 0.156 mm3.
#[test]
fn the_lining_of_a_slot_or_square_follows_its_outline() {
    let wall = 0.025;
    let lining = |at: Point, shape: board_model::Hole| Tube {
        at,
        outer_radius: shape.bounding_diameter() / 2.0,
        inner_radius: shape.bounding_diameter() / 2.0 - wall,
        span: None,
        shape: Some(shape),
    };
    let volume = |t: &Tube| {
        let (outer, inner) = tube_walls(t).unwrap();
        (exact_area(&outer) - exact_area(&inner)) * 1.6
    };
    let s = lining(p(10.0, 15.0), slot(30.0));
    let want = (2.0 * 1.4 * 0.025 + PI * (0.4f64.powi(2) - 0.375f64.powi(2))) * 1.6;
    assert!((want - 0.209_389_4).abs() < 1e-7, "{want}");
    assert!((volume(&s) - want).abs() < 1e-9, "{}", volume(&s));
    let q = lining(p(20.0, 15.0), square(45.0));
    assert!((volume(&q) - 0.156).abs() < 1e-9, "{}", volume(&q));
    // Every point of the inner wall is the plating's thickness in from the outer one.
    let (outer, inner) = tube_walls(&s).unwrap();
    for e in &inner {
        let near = outer
            .iter()
            .map(|o| distance_to_edge(o, e.start))
            .fold(f64::MAX, f64::min);
        assert!((near - wall).abs() < 1e-9, "{near}");
    }
    let out = tubes(&[s, q, tube(30.0, 15.0, 0.5, 0.475)], 0.0, 1.6, "plating").unwrap();
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP(").count(), 3);
    // Two half circles outside and two inside for the slot, two of each for the round tube.
    assert_eq!(out.text.matches("CYLINDRICAL_SURFACE(").count(), 4 + 4);
    check_topology(&out.text);
    // A lining as thick as the slot is wide leaves nothing inside.
    let thick = Tube {
        inner_radius: 1.1 - 0.4,
        ..s
    };
    assert!(matches!(
        tubes(&[thick], 0.0, 1.6, "t"),
        Err(StepError::Size(_))
    ));
}

#[test]
fn explicit_body_plane_overrides_the_general_thickness() {
    let mut board = Board {
        thickness: Some(2.0),
        stack: Some(board_model::Stack {
            body_top: 1.51,
            copper: [0.035; 2],
            mask: [0.01; 2],
            part_plane: [1.595, -0.085],
            assumed: false,
        }),
        ..Board::default()
    };
    // We use the same rectangle as the prism tests, with a deliberately different total.
    board.outline.outer = board_model::Contour {
        segments: [
            (0.0, 0.0, 10.0, 0.0),
            (10.0, 0.0, 10.0, 5.0),
            (10.0, 5.0, 0.0, 5.0),
            (0.0, 5.0, 0.0, 0.0),
        ]
        .into_iter()
        .map(|(x, y, a, b)| board_model::Segment::Line {
            from: board_model::Point { x, y },
            to: board_model::Point { x: a, y: b },
        })
        .collect(),
    };
    let step = write(&board, "stack").unwrap();
    assert!((step.thickness - 1.51).abs() < 0.001);
    assert!(step.text.contains("1.51"));
    board.stack.as_mut().unwrap().body_top = -0.01;
    assert!(write(&board, "stack").is_err());
}

#[test]
fn shaped_point_contacts_preserve_every_drill() {
    for (shape, delta) in [
        (
            Hole::Square {
                side: 2.0,
                rotation_deg: 0.0,
            },
            (2.0, 2.0),
        ),
        (
            Hole::Slot {
                width: 1.0,
                length: 3.0,
                rotation_deg: 0.0,
            },
            (3.0, 0.0),
        ),
    ] {
        let mut a = hole(10.0, 10.0, 1.0);
        let mut b = hole(10.0 + delta.0, 10.0 + delta.1, 1.0);
        for h in [&mut a, &mut b] {
            if let CopperItem::Pad { hole, plated, .. } = h {
                *hole = Some(shape);
                *plated = true;
            }
        }
        let board = board(rect(0.0, 0.0, 50.0, 30.0), vec![], vec![a, b]);
        let out = write(&board, "point contacts").unwrap();
        export_step(
            if matches!(shape, Hole::Square { .. }) {
                "square-point-board"
            } else {
                "slot-point-board"
            },
            &out.text,
        );
        assert_eq!(out.holes.len(), 2);
        assert_eq!(out.plated_holes_cut(), 2);
        assert!(out.notes.iter().all(|n| n.severity != Severity::Dropped));
        // The reported inset leaves a finite web, with less than 0.001 mm dimensional change.
        let mut notes = vec![];
        let p = profile(&board, 1.6, &mut notes).unwrap();
        let expected = match shape {
            Hole::Square { .. } => 8.0,
            _ => 4.0 + PI / 2.0,
        };
        let removed = p.openings.iter().map(|e| -exact_area(e)).sum::<f64>();
        assert!(removed < expected);
        assert!((removed - expected).abs() < 0.002);
        let drills = &out.holes;
        assert!(drills[1].radius < drills[0].radius);
        let as_drill = |h: &CutHole| Drill {
            at: h.at,
            radius: h.radius,
            shape: h.shape,
            plated: h.plated,
            span: h.span,
            unplaced: false,
        };
        assert!(relation(as_drill(&drills[0]), as_drill(&drills[1])) == Relation::Clear);
        check_edges(&out.text);
    }
}

#[test]
fn square_holes_surround_a_material_island_and_line_both_boundaries() {
    let shape = Hole::Square {
        side: 2.0,
        rotation_deg: 0.0,
    };
    let mut copper = vec![];
    for (x, y) in [(10.0, 11.5), (11.5, 10.0), (10.0, 8.5), (8.5, 10.0)] {
        let mut h = plated_hole(x, y, 2.0);
        if let CopperItem::Pad { hole, .. } = &mut h {
            *hole = Some(shape);
        }
        copper.push(h);
    }
    let b = board(rect(0.0, 0.0, 20.0, 20.0), vec![], copper);
    let out = write(&b, "square island").unwrap();
    assert_eq!(out.merged.len(), 1);
    let m = &out.merged[0];
    assert_eq!(m.islands.len(), 1);
    // Four 2 x 2 squares less four 0.5 x 0.5 overlaps remove 15 mm2.
    // The one square millimeter enclosed in the center remains laminate.
    let outer = contour_edges(m.outline.as_ref().unwrap()).unwrap();
    let island = contour_edges(&m.islands[0]).unwrap();
    assert!((exact_area(&outer) - 16.0).abs() < 1e-9);
    assert!((exact_area(&island) + 1.0).abs() < 1e-9);
    let wall = 0.025;
    let inset = union::inset(&outer, wall).unwrap();
    let grown_island = union::inset(&island, wall).unwrap();
    // We line an outer perimeter of 20 mm (eight mitered convex corners,
    // four rounded concave corners) and the island's 4 mm perimeter.
    // Outer lining: 20*w - (8-pi)*w^2; island lining: 4*w + pi*w^2.
    let lining_area =
        exact_area(&outer) - exact_area(&inset) + exact_area(&island) - exact_area(&grown_island);
    assert!((lining_area - (24.0 * wall + (2.0 * PI - 8.0) * wall * wall)).abs() < 1e-9);
    assert_eq!(out.text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    let tube = UnionTube {
        outline: m.outline.clone(),
        islands: m.islands.clone(),
        circles: m.circles.clone(),
        wall: 0.025,
        span: None,
    };
    let lining = tubes_and_unions(&[], &[tube], 0.0, 1.6, "island plating").unwrap();
    assert_eq!(lining.text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
    export_step("square-island-board", &out.text);
    export_step("square-island-lining", &lining.text);
    check_topology(&out.text);
    check_topology(&lining.text);
}

#[test]
fn a_blind_opening_keeps_its_material_island_joined_to_the_floor() {
    for from_top in [true, false] {
        let mut edge = contour_edges(&rect(8.0, 8.0, 12.0, 12.0)).unwrap();
        reverse(&mut edge);
        let mut island = contour_edges(&rect(9.5, 9.5, 10.5, 10.5)).unwrap();
        reverse(&mut island);
        let mut stats = Stats::default();
        let text = solid(
            contour_edges(&rect(0.0, 0.0, 20.0, 20.0)).unwrap(),
            vec![],
            vec![Pocket {
                edges: edge,
                islands: vec![island],
                z: if from_top { (0.8, 1.6) } else { (0.0, 0.8) },
                from_top,
            }],
            (0.0, 1.6),
            "blind island",
            "blind island",
            &mut stats,
        );
        // A 4 x 4 pocket, 0.8 deep, leaves its central 1 x 1 column:
        // volume = 20*20*1.6 - (16 - 1)*0.8 = 628 mm3.
        // Both the board face and pocket floor have an inner loop.
        check_topology_blind(&text, 2);
        assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
        export_step(
            if from_top {
                "top-blind-island-board"
            } else {
                "bottom-blind-island-board"
            },
            &text,
        );
    }
}

#[test]
fn almost_tangent_round_holes_are_not_silently_omitted() {
    for gap in [-0.000_000_5, 0.000_000_5] {
        let b = board(
            rect(0.0, 0.0, 50.0, 30.0),
            vec![],
            vec![hole(20.0, 15.0, 1.0), hole(21.0 + gap, 15.0, 1.0)],
        );
        let out = write(&b, "almost tangent").unwrap();
        assert!(out.notes.iter().all(|n| n.severity != Severity::Dropped));
        if gap > 0.0 {
            assert_eq!(out.holes.len(), 2);
        } else {
            assert_eq!(out.merged.len(), 1);
            assert_eq!(out.merged[0].circles.len(), 2);
        }
    }
}

#[test]
fn island_linings_share_the_total_tube_budget() {
    let tube = UnionTube {
        outline: None,
        islands: vec![Contour::default(); MAX_TUBES],
        circles: vec![],
        wall: 0.025,
        span: None,
    };
    assert!(matches!(
        tubes_and_unions(&[], &[tube], 0.0, 1.6, "too many islands"),
        Err(StepError::TooLarge(_))
    ));
}

#[test]
fn castellated_drills_cut_the_outer_wall_and_line_as_partial_tubes() {
    let pads = [10.0, 15.0, 20.0, 25.0].map(|x| {
        let mut pad = hole(x, 0.0, 1.0);
        if let CopperItem::Pad { plated, .. } = &mut pad {
            *plated = true;
        }
        pad
    });
    let b = board(rect(0.0, 0.0, 50.0, 30.0), vec![], pads.to_vec());
    let out = write(&b, "castellated").unwrap();
    assert_eq!(out.edge_holes.len(), 4);
    assert_eq!(out.plated_holes_cut(), 4);
    assert_eq!(out.stats.openings, 0, "notches are part of the outer wire");
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    check_topology(&out.text);
    let lining =
        tubes_unions_and_edges(&[], &[], &out.edge_holes, 0.025, 0.0, 1.6, "Plating").unwrap();
    assert!(lining.notes.is_empty());
    assert_eq!(lining.text.matches("MANIFOLD_SOLID_BREP(").count(), 4);
    check_topology(&lining.text);
    export_step("castellated-board", &out.text);
    export_step("castellated-plating", &lining.text);
}

#[test]
fn edge_cutouts_keep_closed_step_topology_for_lines_and_arcs() {
    let shapes = [
        rect(8.0, 3.0, 12.0, 7.0),
        polyline(&[(8.0, 4.0), (12.0, 2.0), (12.0, 8.0)]),
        Hole::Round { diameter: 4.0 }.outline(p(10.0, 5.0), 0.0),
        Hole::Slot {
            width: 2.0,
            length: 6.0,
            rotation_deg: 35.0,
        }
        .outline(p(9.0, 5.0), 0.0),
    ];
    for shape in shapes {
        let b = board(rect(0.0, 0.0, 10.0, 10.0), vec![shape], vec![]);
        let out = write(&b, "notch").unwrap();
        assert!(
            !out.notes.iter().any(|n| n.severity == Severity::Dropped),
            "{:?}",
            out.notes
        );
        assert_eq!(out.stats.openings, 0);
        check_topology(&out.text);
    }
}

#[test]
fn offset_castellations_keep_board_and_plating_topology_on_every_edge() {
    for depth in [-0.2, 0.0, 0.2] {
        for (x, y) in [
            (10.0, depth),
            (10.0, 30.0 - depth),
            (depth, 15.0),
            (50.0 - depth, 15.0),
        ] {
            let b = board(
                rect(0.0, 0.0, 50.0, 30.0),
                vec![],
                vec![plated_hole(x, y, 1.0)],
            );
            let out = write(&b, "offset castellation").unwrap();
            assert_eq!(out.edge_holes.len(), 1);
            assert!(out.notes.is_empty(), "{:?}", out.notes);
            check_topology(&out.text);
            let lining =
                tubes_unions_and_edges(&[], &[], &out.edge_holes, 0.025, 0.0, 1.6, "Plating")
                    .unwrap();
            assert!(lining.notes.is_empty(), "{:?}", lining.notes);
            check_topology(&lining.text);
        }
    }
}

#[test]
fn outside_drills_do_not_become_castellations_when_subtraction_is_unchanged() {
    for y in [-1.0, -0.5] {
        let b = board(
            rect(0.0, 0.0, 50.0, 30.0),
            vec![],
            vec![plated_hole(10.0, y, 1.0)],
        );
        let out = write(&b, "outside drill").unwrap();
        assert!(out.edge_holes.is_empty());
        assert_eq!(out.plated_holes_cut(), 0);
        assert!(out.notes.iter().any(|n| n.severity == Severity::Dropped));
        check_topology(&out.text);
    }
}

#[test]
fn sizes_too_large_to_square_are_refused() {
    // A length that overflows when squared would write `inf` into the file.
    let mut b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    b.thickness = Some(1e300);
    assert!(write(&b, "t").is_err());
    let b = board(rect(0.0, 0.0, f64::MAX, 10.0), vec![], vec![]);
    assert!(write(&b, "t").is_err());
    assert!(prism(&rect(0.0, 0.0, 10.0, 10.0), 0.0, 1e300, "p").is_err());
    let ok = board(rect(-1e5, -1e5, 1e5, 1e5), vec![], vec![]);
    assert!(write(&ok, "t").is_ok());
}

#[test]
fn filled_barrel_keeps_its_blind_span() {
    // V5 of k10-via-fill supplies the 0.3 mm drill and (120, -120) center.
    // A synthetic Z span isolates the cylinder writer from stack assumptions.
    let tube = Tube {
        at: p(120.0, -120.0),
        outer_radius: 0.15,
        inner_radius: 0.0,
        span: Some((1.2, 1.6)),
        shape: None,
    };
    let solid = tubes(&[tube], 0.0, 1.6, "filled").unwrap();
    assert_eq!(solid.text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
    check_topology(&solid.text);
    assert!(!solid.text.contains("0.125"));
    let through = tubes(&[Tube { span: None, ..tube }], 0.0, 1.6, "filled").unwrap();
    assert_ne!(solid.text, through.text);
}

/// Decode the emitted Part 21 string subset independently of the writer.
fn decoded_name(token: &str) -> String {
    let mut input = token
        .strip_prefix('\'')
        .unwrap()
        .strip_suffix('\'')
        .unwrap();
    let mut decoded = String::new();
    while !input.is_empty() {
        if let Some(rest) = input.strip_prefix("''") {
            decoded.push('\'');
            input = rest;
        } else if let Some(rest) = input.strip_prefix("\\\\") {
            decoded.push('\\');
            input = rest;
        } else if input.starts_with("\\X2\\") || input.starts_with("\\X4\\") {
            let width = if input.starts_with("\\X2\\") { 4 } else { 8 };
            let (digits, rest) = input[4..].split_once("\\X0\\").unwrap();
            assert_eq!(digits.len(), width);
            assert!(digits.bytes().all(|b| b.is_ascii_hexdigit()));
            decoded.push(char::from_u32(u32::from_str_radix(digits, 16).unwrap()).unwrap());
            input = rest;
        } else {
            let c = input.chars().next().unwrap();
            assert!((' '..='~').contains(&c) && c != '\'' && c != '\\');
            decoded.push(c);
            input = &input[c.len_utf8()..];
        }
    }
    decoded
}

#[test]
fn part_designator_step_names_round_trip() {
    let designator = "R'é\\𐐀";
    let mut board = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    board.components.push(board_model::Placement {
        designator: designator.into(),
        footprint: String::new(),
        at: p(1.0, 1.0),
        rotation_deg: 0.0,
        side: Side::Top,
        models: vec![],
        models_hidden: false,
        footprint_library: None,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    });
    let name = &board.components[0].designator;
    let encoded = "'R''\\X2\\00E9\\X0\\\\\\\\X4\\00010400\\X0\\'";
    let substrate = write(&board, name).unwrap();
    let part = prism(&rect(0.0, 0.0, 1.0, 1.0), 0.0, 1.0, name).unwrap();
    for step in [&substrate.text, &part.text] {
        assert!(step.is_ascii());
        assert!(step.contains(&format!("PRODUCT({encoded},{encoded},")));
        assert!(step.contains(&format!("MANIFOLD_SOLID_BREP({encoded},")));
        assert_eq!(decoded_name(encoded), designator);
    }
    for name in ["plain", "'", "\\X2\\00E9\\X0\\", "é", "𐐀", "\n"] {
        assert_eq!(decoded_name(&text(name)), name);
    }
}

#[test]
fn oversized_step_names_and_descriptions_are_errors() {
    let name = "'".repeat(MAX_STEP_TEXT_BYTES + 1);
    assert!(matches!(sphere(1.0, &name), Err(StepError::TooLarge(_))));
    let b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    assert!(matches!(write(&b, &name), Err(StepError::TooLarge(_))));
    assert!(matches!(
        prism(&rect(0.0, 0.0, 1.0, 1.0), 0.0, 1.0, &name),
        Err(StepError::TooLarge(_))
    ));
    assert!(matches!(
        tubes(&[], 0.0, 1.0, &name),
        Err(StepError::TooLarge(_))
    ));
    assert!(matches!(
        solids(&[], "name", &name),
        Err(StepError::TooLarge(_))
    ));
    assert!(matches!(
        shapes(&[], "name", &name),
        Err(StepError::TooLarge(_))
    ));
    assert!(matches!(mesh(&[], &name), Err(StepError::TooLarge(_))));
    let at_limit = "'".repeat(MAX_STEP_TEXT_BYTES);
    let step = sphere(1.0, &at_limit).unwrap();
    assert!(step.text.contains(&text(&at_limit)));
}

#[test]
fn excessive_profile_and_solid_openings_are_errors() {
    let mut b = board(rect(0.0, 0.0, 10.0, 10.0), vec![], vec![]);
    b.outline.cutouts = vec![Contour::default(); MAX_OPENINGS + 1];
    assert!(matches!(write(&b, "board"), Err(StepError::TooLarge(_))));
    let solid = Solid {
        outline: rect(0.0, 0.0, 10.0, 10.0),
        openings: vec![Contour::default(); MAX_OPENINGS + 1],
        axis: Axis::Z,
        from: 0.0,
        to: 1.0,
    };
    assert!(matches!(
        solids(&[solid], "solid", "test"),
        Err(StepError::TooLarge(_))
    ));
}

#[test]
fn unusable_holes_still_count_toward_the_board_input_limit() {
    let b = board(
        rect(0.0, 0.0, 10.0, 10.0),
        vec![],
        vec![hole(1.0, 1.0, 0.0), hole(2.0, 2.0, 0.0)],
    );
    assert!(matches!(
        write_within(&b, "board", 1),
        Err(StepError::TooLarge(_))
    ));
    assert!(write_within(&b, "board", 2).is_ok());
}

#[test]
fn edges_on_one_line_with_a_gap_between_them_do_not_meet() {
    // A block with two notches in one side: three of its edges lie on the line y = 0. Turned by
    // 0, 30, and 90 degrees.
    let points = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 0.5),
        (2.0, 0.5),
        (2.0, 0.0),
        (3.0, 0.0),
        (3.0, 0.5),
        (4.0, 0.5),
        (4.0, 0.0),
        (5.0, 0.0),
        (5.0, 2.0),
        (0.0, 2.0),
    ];
    for turn in [0.0_f64, 30.0, 90.0] {
        let (sin, cos) = turn.to_radians().sin_cos();
        let turned: Vec<(f64, f64)> = points
            .iter()
            .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos))
            .collect();
        check_topology(&prism(&polyline(&turned), 0.0, 1.0, "n").unwrap().text);
    }
    // An edge that runs back over another one still counts as crossing.
    let back = polyline(&[
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 1.0),
        (3.0, 1.0),
        (3.0, 0.0),
        (1.0, 0.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ]);
    assert!(prism(&back, 0.0, 1.0, "r").is_err());
}
