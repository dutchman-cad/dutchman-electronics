//! Footprint marks, net ties, locks, and editor groups of a board, for a read that keeps a
//! design. The forms are those of the published format
//! (https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) and of our CC0 board `k10-marks`,
//! which KiCad 10.0.9 saved.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{ItemGroup, MarkedItem, Marks, Note, PartMarks, Severity};

use crate::sexpr::Node;

/// The most groups, and members of all groups, that are kept.
const MAX_GROUPS: usize = 10_000;
const MAX_MEMBERS: usize = 1_000_000;
/// The most net-tie pad groups of one part, and pads of one of them.
const MAX_TIES: usize = 256;
const MAX_TIE_PADS: usize = 1_024;

/// The notes that the reader writes about what an output without marks loses. An output that
/// keeps marks leaves them out.
const READ_NOTES: [&str; 5] = [
    "locked flag(s) (editor state is not retained)",
    "net-tie pad group(s) (electrical grouping is not retained)",
    "(the marks are not retained)",
    "their tie to the part is omitted, so moving the part does not move them",
    "editor group(s) of the board (\"group\") omitted: their items are read one by one",
];
/// With a layer mapping only the marks of the parts are kept.
const PART_NOTES: [&str; 1] = ["(the marks are not retained)"];

/// How long each of the reader's lists is.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lengths {
    pub components: usize,
    pub copper: usize,
    pub graphics: usize,
    pub texts: usize,
    pub mask_openings: usize,
    pub keepouts: usize,
    pub pours: usize,
}

struct Group<'a> {
    name: &'a str,
    locked: bool,
    /// The ids it lists that name no group.
    listed: usize,
    found: usize,
    parent: Option<usize>,
    /// A group further up its chain of parents, or itself when it has none: a short way to the top.
    above: usize,
    members: BTreeSet<MarkedItem>,
}

/// Collects the marks while the board's items are read one by one.
pub(crate) struct Collector<'a> {
    marks: Marks,
    groups: Vec<Group<'a>>,
    /// The group that lists each item's id.
    group_of: BTreeMap<&'a str, usize>,
    /// How many of the file's lock flags are kept.
    locks: usize,
    /// Groups and members past the limits, listed twice, or in a cycle.
    left: usize,
    /// Net-tie pad groups of a part, and pads of one, past the limits.
    ties_left: usize,
}

fn id_of(node: &Node) -> Option<&str> {
    ["uuid", "tstamp", "id"]
        .iter()
        .find_map(|name| node.child(name)?.str_at(0))
}

/// Whether an item is locked: `locked` or `(locked yes)`, but not `(locked no)`.
pub(crate) fn locked(node: &Node) -> bool {
    node.has_flag("locked")
        || node
            .child("locked")
            .is_some_and(|l| l.str_at(0) != Some("no"))
}

/// How many of the reader's counted lock flags a locked item with a place in the result answers.
/// The reader does not count a copper zone's lock as lost, so it is not one of those that are kept
/// either. KiCad 10.0.9 saves the lock of a dimension on its text too (`k10-keeps`).
pub(crate) fn flags(node: &Node) -> usize {
    match node.head() {
        Some("zone") if node.child("keepout").is_none() => 0,
        Some("dimension") => {
            let texts = node.children("gr_text").filter(|text| locked(text));
            texts.count().saturating_add(1)
        }
        _ => 1,
    }
}

/// What the reader made of one item that is no footprint: the lists were `before` long, and are
/// `after` long now.
pub(crate) fn added(node: &Node, before: Lengths, after: Lengths) -> Vec<MarkedItem> {
    let mut items: Vec<MarkedItem> = Vec::new();
    items.extend((before.pours..after.pours).map(MarkedItem::Pour));
    items.extend((before.keepouts..after.keepouts).map(MarkedItem::Keepout));
    // A zone's saved copper belongs to the zone.
    if node.head() != Some("zone") || items.is_empty() {
        items.extend((before.copper..after.copper).map(MarkedItem::Copper));
        items.extend((before.graphics..after.graphics).map(MarkedItem::Graphic));
        items.extend((before.texts..after.texts).map(MarkedItem::Text));
        items.extend((before.mask_openings..after.mask_openings).map(MarkedItem::MaskOpening));
    }
    items
}

impl<'a> Collector<'a> {
    pub(crate) fn new(root: &'a Node) -> Collector<'a> {
        let mut found = Collector {
            marks: Marks::default(),
            groups: Vec::new(),
            group_of: BTreeMap::new(),
            locks: 0,
            left: 0,
            ties_left: 0,
        };
        let mut ids: BTreeMap<&str, usize> = BTreeMap::new();
        for node in root.children("group") {
            if found.groups.len() >= MAX_GROUPS {
                found.left = found.left.saturating_add(1);
                continue;
            }
            if let Some(id) = id_of(node) {
                ids.entry(id).or_insert(found.groups.len());
            }
            found.groups.push(Group {
                name: node.str_at(0).unwrap_or(""),
                locked: locked(node),
                listed: 0,
                found: 0,
                parent: None,
                above: found.groups.len(),
                members: BTreeSet::new(),
            });
        }
        let mut members = 0usize;
        for (index, node) in root.children("group").take(MAX_GROUPS).enumerate() {
            let listed = node.child("members").map_or(&[][..], Node::args);
            for id in listed.iter().filter_map(Node::text) {
                if members >= MAX_MEMBERS {
                    found.left = found.left.saturating_add(1);
                    continue;
                }
                members = members.saturating_add(1);
                if let Some(&child) = ids.get(id) {
                    found.nest(child, index);
                } else if found.group_of.contains_key(id) {
                    found.left = found.left.saturating_add(1);
                } else {
                    found.group_of.insert(id, index);
                    if let Some(group) = found.groups.get_mut(index) {
                        group.listed = group.listed.saturating_add(1);
                    }
                }
            }
        }
        found
    }

    /// Puts the group `child` in the group `parent`, unless it has one or that makes a cycle.
    fn nest(&mut self, child: usize, parent: usize) {
        // A group without a parent is the top of its own chain, so it makes a cycle only when it
        // is also the top of the new parent's.
        let free = self.groups.get(child).is_some_and(|g| g.parent.is_none());
        if !free || self.top(parent) == child {
            self.left = self.left.saturating_add(1);
            return;
        }
        if let Some(group) = self.groups.get_mut(child) {
            group.parent = Some(parent);
            group.above = parent;
        }
    }

    /// The group at the top of the chain of parents of `at`. Each step shortens the way for the
    /// next call, so that a file of deeply nested groups listed many times costs little.
    fn top(&mut self, mut at: usize) -> usize {
        for _ in 0..self.groups.len() {
            let Some(next) = self.groups.get(at).map(|g| g.above) else {
                break;
            };
            let Some(after) = self.groups.get(next).map(|g| g.above) else {
                break;
            };
            if next == at {
                break;
            }
            if let Some(group) = self.groups.get_mut(at) {
                group.above = after;
            }
            at = after;
        }
        at
    }

    /// Takes what the reader made of one item of the board: the lists were `before` long, and
    /// are `after` long now.
    pub(crate) fn item(&mut self, node: &'a Node, before: Lengths, after: Lengths) {
        let footprint = matches!(node.head(), Some("footprint" | "module"));
        let items = if footprint && after.components > before.components {
            vec![MarkedItem::Part(before.components)]
        } else {
            added(node, before, after)
        };
        if items.is_empty() {
            return;
        }
        if locked(node) {
            self.marks.locked.extend(items.iter().copied());
            self.locks = self.locks.saturating_add(flags(node));
        }
        let group = id_of(node).and_then(|id| self.group_of.remove(id));
        if let Some(group) = group.and_then(|g| self.groups.get_mut(g)) {
            group.found = group.found.saturating_add(1);
            group.members.extend(items);
        }
    }

    /// Takes the lock of an item that is kept but is in none of the board's lists, a picture or a
    /// barcode.
    pub(crate) fn kept_lock(&mut self, node: &Node) {
        if locked(node) {
            self.locks = self.locks.saturating_add(flags(node));
        }
    }

    /// Takes the locks of what a footprint holds: the locked items, and how many of the file's
    /// lock flags they answer.
    pub(crate) fn part_locks(&mut self, items: &[MarkedItem], flags: usize) {
        self.marks.locked.extend(items.iter().copied());
        self.locks = self.locks.saturating_add(flags);
    }

    /// Takes the marks of the footprint that became part `part`, whose own shapes on copper and
    /// the solder mask are `shapes`.
    pub(crate) fn footprint(&mut self, node: &Node, part: usize, shapes: &[MarkedItem]) {
        for shape in shapes {
            match *shape {
                MarkedItem::Copper(index) => self.marks.part_copper.insert(index, part),
                MarkedItem::MaskOpening(index) => self.marks.part_mask_openings.insert(index, part),
                MarkedItem::Graphic(index) => self.marks.part_graphics.insert(index, part),
                _ => None,
            };
        }
        let said = |word: &str| {
            node.child("attr")
                .is_some_and(|a| a.args().iter().any(|k| k.text() == Some(word)))
        };
        let mut ties: Vec<Vec<String>> = Vec::new();
        let listed = node
            .child("net_tie_pad_groups")
            .map_or(&[][..], Node::args)
            .iter()
            .filter_map(Node::text);
        for (nth, group) in listed.enumerate() {
            if nth >= MAX_TIES {
                self.ties_left = self.ties_left.saturating_add(1);
                continue;
            }
            let mut numbers = group
                .split(',')
                .map(str::trim)
                .filter(|number| !number.is_empty());
            let pads: Vec<String> = numbers
                .by_ref()
                .take(MAX_TIE_PADS)
                .map(str::to_string)
                .collect();
            self.ties_left = self.ties_left.saturating_add(numbers.count());
            if !pads.is_empty() {
                ties.push(pads);
            }
        }
        let marks = PartMarks {
            exclude_from_bom: said("exclude_from_bom"),
            exclude_from_position_files: said("exclude_from_pos_files"),
            board_only: said("board_only"),
            allow_missing_courtyard: said("allow_missing_courtyard"),
            allow_solder_mask_bridges: said("allow_soldermask_bridges"),
            net_tie_pad_groups: ties,
        };
        if marks != PartMarks::default() {
            self.marks.parts.insert(part, marks);
        }
    }

    /// Follows the mask openings to their new places after the reader took those at `taken` out
    /// of its list.
    pub(crate) fn openings_removed(&mut self, taken: &BTreeSet<usize>) {
        if taken.is_empty() {
            return;
        }
        let taken: Vec<usize> = taken.iter().copied().collect();
        // The new place of an opening, unless it is one that left.
        let place = |old: usize| match taken.binary_search(&old) {
            Ok(_) => None,
            Err(before) => Some(old.saturating_sub(before)),
        };
        let item = |item: MarkedItem| match item {
            MarkedItem::MaskOpening(old) => place(old).map(MarkedItem::MaskOpening),
            other => Some(other),
        };
        self.marks.locked = std::mem::take(&mut self.marks.locked)
            .into_iter()
            .filter_map(item)
            .collect();
        for group in &mut self.groups {
            group.members = std::mem::take(&mut group.members)
                .into_iter()
                .filter_map(item)
                .collect();
        }
        self.marks.part_mask_openings = std::mem::take(&mut self.marks.part_mask_openings)
            .into_iter()
            .filter_map(|(old, part)| Some((place(old)?, part)))
            .collect();
    }

    /// The marks, with what of `notes` and of `flags` lock flags of the file they answer.
    /// `mapped` says that a layer mapping moved items, so only the marks of the parts hold.
    pub(crate) fn finish(mut self, notes: &[Note], flags: usize, mapped: bool) -> Marks {
        let answered: &[&str] = if mapped { &PART_NOTES } else { &READ_NOTES };
        self.marks.read_notes = notes
            .iter()
            .filter(|n| answered.iter().any(|end| n.message.ends_with(end)))
            .map(|n| n.message.clone())
            .collect();
        if mapped {
            self.marks.locked.clear();
            self.marks.part_copper.clear();
            self.marks.part_mask_openings.clear();
            self.marks.part_graphics.clear();
            return self.marks;
        }
        // A group with nothing in the result, and no group that has something, is left out.
        let mut kept: Vec<bool> = self.groups.iter().map(|g| !g.members.is_empty()).collect();
        for start in 0..self.groups.len() {
            if !self
                .groups
                .get(start)
                .is_some_and(|g| !g.members.is_empty())
            {
                continue;
            }
            let mut at = self.groups.get(start).and_then(|g| g.parent);
            while let Some(found) = at {
                match kept.get_mut(found) {
                    Some(seen) if !*seen => *seen = true,
                    _ => break,
                }
                at = self.groups.get(found).and_then(|g| g.parent);
            }
        }
        let mut place = Vec::with_capacity(kept.len());
        let mut count = 0usize;
        for keep in &kept {
            place.push(keep.then_some(count));
            count = count.saturating_add(usize::from(*keep));
        }
        let new_place = |old: usize| place.get(old).copied().flatten();
        let mut missing = 0usize;
        let mut empty = 0usize;
        let mut groups = Vec::with_capacity(count);
        let mut nested = Vec::new();
        for (index, group) in self.groups.into_iter().enumerate() {
            missing = missing.saturating_add(group.listed.saturating_sub(group.found));
            let Some(new) = new_place(index) else {
                empty = empty.saturating_add(1);
                continue;
            };
            if group.locked {
                self.marks.locked.insert(MarkedItem::Group(new));
                self.locks = self.locks.saturating_add(1);
            }
            if let Some(parent) = group.parent.and_then(new_place) {
                nested.push((parent, new));
            }
            groups.push(ItemGroup {
                name: group.name.to_string(),
                locked: group.locked,
                members: group.members,
            });
        }
        for (parent, child) in nested {
            if let Some(group) = groups.get_mut(parent) {
                group.members.insert(MarkedItem::Group(child));
            }
        }
        self.marks.groups = groups;
        for (count, severity, what) in [
            (
                missing,
                Severity::Info,
                "member(s) of editor groups that are not items of the result omitted from their \
                 groups",
            ),
            (
                empty,
                Severity::Info,
                "editor group(s) with nothing in the result omitted",
            ),
            (
                self.left,
                Severity::Info,
                "editor group(s) or member(s) listed twice, in a cycle, or past the limit \
                 omitted",
            ),
            (
                self.ties_left,
                Severity::Dropped,
                "net-tie pad group(s) past the 256 of a footprint, or pad(s) of a group past its \
                 1024, omitted",
            ),
            (
                flags.saturating_sub(self.locks),
                Severity::Info,
                "locked flag(s) of hidden fields, or of other items that are not in the result, \
                 omitted",
            ),
        ] {
            if count > 0 {
                self.marks.kept_notes.push(Note {
                    severity,
                    message: format!("{count} {what}"),
                });
            }
        }
        self.marks
    }
}
