//! New names for a writer of a format that knows a net or a net class by its name only. There a
//! net without a name is no net, and two of one name are one.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use dutchman_board_core::{Disposition, Note, Stage};
use serde_json::Value;

use crate::common::{Id, NetRef};
use crate::document::{Board, Document};

/// What the note on renamed nets starts with. The checks of our written files read it.
const NETS: &str = "These nets had no name, or the name of another net, which would lose \
                    connections. They have new names: ";

/// What the note on renamed net classes starts with.
const CLASSES: &str = "These net classes had the name of another one, and only one of them would \
                       be kept. They have new names: ";

/// What the name of a net without one starts with, before its number.
const MADE_UP: &str = "Net-";

/// The nets that have copper, pads, or zones, by ID.
pub fn used_nets(board: &Board) -> BTreeSet<&str> {
    let pads = board.components.values().flat_map(|c| c.pad_nets.values());
    pads.chain(board.routes.values().map(|r| &r.net))
        .chain(board.vias.values().map(|v| &v.net))
        .chain(board.zones.values().map(|z| &z.net))
        .chain(board.copper_regions.values().map(|c| &c.net))
        .filter_map(|net| match net {
            NetRef::Net { id } => Some(id.as_str()),
            NetRef::Unconnected | NetRef::Unknown => None,
        })
        .collect()
}

/// One new name: of what, its path, and the old and the new name.
struct Renamed {
    board: Id,
    id: Id,
    old: String,
    new: String,
}

/// The first of `stem` with a number from `next` on that is not `taken`. `next` only grows and
/// `taken` is finite, so this ends.
fn free(stem: &str, next: &mut u64, taken: &BTreeSet<&str>) -> String {
    loop {
        let name = format!("{stem}{next}");
        *next = next.saturating_add(1);
        if !taken.contains(name.as_str()) {
            return name;
        }
    }
}

/// The new name of each later object of one name: `GND_2`, or the next number that is free.
/// Each object is its ID and name, in document order. Two names made from different names
/// differ, as what stands before the last `_` is the old name.
fn later<'a>(
    board: &str,
    objects: impl Iterator<Item = (&'a Id, &'a str)>,
    taken: &BTreeSet<&str>,
    found: &mut Vec<Renamed>,
) {
    // The next number to try, by name.
    let mut next: BTreeMap<&str, u64> = BTreeMap::new();
    for (id, name) in objects {
        match next.get_mut(name) {
            Some(number) => found.push(Renamed {
                board: board.to_string(),
                id: id.clone(),
                old: name.to_string(),
                new: free(&format!("{name}_"), number, taken),
            }),
            None => {
                next.insert(name, 2);
            }
        }
    }
}

/// The new names of the nets of one board, in document order.
fn nets(id: &str, board: &Board, found: &mut Vec<Renamed>) {
    let used = used_nets(board);
    let taken: BTreeSet<&str> = board.nets.values().map(|n| n.net_name.as_str()).collect();
    let first = found.len();
    let mut number = 1;
    for (net_id, net) in &board.nets {
        if net.net_name.is_empty() && used.contains(net_id.as_str()) {
            found.push(Renamed {
                board: id.to_string(),
                id: net_id.clone(),
                old: String::new(),
                new: free(MADE_UP, &mut number, &taken),
            });
        }
    }
    // A net with nothing on it and no class is written nowhere, so it takes no name.
    let named = board.nets.iter().filter(|(net_id, net)| {
        !net.net_name.is_empty() && (used.contains(net_id.as_str()) || !net.classes.is_empty())
    });
    later(
        id,
        named.map(|(net_id, net)| (net_id, net.net_name.as_str())),
        &taken,
        found,
    );
    if let Some(own) = found.get_mut(first..) {
        own.sort_by(|a, b| a.id.cmp(&b.id));
    }
}

/// The one counted note on new names, with a path for each in the order of the message.
fn note(start: &str, kind: &str, field: &str, found: &[Renamed]) -> Note {
    let escaped = |id: &str| id.replace('~', "~0").replace('/', "~1");
    // As JSON strings, so that any name can be read back.
    let quoted = |name: &str| Value::from(name).to_string();
    let said: Vec<String> = found
        .iter()
        .map(|r| {
            let old = if r.old.is_empty() {
                "a net with no name".to_string()
            } else {
                quoted(&r.old)
            };
            format!("{old} is now {}", quoted(&r.new))
        })
        .collect();
    let mut note = Note::new(
        "target.intent_flattened",
        Stage::Encode,
        format!("{start}{}", said.join("; ")),
    )
    .with_disposition(Disposition::Substituted);
    note.count = found.len() as u64;
    note.field_paths = found
        .iter()
        .map(|r| {
            let (board, id) = (escaped(&r.board), escaped(&r.id));
            format!("/boards/{board}/{kind}/{id}/{field}")
        })
        .collect();
    note
}

/// The document with a name of its own for every net that has copper, pads, or zones, and for
/// every net with a class, and the note that says what was renamed. Of two nets with one name,
/// the first keeps it. A document with nothing to rename is returned as it is, without a note.
pub fn name_nets(document: &Document) -> (Cow<'_, Document>, Option<Note>) {
    let mut found = Vec::new();
    for (id, board) in &document.boards {
        nets(id, board, &mut found);
    }
    if found.is_empty() {
        return (Cow::Borrowed(document), None);
    }
    let mut named = document.clone();
    for r in &found {
        let board = named.boards.get_mut(&r.board);
        if let Some(net) = board.and_then(|b| b.nets.get_mut(&r.id)) {
            net.net_name.clone_from(&r.new);
        }
    }
    let note = note(NETS, "nets", "net_name", &found);
    (Cow::Owned(named), Some(note))
}

/// The document with a name of its own for every net class, and the note that says what was
/// renamed. A class without a name goes by its ID. Of two classes with one name, the first keeps
/// it.
pub fn name_net_classes(document: &Document) -> (Cow<'_, Document>, Option<Note>) {
    let mut found = Vec::new();
    for (id, board) in &document.boards {
        let names: Vec<(&Id, String)> = board
            .netclasses
            .iter()
            .map(|(class_id, class)| {
                let name = class.name.clone().unwrap_or_else(|| class_id.clone());
                (class_id, name)
            })
            .filter(|(_, name)| !name.is_empty())
            .collect();
        let taken: BTreeSet<&str> = names.iter().map(|(_, name)| name.as_str()).collect();
        later(
            id,
            names
                .iter()
                .map(|(class_id, name)| (*class_id, name.as_str())),
            &taken,
            &mut found,
        );
    }
    if found.is_empty() {
        return (Cow::Borrowed(document), None);
    }
    let mut named = document.clone();
    for r in &found {
        let board = named.boards.get_mut(&r.board);
        if let Some(class) = board.and_then(|b| b.netclasses.get_mut(&r.id)) {
            class.name = Some(r.new.clone());
        }
    }
    let note = note(CLASSES, "netclasses", "name", &found);
    (Cow::Owned(named), Some(note))
}
