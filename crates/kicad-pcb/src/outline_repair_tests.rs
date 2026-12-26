#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use crate::geom::circle_segment;
use crate::outline::{join, polygon};

fn rectangle(x: f64, gap: f64) -> Vec<(Segment, f64)> {
    let p = |x, y| Point { x, y };
    [
        (p(x, 0.0), p(x + 20.0, 0.0)),
        (p(x + 20.0, gap), p(x + 20.0, 10.0)),
        (p(x + 20.0, 10.0), p(x, 10.0)),
        (p(x, 10.0), p(x, 0.0)),
    ]
    .map(|(from, to)| (Segment::Line { from, to }, 0.05))
    .to_vec()
}

fn circle(x: f64) -> (Contour, f64) {
    (
        Contour {
            segments: vec![circle_segment(Point { x, y: 5.0 }, 1.0)],
        },
        0.1,
    )
}

fn pads(x: f64) -> Vec<Point> {
    (1..=10)
        .map(|i| Point {
            x: x + f64::from(i),
            y: 2.0,
        })
        .collect()
}

#[test]
fn a_round_hole_or_a_closed_slot_does_not_hide_a_gapped_edge() {
    let slot = board_model::Hole::Slot {
        width: 1.0,
        length: 4.0,
        rotation_deg: 0.0,
    }
    .outline(Point { x: 10.0, y: 5.0 }, 0.0);
    for hole in [circle(10.0), (slot, 0.1)] {
        let out = join(rectangle(0.0, 0.02), vec![hole], &pads(0.0));
        assert_eq!(out.outline.outer.segments.len(), 4);
        assert_eq!(out.outline.cutouts.len(), 1);
        assert_eq!(out.open_chains, 0);
        assert!((out.widest_gap - 0.02).abs() < 0.001);
        assert_eq!(out.widths[0], [0.05; 4]);
    }
}

#[test]
fn a_closed_edge_keeps_stray_lines_and_a_gapped_surround_out() {
    let closed = polygon(&[
        Point { x: 2.0, y: 1.0 },
        Point { x: 18.0, y: 1.0 },
        Point { x: 18.0, y: 9.0 },
        Point { x: 2.0, y: 9.0 },
    ]);
    for open in [
        vec![(
            Segment::Line {
                from: Point { x: 4.0, y: 4.0 },
                to: Point { x: 8.0, y: 4.0 },
            },
            0.05,
        )],
        rectangle(0.0, 0.02),
    ] {
        for centers in [pads(3.0), {
            let mut centers = pads(3.0);
            centers.push(Point { x: 19.0, y: 2.0 });
            centers
        }] {
            let out = join(open.clone(), vec![(closed.clone(), 0.1)], &centers);
            assert_eq!(out.outline.outer, closed);
            assert!(out.outline.cutouts.is_empty());
            assert_eq!(out.widths, [vec![0.1; 4]]);
            assert!(out.open_chains > 0);
            assert_eq!(out.widest_gap, 0.0);
        }
    }
}

#[test]
fn only_a_small_part_of_the_local_pads_may_be_in_an_old_contour() {
    let hole = circle(10.0);
    let mut centers = pads(0.0);
    centers[0] = Point { x: 10.0, y: 5.0 };
    let out = join(rectangle(0.0, 0.02), vec![hole.clone()], &centers);
    assert_eq!(out.outline.outer.segments.len(), 4); // One of ten is a small part.
    centers[1] = centers[0];
    let out = join(rectangle(0.0, 0.02), vec![hole], &centers);
    assert_eq!(out.outline.outer.segments.len(), 1); // Ambiguous: keep the original.
    assert_eq!(out.widest_gap, 0.0);
}

#[test]
fn each_board_uses_its_own_pads() {
    let mut open = rectangle(0.0, 0.0);
    open.extend(rectangle(30.0, 0.02));
    let mut centers = pads(0.0);
    // The intact board has many more pads than the damaged one.
    centers.extend((0..100).flat_map(|_| pads(0.0)));
    centers.extend(pads(30.0));
    let out = join(open, vec![circle(40.0)], &centers);
    assert_eq!(out.more.len(), 1);
    assert_eq!(out.outline.outer.segments.len(), 4);
    assert_eq!(out.more[0].outer.segments.len(), 4);
    assert_eq!(out.outline.cutouts.len() + out.more[0].cutouts.len(), 1);
    assert_eq!(out.open_chains, 0);
}

#[test]
fn two_closed_boards_and_an_open_piece_stay_two_boards() {
    let mut open = rectangle(0.0, 0.0);
    open.extend(rectangle(30.0, 0.0));
    open.push((
        Segment::Line {
            from: Point { x: 21.0, y: 5.0 },
            to: Point { x: 29.0, y: 5.0 },
        },
        0.05,
    ));
    let mut centers = pads(0.0);
    centers.extend(pads(30.0));
    let out = join(open, Vec::new(), &centers);
    assert_eq!(out.more.len(), 1);
    assert_eq!(out.open_chains, 1);
    assert_eq!(out.widest_gap, 0.0);
}

#[test]
fn without_pads_a_new_edge_must_enclose_every_closed_contour() {
    for (x, repairs) in [(10.0, true), (40.0, false), (20.0, false)] {
        let out = join(rectangle(0.0, 0.02), vec![circle(x)], &[]);
        assert_eq!(
            out.outline.outer.segments.len(),
            if repairs { 4 } else { 1 }
        );
        assert_eq!(out.widest_gap > 0.0, repairs);
    }
}

#[test]
fn a_gap_beyond_the_limit_stays_open() {
    let out = join(rectangle(0.0, 0.11), vec![circle(10.0)], &pads(0.0));
    assert_eq!(out.outline.outer.segments.len(), 1);
    assert!(out.open_chains > 0);
    assert_eq!(out.widest_gap, 0.0);
}

#[test]
fn crossing_joins_and_joins_across_other_edges_are_refused() {
    let points = [
        Point { x: 0.0, y: 0.0 },
        Point { x: 20.0, y: 10.0 },
        Point { x: 0.0, y: 10.0 },
        Point { x: 20.0, y: 0.0 },
    ];
    let mut crossing = polygon(&points).segments;
    if let Segment::Line { to, .. } = &mut crossing[3] {
        to.x = 0.02;
    }
    let out = join(
        crossing.into_iter().map(|s| (s, 0.05)).collect(),
        vec![circle(40.0)],
        &pads(0.0),
    );
    assert_eq!(out.outline.outer.segments.len(), 1);
    assert_eq!(out.widest_gap, 0.0);
    // A circle cuts the new edge, despite most pad centers lying inside it.
    let out = join(rectangle(0.0, 0.02), vec![circle(20.0)], &pads(0.0));
    assert_eq!(out.outline.outer.segments.len(), 1);
    assert_eq!(out.widest_gap, 0.0);
    // An unjoined line also crosses the new edge.
    let mut open = rectangle(0.0, 0.02);
    open.push((
        Segment::Line {
            from: Point { x: 19.0, y: 3.0 },
            to: Point { x: 21.0, y: 3.0 },
        },
        0.1,
    ));
    let out = join(open, vec![circle(10.0)], &pads(0.0));
    assert_eq!(out.outline.outer.segments.len(), 1);
    assert_eq!(out.widest_gap, 0.0);
}

#[test]
fn repair_work_is_bounded_and_the_reader_gets_a_note_flag() {
    let c = circle(10.0).0;
    let mut loose = Chains::default();
    loose.contours.push((c, Vec::new()));
    assert_eq!(accept_with(&[], &loose, &pads(0.0), &mut Work(2)), Err(()));
    // At the public entry, 5000 edges require more than the shared work budget with these pads.
    let centers = vec![Point { x: 4.0, y: 4.0 }; 2000];
    let mut open = Vec::new();
    for i in 0..4997 {
        let x = f64::from(i) * 20.0 / 4997.0;
        let next = f64::from(i + 1) * 20.0 / 4997.0;
        open.push((
            Segment::Line {
                from: Point { x, y: 0.0 },
                to: Point { x: next, y: 0.0 },
            },
            0.05,
        ));
    }
    open.extend(rectangle(0.0, 0.02).into_iter().skip(1));
    let out = join(open, vec![circle(10.0)], &centers);
    assert!(out.repair_limit);
    assert_eq!(out.outline.outer.segments.len(), 1);
    assert_eq!(out.widest_gap, 0.0);
}

#[test]
fn circular_containment_and_intersections_use_the_arc_not_its_box_or_chord() {
    let c = circle(0.0).0;
    for (p, held) in [
        (Point { x: 0.0, y: 5.0 }, true),
        (Point { x: 0.9, y: 5.9 }, false),
        (Point { x: 0.7, y: 5.7 }, true),
    ] {
        assert_eq!(contains(&c, p, &mut Work(MAX_WORK)), Ok(held));
        let reversed = Contour {
            segments: c.segments.iter().map(crate::geom::reversed).collect(),
        };
        assert_eq!(contains(&reversed, p, &mut Work(MAX_WORK)), Ok(held));
    }
    let arc = &c.segments[0];
    let line = Segment::Line {
        from: Point { x: -2.0, y: 5.9 },
        to: Point { x: 2.0, y: 5.9 },
    };
    assert!(intersects(arc, &line, false));
    let shifted = circle(1.9).0;
    assert!(intersects(arc, &shifted.segments[0], false));
    let far = circle(3.0).0;
    assert!(!intersects(arc, &far.segments[0], false));
}
