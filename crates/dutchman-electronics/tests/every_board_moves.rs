//! A board that is moved, turned a quarter, or mirrored to the other side before the conversion
//! gives the same new board, moved the same way.
//!
//! Each test board is converted as it is and changed. The first new board then gets the same
//! change, and the two must hold the same pieces. Nothing is compared with the source here, so a
//! loss that happens both times does not fail this test; `every_board_counts.rs` finds those.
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

use board_model::{Board, ReadOutcome};
use dutchman_electronics::convert::Target;
use every_board::{every_format, write, New, Source};
use std::collections::BTreeMap;

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/changed_board.rs"]
mod changed_board;
#[path = "support/every_board.rs"]
mod every_board;

use board_pieces::{differences, pieces};
use changed_board::{changed, Change};

/// How often each kind of note is there. The words of a note may name a place, so only the code
/// and the count are compared.
fn noted(new: &New) -> BTreeMap<&str, u64> {
    let mut counts = BTreeMap::new();
    for note in &new.notes {
        *counts.entry(note.code.as_str()).or_default() += note.count;
    }
    counts
}

/// The added parts that hold what belongs to no part are at the origin and not turned, wherever
/// the board is; what they hold moves. The part of 3D shapes is always on the top.
fn stand_ins_stay(before: &Board, after: &mut Board) {
    for (old, new) in before.components.iter().zip(&mut after.components) {
        let bodies = old.designator.starts_with("free-bodies-");
        if bodies || old.designator.starts_with("loose-pad-") {
            new.at = old.at;
            new.rotation_deg = old.rotation_deg;
        }
        if bodies {
            new.side = old.side;
        }
    }
}

fn compare(source: &Source, read: &ReadOutcome, change: Change, target: Target) -> Vec<String> {
    let from_kicad = source.format.is_kicad();
    let other = ReadOutcome {
        board: changed(&read.board, change),
        ..read.clone()
    };
    let as_it_is = write(read, from_kicad, target);
    let first = write(&other, from_kicad, target);
    let (new, other) = match (as_it_is, first) {
        (Ok(new), Ok(other)) => (new, other),
        // A board that cannot be written either way is not a matter of its place.
        (Err(_), Err(_)) => return Vec::new(),
        (Ok(_), Err(why)) => return vec![format!("{change:?} it is refused: {why}")],
        (Err(why), Ok(_)) => {
            return vec![format!("it is refused, but {change:?} it is not: {why}")];
        }
    };
    let mut expected = ReadOutcome {
        board: changed(&new.back.board, change),
        ..ReadOutcome::default()
    };
    stand_ins_stay(&new.back.board, &mut expected.board);
    let mut wrong = differences(&pieces(&expected), &pieces(&other.back));
    let (before, after) = (noted(&new), noted(&other));
    if before != after {
        wrong.push(format!("the notes differ: {before:?}, then {after:?}"));
    }
    wrong
        .into_iter()
        .map(|what| format!("{change:?}, {target:?}: {what}"))
        .collect()
}

macro_rules! moves {
    ($($name:ident: $change:ident to $target:ident;)*) => {
        $(
            mod $name {
                use super::*;

                fn check(source: &Source, read: &ReadOutcome) -> Vec<String> {
                    compare(source, read, Change::$change, Target::$target)
                }

                every_format!(check);
            }
        )*
    };
}

moves! {
    moved_to_kicad: Moved to Kicad;
    moved_to_circuit_json: Moved to Tscircuit;
    turned_to_kicad: Turned to Kicad;
    turned_to_circuit_json: Turned to Tscircuit;
    mirrored_to_kicad: Mirrored to Kicad;
    mirrored_to_circuit_json: Mirrored to Tscircuit;
}

/// The changes themselves lose nothing: four quarter turns, and two flips, give the board back.
/// Without this, a mistake in a change would look like a fault of the conversion.
fn undone(_: &Source, read: &ReadOutcome) -> Vec<String> {
    let mut turned = read.board.clone();
    for _ in 0..4 {
        turned = changed(&turned, Change::Turned);
    }
    let flipped = changed(&changed(&read.board, Change::Mirrored), Change::Mirrored);
    let own = pieces(read);
    let mut wrong = Vec::new();
    for (what, board) in [("four turns", turned), ("two flips", flipped)] {
        let back = ReadOutcome {
            board,
            ..ReadOutcome::default()
        };
        let found = differences(&own, &pieces(&back));
        wrong.extend(found.into_iter().map(|w| format!("after {what}: {w}")));
    }
    wrong
}

mod the_changes_undo_themselves {
    use super::*;

    every_format!(undone);
}
