//! Solder mask settings that a KiCad object has no place for, and the tenting of vias, in the
//! form of our CC0 KiCad 10 boards. The evidence is in `docs/neutral-format/kicad-writer.md`.
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{Board, LayerKind, Pad, Padstack, Side, Via, ViaType};

fn lost(notes: &mut Vec<Note>, path: String, message: String) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
}

fn on_side(board: &Board, id: &str, side: Side) -> bool {
    board
        .layers
        .get(id)
        .is_some_and(|l| l.kind == LayerKind::SolderMask && l.side == side)
}

/// Whether the mask covers one side. `None` when nothing says, or when two layers disagree.
fn tented(board: &Board, stack: &Padstack, side: Side) -> Option<bool> {
    let mut stated = stack
        .tenting
        .iter()
        .filter(|(id, _)| on_side(board, id, side))
        .map(|(_, tented)| *tented);
    let first = stated.next()?;
    stated.all(|t| t == first).then_some(first)
}

/// The `tenting` token of a via, with a space before it, or nothing. Each setting that is not
/// written gets a note at its own path.
pub(super) fn via_tenting(board: &Board, via: &Via, notes: &mut Vec<Note>, path: &str) -> String {
    let stack = &via.padstack;
    for (id, margin) in &stack.margins {
        let size = margin
            .absolute
            .map_or_else(String::new, |m| format!(" of {m:.4} mm"));
        lost(
            notes,
            format!("{path}/padstack/margins/{id}"),
            format!("Our boards show no mask margin on a via, so its margin{size} is not written; KiCad applies its own"),
        );
    }
    let shown = matches!(via.via_type, ViaType::Through | ViaType::Blind);
    let sides = (
        tented(board, stack, Side::Top),
        tented(board, stack, Side::Bottom),
    );
    if let (true, (Some(front), Some(back))) = (shown, sides) {
        let word = |tented: bool| if tented { "yes" } else { "no" };
        return format!(" (tenting (front {}) (back {}))", word(front), word(back));
    }
    for (id, tented) in &stack.tenting {
        let state = if *tented { "tented" } else { "open" };
        lost(
            notes,
            format!("{path}/padstack/tenting/{id}"),
            format!("The via is {state} on this side, which is not written: our boards show tenting only on through and blind vias, with both sides known"),
        );
    }
    String::new()
}

/// Notes what a surface pad with copper on `near` alone says about the mask on the other side,
/// `far`; both are sides of the footprint before it is placed. A setting
/// equal to the one on its own side is not lost, and neither is a value the board gave it.
pub(super) fn far_side(board: &Board, pad: &Pad, near: Side, notes: &mut Vec<Note>, path: &str) {
    const MESSAGE: &str =
        "The pad has no copper on this side, so its own mask setting there is not written";
    let far = if near == Side::Bottom {
        Side::Top
    } else {
        Side::Bottom
    };
    let stack = &pad.padstack;
    let near_margin = stack
        .margins
        .iter()
        .find(|(id, _)| on_side(board, id, near))
        .map(|(_, margin)| margin);
    let near_tenting = tented(board, stack, near);
    for (id, tented) in &stack.tenting {
        if on_side(board, id, far) && Some(*tented) != near_tenting {
            lost(
                notes,
                format!("{path}/padstack/tenting/{id}"),
                MESSAGE.into(),
            );
        }
    }
    for (id, margin) in &stack.margins {
        if on_side(board, id, far) && margin.inherited_from.is_none() && Some(margin) != near_margin
        {
            lost(
                notes,
                format!("{path}/padstack/margins/{id}"),
                MESSAGE.into(),
            );
        }
    }
    for id in stack.layers.keys() {
        if on_side(board, id, far) {
            lost(
                notes,
                format!("{path}/padstack/layers/{id}"),
                MESSAGE.into(),
            );
        }
    }
}
