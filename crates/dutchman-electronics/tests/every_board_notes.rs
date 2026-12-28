//! Every note about a conversion is true and says something: its paths exist, it counts as many
//! things as it lists and as it says it did not list, it does not call an object lost that is in
//! the new file, and its sentence says what is lost.
//!
//! This runs the command itself on every test board.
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

use board_model::{Board, ReadOutcome, Text};
use dutchman_board_core::{Note, Severity, Stage};
use dutchman_electronics::convert::Target;
use every_board::{command, every_format, Scratch, Shown, Source};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/note_paths.rs"]
mod note_paths;

use board_pieces::{copper, graphic, inner_layers, pieces, Piece, TOLERANCE};
use note_paths::parts;

/// The lists of the source board that a path can start with, and how long each one is.
fn length(board: &Board, list: &str) -> Option<usize> {
    Some(match list {
        "components" => board.components.len(),
        "copper" => board.copper.len(),
        "free_models" => board.free_models.len(),
        "graphics" => board.graphics.len(),
        "keepouts" => board.keepouts.len(),
        "layers" => board.layers.len(),
        "pours" => board.pours.len(),
        "strata" => board.strata.len(),
        "texts" => board.texts.len(),
        "variants" => board.variants.len(),
        _ => return None,
    })
}

/// The fields of the board model that a path may name after an object, or in the place of one.
/// `size` stands for the sizes of a pad and the height of a text.
const FIELDS: &[&str] = &[
    "appearance",
    "cutouts",
    "designator",
    "fitted",
    "inner",
    "kind",
    "layers",
    "models",
    "not_fitted",
    "number",
    "opacity",
    "outline",
    "owner",
    "pad_paste",
    "position",
    "protection",
    "size",
    "solder_mask_expansion",
    "stack",
    "thickness",
    "values",
];

/// Whether a path of the source board names something that is there.
fn is_in_source(parts: &[String], board: &Board) -> bool {
    let Some((first, rest)) = parts.split_first() else {
        return false;
    };
    let mut rest = rest;
    if let Some(length) = length(board, first) {
        // A whole list, or one object of it.
        let Some((place, fields)) = rest.split_first() else {
            return length > 0;
        };
        if !place.parse::<usize>().is_ok_and(|place| place < length) {
            return false;
        }
        rest = fields;
    } else if !FIELDS.contains(&first.as_str()) {
        return false;
    }
    let known = |part: &String| FIELDS.contains(&part.as_str()) || part.parse::<usize>().is_ok();
    rest.iter().all(known)
}

/// The IDs of the document that stand for an object of the source, and the list it is in. An
/// object that was left out is no longer in the document, but its path still tells which it was.
const STAND_FOR: &[(&str, &str)] = &[
    ("component-", "components"),
    ("copper-", "copper"),
    ("copper-text-", "texts"),
    ("footprint-", "components"),
    ("graphic-", "graphics"),
    ("keepout-", "keepouts"),
    ("loose-component-", "copper"),
    ("loose-footprint-", "copper"),
    ("pad-", "copper"),
    ("pour-", "pours"),
    ("text-", "texts"),
    ("variant-", "variants"),
];

fn stands_for_source(id: &str, board: &Board) -> bool {
    STAND_FOR.iter().any(|(start, list)| {
        id.strip_prefix(*start)
            .and_then(|place| place.parse::<usize>().ok())
            .is_some_and(|place| length(board, list).is_some_and(|length| place < length))
    })
}

fn schema() -> &'static Value {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    SCHEMA.get_or_init(dutchman_board_format_neutral::schema)
}

/// The schemas that may describe a value, with references and choices followed.
fn followed(schema: &'static Value) -> Vec<&'static Value> {
    let mut found = Vec::new();
    let mut open = vec![schema];
    while let Some(next) = open.pop() {
        if let Some(name) = next.get("$ref").and_then(Value::as_str) {
            let path = name.strip_prefix('#').unwrap();
            open.push(self::schema().pointer(path).unwrap());
        }
        for choice in ["allOf", "anyOf", "oneOf"] {
            open.extend(
                next.get(choice)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten(),
            );
        }
        found.push(next);
    }
    found
}

/// A path names a pad, and all that a footprint holds, by the part that has it, so that a note
/// leads to one object on the board. The document holds them in the footprint of the part. A pad
/// there also has a net, paste, and mask on a face, which the document says elsewhere or not at
/// all, so a path ends at the pad.
fn in_footprint(parts: &[String], document: &Value) -> Vec<String> {
    let [boards, board, components, id, rest @ ..] = parts else {
        return parts.to_vec();
    };
    let below = rest.first().map(String::as_str);
    if components != "components" || !matches!(below, Some("pads" | "footprint")) {
        return parts.to_vec();
    }
    let part = document.get(boards).and_then(|b| b.get(board));
    let part = part.and_then(|b| b.get(components)?.get(id));
    // A part that was left out is not there: its footprint has its number.
    let footprint = part.and_then(|part| part.get("footprint")?.as_str());
    let footprint = footprint.map_or_else(
        || id.replace("component-", "footprint-"),
        ToString::to_string,
    );
    let mut rest = rest;
    if below == Some("footprint") {
        rest = &rest[1..];
    } else if let [_, _, field @ ..] = rest {
        let own = match field {
            [name] => matches!(name.as_str(), "net" | "paste"),
            [name, face] => name == "mask" && matches!(face.as_str(), "top" | "bottom"),
            _ => false,
        };
        if own {
            rest = &rest[..2];
        }
    }
    let start = [boards, board, &"footprints".to_string(), &footprint];
    start.into_iter().chain(rest).cloned().collect()
}

/// Whether a path of the document names something in it. A field that the document leaves unset
/// is there when the schema knows it; an entry of a map or a list is there only when it is.
fn is_in_document(parts: &[String], document: &Value, board: &Board) -> bool {
    let mut schemas = followed(schema());
    let mut value = Some(document);
    for part in &in_footprint(parts, document) {
        let field = schemas
            .iter()
            .find_map(|s| s.get("properties").and_then(|p| p.get(part)));
        if let Some(field) = field {
            schemas = followed(field);
            value = value.and_then(|v| v.get(part));
            continue;
        }
        // From here on it is an entry.
        let entry = match value {
            Some(Value::Object(map)) => map.get(part),
            Some(Value::Array(list)) => part.parse::<usize>().ok().and_then(|i| list.get(i)),
            _ => None,
        };
        if entry.is_none() && !stands_for_source(part, board) {
            return false;
        }
        let entries: Vec<&'static Value> = schemas
            .iter()
            .copied()
            .flat_map(|s| [s.get("additionalProperties"), s.get("items")])
            .flatten()
            .collect();
        schemas = entries.into_iter().flat_map(followed).collect();
        value = entry;
    }
    true
}

/// An object of the source that a path names whole.
#[derive(Clone, Copy, Debug)]
enum Object {
    Copper(usize),
    Graphic(usize),
    Text(usize),
    Part(usize),
}

fn whole_object(parts: &[String]) -> Option<Object> {
    let (list, place) = match parts {
        [list, place] => (list.as_str(), place.parse().ok()?),
        [boards, _, list, id] if boards == "boards" => {
            let (start, list) = match list.as_str() {
                "routes" | "vias" => ("copper-", "copper"),
                "copper_regions" if id.starts_with("copper-text-") => ("copper-text-", "texts"),
                "copper_regions" => ("copper-", "copper"),
                "graphics" => ("graphic-", "graphics"),
                "texts" => ("text-", "texts"),
                "components" => ("component-", "components"),
                _ => return None,
            };
            (list, id.strip_prefix(start)?.parse().ok()?)
        }
        _ => return None,
    };
    match list {
        "copper" => Some(Object::Copper(place)),
        "graphics" => Some(Object::Graphic(place)),
        "texts" => Some(Object::Text(place)),
        "components" => Some(Object::Part(place)),
        _ => None,
    }
}

/// The pieces of a board, found by their labels.
struct Pieces(BTreeMap<String, Vec<Piece>>);

impl Pieces {
    fn of(read: &ReadOutcome) -> Pieces {
        let mut all: BTreeMap<String, Vec<Piece>> = BTreeMap::new();
        for piece in pieces(read) {
            all.entry(piece.label.clone()).or_default().push(piece);
        }
        Pieces(all)
    }

    fn like(&self, piece: &Piece) -> usize {
        let own = self.0.get(&piece.label).into_iter().flatten();
        own.filter(|other| other.fits(piece)).count()
    }
}

/// Whether the new board has as many objects like this one as the source has, each at its place.
/// Of two equal objects one may be lost, and then there are fewer.
fn is_there(object: Object, source: &ReadOutcome, back: &ReadOutcome, all: &[Pieces; 2]) -> bool {
    let board = &source.board;
    let own = match object {
        Object::Copper(i) => copper(board, &inner_layers(board), &board.copper[i]),
        Object::Graphic(i) => vec![graphic(board, &board.graphics[i])],
        Object::Text(i) => {
            // A text may come back in another font or size, and it is there all the same.
            let own = &board.texts[i];
            let same = |text: &&Text| {
                text.content == own.content
                    && (text.at.x - own.at.x).abs() <= TOLERANCE
                    && (text.at.y - own.at.y).abs() <= TOLERANCE
            };
            let count = |board: &Board| board.texts.iter().filter(same).count();
            return count(&back.board) >= count(board);
        }
        Object::Part(i) => {
            let own = &board.components[i];
            let count = |board: &Board| {
                let parts = board.components.iter();
                parts
                    .filter(|part| part.designator == own.designator && part.side == own.side)
                    .count()
            };
            return count(&back.board) >= count(board);
        }
    };
    let [before, after] = all;
    own.iter()
        .all(|piece| after.like(piece) >= before.like(piece))
}

/// Words that say that something is lost, changed, or for the reader to do. The list is ours: it
/// holds what the sentences of the two writers say, and a new sentence may need a new word.
const SAYS_WHAT: &[&str] = &[
    "already",
    "another size",
    "approximat",
    "broken",
    "cannot",
    "cuts",
    "different",
    "do not",
    "does not",
    "drawn as",
    "drops",
    "draws them",
    "flattened",
    "gets the size",
    "gone",
    "has no net",
    "has no number",
    "has none",
    "higher or lower",
    "holds each as",
    "instead",
    "is now",
    "is used",
    "left out",
    "less",
    "lose",
    "lost",
    "lower than",
    "missing",
    "neither is written",
    "no longer",
    "no place for",
    "not ",
    "omitted",
    "only",
    "other letters",
    "other words",
    "replace",
    "straight",
    "become one",
    "becomes",
    "unconnected",
    "unknown",
    "without",
    "written as",
];

/// What is wrong with the sentence of a note about a loss.
fn wording(note: &Note) -> Option<&'static str> {
    // Names from the board are in quotes, and they may be anything.
    let mut quoted = false;
    let mut before = ' ';
    let mut plain = String::new();
    for c in note.message.chars() {
        if c == '"' && before != '\\' {
            quoted = !quoted;
        } else if !quoted {
            plain.push(c);
        }
        before = c;
    }
    let small = plain.to_lowercase();
    let inside = ["Some(", "None", "::", "{", "}", "copper-", "layer-", "net-"];
    if plain.split_whitespace().count() < 3 {
        Some("it is no sentence")
    } else if inside.iter().any(|word| plain.contains(word)) {
        Some("it shows the inside of our program")
    } else if !SAYS_WHAT.iter().any(|word| small.contains(word)) {
        Some("it does not say what is lost")
    } else {
        None
    }
}

/// The same path with every number as `N`, to say one mistake once for each board.
fn kind_of(path: &str) -> String {
    let mut kind = String::new();
    for c in path.chars() {
        if !c.is_ascii_digit() {
            kind.push(c);
        } else if !kind.ends_with('N') {
            kind.push('N');
        }
    }
    kind
}

/// Whether a note counts what it lists and what it says it did not list. It may list the paths of
/// the objects, or their names with one path to the list that holds all of them.
fn counts_what_it_names(note: &Note) -> bool {
    let counts = |listed: usize| (listed as u64).saturating_add(note.omitted_examples);
    let objects: BTreeSet<Vec<String>> = note.field_paths.iter().map(|p| object_of(p)).collect();
    // One thing may be said of several fields of one object.
    let fields_of_one = note.count == 1 && note.omitted_examples == 0 && objects.len() == 1;
    note.count == counts(note.field_paths.len())
        || (!note.objects.is_empty() && note.count == counts(note.objects.len()))
        || fields_of_one
        // It says how many there are, and they lie in more objects than that.
        || (note.omitted_examples == 0
            && note.message.starts_with(&format!("{} ", note.count))
            && note.count < counts(note.field_paths.len()))
}

/// The path of the object that a path leads into: up to the first ID or place in a list after the
/// board, with that of the pad when it is one of a part.
fn object_of(path: &str) -> Vec<String> {
    let parts = parts(path);
    let start = if parts.first().is_some_and(|p| p == "boards") {
        2
    } else {
        0
    };
    let is_id = |part: &String| part.chars().any(|c| c.is_ascii_digit());
    let mut end = parts.len();
    if let Some(at) = parts.iter().skip(start).position(is_id) {
        end = start + at + 1;
        if parts.get(end).is_some_and(|p| p == "pads") {
            end = parts.len().min(end + 2);
        }
    } else if start > 0 {
        // Fields of an object without an ID of its own, such as the stack of the board.
        end = end.saturating_sub(1);
    }
    parts.into_iter().take(end).collect()
}

fn compare(shown: &Shown, back: Option<&ReadOutcome>) -> Vec<String> {
    let board = &shown.source.board;
    let document = serde_json::to_value(&shown.document).unwrap();
    let all = back.map(|back| (back, [Pieces::of(&shown.source), Pieces::of(back)]));
    // By what is wrong, with the first example.
    let mut wrong: BTreeMap<String, String> = BTreeMap::new();
    for note in &shown.notes {
        let mut say = |what: String| {
            let example = format!("{:?} {:?}", note.message, note.field_paths.first());
            wrong.entry(what).or_insert(example);
        };
        // What a reader says about its file has no path; `notes_wording.rs` checks its words.
        // Only a short of the source itself has some: one short, and all the copper it joins.
        let of_reader = note.stage == Stage::Decode;
        if note.field_paths.is_empty() {
            if !of_reader {
                say(format!("a note {} has no path", note.code));
            }
        } else if !of_reader && !counts_what_it_names(note) {
            say(format!(
                "a note {} counts {} and has {} path(s)",
                note.code,
                note.count,
                note.field_paths.len()
            ));
        }
        let distinct: BTreeSet<&String> = note.field_paths.iter().collect();
        if distinct.len() != note.field_paths.len() {
            say(format!("a note {} has one path twice", note.code));
        }
        for path in &note.field_paths {
            let parts = parts(path);
            let found = match parts.first().map(String::as_str) {
                Some("boards" | "extensions" | "project" | "resources") => {
                    is_in_document(&parts, &document, board)
                }
                _ => is_in_source(&parts, board),
            };
            if !found {
                say(format!("no such path: {}", kind_of(path)));
                continue;
            }
            if note.severity != Severity::Dropped || of_reader {
                continue;
            }
            // A note about a whole text may tell of a feature of it, such as its font: it calls
            // the text itself lost only when it says so.
            let of_feature = matches!(whole_object(&parts), Some(Object::Text(_)))
                && !["left out", "missing", "is not in"]
                    .iter()
                    .any(|word| note.message.contains(word));
            if of_feature {
                continue;
            }
            if let (Some(object), Some((back, all))) = (whole_object(&parts), &all) {
                if is_there(object, &shown.source, back, all) {
                    let path = kind_of(path);
                    say(format!("{path} is called lost, and it is in the new file"));
                }
            }
        }
        if !of_reader && note.severity != Severity::Info {
            if let Some(why) = wording(note) {
                say(format!("a note {}: {why}", note.code));
            }
        }
    }
    wrong
        .into_iter()
        .map(|(what, example)| format!("{what}, such as {example}"))
        .collect()
}

fn check(source: &Source, target: Target) -> Vec<String> {
    let scratch = Scratch::new(&format!("notes-{}-{target:?}", source.name));
    // A refused board has a sentence of its own and no notes.
    let Ok(shown) = command(&source.path, target, &scratch.0) else {
        return Vec::new();
    };
    let back = match target {
        Target::Neutral => None,
        _ => Some(every_board::read(shown.board())),
    };
    let back = match back.transpose() {
        Ok(back) => back,
        Err(why) => return vec![format!("{target:?}: the new file cannot be read: {why}")],
    };
    compare(&shown, back.as_ref())
        .into_iter()
        .map(|what| format!("{target:?}: {what}"))
        .collect()
}

fn to_kicad(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Kicad)
}

fn to_circuit_json(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Tscircuit)
}

fn to_neutral(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Neutral)
}

mod kicad {
    use super::*;

    every_format!(to_kicad);
}

mod circuit_json {
    use super::*;

    every_format!(to_circuit_json);
}

mod neutral {
    use super::*;

    every_format!(to_neutral);
}
