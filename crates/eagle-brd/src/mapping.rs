//! Shared neutral artwork policy, following our Circuit JSON reader.
use super::*;
pub(super) fn apply(
    out: &mut ReadOutcome,
    original: &[Layer],
    drawings: &BTreeSet<usize>,
) -> Result<(), ReadError> {
    let board = &mut out.board;
    let kept = board_model::map_pad_roles_tracked(
        &mut board.copper,
        &mut board.graphics,
        original,
        &board.layers,
        &mut out.notes,
    )?;
    // Paste is kept by copper index. A mapping may split a pad or move it off its layer, and
    // then we do not know where its paste belongs. Pads that stay as they are keep it.
    let mut stated = std::mem::take(&mut board.pad_paste);
    let mut moved: BTreeMap<usize, PadPaste> = kept
        .iter()
        .filter_map(|(from, to)| stated.remove(from).map(|paste| (*to, paste)))
        .collect();
    let lost = stated.len();
    if lost > 0 {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{lost} pad(s) that the layer mapping changes: their solder paste was omitted"),
        );
    }
    let mut retained = Vec::new();
    // Copper items with no artwork form (pads, vias) on a layer mapped away from copper.
    let mut unmapped = 0usize;
    for (index, item) in std::mem::take(&mut board.copper).into_iter().enumerate() {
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
            if let Some(paste) = moved.remove(&index) {
                board.pad_paste.insert(retained.len(), paste);
            }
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
