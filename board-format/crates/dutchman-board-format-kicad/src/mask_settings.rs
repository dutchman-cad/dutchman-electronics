//! The mask settings of vias, the one mask margin of a board, and the mask settings that a KiCad
//! object has no place for. The evidence is in `docs/neutral-format/kicad-writer.md`.
use super::pad_shapes::num;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{Board, LayerKind, Margin, Pad, Padstack, Side, Via, ViaType};
use std::collections::BTreeMap;

/// How far a via's margin may be from the board's and still give the same opening, millimeters.
const SAME_MARGIN: f64 = 1e-6;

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

/// The mask margin that one side of a padstack states, with the ID of its layer.
fn side_margin<'a>(board: &Board, stack: &'a Padstack, side: Side) -> Option<&'a Margin> {
    stack
        .margins
        .iter()
        .find(|(id, _)| on_side(board, id, side))
        .map(|(_, margin)| margin)
}

/// Whether the source opens the mask over one side of a via: it says the side is open, or it
/// gives a margin and does not say the side is covered.
fn opens(board: &Board, stack: &Padstack, side: Side) -> Option<bool> {
    tented(board, stack, side)
        .map(|covered| !covered)
        .or_else(|| side_margin(board, stack, side).map(|_| true))
}

/// Whether a via reaches the top and the bottom face of the board.
fn reaches(via: &Via, copper: &[(String, String)]) -> (bool, bool) {
    let through = via.via_type == ViaType::Through;
    match &via.span {
        Some(span) => (
            copper.first().is_some_and(|(id, _)| *id == span.start),
            copper.last().is_some_and(|(id, _)| *id == span.end),
        ),
        None => (through, through),
    }
}

/// The mask margin of the board, KiCad's `pad_to_mask_clearance`. KiCad 10.0.9 saves no margin
/// on a via, so every open via gets this one. We take the margin that is right for the most open
/// via faces; of two that are right for as many, the smaller one. Zero when no via states one.
pub(super) fn board_margin(board: &Board, copper: &[(String, String)]) -> f64 {
    let mut found: BTreeMap<u64, (f64, usize)> = BTreeMap::new();
    for via in board.vias.values() {
        let (top, bottom) = reaches(via, copper);
        for (side, reached) in [(Side::Top, top), (Side::Bottom, bottom)] {
            let stack = &via.padstack;
            if !reached || opens(board, stack, side) != Some(true) {
                continue;
            }
            let Some(margin) = side_margin(board, stack, side).and_then(|m| m.absolute) else {
                continue;
            };
            let margin = num(margin);
            let entry = found.entry(margin.to_bits()).or_insert((margin, 0));
            entry.1 = entry.1.saturating_add(1);
        }
    }
    found
        .into_values()
        .max_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| b.0.abs().total_cmp(&a.0.abs()))
                .then_with(|| a.0.total_cmp(&b.0))
        })
        .map_or(0.0, |(margin, _)| margin)
}

/// Puts the board's mask margin and its paste margin and ratio in the `setup` of a written board:
/// after the stack, where KiCad saves them, or in a `setup` of its own after the layer table.
/// Zero is KiCad's own.
pub(super) fn write_board_margin(output: &mut String, mask: f64, paste: Option<(f64, f64)>) {
    let (margin, ratio) = paste.map_or((0.0, 0.0), |(m, r)| (num(m), num(r)));
    let token = [
        ("pad_to_mask_clearance", mask),
        ("pad_to_paste_clearance", margin),
        ("pad_to_paste_clearance_ratio", ratio),
    ]
    .iter()
    .filter(|(_, value)| *value != 0.0)
    .map(|(name, value)| format!("({name} {value})"))
    .collect::<Vec<_>>()
    .join(" ");
    if token.is_empty() {
        return;
    }
    const STACK_END: &str = "\n))\n";
    const TABLE_END: &str = "(25 \"Edge.Cuts\" user))\n";
    if let Some(start) = output.find("(setup (stackup\n") {
        if let Some(end) = output.get(start..).and_then(|stack| stack.find(STACK_END)) {
            // Between the parenthesis that closes the stack and the one that closes `setup`.
            let at = start.saturating_add(end).saturating_add(2);
            output.insert_str(at, &format!("\n{token}"));
        }
    } else if let Some(start) = output.find(TABLE_END) {
        let at = start.saturating_add(TABLE_END.len());
        output.insert_str(at, &format!("(setup {token})\n"));
    }
}

/// What a written via needs for its faces whose opening is not the one KiCad would give them.
#[derive(Default)]
pub(super) struct Own {
    /// For the top and the bottom, the radius of an opening that is drawn as a filled circle over
    /// a tented face. A radius of zero or less is an opening of nothing, so nothing is drawn.
    pub radius: [Option<f64>; 2],
    /// The paths of those margins.
    pub paths: Vec<String>,
}

/// What the written via has on each face: whether it reaches it, and whether it has a ring there.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub reached: bool,
    pub ring: bool,
}

/// The `tenting` token of a via, with a space before it, or nothing, and the openings to draw.
/// `faces` are the top and the bottom, `size` is the via's ring diameter, and `board_margin` is
/// the margin that KiCad gives each of its openings. A side whose margin differs from that one is
/// tented, and its opening goes to the returned [`Own`]. Without a ring there, or with a margin by
/// ratio, we do not know the opening, and the side goes to `unlike`, with the difference. Each
/// other setting that is not written gets a note at its own path.
pub(super) fn via_tenting(
    board: &Board,
    via: &Via,
    (faces, size): ([Face; 2], f64),
    board_margin: f64,
    unlike: &mut Vec<(String, f64)>,
    notes: &mut Vec<Note>,
    path: &str,
) -> (String, Own) {
    let stack = &via.padstack;
    let mut drawn = Own::default();
    for ((side, face), radius) in [Side::Top, Side::Bottom]
        .into_iter()
        .zip(faces)
        .zip(&mut drawn.radius)
    {
        if !face.reached || opens(board, stack, side) != Some(true) {
            continue;
        }
        let unknown = format!("The original does not say how far the solder mask opens past the copper here, so KiCad \
         uses the board's {board_margin} mm. Check the opening");
        let Some((id, margin)) = stack
            .margins
            .iter()
            .find(|(id, _)| on_side(board, id, side))
        else {
            for id in stack.tenting.keys().filter(|id| on_side(board, id, side)) {
                lost(
                    notes,
                    format!("{path}/padstack/margins/{id}"),
                    unknown.clone(),
                );
            }
            continue;
        };
        let field = format!("{path}/padstack/margins/{id}");
        if margin.ratio.is_some() {
            lost(
                notes,
                format!("{field}/ratio"),
                "KiCad cannot set a via's mask opening as a share of its size, so that share is \
                 left out"
                    .into(),
            );
        }
        match margin.absolute {
            None => lost(notes, format!("{field}/absolute"), unknown),
            Some(own) if (own - board_margin).abs() > SAME_MARGIN => {
                if face.ring && margin.ratio.is_none() {
                    *radius = Some(num(size / 2.0 + own));
                    drawn.paths.push(format!("{field}/absolute"));
                    continue;
                }
                unlike.push((format!("{field}/absolute"), (own - board_margin).abs()));
            }
            Some(_) => {}
        }
    }
    for id in stack.margins.keys() {
        if board
            .layers
            .get(id)
            .is_some_and(|l| l.kind == LayerKind::Paste)
        {
            lost(
                notes,
                format!("{path}/padstack/margins/{id}"),
                "KiCad has no solder paste on a via, so this margin is not written".into(),
            );
        }
    }
    let word = |side, radius: Option<f64>| match opens(board, stack, side) {
        _ if radius.is_some() => "yes",
        Some(true) => "no",
        Some(false) => "yes",
        None => "none",
    };
    // Each side is worked out once: that looks at every entry.
    let sides = [Side::Top, Side::Bottom].map(|side| (side, tented(board, stack, side)));
    for (id, tented_side) in &stack.tenting {
        let written = sides
            .iter()
            .any(|(side, said)| *said == Some(*tented_side) && on_side(board, id, *side));
        if !written {
            let state = if *tented_side { "tented" } else { "open" };
            lost(
                notes,
                format!("{path}/padstack/tenting/{id}"),
                format!("The via is {state} on this layer, but a KiCad via has one solder mask setting \
                 for each side of the board, so this is left out"),
            );
        }
    }
    let [top, bottom] = drawn.radius;
    let token = match (word(Side::Top, top), word(Side::Bottom, bottom)) {
        ("none", "none") => String::new(),
        (front, back) => format!(" (tenting (front {front}) (back {back}))"),
    };
    (token, drawn)
}

/// One counted note for all the via openings that are drawn as circles of their own.
pub(super) fn drawn_openings(paths: Vec<String>, notes: &mut Vec<Note>) {
    if paths.is_empty() {
        return;
    }
    let count = paths.len();
    let mut note = Note::new(
        "target.intent_flattened",
        Stage::Encode,
        format!("KiCad 10.0.9 saves no mask margin on a via, so {count} via opening(s) are written as a tented side with a filled circle of the opening's size on the mask layer, or with none where the opening is of nothing"),
    );
    note.count = count as u64;
    note.field_paths = paths;
    notes.push(note);
}

/// One counted note for all the via openings that take the board's margin instead of their own.
pub(super) fn unlike_margins(unlike: Vec<(String, f64)>, board_margin: f64, notes: &mut Vec<Note>) {
    if unlike.is_empty() {
        return;
    }
    let most = unlike.iter().fold(0.0_f64, |most, (_, d)| most.max(*d));
    let count = unlike.len();
    let mut note = Note::new(
        "target.feature_dropped",
        Stage::Encode,
        format!("KiCad 10.0.9 saves no mask margin on a via, so {count} via opening(s) take the board's {board_margin} mm, up to {most:.4} mm from their own"),
    );
    note.count = count as u64;
    note.field_paths = unlike.into_iter().map(|(path, _)| path).collect();
    notes.push(note);
}

/// Notes what a surface pad with copper on `near` alone says about the mask on the other side,
/// `far`; both are sides of the footprint before it is placed. A setting
/// equal to the one on its own side is not lost, and neither is a value the board gave it.
pub(super) fn far_side(board: &Board, pad: &Pad, near: Side, notes: &mut Vec<Note>, path: &str) {
    const MESSAGE: &str =
        "The pad has no copper on this side, so its own solder mask setting there is left out";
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
