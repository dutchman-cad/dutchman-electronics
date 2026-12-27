//! Keepouts of the reader's board as keepouts of the document.
//!
//! The document's keepout names the classes it keeps out and the layers it is on, and no layer
//! means every layer. So an area goes in only when the source states at least one class it keeps
//! out and at least one layer. Everything else is a note.

use board_model as b;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model as n;
use std::collections::BTreeSet;

use crate::{drawings::part as part_of, dropped, region};

/// Adds keepout `i` of `board`, or says why it is left out.
pub(crate) fn write(
    board: &b::Board,
    (i, keepout): (usize, &b::Keepout),
    // The part whose footprint the area is in, or why it has none although the source names one.
    part: Option<Result<usize, String>>,
    out: &mut n::Board,
    doc: &mut n::Document,
) {
    let settings = [
        (keepout.tracks, n::ObjectClass::Track, "tracks"),
        (keepout.vias, n::ObjectClass::Via, "vias"),
        (keepout.pads, n::ObjectClass::Pad, "pads"),
        (keepout.pours, n::ObjectClass::Pour, "poured copper"),
        (keepout.parts, n::ObjectClass::Component, "parts"),
    ];
    let affects: BTreeSet<_> = settings
        .iter()
        .filter(|(kept_out, ..)| *kept_out == Some(true))
        .map(|(_, class, _)| *class)
        .collect();
    let unstated: Vec<&str> = settings
        .iter()
        .filter(|(kept_out, ..)| kept_out.is_none())
        .map(|(.., name)| *name)
        .collect();
    let unstated = b::english_list(&unstated, b::Conjunction::Or);
    let layers: BTreeSet<n::Id> = keepout
        .layers
        .iter()
        .filter(|&&l| l < board.layers.len())
        .map(|l| format!("layer-{l}"))
        .collect();
    let mut left_out = Vec::new();
    if affects.is_empty() {
        left_out.push(if unstated.is_empty() {
            "it keeps nothing out".to_string()
        } else {
            format!("the source does not state whether it keeps out {unstated}")
        });
    }
    if layers.is_empty() {
        left_out.push("the source does not state its layers".to_string());
    }
    if !left_out.is_empty() {
        let why = b::english_list(&left_out, b::Conjunction::And);
        dropped(
            doc,
            &format!("/keepouts/{i}"),
            format!("This keepout is left out: {why}."),
        );
        return;
    }
    let id = format!("keepout-{i}");
    if !unstated.is_empty() {
        let message = format!(
            "The source does not state whether this keepout keeps out {unstated}; the document \
             does not say that it does."
        );
        doc.notes.push(
            Note::new("source.recovery_applied", Stage::Encode, message)
                .with_path(format!("/boards/board/keepouts/{id}")),
        );
    }
    let owner = match part {
        Some(Ok(part)) => Some(part_of(part)),
        Some(Err(reason)) => {
            dropped(doc, &format!("/keepouts/{i}/owner"), reason);
            None
        }
        None => None,
    };
    out.keepouts.insert(
        id,
        n::Keepout {
            name: keepout.name.clone(),
            attributes: Default::default(),
            source_ref: None,
            locked: None,
            layers,
            regions: vec![region(&keepout.contour, &keepout.holes)],
            affects,
            restriction: n::Restriction::Prohibit,
            rule_overrides: Default::default(),
            owner,
        },
    );
}
