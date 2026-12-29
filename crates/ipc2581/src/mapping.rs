//! Applies a layer mapping to a board that was read with the layers the file declares.
use super::*;

/// Gives the layers their mapped roles, and lets everything on them follow ([`apply_roles`]).
/// `openings` holds the layer of each mask opening.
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
    let rules = RoleRules {
        mapped: mapped.clone(),
        retained_drawings: want.map.retained_drawings(&original),
        openings: openings.iter().copied().map(Some).collect(),
        // A design keeps the drawings of the layers without a role.
        keeps_drawings: (0..original.len()).filter(|_| want.design).collect(),
        areas_are_openings: true,
        tenting_from_masks: true,
        design: want.design,
        paste_moves: false,
    };
    apply_roles(&mut out.board, &original, &rules, &mut out.notes)?;
    if !want.design {
        return Ok(());
    }
    // A design file keeps its layers, and what the mapping moves goes to the layer with that role.
    let changed = original
        .iter()
        .zip(&out.board.layers)
        .enumerate()
        .filter(|(index, (old, new))| {
            // A layer without a role that is left out keeps its kind, and its texts go all the same.
            old != new || new.kind == LayerKind::Other && mapped.contains(index)
        })
        .map(|(index, _)| index)
        .collect();
    let mapped = MappedBoard {
        retained_drawings: want.map.retained_drawings(&original),
        original,
        changed,
    };
    settle_layers(&mut out.board, &mapped, &mut out.notes)
}
