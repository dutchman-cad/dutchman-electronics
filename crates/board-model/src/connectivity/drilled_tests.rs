#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Tracks inside drilled holes, on boards of our own. The pad is 1.65 wide with a hole of 1.02,
//! so the wall of the hole is 0.51 from the middle and the ring ends at 0.825.
use super::{check, Connectivity};
use crate::{Board, CopperItem, Hole, Layer, LayerKind, PadShape, Point, Side};

/// Top (0) and bottom (1) copper, and the layer of through pads (2).
fn board(copper: Vec<CopperItem>) -> Board {
    let layer = |name: &str, side| Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    };
    Board {
        layers: vec![
            layer("top", Some(Side::Top)),
            layer("bottom", Some(Side::Bottom)),
            layer("all", None),
        ],
        copper,
        ..Board::default()
    }
}

fn track(net: &str, layer: usize, from: f64, to: f64) -> CopperItem {
    CopperItem::Track {
        layer,
        from: Point { x: from, y: 0.0 },
        to: Point { x: to, y: 0.0 },
        width: 0.2,
        net: Some(net.into()),
    }
}

fn pad(plated: bool, size: f64) -> CopperItem {
    CopperItem::Pad {
        number: None,
        layer: 2,
        at: Point { x: 0.0, y: 0.0 },
        shape: PadShape::Round,
        size_x: size,
        size_y: size,
        bottom: None,
        rotation_deg: 0.0,
        inner: vec![],
        hole: Some(Hole::Round { diameter: 1.02 }),
        plated,
        net: Some("A".into()),
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

/// The result, and how many tracks the note says were not counted.
fn run(copper: Vec<CopperItem>) -> (Connectivity, usize) {
    let (result, notes) = check(&board(copper));
    assert!(result.complete);
    let aside = notes
        .iter()
        .find(|n| n.message.contains("wholly inside a drilled hole"))
        .map_or(0, |n| {
            n.message
                .split(' ')
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap()
        });
    (result, aside)
}

#[test]
fn a_stub_inside_a_drill_is_no_island() {
    // From the middle of the pad to 0.21 from it, on a layer where the net has nothing else.
    let (result, aside) = run(vec![
        pad(true, 1.65),
        track("A", 0, 0.0, 3.0),
        track("A", 1, 0.0, 0.21),
    ]);
    assert_eq!(result.nets.get("A"), Some(&1));
    assert_eq!(aside, 1);
}

#[test]
fn a_stub_inside_an_unplated_drill_is_no_island() {
    // With a ring on each side, which nothing joins, and with no land at all.
    for size in [1.65, 1.02] {
        let (result, aside) = run(vec![pad(false, size), track("A", 1, 0.0, 0.21)]);
        assert_eq!(result.nets.get("A").copied(), (size > 1.02).then_some(2));
        assert_eq!(aside, 1);
    }
}

#[test]
fn a_gap_of_a_hundredth_beside_a_ring_is_still_open() {
    // The track ends, with its round end, 0.01 short of the ring.
    let start = 0.825 + 0.1 + 0.01;
    let (result, aside) = run(vec![
        pad(true, 1.65),
        track("A", 0, start, 3.0),
        track("A", 1, 0.0, 0.21),
    ]);
    assert_eq!(result.nets.get("A"), Some(&2));
    assert_eq!(aside, 1);
}

#[test]
fn a_track_that_reaches_the_wall_of_a_drill_counts() {
    // Its round end touches the wall, so it joins the ring.
    let (result, aside) = run(vec![pad(true, 1.65), track("A", 1, 0.0, 0.41)]);
    assert_eq!(result.nets.get("A"), Some(&1));
    assert_eq!(aside, 0);
}

#[test]
fn stubs_of_two_nets_inside_a_drill_are_no_short() {
    let (result, aside) = run(vec![
        pad(true, 1.65),
        track("B", 1, 0.0, 0.2),
        track("C", 1, 0.1, 0.3),
    ]);
    assert!(result.shorts.is_empty());
    assert_eq!(result.nets.get("B"), None);
    assert_eq!(result.nets.get("C"), None);
    assert_eq!(aside, 2);
}

#[test]
fn a_via_drill_takes_stubs_only_on_the_layers_it_goes_through() {
    let via = |layers| CopperItem::Via {
        protection: Default::default(),
        at: Point { x: 0.0, y: 0.0 },
        diameter: 0.6,
        drill: 0.4,
        layers,
        net: Some("A".into()),
        tented: [None; 2],
        mask_expansion: [None; 2],
    };
    // A short arc inside the hole.
    let arc = CopperItem::TrackArc {
        layer: 1,
        center: Point { x: 0.0, y: 0.0 },
        radius: 0.05,
        start_deg: 0.0,
        end_deg: 90.0,
        width: 0.1,
        net: Some("A".into()),
    };
    let (result, aside) = run(vec![via(None), arc.clone()]);
    assert_eq!(result.nets.get("A"), Some(&1));
    assert_eq!(aside, 1);
    // A via that stays on the top layer leaves the bottom one whole.
    let (result, aside) = run(vec![via(Some((0, 0))), arc]);
    assert_eq!(result.nets.get("A"), Some(&2));
    assert_eq!(aside, 0);
}
