#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
// Original generated test geometry, released under CC0 1.0.
use super::*;
use crate::{Layer, Side, StackPosition};

fn board() -> Board {
    Board {
        layers: (0..4)
            .map(|layer| Layer {
                name: format!("copper {layer}"),
                kind: LayerKind::Copper,
                side: match layer {
                    0 => Some(Side::Top),
                    3 => Some(Side::Bottom),
                    _ => None,
                },
                position: Some(StackPosition {
                    depth: f64::from(layer) * 0.5,
                    thickness: 0.035,
                }),
                purpose: None,
                pair: None,
                counts: None,
            })
            .collect(),
        ..Board::default()
    }
}

fn track(net: &str, layer: usize, x: f64) -> CopperItem {
    CopperItem::Track {
        net: Some(net.into()),
        layer,
        from: Point { x, y: 0.0 },
        to: Point { x: x + 2.0, y: 0.0 },
        width: 0.4,
    }
}

fn pour(net: &str, layer: usize, x: f64, count: usize) -> CopperItem {
    let point = |i: usize| {
        let angle = std::f64::consts::TAU * (i % count) as f64 / count as f64;
        Point {
            x: x + angle.cos(),
            y: angle.sin(),
        }
    };
    CopperItem::Region {
        layer,
        net: Some(net.into()),
        holes: vec![],
        contour: Contour {
            segments: (0..count)
                .map(|i| Segment::Line {
                    from: point(i),
                    to: point(i + 1),
                })
                .collect(),
        },
    }
}

fn faults(board: &mut Board) {
    board.copper.extend([
        track("A", 0, 10_000.0),
        track("B", 0, 10_001.0),
        track("OPEN", 3, 20_000.0),
        track("OPEN", 3, 20_010.0),
    ]);
}

#[test]
fn two_million_points_on_four_layers_keep_the_short_and_open() {
    let mut board = board();
    for layer in 0..4 {
        for n in 0..40 {
            board
                .copper
                .push(pour("FILL", layer, f64::from(n) * 4.0, 12_500));
        }
    }
    faults(&mut board);
    assert!(contacts(&board, MAX_VERTICES, MAX_WORK).is_err());
    let started = std::time::Instant::now();
    let (result, notes) = check(&board);
    println!(
        "large generated contact check: {:?}; peak memory not measured",
        started.elapsed()
    );
    assert!(result.complete, "{notes:?}");
    assert_eq!(
        result.nets,
        BTreeMap::from([("A".into(), 1), ("B".into(), 1), ("OPEN".into(), 2)])
    );
    assert_eq!(result.isolated, BTreeMap::from([("FILL".into(), 160)]));
    assert_eq!(result.shorts, vec![vec!["A", "B"]]);
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.severity == Severity::Warning)
            .count(),
        2
    );
    assert_eq!(
        result,
        findings(contacts(&board, 3_000_000, MAX_WORK).unwrap())
    );
}

#[test]
fn one_oversized_pour_names_affected_nets_and_keeps_unrelated_answers() {
    let mut board = board();
    board
        .copper
        .push(pour("OVERSIZED", 0, 0.0, MAX_VERTICES + 1));
    board.copper.push(track("NEAR", 0, 0.0));
    faults(&mut board);
    let (result, notes) = check(&board);
    assert!(!result.complete);
    assert_eq!(result.shorts, vec![vec!["A", "B"]]);
    assert_eq!(result.nets.get("OPEN"), Some(&2));
    assert!(!result.nets.contains_key("NEAR"));
    assert!(!result.isolated.contains_key("OVERSIZED"));
    assert!(notes.iter().any(|n| n.severity == Severity::Dropped
        && n.message.contains("OVERSIZED")
        && n.message.contains("NEAR")));
    assert!(notes
        .iter()
        .any(|n| n.message.contains("copper 0") && n.message.contains("1,000,000")));
    assert!(layered::contacts(&board, MAX_VERTICES, MAX_WORK).is_err());
}

#[test]
fn small_point_budget_is_released_between_groups_and_layers() {
    let mut board = board();
    for layer in 0..4 {
        // Disjoint boxes also allow more than a layer's budget in total.
        board.copper.push(pour("FILL", layer, 0.0, 24));
        board.copper.push(pour("FILL", layer, 10.0, 24));
    }
    let expected = findings(contacts(&board, MAX_VERTICES, MAX_WORK).unwrap());
    let (result, notes) = layered::analyze(&board, 32, MAX_WORK).unwrap();
    assert!(result.complete, "{notes:?}");
    assert_eq!(result, expected);
}

#[test]
fn a_small_work_budget_keeps_finished_groups_without_resetting_work() {
    let mut board = board();
    board
        .copper
        .extend([track("A", 0, 0.0), track("B", 0, 1.0)]);
    board.copper.push(pour("LATE", 0, 50.0, 64));
    board.copper.push(track("UNREACHED", 3, 100.0));
    let (result, notes) = layered::analyze(&board, MAX_VERTICES, 110).unwrap();
    assert!(!result.complete);
    assert_eq!(result.shorts, vec![vec!["A", "B"]]);
    assert!(!result.nets.contains_key("UNREACHED"));
    assert!(!result.isolated.contains_key("LATE"));
    assert!(notes.iter().any(|n| n.message.contains("work units")));
}

#[test]
fn failed_components_follow_unnamed_barrels_and_named_shorts() {
    let mut board = board();
    board.copper.push(pour("LARGE", 0, 0.0, 64));
    board.copper.push(CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: Point { x: 0.0, y: 0.0 },
        diameter: 0.8,
        drill: 0.4,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers: None,
    });
    board
        .copper
        .extend([track("REACHED", 3, 0.0), track("OTHER", 3, 1.0)]);
    faults(&mut board);
    let (result, notes) = layered::analyze(&board, 32, MAX_WORK).unwrap();
    assert!(!result.complete);
    assert_eq!(result.shorts, vec![vec!["A", "B"]]);
    assert_eq!(result.nets.get("OPEN"), Some(&2));
    assert!(!result.nets.contains_key("REACHED"));
    assert!(!result.nets.contains_key("OTHER"));
    assert!(notes
        .iter()
        .any(|n| n.message.contains("REACHED") && n.message.contains("OTHER")));
}

#[test]
fn unnamed_islands_remain_in_first_source_item_order() {
    let mut board = board();
    board.copper = vec![track("", 3, 0.0), track("", 0, 0.0), track("", 2, 50.0)];
    assert_eq!(islands(&board).unwrap(), vec![vec![0], vec![1], vec![2]]);
}

#[test]
fn legacy_and_layered_contacts_agree_on_generated_multilayer_copper() {
    let mut board = board();
    faults(&mut board);
    for layer in 0..4 {
        board
            .copper
            .extend([pour("P", layer, 20.0, 24), track("P", layer, 20.0)]);
    }
    let expected = findings(contacts(&board, MAX_VERTICES, MAX_WORK).unwrap());
    assert_eq!(check(&board).0, expected);
}

#[test]
fn omissions_follow_an_earlier_unnamed_barrel_and_transitive_shorts() {
    let mut board = board();
    board.copper.push(CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: Point { x: 0.0, y: 0.0 },
        diameter: 0.8,
        drill: 0.4,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers: None,
    });
    board.copper.extend([
        track("REACHED", 0, 0.0),
        track("OTHER", 0, 1.0),
        track("OTHER", 0, 50.0),
        track("TRANSITIVE", 0, 51.0),
        pour("LARGE", 3, 0.0, 64),
    ]);
    faults(&mut board);
    let (result, notes) = layered::analyze(&board, 32, MAX_WORK).unwrap();
    assert!(!result.complete);
    assert_eq!(result.shorts, vec![vec!["A", "B"]]);
    assert_eq!(result.nets.get("OPEN"), Some(&2));
    assert!(!result.nets.contains_key("TRANSITIVE"));
    assert!(notes.iter().any(|n| n.message.contains("TRANSITIVE")));
}

#[test]
fn an_outline_is_indexed_only_when_a_contact_test_needs_it() {
    let CopperItem::Region { contour, .. } = pour("P", 0, 0.0, 24) else {
        return;
    };
    let mut budget = Budget {
        point_work: true,
        vertices: 0,
        work: 0,
        max_vertices: MAX_VERTICES,
        max_work: MAX_WORK,
    };
    let shape = Shape::new(budget.polygon(&contour, &[]).unwrap());
    assert!(shape.edges.get().is_none());
    assert!(shape
        .holds_point(Coord { x: 0.0, y: 0.0 }, &mut budget)
        .unwrap());
    assert!(shape.edges.get().is_some());
}
