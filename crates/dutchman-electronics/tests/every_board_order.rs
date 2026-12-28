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
    feature = "easyeda",
    feature = "librepcb",
    feature = "gencad",
    feature = "fritzing"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Point, ReadOutcome};
use dutchman_electronics::convert::Target;
use every_board::{every_format, fail_with, write, Source};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/changed_board.rs"]
mod changed_board;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/made_board.rs"]
mod made_board;

use board_pieces::{differences, pieces, Piece};
use changed_board::reordered;
use made_board::{layered, pad, track};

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

/// How a name starts that the Gerber reader or a writer gave by counting, for a net or a pad
/// that the files do not name.
const MADE_UP: [&str; 2] = ["Net-", "unnumbered-pad-"];

/// The made-up names in quotes in a label.
fn made_up(label: &str) -> Vec<String> {
    let made = |name: &&str| {
        MADE_UP.iter().any(|start| {
            let number = name.strip_prefix(start);
            number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
    };
    let quoted = label.split('"').skip(1).step_by(2);
    quoted
        .filter(made)
        .map(|name| format!("\"{name}\""))
        .collect()
}

/// The pieces with each made-up name replaced by what has the name: the number says only how
/// far the counting was, so two boards agree when the same pieces share a name.
fn by_connection(mut all: Vec<Piece>) -> Vec<Piece> {
    let mut joined: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for piece in &all {
        let names = made_up(&piece.label);
        let mut plain = piece.label.clone();
        for name in &names {
            plain = plain.replace(name, "?");
        }
        let sizes = piece.sizes.iter().map(|(v, _)| format!("{v:.2}"));
        let sizes: Vec<String> = sizes.collect();
        for name in names {
            let own = joined.entry(name).or_default();
            own.push(format!("{plain} {sizes:?}"));
        }
    }
    let joined: BTreeMap<String, String> = joined
        .into_iter()
        .map(|(name, mut own)| {
            own.sort();
            let mut hash = DefaultHasher::new();
            own.hash(&mut hash);
            (name, format!("made-up {:016x}", hash.finish()))
        })
        .collect();
    for piece in &mut all {
        for name in made_up(&piece.label) {
            piece.label = piece.label.replace(&name, &joined[&name]);
        }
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
        &by_connection(without_numbers(&first.back)),
        &by_connection(without_numbers(&second.back)),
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

/// A board with four copper layers and a track on each. `rows` is the order of the layers in the
/// table: 0 is the top.
fn four_layers(rows: [usize; 4], assumed: bool) -> ReadOutcome {
    let mut board = layered(10.0, &rows, assumed);
    for (row, depth) in rows.into_iter().enumerate() {
        let y = 1.0 + depth as f64;
        let ends = [Point { x: 1.0, y }, Point { x: 9.0, y }];
        board
            .copper
            .push(track(row, ends, 0.25, &format!("N{depth}")));
    }
    ReadOutcome {
        board,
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
    read.board
        .copper
        .push(pad(0, Point { x: 5.0, y: 8.0 }, 1.0, None, "N0"));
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
