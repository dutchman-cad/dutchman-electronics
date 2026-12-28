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
    let mapped = resolved.iter().map(|(index, _)| *index).collect();
    for (index, target) in resolved {
        if let Some(layer) = out.board.layers.get_mut(index) {
            *layer = target;
        }
    }
    let rules = RoleRules {
        mapped,
        openings: openings.iter().copied().map(Some).collect(),
        // A design keeps the drawings of the layers without a role.
        keeps_drawings: (0..original.len()).filter(|_| want.design).collect(),
        areas_are_openings: true,
        tenting_from_masks: true,
    };
    apply_roles(&mut out.board, &original, &rules, &mut out.notes)
}
