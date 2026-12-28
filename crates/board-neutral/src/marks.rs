//! The reader's marks in the document: assembly marks of parts, net ties, locks, and groups.
//! They go in after the document is checked and repaired, so each names only an object that the
//! document holds.

use board_model as b;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model as n;
use std::collections::{BTreeMap, BTreeSet};

fn group_id(group: usize) -> n::Id {
    format!("group-{group:05}")
}

pub(crate) fn write(board: &b::Board, doc: &mut n::Document) {
    let Some(out) = doc.boards.get_mut("board") else {
        return;
    };
    let marks = &board.marks;
    let yes = |said: bool| said.then_some(true);
    for (part, said) in &marks.parts {
        let Some(component) = out.components.get_mut(&format!("component-{part}")) else {
            continue;
        };
        component.exclude_from_bom = yes(said.exclude_from_bom);
        component.exclude_from_position_files = yes(said.exclude_from_position_files);
        component.board_only = yes(said.board_only);
        component.allow_missing_courtyard = yes(said.allow_missing_courtyard);
        component.allow_solder_mask_bridges = yes(said.allow_solder_mask_bridges);
        if let Some(footprint) = out.footprints.get_mut(&component.footprint) {
            footprint.net_tie_pad_groups = said.net_tie_pad_groups.clone();
        }
    }
    let shapes = (marks.part_copper.iter())
        .map(|(i, part)| (b::MarkedItem::Copper(*i), part))
        .chain(
            (marks.part_mask_openings.iter())
                .map(|(i, part)| (b::MarkedItem::MaskOpening(*i), part)),
        )
        .chain((marks.part_graphics.iter()).map(|(i, part)| (b::MarkedItem::Graphic(*i), part)));
    for (item, part) in shapes {
        let id = format!("component-{part}");
        if !out.components.contains_key(&id) {
            continue;
        }
        let owner = Some(n::ObjectRef {
            kind: n::ObjectKind::Component,
            id,
        });
        for object in objects(out, item) {
            let id = &object.id;
            let slot = match object.kind {
                n::ObjectKind::Route => out.routes.get_mut(id).map(|o| &mut o.owner),
                n::ObjectKind::CopperRegion => out.copper_regions.get_mut(id).map(|o| &mut o.owner),
                n::ObjectKind::Graphic => out.graphics.get_mut(id).map(|o| &mut o.owner),
                _ => None,
            };
            if let Some(slot) = slot {
                *slot = owner.clone();
            }
        }
    }
    // The footprint that holds each pad: a pad is no object of the board itself.
    let holds: BTreeMap<n::Id, n::Id> = if marks.locked.is_empty() {
        BTreeMap::new()
    } else {
        (out.footprints.iter())
            .flat_map(|(id, held)| held.pads.keys().map(move |pad| (pad.clone(), id.clone())))
            .collect()
    };
    let mut unlocked = 0u64;
    for item in &marks.locked {
        let found = objects(out, *item);
        let mut pad = None;
        if let b::MarkedItem::Copper(index) = item {
            let id = format!("pad-{index}");
            let held = holds.get(&id).and_then(|part| out.footprints.get_mut(part));
            pad = held.and_then(|part| part.pads.get_mut(&id));
        }
        let gone = match item {
            // One more layer of a pad that an item before it stands for.
            b::MarkedItem::Copper(index) => !board.further_layers.contains(index),
            // A group is locked where it is made, below.
            b::MarkedItem::Group(_) => false,
            _ => true,
        };
        if gone && found.is_empty() && pad.is_none() {
            unlocked = unlocked.saturating_add(1);
        }
        if let Some(pad) = pad {
            pad.locked = Some(true);
        }
        for object in found {
            let id = &object.id;
            let lock = match object.kind {
                n::ObjectKind::Component => out.components.get_mut(id).map(|o| &mut o.locked),
                n::ObjectKind::Route => out.routes.get_mut(id).map(|o| &mut o.locked),
                n::ObjectKind::Via => out.vias.get_mut(id).map(|o| &mut o.locked),
                n::ObjectKind::CopperRegion => {
                    out.copper_regions.get_mut(id).map(|o| &mut o.locked)
                }
                n::ObjectKind::Graphic => out.graphics.get_mut(id).map(|o| &mut o.locked),
                n::ObjectKind::Text => out.texts.get_mut(id).map(|o| &mut o.locked),
                n::ObjectKind::Zone => out.zones.get_mut(id).map(|o| &mut o.locked),
                n::ObjectKind::Keepout => out.keepouts.get_mut(id).map(|o| &mut o.locked),
                // A group is locked where it is made, below.
                _ => None,
            };
            if let Some(lock) = lock {
                *lock = Some(true);
            }
        }
    }
    if unlocked > 0 {
        let message = "Locked objects of the original board are not in the new file as objects of \
                       their own, so their locks are gone";
        let mut note =
            Note::new("target.feature_dropped", Stage::Encode, message).with_path("/boards/board");
        note.count = unlocked;
        doc.notes.push(note);
    }
    let mut lost = Vec::new();
    for (index, group) in marks.groups.iter().enumerate() {
        let mut members = BTreeSet::new();
        for item in &group.members {
            if let b::MarkedItem::Group(child) = item {
                if *child < marks.groups.len() {
                    members.insert(n::ObjectRef {
                        kind: n::ObjectKind::Group,
                        id: group_id(*child),
                    });
                }
                continue;
            }
            let found = objects(out, *item);
            if found.is_empty() {
                lost.push(format!("/boards/board/groups/{}/members", group_id(index)));
            }
            members.extend(found);
        }
        out.groups.insert(
            group_id(index),
            n::Group {
                name: (!group.name.is_empty()).then(|| group.name.clone()),
                attributes: Default::default(),
                source_ref: None,
                locked: yes(group.locked),
                members,
            },
        );
    }
    if !lost.is_empty() {
        let message = "Objects of a group are not in the new file as objects of their own, so the \
                       group is without them";
        let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
        note.count = lost.len() as u64;
        note.field_paths = lost;
        doc.notes.push(note);
    }
}

/// The objects of the document that stand for one object of the reader's board.
fn objects(out: &n::Board, item: b::MarkedItem) -> Vec<n::ObjectRef> {
    use n::ObjectKind as Kind;
    let candidates = match item {
        b::MarkedItem::Part(i) => vec![(Kind::Component, format!("component-{i}"))],
        b::MarkedItem::Copper(i) => vec![
            (Kind::Route, format!("copper-{i}")),
            (Kind::Via, format!("copper-{i}")),
            (Kind::CopperRegion, format!("copper-{i}")),
        ],
        b::MarkedItem::Graphic(i) => vec![(Kind::Graphic, format!("graphic-{i}"))],
        b::MarkedItem::Text(i) => vec![
            (Kind::Text, format!("text-{i}")),
            (Kind::CopperRegion, format!("copper-text-{i}")),
        ],
        b::MarkedItem::MaskOpening(i) => vec![(Kind::Graphic, format!("mask-opening-{i}"))],
        b::MarkedItem::Pour(i) => vec![(Kind::Zone, format!("pour-{i}"))],
        b::MarkedItem::Keepout(i) => vec![(Kind::Keepout, format!("keepout-{i}"))],
        b::MarkedItem::Group(i) => vec![(Kind::Group, group_id(i))],
    };
    candidates
        .into_iter()
        .filter(|(kind, id)| match kind {
            Kind::Component => out.components.contains_key(id),
            Kind::Route => out.routes.contains_key(id),
            Kind::Via => out.vias.contains_key(id),
            Kind::CopperRegion => out.copper_regions.contains_key(id),
            Kind::Graphic => out.graphics.contains_key(id),
            Kind::Text => out.texts.contains_key(id),
            Kind::Zone => out.zones.contains_key(id),
            Kind::Keepout => out.keepouts.contains_key(id),
            _ => false,
        })
        .map(|(kind, id)| n::ObjectRef { kind, id })
        .collect()
}

/// Where the copper of the reader's board is in the document.
pub struct CopperPaths<'a> {
    out: Option<&'a n::Board>,
    /// The component that holds each pad, by the pad's ID.
    pads: BTreeMap<&'a str, &'a str>,
    /// The pour that each item of copper fills.
    pours: BTreeMap<usize, usize>,
}

impl<'a> CopperPaths<'a> {
    /// `doc` is the document made from `board`.
    pub fn new(board: &b::Board, doc: &'a n::Document) -> CopperPaths<'a> {
        let out = doc.boards.get("board");
        CopperPaths {
            out,
            pads: (out.into_iter())
                .flat_map(|out| &out.components)
                .flat_map(|(id, part)| {
                    part.pad_nets
                        .keys()
                        .map(move |pad| (pad.as_str(), id.as_str()))
                })
                .collect(),
            pours: (board.pours.iter().enumerate())
                .flat_map(|(k, pour)| pour.copper.iter().map(move |&i| (i, k)))
                .collect(),
        }
    }

    /// The path of the object that holds this copper, or `None` when no object of the document
    /// does.
    pub fn of(&self, item: b::MarkedItem) -> Option<String> {
        let out = self.out?;
        if let b::MarkedItem::Copper(i) = item {
            let pad = format!("pad-{i}");
            if let Some(part) = self.pads.get(pad.as_str()) {
                return Some(format!("/boards/board/components/{part}/pads/{pad}"));
            }
        }
        let own = objects(out, item).into_iter().next();
        let object = own.or_else(|| match item {
            b::MarkedItem::Copper(i) => {
                let pour = b::MarkedItem::Pour(*self.pours.get(&i)?);
                objects(out, pour).into_iter().next()
            }
            _ => None,
        })?;
        let family = match object.kind {
            n::ObjectKind::Route => "routes",
            n::ObjectKind::Via => "vias",
            n::ObjectKind::CopperRegion => "copper_regions",
            n::ObjectKind::Graphic => "graphics",
            n::ObjectKind::Zone => "zones",
            _ => return None,
        };
        Some(format!("/boards/board/{family}/{}", object.id))
    }
}
