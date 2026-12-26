#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

// Original synthetic test geometry, released under CC0 1.0.
fn ring_path(layer: usize, x: f64) -> Graphic {
    Graphic::Path {
        layer,
        contour: Contour {
            segments: vec![Segment::Arc {
                center: p(x, 5.0),
                radius: 1.0,
                start_deg: 0.0,
                end_deg: 0.0,
                clockwise: false,
            }],
        },
        width: 0.2,
        owner: None,
    }
}

#[test]
fn curved_paths_do_not_use_up_copper_region_holes() {
    let mut b = pour(vec![square(4.0, 4.0, 6.0, 6.0)]);
    let (before, _) = overlays_within(&b, 1.6, "Board", 20, 4, MAX_SOLID_FACES);
    b.graphics = vec![ring_path(3, 2.0), ring_path(0, 8.0)];
    let (after, notes) = overlays_within(&b, 1.6, "Board", 20, 4, MAX_SOLID_FACES);
    assert_eq!(named(&before, "Copper top"), named(&after, "Copper top"));
    assert!(!covers(named(&after, "Copper top"), 5.0, 5.0));
    assert!(!messages(&notes).iter().any(|m| m.contains("drawn solid")));
}

#[test]
fn paths_past_their_budget_get_a_limit_note_instead_of_unusable_sizes() {
    for (layer, side) in [(3, "top"), (1, "bottom")] {
        let b = board(vec![], vec![ring_path(layer, 2.0), ring_path(layer, 8.0)]);
        let (_, notes) = overlays_within(&b, 1.6, "Board", 20, 4, MAX_SOLID_FACES);
        assert_eq!(
            messages(&notes),
            [format!(
                "2 drawn path(s) were partly or wholly omitted on {side}: the path drawing budget of 4 points is used up"
            )]
        );
        assert_eq!(notes[0]["severity"], "Dropped");
    }
}

#[test]
fn copper_region_holes_do_not_use_up_the_path_budget() {
    // The pour spends four hole points. The path can still spend its own full allowance.
    let mut b = pour(vec![square(4.0, 4.0, 6.0, 6.0)]);
    b.graphics.push(Graphic::Path {
        layer: 3,
        contour: Contour {
            segments: vec![Segment::Line {
                from: p(1.0, 1.0),
                to: p(3.0, 1.0),
            }],
        },
        width: 0.2,
        owner: None,
    });
    let cost = silk::raw_stroke(p(1.0, 1.0), p(3.0, 1.0), 0.2)
        .unwrap()
        .exterior()
        .0
        .len();
    let (list, notes) = overlays_within(&b, 1.6, "Board", 20, cost, MAX_SOLID_FACES);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(covers(&whole(&list, "Silkscreen top"), 2.0, 1.0));
    assert!(!covers(named(&list, "Copper top"), 5.0, 5.0));
}

fn ring_cost() -> usize {
    let shapes = Geometry::for_format(true, false).arc_stroke(p(2.0, 5.0), 1.0, 0.0, 0.0, 0.2);
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].interiors().len(), 1);
    shapes[0].exterior().0.len() + shapes[0].interiors()[0].0.len()
}

#[test]
fn a_ring_charges_both_rims_and_keeps_its_hole_at_the_exact_budget() {
    let b = board(vec![], vec![ring_path(3, 2.0)]);
    let cost = ring_cost();
    let (normal, normal_notes) = overlays(&b, 1.6, "Board");
    let (exact, notes) = overlays_within(&b, 1.6, "Board", 20, cost, MAX_SOLID_FACES);
    assert_eq!(normal, exact);
    assert_eq!(normal_notes, notes);
    assert!(notes.is_empty(), "{notes:?}");
    let silk = whole(&exact, "Silkscreen top");
    assert!(!covers(&silk, 2.0, 5.0));
    assert!(covers(&silk, 3.0, 5.0));

    for budget in [0, cost - 1] {
        let (list, notes) = overlays_within(&b, 1.6, "Board", 20, budget, MAX_SOLID_FACES);
        assert!(list.iter().all(|o| o["kind"] != "silkscreen"));
        assert_eq!(
            messages(&notes),
            [format!(
                "1 drawn path(s) were partly or wholly omitted on top: the path drawing budget of {budget} points is used up"
            )]
        );
    }
}

#[test]
fn a_partly_drawn_path_is_counted_once_and_later_paths_can_still_fit() {
    let mut first = ring_path(3, 2.0);
    if let Graphic::Path { contour, .. } = &mut first {
        contour.segments.extend([
            Segment::Arc {
                center: p(5.0, 5.0),
                radius: 1.0,
                start_deg: 0.0,
                end_deg: 0.0,
                clockwise: false,
            },
            Segment::Arc {
                center: p(8.0, 5.0),
                radius: 1.0,
                start_deg: 0.0,
                end_deg: 0.0,
                clockwise: false,
            },
        ]);
    }
    let line = Graphic::Path {
        layer: 3,
        contour: Contour {
            segments: vec![Segment::Line {
                from: p(1.0, 1.0),
                to: p(3.0, 1.0),
            }],
        },
        width: 0.2,
        owner: None,
    };
    let line_cost = silk::raw_stroke(p(1.0, 1.0), p(3.0, 1.0), 0.2)
        .unwrap()
        .exterior()
        .0
        .len();
    assert!(line_cost < ring_cost());
    let budget = ring_cost() + line_cost;
    let (list, notes) = overlays_within(
        &board(vec![], vec![first, line]),
        1.6,
        "Board",
        20,
        budget,
        MAX_SOLID_FACES,
    );
    assert_eq!(
        messages(&notes),
        [format!(
            "1 drawn path(s) were partly or wholly omitted on top: the path drawing budget of {budget} points is used up"
        )]
    );
    let silk = whole(&list, "Silkscreen top");
    assert!(covers(&silk, 3.0, 5.0));
    assert!(!covers(&silk, 2.0, 5.0));
    assert!(!covers(&silk, 6.0, 5.0));
    assert!(covers(&silk, 2.0, 1.0));
}

#[test]
fn filled_areas_and_paths_keep_separate_allowances() {
    let mut b = board(
        vec![],
        vec![
            ring_path(3, 2.0),
            Graphic::Area {
                layer: 3,
                contour: square(4.0, 4.0, 6.0, 6.0),
                holes: vec![square(4.5, 4.5, 5.5, 5.5)],
                owner: None,
            },
        ],
    );
    let (before, _) = overlays(&b, 1.6, "Board");
    // The path spends its whole allowance, without taking any of the area's points.
    let (after, notes) = overlays_within(&b, 1.6, "Board", 20, ring_cost(), MAX_SOLID_FACES);
    assert_eq!(before, after);
    assert!(notes.is_empty(), "{notes:?}");
    // The result is independent of which kind of artwork comes first.
    b.graphics.reverse();
    let (reversed, notes) = overlays_within(&b, 1.6, "Board", 20, ring_cost(), MAX_SOLID_FACES);
    let silk = whole(&reversed, "Silkscreen top");
    assert!((area(&silk) - area(&whole(&after, "Silkscreen top"))).abs() < 1e-9);
    assert!(covers(&silk, 3.0, 5.0));
    assert!(!covers(&silk, 2.0, 5.0));
    assert!(covers(&silk, 4.25, 5.0));
    assert!(!covers(&silk, 5.0, 5.0));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn invalid_paths_still_get_the_unusable_note() {
    let mut path = ring_path(3, 2.0);
    if let Graphic::Path { width, .. } = &mut path {
        *width = f64::NAN;
    }
    let (_, notes) = overlays_within(
        &board(vec![], vec![path]),
        1.6,
        "Board",
        20,
        0,
        MAX_SOLID_FACES,
    );
    assert_eq!(
        messages(&notes),
        ["1 copper or silkscreen item(s) have unusable sizes or layers and were left out"]
    );
}

#[test]
fn the_path_allowance_is_shared_by_both_faces() {
    let b = board(vec![], vec![ring_path(3, 2.0), ring_path(1, 8.0)]);
    let budget = ring_cost();
    let (list, notes) = overlays_within(&b, 1.6, "Board", 20, budget, MAX_SOLID_FACES);
    assert!(covers(&whole(&list, "Silkscreen top"), 3.0, 5.0));
    assert!(list.iter().all(|o| o["name"] != "Copper bottom"));
    assert_eq!(
        messages(&notes),
        [format!(
            "1 drawn path(s) were partly or wholly omitted on bottom: the path drawing budget of {budget} points is used up"
        )]
    );
}

#[test]
fn a_path_past_the_segment_limit_gets_a_limit_note() {
    let limit = crate::overlay::path_budget::MAX_PATH_SEGMENTS;
    let b = board(
        vec![],
        vec![Graphic::Path {
            layer: 3,
            contour: Contour {
                segments: vec![
                    Segment::Line {
                        from: p(1.0, 1.0),
                        to: p(3.0, 1.0),
                    };
                    limit + 1
                ],
            },
            width: 0.01,
            owner: None,
        }],
    );
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(covers(&whole(&list, "Silkscreen top"), 2.0, 1.0));
    assert_eq!(
        messages(&notes),
        ["1 drawn path(s) were partly or wholly omitted on top: the path drawing limit of 4096 segments is reached"]
    );
}

#[test]
fn path_limit_notes_group_sides_and_distinguish_the_segment_limit() {
    let mut budget = crate::overlay::path_budget::PathBudget::new(4);
    budget.omit(Some(Side::Top), true);
    budget.omit(Some(Side::Bottom), true);
    budget.omit(None, true);
    budget.omit(None, false);
    assert_eq!(
        budget.messages(),
        [
            "1 drawn path(s) were partly or wholly omitted on top: the path drawing budget of 4 points is used up",
            "1 drawn path(s) were partly or wholly omitted on bottom: the path drawing budget of 4 points is used up",
            "1 drawn path(s) were partly or wholly omitted on inner layers: the path drawing budget of 4 points is used up",
            "1 drawn path(s) were partly or wholly omitted on inner layers: the path drawing limit of 4096 segments is reached",
        ]
    );
}
