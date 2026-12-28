//! Locks, groups, and net ties, in the forms of our CC0 board `k10-marks`, which KiCad 10.0.9
//! saved. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::{quoted, Growth};
use dutchman_board_core::{Budget, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::{object_path, Board, Group, Id, ObjectKind, ObjectRef};
use std::collections::{BTreeMap, BTreeSet};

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

/// Where each form in a piece of output closes, as the byte of its last parenthesis, with the ID
/// that the form already states for itself.
fn closes(text: &str) -> Vec<(usize, Option<&str>)> {
    let mut found = Vec::new();
    let mut own = None;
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
            b'(' => {
                if depth == 1 {
                    let id = text.get(at..).and_then(|f| f.strip_prefix("(uuid \""));
                    own = id
                        .and_then(|rest| rest.split_once('"'))
                        .map(|p| p.0)
                        .or(own);
                }
                depth = depth.saturating_add(1);
            }
            b')' => {
                if depth == 1 {
                    found.push((at, own.take()));
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    found
}

/// Locks each form written since `from`, which is inside a footprint. A group never names one.
pub(super) fn lock(output: &mut String, from: usize) {
    if !output.is_char_boundary(from) {
        return;
    }
    let tail = output.split_off(from);
    let mut copied = 0usize;
    for (at, _) in closes(&tail) {
        output.push_str(tail.get(copied..at).unwrap_or_default());
        output.push_str(" (locked yes)");
        copied = at;
    }
    output.push_str(tail.get(copied..).unwrap_or_default());
}

/// The last number that we have to skip so that no new ID repeats one that a zone keeps: a board
/// we wrote, read and written again keeps our own numbers. The copies of a zone in pieces differ
/// in the last two digits, so the whole block of 256 is skipped.
fn taken_numbers(board: &Board) -> u64 {
    let kept = board.zones.values().filter_map(|zone| {
        let id = zone.attributes.get(super::copper_areas::UUID)?;
        let number = id.strip_prefix(ISSUED)?;
        let number = u64::from_str_radix(number, 16).ok()?;
        // We never issue as many, so a higher one is not in the way, and the ID keeps its length.
        (number < MOST_ISSUED).then_some(number)
    });
    kept.map(|number| number | 0xff).max().unwrap_or(0)
}

/// Far more IDs than a board of the size we read can need.
const MOST_ISSUED: u64 = 1 << 40;

/// The start of every ID that we issue.
const ISSUED: &str = "00000000-0000-4000-8000-";

/// The groups that are no component classes: the footprints hold those.
fn ordinary(board: &Board) -> impl Iterator<Item = (&Id, &Group)> {
    board
        .groups
        .iter()
        .filter(|(_, group)| group.component_class().is_none())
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
    pub(super) fn new(board: &Board, budget: &Budget) -> Result<Marks, Refusal> {
        let mut work = WorkMeter::new(budget);
        let mut bytes = 0usize;
        let mut marks = Marks {
            members: BTreeMap::new(),
            groups: BTreeMap::new(),
            issued: taken_numbers(board),
        };
        for (id, group) in ordinary(board) {
            work.spend(1)?;
            bytes = bytes.saturating_add(id.len());
            budget.check("max_output_bytes", budget.max_output_bytes, bytes as u64)?;
            let written = marks.issue();
            marks.groups.insert(id.clone(), written);
            for member in &group.members {
                work.spend(1)?;
                if member.kind != ObjectKind::Group && !marks.members.contains_key(member) {
                    bytes = bytes.saturating_add(member.id.len());
                    budget.check("max_output_bytes", budget.max_output_bytes, bytes as u64)?;
                    marks.members.entry(member.clone()).or_default();
                }
            }
        }
        Ok(marks)
    }

    /// A new ID. The same board gets the same IDs.
    fn issue(&mut self) -> String {
        self.issued = self.issued.saturating_add(1);
        format!("{ISSUED}{:012x}", self.issued)
    }

    /// Gives each form written since `from`, which stands for one object, its lock, and its ID
    /// when a group names the object. A form that states its own ID keeps that one only.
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
        for (at, own) in closes(&tail) {
            output.push_str(tail.get(copied..at).unwrap_or_default());
            if locked {
                output.push_str(" (locked yes)");
            }
            match own {
                _ if !grouped => {}
                Some(own) => ids.push(own.to_string()),
                None => {
                    let written = self.issue();
                    output.push_str(&format!(" (uuid \"{written}\")"));
                    ids.push(written);
                }
            }
            copied = at;
        }
        output.push_str(tail.get(copied..).unwrap_or_default());
        if let Some(found) = self.members.get_mut(&object) {
            found.append(&mut ids);
        }
    }

    /// Gives the one form written since `from`, which stands for all these objects, an ID when a
    /// group names one of them. It has its lock already.
    pub(super) fn stamp_all<'o>(
        &mut self,
        output: &mut String,
        from: usize,
        objects: impl Iterator<Item = (ObjectKind, &'o str)>,
    ) {
        let grouped: Vec<ObjectRef> = objects
            .map(|(kind, id)| ObjectRef {
                kind,
                id: id.to_string(),
            })
            .filter(|object| self.members.contains_key(object))
            .collect();
        let Some(first) = grouped.first() else {
            return;
        };
        self.stamp(output, from, first.kind, &first.id, false);
        let ids = self.members.get(first).cloned().unwrap_or_default();
        for other in grouped.iter().skip(1) {
            if let Some(found) = self.members.get_mut(other) {
                found.clone_from(&ids);
            }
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
        // The default allows a hundred million memberships or expanded forms, far beyond a
        // board's groups. Shared multi-form objects are looked up only once.
        let mut work = WorkMeter::new(growth.budget);
        // The groups that hold something written, themselves or in a group of theirs.
        let mut parents: BTreeMap<&Id, Vec<&Id>> = BTreeMap::new();
        let mut waiting: Vec<&Id> = Vec::new();
        let mut written: BTreeSet<&Id> = BTreeSet::new();
        for (id, group) in ordinary(board) {
            work.spend(1)?;
            for member in &group.members {
                work.spend(1)?;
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
                work.spend(1)?;
                if written.insert(parent) {
                    waiting.push(parent);
                }
            }
        }
        let mut taken: BTreeSet<&str> = BTreeSet::new();
        let mut seen = BTreeSet::<&ObjectRef>::new();
        for (id, group) in ordinary(board) {
            growth.report(notes)?;
            let field = object_path(path, "groups", id);
            let Some(own) = self.groups.get(id).filter(|_| written.contains(id)) else {
                super::dropped(notes, &field);
                continue;
            };
            let mut members = Vec::new();
            let mut member_bytes = output.len();
            // One form, such as a table, may stand for several members.
            let mut added: BTreeSet<&str> = BTreeSet::new();
            for member in &group.members {
                work.spend(1)?;
                // A group's members are a set. A repeated object therefore belongs to an
                // earlier group; do not expand its forms again.
                if !seen.insert(member) {
                    super::dropped(notes, &format!("{field}/members"));
                    growth.report(notes)?;
                    continue;
                }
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
                    work.spend(1)?;
                    if taken.insert(found) {
                        member_bytes = member_bytes.saturating_add(found.len()).saturating_add(3);
                        growth.room(member_bytes)?;
                        added.insert(found);
                        members.push(quoted(found));
                    }
                }
                let there = found.iter().any(|found| added.contains(found));
                if members.len() == before && !there {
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
