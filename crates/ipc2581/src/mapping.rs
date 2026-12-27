//! Applies a layer mapping to a board that was read with the layers the file declares.
use super::*;

/// Gives the layers their mapped roles, and lets copper, openings, drawings, and what is said of via
/// tenting follow. `openings` holds the layer of each mask opening. A layer that keeps its role keeps
/// everything on it as it was.
pub(super) fn apply(
    out: &mut ReadOutcome,
    openings: &[usize],
    want: Want<'_>,
) -> Result<(), ReadError> {
    if want.map.0.is_empty() {
        return Ok(());
    }
    let original = out.board.layers.clone();
    let resolved = want.map.resolve(&original, &mut out.notes)?;
    let mapped: BTreeSet<usize> = resolved.iter().map(|(index, _)| *index).collect();
    for (index, target) in resolved {
        if let Some(layer) = out.board.layers.get_mut(index) {
            *layer = target;
        }
    }
    map_copper_roles(&mut out.board, &original, &mut out.notes)?;
    let layers = out.board.layers.clone();
    let mask_of = |layers: &[Layer], index: usize| {
        layers
            .get(index)
            .filter(|l| l.kind == LayerKind::SolderMask)
            .and_then(|l| l.side)
    };
    // The openings of a mask that has another role now are areas on its layer.
    let mut kept = Vec::new();
    let mut places = openings.iter().copied();
    for mut opening in std::mem::take(&mut out.board.mask_openings) {
        match places.next() {
            Some(layer) if mapped.contains(&layer) => match mask_of(&layers, layer) {
                Some(side) => {
                    opening.side = side;
                    kept.push(opening);
                }
                None => out.board.graphics.push(Graphic::Area {
                    layer,
                    contour: opening.contour,
                    holes: opening.holes,
                    owner: None,
                }),
            },
            _ => kept.push(opening),
        }
    }
    // What a via's tenting says comes from the mask it was read from.
    let masks = |layers: &[Layer], side: Side| -> Vec<usize> {
        (0..layers.len())
            .filter(|i| mask_of(layers, *i) == Some(side))
            .collect()
    };
    let sides = [Side::Top, Side::Bottom];
    let before = sides.map(|side| masks(&original, side));
    let mut unknown = 0usize;
    let sources = sides.map(|side| {
        let now = masks(&layers, side);
        before.iter().position(|old| !now.is_empty() && *old == now)
    });
    if sources != [Some(0), Some(1)] {
        for item in &mut out.board.copper {
            let CopperItem::Via { tented, .. } = item else {
                continue;
            };
            let read = *tented;
            for (state, source) in tented.iter_mut().zip(sources) {
                let new = source.and_then(|i| read.get(i).copied().flatten());
                if state.is_some() && new.is_none() {
                    unknown = unknown.saturating_add(1);
                }
                *state = new;
            }
        }
    }
    if unknown > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{unknown} via tenting side(s) omitted: the layer mapping changes the solder mask"
            ),
        });
    }
    let new_mask = |index: usize| mask_of(&original, index).is_none();
    let reaches = copper::mask_reaches(&out.board, new_mask);
    copper::unsay(out, &reaches);
    // Areas drawn on a new mask are its openings, as they are on the file's own. What lies on a layer
    // without a drawn role is left out, but for the drawings of a design that keep their layer.
    let mut patterns = std::mem::take(&mut out.board.appearance.line_styles);
    let mut graphics = Vec::new();
    let mut dropped = 0usize;
    for (index, graphic) in std::mem::take(&mut out.board.graphics)
        .into_iter()
        .enumerate()
    {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = &graphic;
        let layer = *layer;
        let other = layers.get(layer).is_none_or(|l| l.kind == LayerKind::Other);
        if other && (mapped.contains(&layer) || !want.design) {
            dropped = dropped.saturating_add(1);
            continue;
        }
        match (graphic, mask_of(&layers, layer)) {
            (Graphic::Area { contour, holes, .. }, Some(side)) => kept.push(MaskOpening {
                side,
                contour,
                holes,
            }),
            (graphic, _) => {
                if let Some(pattern) = patterns.remove(&index) {
                    out.board
                        .appearance
                        .line_styles
                        .insert(graphics.len(), pattern);
                }
                graphics.push(graphic);
            }
        }
    }
    out.board.graphics = graphics;
    out.board.mask_openings = kept;
    if dropped > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{dropped} mapped artwork objects omitted by layer role"),
        });
    }
    Ok(())
}
