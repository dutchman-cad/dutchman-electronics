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

use board_model::{
    copper_number, Board, Contour, CopperItem, Graphic, LayerKind, Point, ReadOutcome, Segment,
};
use dutchman_electronics::convert::Target;
use every_board::{every_format, read_back, write, New, Source};
use geo::{Area, BooleanOps, Coord, LineString, MultiPolygon, Polygon};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/changed_board.rs"]
mod changed_board;
#[path = "support/every_board.rs"]
mod every_board;

use board_pieces::{differences, layer_label, on_circle, pieces, start_of, Piece, TOLERANCE};
use changed_board::{changed, changed_point, Change};

/// Millimeters: how far the strips that fill a silkscreen area in Circuit JSON may lie from the
/// edges of two of them, as the writer states for one (0.025 mm).
const STRIPS: f64 = 0.05;

/// How often each kind of note is there. The words of a note may name a place, so only the code
/// and the count are compared.
fn noted(new: &New) -> BTreeMap<&str, u64> {
    let mut counts = BTreeMap::new();
    for note in &new.notes {
        *counts.entry(note.code.as_str()).or_default() += note.count;
    }
    counts
}

/// The points of a contour, its arcs cut into chords of a degree or less.
fn ring(contour: &Contour, clockwise: bool) -> LineString {
    let mut points = Vec::new();
    for segment in &contour.segments {
        let start = start_of(segment);
        points.push(Coord {
            x: start.x,
            y: start.y,
        });
        let Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } = *segment
        else {
            continue;
        };
        let sweep = segment.sweep_deg().unwrap_or_default();
        // A chord over the angle a strays from its circle by r (1 - cos(a / 2)).
        let most = 2.0 * (1.0 - TOLERANCE / 2.0 / radius).clamp(0.0, 1.0).acos();
        let pieces = (sweep.to_radians().abs() / most)
            .ceil()
            .clamp(1.0, 100_000.0) as usize;
        points.extend((1..pieces).map(|i| {
            let p = on_circle(center, radius, start_deg + sweep * i as f64 / pieces as f64);
            Coord { x: p.x, y: p.y }
        }));
    }
    let next = points.iter().cycle().skip(1);
    let winding: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if (winding < 0.0) != clockwise {
        points.reverse();
    }
    LineString::new(points)
}

fn polygon(outer: &Contour, holes: &[Contour]) -> Polygon {
    let holes = holes.iter().map(|hole| ring(hole, true)).collect();
    Polygon::new(ring(outer, false), holes)
}

/// The areas that a writer may cut into other pieces on a board that is turned: copper areas, and
/// in Circuit JSON the silkscreen areas, which become strips. By layer and net.
fn areas(board: &Board, strips: bool) -> BTreeMap<(String, String), Vec<Polygon>> {
    let mut all: BTreeMap<(String, String), Vec<Polygon>> = BTreeMap::new();
    for item in &board.copper {
        if let CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        } = item
        {
            let net = item.net().unwrap_or_default().to_string();
            let key = (layer_label(board, *layer), net);
            all.entry(key).or_default().push(polygon(contour, holes));
        }
    }
    for item in &board.graphics {
        let Graphic::Area {
            layer,
            contour,
            holes,
            ..
        } = item
        else {
            continue;
        };
        let silk = board.layers.get(*layer);
        if strips && silk.is_some_and(|layer| layer.kind == LayerKind::Silkscreen) {
            let key = (layer_label(board, *layer), "silkscreen".to_string());
            all.entry(key).or_default().push(polygon(contour, holes));
        }
    }
    all
}

/// Whether a piece is one of those that [`areas`] compares whole.
fn cut_freely(piece: &Piece, strips: bool) -> bool {
    piece.label.starts_with("copper area ")
        || (strips && piece.label.starts_with("drawn area on Silkscreen"))
}

/// Where the areas of two boards do not cover the same.
fn areas_differ(expected: &Board, found: &Board, strips: bool) -> Vec<String> {
    let (expected, found) = (areas(expected, strips), areas(found, strips));
    let mut keys: Vec<&(String, String)> = expected.keys().chain(found.keys()).collect();
    keys.sort();
    keys.dedup();
    let union = |polygons: Option<&Vec<Polygon>>| -> MultiPolygon {
        geo::unary_union(polygons.into_iter().flatten())
    };
    let edge = |area: &MultiPolygon| -> f64 {
        let rings = area
            .0
            .iter()
            .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()));
        let lines = rings.flat_map(LineString::lines);
        lines.map(|line| line.dx().hypot(line.dy())).sum()
    };
    let mut wrong = Vec::new();
    for key in keys {
        let (one, two) = (union(expected.get(key)), union(found.get(key)));
        let apart = one.xor(&two);
        let off = if key.1 == "silkscreen" {
            STRIPS
        } else {
            2.0 * TOLERANCE
        };
        // Each piece by itself, so that a small area that is gone does not hide behind the long
        // edges of the others: what rounding leaves is a sliver along an edge.
        for piece in apart {
            let area = piece.unsigned_area();
            let piece = MultiPolygon::new(vec![piece]);
            if area > edge(&piece) * off {
                let at = piece.0.first().and_then(|p| p.exterior().0.first());
                wrong.push(format!(
                    "areas of {:?} on {}: {area:.4} mm² near {at:?} lie in one and not the other",
                    key.1, key.0
                ));
            }
        }
    }
    wrong
}

/// Takes the note texts out of a Circuit JSON file and reads the rest. A note text cannot hold
/// every turn, so the strokes that our reader draws of it do not turn with the board; the
/// elements are compared instead.
fn without_note_texts(new: &mut New) -> Result<Vec<Value>, String> {
    let elements: Vec<Value> = serde_json::from_slice(&new.bytes).unwrap();
    let (texts, rest): (Vec<Value>, Vec<Value>) = elements.into_iter().partition(|element| {
        let kind = element["type"].as_str();
        matches!(kind, Some("pcb_note_text" | "pcb_fabrication_note_text"))
    });
    let rest = serde_json::to_vec(&rest).unwrap();
    new.back = read_back(&rest, Target::Tscircuit)?;
    Ok(texts)
}

/// The note texts of the first file, changed, that the second file does not hold.
fn note_texts_differ(change: Change, first: &[Value], mut second: Vec<Value>) -> Vec<String> {
    let mut wrong = Vec::new();
    let number = |value: &Value| value.as_f64().unwrap_or_default();
    let close = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    for text in first {
        let at = &text["anchor_position"];
        let at = Point {
            x: number(&at["x"]),
            y: number(&at["y"]),
        };
        let at = changed_point(change, at);
        let layer = match (change, text["layer"].as_str()) {
            (Change::Mirrored, Some("top")) => Some("bottom"),
            (Change::Mirrored, Some("bottom")) => Some("top"),
            (_, layer) => layer,
        };
        let turn = number(&text["ccw_rotation"]);
        let turn = match change {
            Change::Moved => turn,
            Change::Turned => turn + 90.0,
            Change::Mirrored => 180.0 - turn,
        };
        let same = second.iter().position(|other| {
            let place = &other["anchor_position"];
            // Only a fabrication note text holds a turn.
            let turned = other["type"] != "pcb_fabrication_note_text"
                || close(
                    (number(&other["ccw_rotation"]) - turn + 180.0).rem_euclid(360.0),
                    180.0,
                );
            other["type"] == text["type"]
                && other["text"] == text["text"]
                && other["layer"].as_str() == layer
                && close(number(&place["x"]), at.x)
                && close(number(&place["y"]), at.y)
                && close(number(&other["font_size"]), number(&text["font_size"]))
                && turned
        });
        match same {
            Some(found) => {
                second.swap_remove(found);
            }
            None => wrong.push(format!("missing: note text {text}")),
        }
    }
    wrong.extend(
        second
            .iter()
            .map(|text| format!("not expected: note text {text}")),
    );
    wrong
}

/// The first notes that one conversion has and the other has not, by their words.
fn differing_words(first: &New, second: &New) -> String {
    let words = |new: &New| -> BTreeSet<String> {
        let notes = new.notes.iter();
        notes
            .map(|note| format!("{} x{}: {}", note.code, note.count, note.message))
            .collect()
    };
    let (first, second) = (words(first), words(second));
    let only: Vec<String> = first
        .symmetric_difference(&second)
        .take(4)
        .map(|words| words.chars().take(160).collect())
        .collect();
    only.join(" | ")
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

/// On a plane a drilled pad has no ring, so a shape that a file states for it there is no
/// copper: the KiCad file keeps one and says to remove it. We take it out of both boards.
fn no_plane_rings(source: &Board, board: &mut Board) {
    let planes: BTreeSet<usize> = (0..source.layers.len())
        .filter(|&layer| source.layers[layer].kind == LayerKind::Plane)
        .filter_map(|layer| copper_number(&source.layers, layer))
        .collect();
    let layers = board.layers.clone();
    for item in &mut board.copper {
        if let CopperItem::Pad {
            hole: Some(_),
            inner,
            ..
        }
        | CopperItem::PolygonPad {
            hole: Some(_),
            inner,
            ..
        } = item
        {
            inner.retain(|(layer, _)| {
                copper_number(&layers, *layer).is_none_or(|row| !planes.contains(&row))
            });
        }
    }
}

/// Circuit JSON holds the top, the bottom, and eight inner copper layers, and a note names what lies
/// on a further one. Such a board keeps other inner layers when it is turned over before it is
/// written than when it is turned over afterwards, so only its outer copper can be compared.
const CIRCUIT_JSON_COPPER: usize = 10;

fn without_inner_copper(board: &mut Board) {
    let layers = board.layers.clone();
    let count = (0..layers.len())
        .filter_map(|layer| copper_number(&layers, layer))
        .count();
    let outer =
        |layer: usize| copper_number(&layers, layer).is_none_or(|row| row == 1 || row == count);
    board.copper.retain(|item| match item {
        CopperItem::Track { layer, .. }
        | CopperItem::TrackArc { layer, .. }
        | CopperItem::Region { layer, .. }
        | CopperItem::Pad { layer, .. }
        | CopperItem::PolygonPad { layer, .. } => outer(*layer),
        CopperItem::Via { .. } => true,
    });
    board.graphics.retain(|graphic| {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = graphic;
        outer(*layer)
    });
    board.texts.retain(|text| outer(text.layer));
}

fn compare(source: &Source, read: &ReadOutcome, change: Change, target: Target) -> Vec<String> {
    let from_kicad = source.format.is_kicad();
    let other = ReadOutcome {
        board: changed(&read.board, change),
        ..read.clone()
    };
    let other_source = other.board.clone();
    let as_it_is = write(read, from_kicad, target);
    let first = write(&other, from_kicad, target);
    let (mut new, mut other) = match (as_it_is, first) {
        (Ok(new), Ok(other)) => (new, other),
        // A board that cannot be written either way is not a matter of its place.
        (Err(_), Err(_)) => return Vec::new(),
        (Ok(_), Err(why)) => return vec![format!("{change:?} it is refused: {why}")],
        (Err(why), Ok(_)) => {
            return vec![format!("it is refused, but {change:?} it is not: {why}")];
        }
    };
    let strips = target == Target::Tscircuit;
    let mut wrong = Vec::new();
    if strips {
        match (without_note_texts(&mut new), without_note_texts(&mut other)) {
            (Ok(first), Ok(second)) => wrong = note_texts_differ(change, &first, second),
            (Err(why), _) | (_, Err(why)) => return vec![format!("{change:?} {why}")],
        }
    }
    let mut expected = ReadOutcome {
        board: changed(&new.back.board, change),
        ..ReadOutcome::default()
    };
    stand_ins_stay(&new.back.board, &mut expected.board);
    no_plane_rings(&other_source, &mut expected.board);
    no_plane_rings(&other_source, &mut other.back.board);
    let copper = (0..other_source.layers.len())
        .filter_map(|layer| copper_number(&other_source.layers, layer))
        .count();
    if target == Target::Tscircuit && change == Change::Mirrored && copper > CIRCUIT_JSON_COPPER {
        without_inner_copper(&mut expected.board);
        without_inner_copper(&mut other.back.board);
    }
    let kept = |read: &ReadOutcome| -> Vec<Piece> {
        let mut pieces = pieces(read);
        pieces.retain(|piece| !cut_freely(piece, strips));
        pieces
    };
    wrong.extend(differences(&kept(&expected), &kept(&other.back)));
    wrong.extend(areas_differ(&expected.board, &other.back.board, strips));
    // A turned or mirrored board can lose more or less: a format may hold no turn of a text, or no
    // mirrored one. What is lost without a note is for `every_board_counts.rs` to find.
    let (before, after) = (noted(&new), noted(&other));
    if change == Change::Moved && before != after {
        wrong.push(format!(
            "the notes differ: {before:?}, then {after:?}: {}",
            differing_words(&new, &other)
        ));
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
