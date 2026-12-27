//! Very small and very large boards, tracks, and holes, and a board of 32 copper layers, come
//! back as they were, or a note names what does not.
//!
//! The boards are made in code. All their numbers are whole nanometers.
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

use board_model::{copper_number, Board, CopperItem, Hole, Point, ReadOutcome, Side};
use dutchman_electronics::convert::Target;
use every_board::{fail_with, write};

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/made_board.rs"]
mod made_board;
#[path = "support/note_paths.rs"]
mod note_paths;

use board_pieces::bounds;
use made_board::{add_all_copper, board, owned, pad, part, track, via};
use note_paths::Named;

const TARGETS: [Target; 2] = [Target::Kicad, Target::Tscircuit];

/// Millimeters: the smallest size in these boards.
const NANOMETER: f64 = 1e-6;

/// Two numbers of these boards that differ at all differ by a nanometer, so numbers closer than
/// half of that are one number.
fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() < NANOMETER / 2.0
}

fn is_at(a: Point, b: Point) -> bool {
    is_same(a.x, b.x) && is_same(a.y, b.y)
}

/// The layer by its face or its number, as both boards know it.
fn layer(board: &Board, row: usize) -> String {
    match board.layers[row].side {
        Some(Side::Top) => "top".into(),
        Some(Side::Bottom) => "bottom".into(),
        None => match copper_number(&board.layers, row) {
            Some(number) => format!("copper {number}"),
            None => "all copper".into(),
        },
    }
}

/// Whether two items of two boards are the same copper.
fn is_equal(board: &Board, item: &CopperItem, other: &Board, back: &CopperItem) -> bool {
    if item.net() != back.net() {
        return false;
    }
    match (item, back) {
        (
            CopperItem::Track {
                layer: a,
                from,
                to,
                width,
                ..
            },
            CopperItem::Track {
                layer: b,
                from: start,
                to: end,
                width: wide,
                ..
            },
        ) => {
            let along = is_at(*from, *start) && is_at(*to, *end);
            let against = is_at(*from, *end) && is_at(*to, *start);
            layer(board, *a) == layer(other, *b) && (along || against) && is_same(*width, *wide)
        }
        (
            CopperItem::Via {
                at,
                diameter,
                drill,
                layers,
                ..
            },
            CopperItem::Via {
                at: place,
                diameter: ring,
                drill: hole,
                layers: span,
                ..
            },
        ) => {
            let ends = |board: &Board, span: &Option<(usize, usize)>| {
                // No span is one from face to face.
                let mut ends = span.map_or(["bottom".into(), "top".into()], |(a, b)| {
                    [layer(board, a), layer(board, b)]
                });
                ends.sort();
                ends
            };
            is_at(*at, *place)
                && is_same(*diameter, *ring)
                && is_same(*drill, *hole)
                && ends(board, layers) == ends(other, span)
        }
        (
            CopperItem::Pad {
                layer: a,
                at,
                shape,
                size_x,
                size_y,
                hole,
                plated,
                ..
            },
            CopperItem::Pad {
                layer: b,
                at: place,
                shape: back,
                size_x: x,
                size_y: y,
                hole: drilled,
                plated: lined,
                ..
            },
        ) => {
            let hole = match (hole, drilled) {
                (Some(Hole::Round { diameter: a }), Some(Hole::Round { diameter: b })) => {
                    is_same(*a, *b)
                }
                (None, None) => true,
                _ => false,
            };
            layer(board, *a) == layer(other, *b)
                && is_at(*at, *place)
                && shape == back
                && is_same(*size_x, *x)
                && is_same(*size_y, *y)
                && hole
                && plated == lined
        }
        _ => false,
    }
}

/// Converts a board both ways and fails when something of it is neither there nor named.
fn check(what: &str, board: Board) {
    let read = ReadOutcome {
        board,
        ..ReadOutcome::default()
    };
    let board = &read.board;
    let mut wrong = Vec::new();
    for target in TARGETS {
        let new = match write(&read, false, target) {
            Ok(new) => new,
            Err(why) => {
                wrong.push(format!("{target:?}: refused: {why}"));
                continue;
            }
        };
        let back = &new.back.board;
        let named = Named::by(&new.notes, board);
        for (i, item) in board.copper.iter().enumerate() {
            let there = |other: &CopperItem| is_equal(board, item, back, other);
            let count = back.copper.iter().filter(|other| there(other)).count();
            if count != 1 && !named.copper.contains(&i) {
                wrong.push(format!(
                    "{target:?}: copper {i} is there {count} time(s), and no note names it: \
                     {item:?}"
                ));
            }
        }
        // Copper that nothing in the source stands for.
        for other in &back.copper {
            let of_source = |item: &CopperItem| is_equal(board, item, back, other);
            if named.copper.is_empty() && !board.copper.iter().any(of_source) {
                wrong.push(format!("{target:?}: this copper is new: {other:?}"));
            }
        }
        let edges = [board, back].map(|board| bounds(&[&board.outline.outer]));
        let same_edges = match edges {
            [Some((low, high)), Some((left, right))] => is_at(low, left) && is_at(high, right),
            _ => false,
        };
        if !same_edges {
            wrong.push(format!("{target:?}: the edges are {edges:?}"));
        }
        for own in &board.components {
            let same = |other: &&board_model::Placement| {
                other.designator == own.designator && is_at(other.at, own.at)
            };
            if back.components.iter().filter(same).count() != 1 {
                wrong.push(format!("{target:?}: part {:?} moved", own.designator));
            }
        }
    }
    fail_with(&wrong, what);
}

/// A part with a pad, a track, and a via, all in proportion to the board.
fn in_proportion(size: f64) -> Board {
    let mut board = board(size, 2);
    let at = |x: f64, y: f64| Point {
        x: size * x,
        y: size * y,
    };
    let own = pad(0, at(0.25, 0.25), size / 10.0, None, "N1");
    board.components.push(part("U1", "SMALL", at(0.25, 0.25)));
    board.copper.push(owned(own, "U1"));
    let ends = [at(0.25, 0.25), at(0.75, 0.25)];
    board.copper.push(track(0, ends, size / 20.0, "N1"));
    board
        .copper
        .push(via(at(0.75, 0.75), size / 10.0, size / 20.0, None));
    board
}

#[test]
fn a_board_of_a_tenth_of_a_millimeter() {
    check("a board of 0.1 mm", in_proportion(0.1));
}

#[test]
fn a_board_of_a_meter() {
    check("a board of 1,000 mm", in_proportion(1_000.0));
}

/// A large board with the smallest things in its far corner, where a number has the fewest
/// digits left.
#[test]
fn small_copper_at_the_far_corner_of_a_large_board() {
    let mut board = board(1_000.0, 2);
    let corner = |x: f64, y: f64| Point {
        x: 999.0 + x,
        y: 999.0 + y,
    };
    let ends = [corner(0.000_001, 0.000_002), corner(0.500_003, 0.000_002)];
    board.copper.push(track(0, ends, 0.1, "N1"));
    board
        .copper
        .push(via(corner(0.500_001, 0.500_001), 0.100_001, 0.05, None));
    check("small copper on a large board", board);
}

#[test]
fn tracks_of_a_nanometer() {
    let mut board = board(10.0, 2);
    for (row, y) in [(0, 2.0), (1, 4.0)] {
        // Its width is a nanometer, or its width and its length are.
        let long = [Point { x: 1.0, y }, Point { x: 9.0, y }];
        board.copper.push(track(row, long, NANOMETER, "THIN"));
        let y = y + 1.0;
        let short = [
            Point { x: 1.0, y },
            Point {
                x: 1.0 + NANOMETER,
                y,
            },
        ];
        board.copper.push(track(row, short, NANOMETER, "DOT"));
    }
    check("tracks of 1 nm", board);
}

#[test]
fn holes_of_a_twentieth_of_a_millimeter() {
    let mut board = board(10.0, 2);
    let all = add_all_copper(&mut board);
    board
        .copper
        .push(via(Point { x: 2.0, y: 2.0 }, 0.15, 0.05, None));
    let at = Point { x: 5.0, y: 5.0 };
    let own = pad(all, at, 0.15, Some(0.05), "N1");
    board.components.push(part("J1", "TINY", at));
    board.copper.push(owned(own, "J1"));
    check("holes of 0.05 mm", board);
}

/// Each layer has a track of its own net, and there are vias from face to face, from a face to
/// an inner layer, and between inner layers.
#[test]
fn thirty_two_copper_layers() {
    let mut board = board(40.0, 32);
    for row in 0..32 {
        let y = 1.0 + row as f64;
        let ends = [Point { x: 1.0, y }, Point { x: 30.0, y }];
        board
            .copper
            .push(track(row, ends, 0.25, &format!("N{row}")));
    }
    let spans = [None, Some((0, 15)), Some((15, 16)), Some((16, 31))];
    for (i, span) in spans.into_iter().enumerate() {
        let at = Point {
            x: 32.0 + 2.0 * i as f64,
            y: 5.0,
        };
        board.copper.push(via(at, 0.6, 0.3, span));
    }
    check("a board of 32 copper layers", board);
}
