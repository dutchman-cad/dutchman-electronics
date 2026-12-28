//! Applies a layer mapping to a board whose layers have their new roles already.
use super::*;

/// Lets copper and drawings follow the roles of their layers ([`apply_roles`]). `original` holds the
/// layers without the mapping, and `drawings` those whose drawings the design keeps.
///
/// The masks need nothing here: their shapes were read for the layers' new roles, and whether a via
/// is tented is a design rule's word, not a mask's.
pub(super) fn apply(
    out: &mut ReadOutcome,
    original: &[Layer],
    drawings: &BTreeSet<usize>,
) -> Result<(), ReadError> {
    let mapped = original
        .iter()
        .zip(&out.board.layers)
        .enumerate()
        .filter(|(_, (old, new))| old != new)
        .map(|(index, _)| index)
        .collect();
    let rules = RoleRules {
        mapped,
        keeps_drawings: drawings.clone(),
        ..RoleRules::default()
    };
    apply_roles(&mut out.board, original, &rules, &mut out.notes)
}
