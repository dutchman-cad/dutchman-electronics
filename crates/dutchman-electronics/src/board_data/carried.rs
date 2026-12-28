//! What a conversion to Circuit JSON keeps of the controls that the board data of its source
//! lists. A part can be a button by what only the source says, such as a symbol of its schematic.
//! Where the new file, read back, would not list a button or a switch, we write the kind of part
//! that the definitions have for it. A note names every control that the file then still does not
//! list, or says less about.

use std::collections::{BTreeMap, BTreeSet};

use dutchman_board_core::{Note, Stage};
use dutchman_board_model::Document;
use serde_json::Value;

use super::BoardData;

/// The property of a component that says which `ftype` of `source_component` it is.
const KIND: &str = "board_data_kind";

/// The most names that one note gives.
const MAX_NAMED: usize = 10;

fn reference(entry: &Value) -> Option<&str> {
    entry.get("ref").and_then(Value::as_str)
}

/// Says which kind of part each button and switch of `source` is, when `back`, the board data of
/// the file written without saying so, does not list it. What the file's own names already show is
/// not said again. A reference that several parts have names none of them. Returns whether a part
/// was marked, so that the file must be written again.
pub(crate) fn mark(document: &mut Document, source: &BoardData, back: Option<&BoardData>) -> bool {
    let empty = BoardData::default();
    let back = back.unwrap_or(&empty);
    let kinds: BTreeMap<&str, &str> = [
        (
            "simple_push_button",
            &source.controls.buttons,
            &back.controls.buttons,
        ),
        (
            "simple_switch",
            &source.knobs.switches,
            &back.knobs.switches,
        ),
    ]
    .into_iter()
    .flat_map(|(kind, was, now)| {
        let now: BTreeSet<&str> = now.iter().filter_map(reference).collect();
        was.iter()
            .filter_map(reference)
            .filter(move |name| !now.contains(name))
            .map(move |name| (name, kind))
    })
    .collect();
    let mut marked = false;
    for board in document.boards.values_mut() {
        let mut seen = BTreeSet::new();
        let shared: BTreeSet<String> = board
            .components
            .values()
            .filter(|c| !seen.insert(c.designator.as_str()))
            .map(|c| c.designator.clone())
            .collect();
        for component in board.components.values_mut() {
            let kind = kinds.get(component.designator.as_str());
            if let Some(kind) = kind.filter(|_| !shared.contains(&component.designator)) {
                component.properties.insert(KIND.into(), (*kind).into());
                marked = true;
            }
        }
    }
    marked
}

/// Whether the entry states the answer.
fn known(entry: &Value, field: &str) -> bool {
    entry
        .get(field)
        .is_some_and(|v| !v.is_null() && v.as_str() != Some("unknown"))
}

/// The lists of the board data that hold controls, by the word for one entry.
fn lists(data: &BoardData) -> [(&'static str, &[Value]); 7] {
    [
        ("button", &data.controls.buttons),
        ("switch", &data.knobs.switches),
        ("encoder", &data.knobs.encoders),
        ("relay", &data.knobs.relays),
        ("buzzer", &data.knobs.buzzers),
        ("jumper", &data.controls.jumpers),
        ("test point", &data.controls.test_points),
    ]
}

/// Whether the board data lists any control. Without one there is nothing that a conversion could
/// lose of them, so the new file need not be read back.
pub(crate) fn any(data: &BoardData) -> bool {
    lists(data).iter().any(|(_, list)| !list.is_empty())
}

fn note(document: &Document, parts: &[&str], message: impl Fn(&str) -> String) -> Option<Note> {
    if parts.is_empty() {
        return None;
    }
    let mut names: Vec<String> = parts
        .iter()
        .take(MAX_NAMED)
        .map(|r| format!("{r:?}"))
        .collect();
    let more = parts.len().saturating_sub(MAX_NAMED);
    if more > 0 {
        names.push(format!("{more} more"));
    }
    let mut note = Note::new(
        "target.feature_dropped",
        Stage::Encode,
        message(&names.join(", ")),
    );
    let wanted: BTreeSet<&str> = parts.iter().copied().collect();
    note.field_paths = document
        .boards
        .iter()
        .flat_map(|(board, b)| {
            let wanted = &wanted;
            b.components
                .iter()
                .filter(move |(_, c)| wanted.contains(c.designator.as_str()))
                .map(move |(id, _)| format!("/boards/{board}/components/{id}/properties"))
        })
        .collect();
    // A part that is not in the new document has its own note.
    note.count = note.field_paths.len() as u64;
    (note.count > 0).then_some(note)
}

/// The notes on the controls of `source` that `back`, the board data of the new file, does not
/// list or says less about.
pub(crate) fn lost(document: &Document, source: &BoardData, back: Option<&BoardData>) -> Vec<Note> {
    let empty = BoardData::default();
    let back = back.unwrap_or(&empty);
    let mut notes = Vec::new();
    let mut unsaid: BTreeSet<&str> = BTreeSet::new();
    for ((word, was), (_, now)) in lists(source).into_iter().zip(lists(back)) {
        let now: BTreeMap<&str, &Value> = now
            .iter()
            .filter_map(|e| Some((reference(e)?, e)))
            .collect();
        let mut gone = Vec::new();
        for entry in was {
            let Some(name) = reference(entry) else {
                continue;
            };
            let Some(found) = now.get(name) else {
                gone.push(name);
                continue;
            };
            let fields = ["closes", "kind", "positions", "state"];
            if fields
                .into_iter()
                .any(|f| known(entry, f) && !known(found, f))
            {
                unsaid.insert(name);
            }
        }
        let why = match word {
            "encoder" | "relay" | "buzzer" => {
                "Circuit JSON has no kind of part for an encoder, a relay, or a buzzer. "
            }
            _ => "",
        };
        notes.extend(note(document, &gone, |names| {
            format!(
                "{why}Read back, the new file does not list these as a {word}: {names}. The \
                 board data file beside it does."
            )
        }));
    }
    let unsaid: Vec<&str> = unsaid.into_iter().collect();
    notes.extend(note(document, &unsaid, |names| {
        format!(
            "The new file does not say all that the source says of how these work, such as which \
             pins close: {names}. The board data file beside it does."
        )
    }));
    notes
}
