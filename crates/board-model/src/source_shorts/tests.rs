use super::*;
use crate::{Layer, StackPosition, ViaProtection};

fn layer(name: &str, side: Option<Side>, depth: f64) -> Layer {
    Layer {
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
    }
}

/// Layer 0 is the top, 1 an inner layer, 2 the bottom.
fn board(copper: Vec<CopperItem>) -> Board {
    Board {
        layers: vec![
            layer("F.Cu", Some(Side::Top), 0.0),
            layer("In1.Cu", None, 0.5),
            layer("B.Cu", Some(Side::Bottom), 1.5),
        ],
        copper,
        ..Board::default()
    }
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn track(layer: usize, net: &str, from: (f64, f64), to: (f64, f64)) -> CopperItem {
    CopperItem::Track {
        layer,
        from: at(from.0, from.1),
        to: at(to.0, to.1),
        width: 0.2,
        net: Some(net.into()),
    }
}

fn pad(net: &str, x: f64, number: &str) -> CopperItem {
    CopperItem::Pad {
        number: Some(number.into()),
        net: Some(net.into()),
        inner: vec![],
        layer: 0,
        at: at(x, 0.0),
        shape: PadShape::Rectangle,
        size_x: 1.0,
        size_y: 1.0,
        bottom: None,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: Some("J1".into()),
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

fn via(net: &str, x: f64, y: f64) -> CopperItem {
    CopperItem::Via {
        protection: ViaProtection::default(),
        net: Some(net.into()),
        at: at(x, y),
        diameter: 0.6,
        drill: 0.3,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers: None,
    }
}

fn square(x: f64, half: f64) -> Contour {
    let corners = [
        at(x - half, -half),
        at(x + half, -half),
        at(x + half, half),
        at(x - half, half),
    ];
    let segments = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(&from, &to)| Segment::Line { from, to })
        .collect();
    Contour { segments }
}

fn drawing(from: (f64, f64), to: (f64, f64)) -> Graphic {
    Graphic::Line {
        layer: 0,
        from: at(from.0, from.1),
        to: at(to.0, to.1),
        width: 0.2,
        owner: None,
    }
}

fn said(board: &Board) -> Vec<String> {
    check(board, Filled::Nothing, false)
        .into_iter()
        .map(|found| {
            assert_eq!(found.note.severity, Severity::Warning);
            found.note.message
        })
        .collect()
}

#[test]
fn crossing_tracks_are_named_with_layer_and_place() {
    let board = board(vec![
        track(0, "A", (0.0, 3.0), (2.0, 3.0)),
        track(0, "B", (1.0, 2.0), (1.0, 4.0)),
    ]);
    assert_eq!(
        said(&board),
        [
            "Nets A and B touch on F.Cu at (1.000, 3.000) mm in the source file itself; kept as \
             it is. Please check this place before making the board"
        ]
    );
    let down = check(&board, Filled::Nothing, true);
    assert!(down
        .iter()
        .any(|n| n.note.message.contains("(1.000, -3.000) mm")));
}

#[test]
fn a_via_on_a_pad_of_another_net_is_one_place() {
    let notes = said(&board(vec![pad("GND", 0.0, "1"), via("5V", 0.6, 0.0)]));
    assert_eq!(notes.len(), 1);
    assert!(notes[0].starts_with("Nets 5V and GND touch on F.Cu at ("));
    assert!(notes[0].ends_with("Please check this place before making the board"));
}

#[test]
fn further_places_are_counted() {
    let notes = said(&board(vec![
        track(0, "A", (0.0, 0.0), (6.0, 0.0)),
        track(0, "B", (1.0, -1.0), (1.0, 1.0)),
        track(0, "B", (3.0, -1.0), (3.0, 1.0)),
        track(0, "B", (5.0, -1.0), (5.0, 1.0)),
    ]));
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("mm and at 2 more places in the source file itself"));
}

#[test]
fn a_drawing_without_a_net_joins_two_nets() {
    let mut joined = board(vec![pad("A", 0.0, "1"), pad("B", 3.0, "2")]);
    joined.graphics = vec![drawing((0.0, 0.0), (3.0, 0.0))];
    let notes = said(&joined);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].starts_with("Copper without a net joins nets A and B on F.Cu at ("));
}

#[test]
fn nets_joined_within_one_part_get_milder_words() {
    let of = |name: Option<&str>| {
        let mut line = drawing((0.0, 0.0), (3.0, 0.0));
        if let Graphic::Line { owner, .. } = &mut line {
            *owner = name.map(str::to_string);
        }
        line
    };
    // A net tie: two pads of J1 and its own copper drawing between them, with a track that
    // reaches both the first pad and the drawing.
    let mut tie = board(vec![
        pad("A", 0.0, "1"),
        pad("B", 3.0, "2"),
        track(0, "A", (-2.0, 0.0), (0.6, 0.0)),
    ]);
    tie.graphics = vec![of(Some("J1"))];
    let notes = said(&tie);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("The source file joins nets A and B within one part on F.Cu at ("));
    assert!(notes[0].ends_with("solder jumpers, and antennas do by design; kept as it is"));
    // Two pads of one part that overlap.
    let notes = said(&board(vec![pad("A", 0.0, "1"), pad("B", 0.5, "2")]));
    assert!(notes[0].starts_with("The source file joins nets A and B within one part"));
    // A drawing of another part, and one of no part, are no net tie.
    for owner in [Some("J2"), None] {
        tie.graphics = vec![of(owner)];
        let notes = said(&tie);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("Copper without a net joins nets A and B on F.Cu"));
    }
    // A pair that also touches elsewhere needs a look.
    tie.graphics = vec![of(Some("J1"))];
    tie.copper.push(track(0, "A", (9.0, 0.0), (11.0, 0.0)));
    tie.copper.push(track(0, "B", (10.0, -1.0), (10.0, 1.0)));
    let notes = said(&tie);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("Nets A and B touch on F.Cu at (10.000, 0.000) mm and at 1 more"));
}

#[test]
fn a_drawing_on_one_net_is_not_a_short() {
    let mut one = board(vec![
        pad("A", 0.0, "1"),
        pad("A", 3.0, "2"),
        pad("B", 9.0, "3"),
    ]);
    one.graphics = vec![drawing((0.0, 0.0), (3.0, 0.0))];
    assert!(said(&one).is_empty());
}

#[test]
fn close_copper_and_other_layers_do_not_touch() {
    let close = board(vec![
        track(0, "A", (0.0, 0.0), (2.0, 0.0)),
        track(0, "B", (0.0, 0.201), (2.0, 0.201)),
        track(2, "C", (1.0, -1.0), (1.0, 1.0)),
    ]);
    assert!(said(&close).is_empty());
    let touching = board(vec![
        track(0, "A", (0.0, 0.0), (2.0, 0.0)),
        track(0, "B", (0.0, 0.2), (2.0, 0.2)),
    ]);
    assert_eq!(said(&touching).len(), 1);
}

#[test]
fn a_round_pad_is_compared_by_its_circle() {
    let mut round = pad("A", 0.0, "1");
    if let CopperItem::Pad { shape, .. } = &mut round {
        *shape = PadShape::Round;
    }
    // Inside the pad's box, outside its circle.
    let corner = track(0, "B", (0.5, 0.5), (2.0, 0.5));
    assert!(said(&board(vec![round, corner])).is_empty());
}

#[test]
fn equal_pad_numbers_on_two_nets_are_named() {
    assert_eq!(
        said(&board(vec![pad("A", 0.0, "2"), pad("B", 3.0, "2")])),
        [
            "Part J1 has 2 pads numbered 2 on different nets (A and B) in the source file; \
             KiCad reports them as a short"
        ]
    );
    let same = board(vec![
        pad("A", 0.0, "2"),
        pad("A", 3.0, "2"),
        pad("B", 6.0, "3"),
    ]);
    assert!(said(&same).is_empty());
    // KiCad reports a pad without a net beside one with a net too.
    let bare = board(vec![
        pad("A", 0.0, "2"),
        pad("", 3.0, "2"),
        pad("B", 6.0, "3"),
    ]);
    assert_eq!(
        said(&bare),
        [
            "Part J1 has 2 pads numbered 2 on different nets (no net and A) in the source file; \
             KiCad reports them as a short"
        ]
    );
}

#[test]
fn a_fill_that_we_worked_out_is_not_the_sources() {
    let filled = board(vec![
        CopperItem::Region {
            layer: 0,
            contour: square(0.0, 2.0),
            holes: vec![],
            net: Some("A".into()),
        },
        track(0, "B", (-1.0, 0.0), (1.0, 0.0)),
    ]);
    assert_eq!(said(&filled).len(), 1);
    assert!(check(&filled, Filled::Regions, false).is_empty());
    let mut plane = filled;
    for layer in &mut plane.layers {
        layer.kind = LayerKind::Plane;
    }
    assert!(check(&plane, Filled::Planes, false).is_empty());
}

#[test]
fn copper_in_a_hole_of_an_area_does_not_touch_it() {
    let holed = board(vec![
        CopperItem::Region {
            layer: 0,
            contour: square(0.0, 3.0),
            holes: vec![square(0.0, 2.0)],
            net: Some("A".into()),
        },
        track(0, "B", (-1.0, 0.0), (1.0, 0.0)),
    ]);
    assert!(said(&holed).is_empty());
}

#[test]
fn an_inner_ring_counts_only_where_a_track_joins_it() {
    // An inner fill comes closer to the via than its ring, but not to its hole.
    let fill = CopperItem::Region {
        layer: 1,
        contour: square(0.0, 3.0),
        holes: vec![square(0.0, 0.2)],
        net: Some("A".into()),
    };
    let bare = board(vec![fill.clone(), via("B", 0.0, 0.0)]);
    let notes = said(&bare);
    assert!(notes.is_empty(), "{notes:?}");
    let joined = board(vec![
        fill,
        via("B", 0.0, 0.0),
        track(1, "B", (0.0, 0.0), (0.05, 0.0)),
    ]);
    assert_eq!(said(&joined).len(), 1);
}

#[test]
fn a_short_points_at_its_copper_at_every_place() {
    let copper = |board: &Board| -> Vec<MarkedItem> {
        let found = check(board, Filled::Nothing, false);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].more, 0);
        found[0].copper.clone()
    };
    let two_places = board(vec![
        track(0, "A", (0.0, 0.0), (6.0, 0.0)),
        track(0, "A", (0.0, 5.0), (6.0, 5.0)),
        via("B", 1.0, 0.0),
        track(0, "B", (3.0, -1.0), (3.0, 1.0)),
    ]);
    // The second track of A touches nothing.
    assert_eq!(copper(&two_places), [0, 2, 3].map(MarkedItem::Copper));
    // A drawing without a net joins two pads, and is named with them.
    let mut joined = board(vec![
        pad("A", 0.0, "1"),
        pad("A", 9.0, "3"),
        pad("B", 3.0, "2"),
    ]);
    joined.graphics = vec![drawing((0.0, 0.0), (3.0, 0.0))];
    assert_eq!(
        copper(&joined),
        [
            MarkedItem::Copper(0),
            MarkedItem::Copper(2),
            MarkedItem::Graphic(0)
        ]
    );
    // A note about a part points at no copper.
    let twins = board(vec![pad("A", 0.0, "2"), pad("B", 3.0, "2")]);
    assert!(copper(&twins).is_empty());
}

#[test]
fn a_note_points_at_a_bounded_number_of_items() {
    let mut items = vec![track(0, "A", (0.0, 0.0), (200.0, 0.0))];
    items.extend((0..150).map(|i| {
        let x = f64::from(i) + 0.5;
        track(0, "B", (x, -1.0), (x, 1.0))
    }));
    let found = check(&board(items), Filled::Nothing, false);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].copper.len(), found[0].more), (MOST_COPPER, 51));
}

#[test]
fn only_the_first_pairs_are_named() {
    let copper = (0..25)
        .flat_map(|i| {
            let x = f64::from(i) * 5.0;
            [
                track(0, &format!("A{i:02}"), (x, 0.0), (x + 2.0, 0.0)),
                track(0, &format!("B{i:02}"), (x + 1.0, -1.0), (x + 1.0, 1.0)),
            ]
        })
        .collect();
    let notes = said(&board(copper));
    assert_eq!(notes.len(), 21);
    assert_eq!(
        notes.last().map(String::as_str),
        Some(
            "5 more pair(s) of nets touch or are joined in the source file itself and are not \
             named here"
        )
    );
}

/// A mechanical layer has no side and no position, as the layer that stands for all copper has.
#[test]
fn a_drawing_on_a_mechanical_layer_joins_no_nets() {
    let mut board = board(vec![
        track(0, "A", (0.0, 0.0), (0.0, 2.0)),
        track(0, "B", (1.0, 0.0), (1.0, 2.0)),
        track(2, "C", (2.0, 0.0), (2.0, 2.0)),
    ]);
    for (name, kind) in [
        ("Mechanical 1", LayerKind::Other),
        ("Multi-Layer", LayerKind::Copper),
    ] {
        board.layers.push(Layer {
            kind,
            side: None,
            position: None,
            ..layer(name, None, 0.0)
        });
    }
    let line = |on: usize| Graphic::Line {
        layer: on,
        from: at(-1.0, 1.0),
        to: at(3.0, 1.0),
        width: 0.2,
        owner: None,
    };
    board.graphics = vec![line(3)];
    assert_eq!(said(&board), Vec::<String>::new());
    // The same line on all copper joins the nets of both faces.
    board.graphics = vec![line(4)];
    assert_eq!(said(&board).len(), 3);
}

#[test]
fn a_used_up_budget_is_said() {
    let crossing = board(vec![
        track(0, "A", (0.0, 0.0), (2.0, 0.0)),
        track(0, "B", (1.0, -1.0), (1.0, 1.0)),
    ]);
    let notes = check_within(&crossing, Filled::Nothing, false, 0);
    assert_eq!(notes.len(), 1);
    assert!(notes[0]
        .note
        .message
        .starts_with("Shorts in the source file itself were not checked completely"));
}

/// Overlapping holes stay holes here too, and the halves of an area that its holes cut in two
/// join nothing with each other.
#[test]
fn overlapping_holes_of_an_area_stay_holes() {
    let area = |net: Option<&str>, holes| CopperItem::Region {
        layer: 0,
        contour: square(0.0, 5.0),
        holes,
        net: net.map(str::to_owned),
    };
    let inside = track(0, "B", (-0.1, 0.0), (0.1, 0.0));
    for holes in [
        vec![square(-0.5, 1.0), square(0.5, 1.0)],
        vec![square(0.0, 1.0); 2],
        vec![square(0.0, 1.0), square(0.0, 2.0)],
    ] {
        let clear = board(vec![area(Some("A"), holes.clone()), inside.clone()]);
        assert_eq!(said(&clear), Vec::<String>::new());
        let mut short = clear;
        short.copper.push(track(0, "B", (4.0, 0.0), (4.5, 0.0)));
        assert_eq!(said(&short).len(), 1);
    }
    // Outside the outline, in a hole that reaches past it.
    let past = board(vec![
        area(Some("A"), vec![square(5.0, 2.0)]),
        track(0, "B", (6.0, 0.0), (6.5, 0.0)),
    ]);
    assert_eq!(said(&past), Vec::<String>::new());
    // Copper without a net joins A and B, but not across a cut.
    let ends = |holes| {
        board(vec![
            area(None, holes),
            track(0, "A", (-4.0, 0.0), (-3.0, 0.0)),
            track(0, "B", (3.0, 0.0), (4.0, 0.0)),
        ])
    };
    let slit = |low: f64, high: f64| {
        let corners = [at(-0.5, low), at(0.5, low), at(0.5, high), at(-0.5, high)];
        Contour {
            segments: corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        }
    };
    assert_eq!(said(&ends(vec![slit(-6.0, 1.0)])).len(), 1);
    let cut = ends(vec![slit(-6.0, 1.0), slit(0.0, 6.0)]);
    assert_eq!(said(&cut), Vec::<String>::new());
}
