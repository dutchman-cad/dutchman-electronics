//! The order of the copper, drawings, texts, parts, and nets in the source changes nothing but
//! the order in the new file.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "easyeda"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{
    Board, Contour, CopperItem, Layer, LayerKind, Outline, PadShape, Point, ReadOutcome, Segment,
    Side, Stack, StackPosition,
};
use dutchman_electronics::convert::Target;
use every_board::{every_format, fail_with, write, Source};

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/changed_board.rs"]
mod changed_board;
#[path = "support/every_board.rs"]
mod every_board;

use board_pieces::{differences, pieces, Piece};
use changed_board::reordered;

/// The name of the added part of a pad that belongs to no part, before its number.
const STAND_IN: &str = "loose-pad-";

/// The pieces with the numbers of the added parts left out. The numbers are the pads' places in
/// the source, so they change with the order in every board that has such pads. One test below
/// says that on its own, so that it does not hide everything else here.
fn without_numbers(read: &ReadOutcome) -> Vec<Piece> {
    let mut all = pieces(read);
    for piece in &mut all {
        let mut parts = piece.label.split(STAND_IN);
        let mut label = parts.next().unwrap_or_default().to_string();
        for part in parts {
            label.push_str(STAND_IN);
            label.push_str(part.trim_start_matches(|c: char| c.is_ascii_digit()));
        }
        piece.label = label;
    }
    all
}

fn compare(read: &ReadOutcome, from_kicad: bool, target: Target) -> Vec<String> {
    let other = ReadOutcome {
        board: reordered(&read.board),
        ..read.clone()
    };
    let first = write(read, from_kicad, target);
    let second = write(&other, from_kicad, target);
    let (first, second) = match (first, second) {
        (Ok(first), Ok(second)) => (first, second),
        (Err(_), Err(_)) => return Vec::new(),
        (Ok(_), Err(why)) => return vec![format!("{target:?}: refused in another order: {why}")],
        (Err(why), Ok(_)) => return vec![format!("{target:?}: refused in this order: {why}")],
    };
    let mut wrong = differences(
        &without_numbers(&first.back),
        &without_numbers(&second.back),
    );
    let count = |notes: &[dutchman_board_core::Note]| {
        let mut counts: Vec<(String, u64)> =
            notes.iter().map(|n| (n.code.clone(), n.count)).collect();
        counts.sort();
        counts
    };
    let (before, after) = (count(&first.notes), count(&second.notes));
    if before != after {
        wrong.push(format!("the notes differ: {before:?}, then {after:?}"));
    }
    wrong
        .into_iter()
        .map(|what| format!("{target:?}: {what}"))
        .collect()
}

fn to_kicad(source: &Source, read: &ReadOutcome) -> Vec<String> {
    compare(read, source.format.is_kicad(), Target::Kicad)
}

fn to_circuit_json(source: &Source, read: &ReadOutcome) -> Vec<String> {
    compare(read, source.format.is_kicad(), Target::Tscircuit)
}

mod kicad {
    use super::*;

    every_format!(to_kicad);
}

mod circuit_json {
    use super::*;

    every_format!(to_circuit_json);
}

fn square(size: f64) -> Contour {
    let corner = |x: f64, y: f64| Point { x, y };
    let corners = [
        corner(0.0, 0.0),
        corner(size, 0.0),
        corner(size, size),
        corner(0.0, size),
    ];
    Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: corners[i],
                to: corners[(i + 1) % 4],
            })
            .collect(),
    }
}

/// A board with four copper layers and a track on each. `rows` is the order of the layers in the
/// table: 0 is the top.
fn four_layers(rows: [usize; 4], assumed: bool) -> ReadOutcome {
    let layers: Vec<Layer> = rows
        .iter()
        .map(|&depth| Layer {
            name: format!("Copper {depth}"),
            kind: LayerKind::Copper,
            side: match depth {
                0 => Some(Side::Top),
                3 => Some(Side::Bottom),
                _ => None,
            },
            position: Some(StackPosition {
                depth: depth as f64 * 0.5,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        })
        .collect();
    let copper = rows.iter().enumerate().map(|(row, &depth)| {
        let y = 1.0 + depth as f64;
        CopperItem::Track {
            layer: row,
            from: Point { x: 1.0, y },
            to: Point { x: 9.0, y },
            width: 0.25,
            net: Some(format!("N{depth}")),
        }
    });
    let copper = copper.collect();
    ReadOutcome {
        board: Board {
            name: "four layers".into(),
            thickness: Some(1.535),
            stack: Some(Stack {
                body_top: 1.535,
                copper: [0.035; 2],
                mask: [0.0; 2],
                part_plane: [1.535, 0.0],
                assumed,
            }),
            layers,
            outline: Outline {
                outer: square(10.0),
                cutouts: Vec::new(),
            },
            copper,
            nets_stated: true,
            ..Board::default()
        },
        ..ReadOutcome::default()
    }
}

/// The rows of the layer table say nothing about the stack: the depths do.
#[test]
fn the_order_of_the_layer_table_changes_nothing() {
    let mut wrong = Vec::new();
    for target in [Target::Kicad, Target::Tscircuit] {
        for assumed in [false, true] {
            let first = write(&four_layers([0, 1, 2, 3], assumed), false, target).unwrap();
            for rows in [[3, 2, 1, 0], [0, 3, 1, 2]] {
                let other = write(&four_layers(rows, assumed), false, target).unwrap();
                let found = differences(&pieces(&first.back), &pieces(&other.back));
                wrong.extend(
                    found
                        .into_iter()
                        .map(|w| format!("{target:?}, rows {rows:?}, assumed {assumed}: {w}")),
                );
            }
        }
    }
    fail_with(&wrong, "a board of four layers");
}

/// The name of the part that is added for a pad stays when a track before the pad goes behind it.
#[test]
fn the_names_of_added_parts_do_not_depend_on_the_order() {
    let mut read = four_layers([0, 1, 2, 3], false);
    read.board.copper.push(CopperItem::Pad {
        number: Some("1".into()),
        net: Some("N0".into()),
        inner: Vec::new(),
        layer: 0,
        at: Point { x: 5.0, y: 8.0 },
        shape: PadShape::Rectangle,
        size_x: 1.0,
        size_y: 1.0,
        bottom: None,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    });
    let other = ReadOutcome {
        board: reordered(&read.board),
        ..ReadOutcome::default()
    };
    let mut wrong = Vec::new();
    for target in [Target::Kicad, Target::Tscircuit] {
        let first = write(&read, false, target).unwrap();
        let second = write(&other, false, target).unwrap();
        let found = differences(&pieces(&first.back), &pieces(&second.back));
        wrong.extend(found.into_iter().map(|w| format!("{target:?}: {w}")));
    }
    fail_with(&wrong, "a pad of no part");
}
