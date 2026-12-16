//! Shared neutral artwork policy, following our Circuit JSON reader.
use super::*;
pub(super) fn apply(out: &mut ReadOutcome, original: &[Layer]) -> Result<(), ReadError> {
    let board = &mut out.board;
    board_model::map_pad_roles(
        &mut board.copper,
        &mut board.graphics,
        original,
        &board.layers,
        &mut out.notes,
    )?;
    let mut retained = Vec::new();
    // Copper items with no artwork form (pads, vias) on a layer mapped away from copper.
    let mut unmapped = 0usize;
    for item in std::mem::take(&mut board.copper) {
        let layer = match &item {
            CopperItem::Track { layer, .. }
            | CopperItem::TrackArc { layer, .. }
            | CopperItem::Region { layer, .. } => Some(*layer),
            _ => None,
        };
        if !layer.is_some_and(|i| {
            board
                .layers
                .get(i)
                .is_some_and(|l| !matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
        }) {
            retained.push(item);
            continue;
        }
        let graphic = match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => Graphic::Line {
                layer,
                from,
                to,
                width,
                owner: None,
            },
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner: None,
            },
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => Graphic::Area {
                layer,
                contour,
                holes,
                owner: None,
            },
            _ => {
                unmapped = unmapped.saturating_add(1);
                continue;
            }
        };
        board.graphics.push(graphic);
    }
    board.copper = retained;
    if unmapped > 0 {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{unmapped} pads or vias omitted: their copper layer is mapped to a non-copper role"),
        );
    }
    let before = board.graphics.len();
    board.graphics.retain(|g| {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = g;
        board
            .layers
            .get(*layer)
            .is_some_and(|l| {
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
