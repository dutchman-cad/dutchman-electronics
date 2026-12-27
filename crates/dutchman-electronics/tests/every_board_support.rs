//! Tests of what the `every_board_*.rs` tests are built from: the measures of a shape, the list of
//! differences, the objects that a note names, and the changed boards. A mistake there would hide
//! a loss or report one that is none. The boards here are made in code, with numbers that anyone
//! can check by hand.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "easyeda",
    feature = "librepcb",
    feature = "gencad",
    feature = "fritzing"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{
    Board, Contour, CopperItem, LayerKind, PadShape, Placement, Point, Pour, PourFill, ReadOutcome,
    Segment, Side,
};
use dutchman_board_core::{Note, Severity, Stage};
use dutchman_electronics::convert::Target;
use every_board::{fail_with, write, Scratch};
use std::collections::BTreeSet;
use std::f64::consts::PI;

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/changed_board.rs"]
mod changed_board;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/made_board.rs"]
mod made_board;
#[path = "support/note_paths.rs"]
mod note_paths;

use board_pieces::{bounds, differences, layer_label, measures, pieces, Piece};
use changed_board::{changed, reordered, Change};
use made_board::{add_all_copper, board, drawn_layer, owned, pad, part, square, track, via};
use note_paths::Named;

/// Far below any size here, and far above what an `f64` rounds to.
const NEAR: f64 = 1e-9;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < NEAR
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn arc(center: Point, radius: f64, start_deg: f64, end_deg: f64) -> Segment {
    Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise: false,
    }
}

fn read(board: Board) -> ReadOutcome {
    ReadOutcome {
        board,
        ..ReadOutcome::default()
    }
}

#[test]
fn a_shape_has_the_area_and_the_moments_of_its_formula() {
    // A square of 10 with a hole of 2 around (3, 5): the hole takes 4 mm² away, 2 mm to the left
    // of the middle.
    let mut hole = square(2.0);
    for segment in &mut hole.segments {
        if let Segment::Line { from, to } = segment {
            for p in [from, to] {
                *p = at(p.x + 2.0, p.y + 4.0);
            }
        }
    }
    let plate = square(10.0);
    let all = measures(&[&plate], &[&hole]).unwrap();
    assert!(near(all.area, 96.0), "{all:?}");
    assert!(near(all.moments[0], 8.0), "{all:?}");
    assert!(near(all.moments[1], 0.0), "{all:?}");
    assert!(near(all.edge, 48.0), "{all:?}");

    // A whole circle in one piece.
    let circle = Contour {
        segments: vec![arc(at(4.0, -3.0), 2.0, 30.0, 390.0)],
    };
    let all = measures(&[&circle], &[]).unwrap();
    assert!(near(all.area, 4.0 * PI), "{all:?}");
    assert!(near(all.low.x, 2.0) && near(all.high.y, -1.0), "{all:?}");
    assert!(
        near(all.moments[0], 0.0) && near(all.moments[1], 0.0),
        "{all:?}"
    );

    // The upper half of it: its center of area is 4 r / (3 π) above the straight side, and the
    // bounds have their middle at r / 2.
    let half = Contour {
        segments: vec![
            arc(at(0.0, 0.0), 2.0, 0.0, 180.0),
            Segment::Line {
                from: at(-2.0, 0.0),
                to: at(2.0, 0.0),
            },
        ],
    };
    let all = measures(&[&half], &[]).unwrap();
    assert!(near(all.area, 2.0 * PI), "{all:?}");
    let above = 8.0 / (3.0 * PI) - 1.0;
    assert!(near(all.moments[1], 2.0 * PI * above), "{all:?}");
    assert!(near(all.edge, 2.0 * PI + 4.0), "{all:?}");
}

#[test]
fn the_direction_and_the_start_of_a_contour_change_nothing() {
    let shape = square(3.0);
    let mut other = shape.clone();
    other.segments.rotate_left(1);
    other.segments.reverse();
    for segment in &mut other.segments {
        if let Segment::Line { from, to } = segment {
            std::mem::swap(from, to);
        }
    }
    let [a, b] = [&shape, &other].map(|c| measures(&[c], &[]).unwrap());
    assert!(near(a.area, 9.0) && near(b.area, 9.0), "{a:?} {b:?}");
    let same = a.moments.iter().zip(&b.moments).all(|(a, b)| near(*a, *b));
    assert!(same, "{a:?} {b:?}");
}

/// The label and the numbers of the pieces of one board against those of another.
fn lost(expected: &Board, found: &Board) -> Vec<String> {
    differences(
        &pieces(&read(expected.clone())),
        &pieces(&read(found.clone())),
    )
}

#[test]
fn a_difference_is_found_and_a_reversed_track_is_none() {
    let mut own = board(10.0, 2);
    let ends = [at(1.0, 1.0), at(4.0, 3.0)];
    own.copper.push(track(0, ends, 0.25, "A"));
    let mut other = own.clone();
    other.copper[0] = track(0, [ends[1], ends[0]], 0.25, "A");
    assert_eq!(lost(&own, &other), Vec::<String>::new());

    // Another net, another layer, another width, a mirrored place, and one more of the same.
    let wrong = [
        vec![track(0, ends, 0.25, "B")],
        vec![track(1, ends, 0.25, "A")],
        vec![track(0, ends, 0.26, "A")],
        vec![track(0, [at(1.0, 3.0), at(4.0, 1.0)], 0.25, "A")],
    ];
    for copper in wrong {
        other.copper = copper;
        let found = lost(&own, &other);
        assert_eq!(found.len(), 2, "{found:?}");
    }
    other.copper = vec![own.copper[0].clone(), own.copper[0].clone()];
    let found = lost(&own, &other);
    assert!(
        found.len() == 1 && found[0].starts_with("not expected"),
        "{found:?}"
    );
    other.copper.clear();
    let found = lost(&own, &other);
    assert!(
        found.len() == 1 && found[0].starts_with("missing"),
        "{found:?}"
    );
}

#[test]
fn a_drawn_layer_without_a_side_keeps_its_name_in_the_labels() {
    let mut own = board(10.0, 2);
    let all = add_all_copper(&mut own);
    own.layers.push(drawn_layer("Notes"));
    assert_eq!(layer_label(&own, all), "all copper");
    assert!(layer_label(&own, all + 1).contains("Notes"));
    assert_eq!(layer_label(&own, 0), "copper 1");
    assert_eq!(layer_label(&own, 1), "copper 2");
}

/// A plated pad on all layers of a board of three copper layers, the middle one a plane.
fn over_a_plane() -> Board {
    let mut own = board(10.0, 3);
    own.layers[1].kind = LayerKind::Plane;
    let all = add_all_copper(&mut own);
    own.copper
        .push(pad(all, at(5.0, 5.0), 2.0, Some(1.0), "GND"));
    own
}

#[test]
fn a_drilled_pad_has_no_copper_of_its_own_on_a_plane() {
    let labels = |board: &Board| -> Vec<String> {
        let all = pieces(&read(board.clone())).into_iter();
        let pads = all.map(|piece: Piece| piece.label);
        pads.filter(|label| label.starts_with("pad on")).collect()
    };
    let mut own = over_a_plane();
    let found = labels(&own);
    assert_eq!(found.len(), 2, "{found:?}");
    // The same board with an inner layer that is no plane has the pad there too.
    own.layers[1].kind = LayerKind::Copper;
    let found = labels(&own);
    assert_eq!(found.len(), 3, "{found:?}");
}

fn about(path: &str) -> Note {
    Note::new("target.feature_dropped", Stage::Encode, "It is lost.").with_path(path)
}

/// A board of two parts with a pad each, a loose pad, a track on the bottom, and a pour of one
/// area: copper 0 to 4.
fn with_parts() -> Board {
    let mut own = board(20.0, 2);
    for (i, name) in ["U1", "U2"].into_iter().enumerate() {
        let place = at(5.0 + 5.0 * i as f64, 5.0);
        own.components.push(part(name, "TINY", place));
        let own_pad = pad(0, place, 1.0, None, "N");
        own.copper.push(owned(own_pad, name));
    }
    own.copper.push(pad(0, at(5.0, 10.0), 1.0, None, "N"));
    let ends = [at(1.0, 15.0), at(9.0, 15.0)];
    own.copper.push(track(1, ends, 0.25, "N"));
    own.copper.push(CopperItem::Region {
        layer: 0,
        contour: square(4.0),
        holes: Vec::new(),
        net: Some("N".into()),
    });
    own.pours.push(Pour {
        outline: square(4.0),
        layers: BTreeSet::from([0]),
        net: Some("N".into()),
        fill: PourFill::Solid,
        copper: vec![4],
        clearance: None,
        thermal: None,
        min_width: None,
        islands: None,
        priority: None,
    });
    own
}

#[test]
fn a_note_excuses_only_what_it_says_is_gone() {
    let own = with_parts();
    // The path of a note, and the copper that may be gone after it.
    let cases: [(&str, &[usize]); 14] = [
        ("/copper/3", &[3]),
        ("/copper/2/size", &[2]),
        // The pad is there, in a part that is added for it.
        ("/copper/2/owner", &[]),
        ("/copper/2/number", &[]),
        ("/components/1", &[1]),
        ("/components/1/designator", &[]),
        ("/layers/1", &[]),
        ("/pours/0", &[]),
        ("/boards/board/layers/layer-1", &[3]),
        ("/boards/board/components/component-0", &[0]),
        ("/boards/board/components/component-0/pads/pad-0/net", &[]),
        ("/boards/board/zones/pour-0", &[4]),
        ("/boards/board/zones/pour-0/priority", &[]),
        // A net that looks like a track.
        ("/boards/board/nets/net-copper-3", &[]),
    ];
    for (path, expected) in cases {
        let named = Named::by(&[about(path)], &own);
        let found: Vec<usize> = named.copper.iter().copied().collect();
        assert_eq!(found, expected, "{path}");
    }
    let net = about("/boards/board/components/component-0/pads/pad-0/net");
    let named = Named::by(&[net], &own);
    assert_eq!(named.netless, BTreeSet::from([0]));

    // A note about nothing lost excuses nothing.
    let mut note = about("/copper/3");
    note.severity = Severity::Info;
    assert!(Named::by(&[note], &own).copper.is_empty());
}

#[test]
fn the_parts_of_a_path_are_the_names_themselves() {
    assert_eq!(note_paths::parts("/a/b~1c/~01"), ["a", "b/c", "~1"]);
}

fn the_part(board: &Board) -> &Placement {
    board.components.first().unwrap()
}

#[test]
fn a_changed_board_has_its_objects_where_a_hand_would_put_them() {
    let mut own = board(10.0, 4);
    own.components.push(part("U1", "TINY", at(2.0, 3.0)));
    own.components[0].rotation_deg = 30.0;
    let ends = [at(1.0, 1.0), at(4.0, 1.0)];
    own.copper.push(track(1, ends, 0.25, "A"));
    own.copper.push(via(at(6.0, 7.0), 0.6, 0.3, Some((0, 1))));

    let turned = changed(&own, Change::Turned);
    let placed = the_part(&turned);
    assert!(near(placed.at.x, -3.0) && near(placed.at.y, 2.0));
    assert!(near(placed.rotation_deg, 120.0));

    let over = changed(&own, Change::Mirrored);
    let placed = the_part(&over);
    assert!(near(placed.at.x, 2.0) && near(placed.at.y, -3.0));
    assert!(near(placed.rotation_deg, -30.0));
    assert_eq!(placed.side, Side::Bottom);
    // The second of four copper layers is the third from the other side.
    let CopperItem::Track { layer, .. } = &over.copper[0] else {
        panic!("{:?}", over.copper[0]);
    };
    assert_eq!(layer_label(&over, *layer), "copper 3");
    let CopperItem::Via { layers, .. } = &over.copper[1] else {
        panic!("{:?}", over.copper[1]);
    };
    let (first, last) = layers.unwrap();
    let ends = [first, last].map(|layer| layer_label(&over, layer));
    assert_eq!(ends, ["copper 3", "copper 4"]);
    let (low, high) = bounds(&[&over.outline.outer]).unwrap();
    assert!(near(low.y, -10.0) && near(high.y, 0.0));
}

/// A pad on one face may say something of a bottom, which the board model ignores. The other face
/// of the board must not get it.
#[test]
fn a_mirrored_pad_on_one_face_keeps_its_shape() {
    let mut own = board(10.0, 2);
    let all = add_all_copper(&mut own);
    for (layer, x) in [(0, 2.0), (all, 6.0)] {
        let mut item = pad(layer, at(x, 5.0), 1.0, None, "A");
        if let CopperItem::Pad { bottom, .. } = &mut item {
            *bottom = Some((PadShape::Round, 2.0, 2.0));
        }
        own.copper.push(item);
    }
    let over = changed(&own, Change::Mirrored);
    let sizes: Vec<f64> = over
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Pad { size_x, .. } => Some(*size_x),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [1.0, 2.0]);
}

#[test]
fn a_board_in_another_order_holds_the_same_with_every_index_in_place() {
    let own = with_parts();
    let other = reordered(&own);
    assert_eq!(lost(&own, &other), Vec::<String>::new());
    assert_eq!(other.components[0].designator, "U2");
    let filled = &other.copper[other.pours[0].copper[0]];
    assert!(matches!(filled, CopperItem::Region { .. }), "{filled:?}");
}

/// A board with one of each thing that a turn can get wrong: a span to an inner layer, a pad with
/// another bottom and one with a shape of its own on an inner layer, and a part on the bottom.
fn of_each() -> Board {
    let mut own = board(20.0, 4);
    let all = add_all_copper(&mut own);
    own.copper.push(via(at(4.0, 4.0), 0.6, 0.3, None));
    own.copper.push(via(at(6.0, 4.0), 0.6, 0.3, Some((0, 1))));
    for (row, y) in [(0, 8.0), (1, 9.0), (2, 10.0), (3, 11.0)] {
        let ends = [at(3.0, y), at(9.0, y + 0.5)];
        own.copper.push(track(row, ends, 0.2, &format!("N{row}")));
    }
    own.copper.push(CopperItem::TrackArc {
        layer: 0,
        center: at(14.0, 4.0),
        radius: 2.0,
        start_deg: 10.0,
        end_deg: 100.0,
        width: 0.2,
        net: Some("ARC".into()),
    });
    let mut upper = part("U1", "UPPER", at(5.0, 15.0));
    upper.rotation_deg = 30.0;
    let mut lower = part("U2", "LOWER", at(14.0, 15.0));
    lower.side = Side::Bottom;
    own.components.extend([upper, lower]);

    let mut through = pad(all, at(5.0, 15.0), 1.6, Some(0.8), "P");
    if let CopperItem::Pad {
        bottom,
        rotation_deg,
        inner,
        ..
    } = &mut through
    {
        *bottom = Some((PadShape::Round, 2.0, 2.0));
        *rotation_deg = 30.0;
        let shape = board_model::pad_outline(PadShape::Round, 1.2, 1.2, at(5.0, 15.0), 0.0);
        inner.push((1, vec![shape]));
    }
    own.copper.push(owned(through, "U1"));
    let mut surface = pad(3, at(14.0, 15.0), 1.0, None, "P");
    if let CopperItem::Pad { size_x, .. } = &mut surface {
        *size_x = 2.0;
    }
    own.copper.push(owned(surface, "U2"));
    own
}

/// [`of_each`] in another place converts to the same new board in that place.
#[test]
fn a_made_board_converts_the_same_in_every_place_and_order() {
    let own = of_each();
    let mut wrong = Vec::new();
    for target in [Target::Kicad, Target::Tscircuit] {
        let first = write(&read(own.clone()), false, target).unwrap();
        for change in [Change::Moved, Change::Turned, Change::Mirrored] {
            let other = write(&read(changed(&own, change)), false, target).unwrap();
            let expected = changed(&first.back.board, change);
            let found = lost(&expected, &other.back.board);
            wrong.extend(found.iter().map(|w| format!("{target:?}, {change:?}: {w}")));
        }
        let other = write(&read(reordered(&own)), false, target).unwrap();
        let found = lost(&first.back.board, &other.back.board);
        wrong.extend(found.iter().map(|w| format!("{target:?}, reordered: {w}")));
    }
    fail_with(&wrong, "a made board");
}

#[test]
fn two_folders_with_names_alike_are_apart() {
    let [first, second] = ["a-b", "a_b"].map(Scratch::new);
    assert_ne!(first.0, second.0);
    assert!(first.0.is_dir() && second.0.is_dir());
}
