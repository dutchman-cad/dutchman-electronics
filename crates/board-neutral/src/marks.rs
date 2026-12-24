//! The reader's marks in the document: assembly marks of parts, net ties, locks, and groups.
//! They go in after the document is checked and repaired, so each names only an object that the
//! document holds.

use board_model as b;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model as n;
use std::collections::BTreeSet;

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
    for item in &marks.locked {
        for object in objects(out, *item) {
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
