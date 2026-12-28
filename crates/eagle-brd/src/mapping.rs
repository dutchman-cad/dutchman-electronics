//! Shared neutral artwork policy, following our Circuit JSON reader.
use super::*;
pub(super) fn apply(
    out: &mut ReadOutcome,
    original: &[Layer],
    drawings: &BTreeSet<usize>,
) -> Result<(), ReadError> {
    board_model::map_copper_roles(&mut out.board, original, &mut out.notes)?;
    let board = &mut out.board;
    let before = board.graphics.len();
    board.graphics.retain(|g| {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = g;
        drawings.contains(layer)
            || board.layers.get(*layer).is_some_and(|l| {
                l.kind != LayerKind::Other || l.purpose == Some(LayerPurpose::Assembly)
            })
    });
    let dropped = before.saturating_sub(board.graphics.len());
    if dropped > 0 {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{dropped} mapped artwork objects omitted by layer role"),
        );
    }
    Ok(())
}
