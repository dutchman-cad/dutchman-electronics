//! Locks, groups, and net ties, in the forms of our CC0 board `k10-marks`, which KiCad 10.0.9
//! saved. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::{quoted, Growth};
use dutchman_board_core::{Note, Refusal, Stage};
use dutchman_board_model::{Board, CopperRegion, Id, NetRef, ObjectKind, ObjectRef, Side};
use std::collections::{BTreeMap, BTreeSet};

/// The component whose footprint holds this copper shape: a shape of a part with a net tie,
/// which KiCad allows to join two nets only inside the footprint.
pub(super) fn tie_part<'a>(board: &Board, region: &'a CopperRegion) -> Option<&'a Id> {
    let owner = region
        .owner
        .as_ref()
        .filter(|o| o.kind == ObjectKind::Component)?;
    let component = board.components.get(&owner.id)?;
    let placed = matches!(component.placement.side, Side::Top | Side::Bottom);
    let tie = board
        .footprints
        .get(&component.footprint)
        .is_some_and(|f| !f.net_tie_pad_groups.is_empty());
    (placed && tie && !matches!(region.net, NetRef::Net { .. })).then_some(&owner.id)
}

/// The `net_tie_pad_groups` line of a footprint.
pub(super) fn net_ties(
    groups: &[Vec<String>],
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) {
    let mut list = String::new();
    for (i, group) in groups.iter().enumerate() {
        // KiCad separates the numbers of one entry with commas.
        if group.is_empty() || group.iter().any(|n| n.is_empty() || n.contains(',')) {
            notes.push(
                Note::new(
                    "target.feature_dropped",
                    Stage::Encode,
                    "KiCad cannot name these pads in a net tie, so its design check may report \
                     a short there",
                )
                .with_path(format!("{path}/net_tie_pad_groups/{i}")),
            );
            continue;
        }
        list.push(' ');
        list.push_str(&quoted(&group.join(",")));
    }
    if !list.is_empty() {
        output.push_str(&format!("(net_tie_pad_groups{list})\n"));
    }
}

/// Where each form in a piece of output closes: the byte of its last parenthesis.
fn closes(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let (mut depth, mut string, mut escaped) = (0usize, false, false);
    for (at, byte) in text.bytes().enumerate() {
        if string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => string = true,
            b'(' => depth = depth.saturating_add(1),
            b')' => {
                if depth == 1 {
                    found.push(at);
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    found
}

/// The IDs of what is written for the objects that groups name.
pub(super) struct Marks {
    /// The IDs of the written forms of each object that is in a group.
    members: BTreeMap<ObjectRef, Vec<String>>,
    /// The ID of each group.
    groups: BTreeMap<Id, String>,
    issued: u64,
}

impl Marks {
    pub(super) fn new(board: &Board) -> Marks {
        let mut marks = Marks {
            members: BTreeMap::new(),
            groups: BTreeMap::new(),
            issued: 0,
        };
        for (id, group) in &board.groups {
            let written = marks.issue();
            marks.groups.insert(id.clone(), written);
            for member in &group.members {
                if member.kind != ObjectKind::Group {
                    marks.members.entry(member.clone()).or_default();
                }
            }
        }
        marks
    }

    /// A new ID. The same board gets the same IDs.
    fn issue(&mut self) -> String {
        self.issued = self.issued.saturating_add(1);
        format!("00000000-0000-4000-8000-{:012x}", self.issued)
    }

    /// Gives each form written since `from`, which stands for one object, its lock, and its ID
    /// when a group names the object.
    pub(super) fn stamp(
        &mut self,
        output: &mut String,
        from: usize,
        kind: ObjectKind,
        id: &str,
        locked: bool,
    ) {
        let object = ObjectRef {
            kind,
            id: id.to_string(),
        };
        let grouped = self.members.contains_key(&object);
        if (!locked && !grouped) || !output.is_char_boundary(from) {
            return;
        }
        let tail = output.split_off(from);
        let mut copied = 0usize;
        let mut ids = Vec::new();
        for at in closes(&tail) {
            output.push_str(tail.get(copied..at).unwrap_or_default());
            if locked {
                output.push_str(" (locked yes)");
            }
            if grouped {
                let written = self.issue();
                output.push_str(&format!(" (uuid \"{written}\")"));
                ids.push(written);
            }
            copied = at;
        }
        output.push_str(tail.get(copied..).unwrap_or_default());
        if let Some(found) = self.members.get_mut(&object) {
            found.append(&mut ids);
        }
    }

    /// Writes the groups. KiCad keeps one group for each item.
    pub(super) fn groups(
        &self,
        board: &Board,
        growth: &mut Growth,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Result<(), Refusal> {
        // The groups that hold something written, themselves or in a group of theirs.
        let mut parents: BTreeMap<&Id, Vec<&Id>> = BTreeMap::new();
        let mut waiting: Vec<&Id> = Vec::new();
        let mut written: BTreeSet<&Id> = BTreeSet::new();
        for (id, group) in &board.groups {
            for member in &group.members {
                if member.kind == ObjectKind::Group {
                    parents.entry(&member.id).or_default().push(id);
                } else if self.members.get(member).is_some_and(|f| !f.is_empty())
                    && written.insert(id)
                {
                    waiting.push(id);
                }
            }
        }
        // Each group waits once.
        while let Some(child) = waiting.pop() {
            for &parent in parents.get(child).into_iter().flatten() {
                if written.insert(parent) {
                    waiting.push(parent);
                }
            }
        }
        let mut taken: BTreeSet<&str> = BTreeSet::new();
        for (id, group) in &board.groups {
            growth.report(notes)?;
            let field = format!("{path}/groups/{id}");
            let Some(own) = self.groups.get(id).filter(|_| written.contains(id)) else {
                super::dropped(notes, &field);
                continue;
            };
            let mut members = Vec::new();
            for member in &group.members {
                let found: Vec<&str> = if member.kind == ObjectKind::Group {
                    self.groups
                        .get(&member.id)
                        .filter(|_| written.contains(&member.id))
                        .map(String::as_str)
                        .into_iter()
                        .collect()
                } else {
                    let ids = self.members.get(member).into_iter().flatten();
                    ids.map(String::as_str).collect()
                };
                let before = members.len();
                for found in &found {
                    if taken.insert(found) {
                        members.push(quoted(found));
                    }
                }
                if members.len() == before {
                    super::dropped(notes, &format!("{field}/members"));
                    growth.report(notes)?;
                }
            }
            if !group.attributes.is_empty() {
                super::dropped(notes, &format!("{field}/attributes"));
            }
            if group.source_ref.is_some() {
                super::dropped(notes, &format!("{field}/source_ref"));
            }
            let locked = if group.locked == Some(true) {
                " (locked yes)"
            } else {
                ""
            };
            output.push_str(&format!(
                "(group {} (uuid \"{own}\"){locked} (members {}))\n",
                quoted(group.name.as_deref().unwrap_or("")),
                members.join(" ")
            ));
            growth.check(output, notes)?;
        }
        Ok(())
    }
}
