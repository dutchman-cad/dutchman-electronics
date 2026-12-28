//! What a layer mapping does to copper, for a reader that applies the mapping to a board it has read.
use crate::{Board, CopperItem, Graphic, Layer, LayerKind, Note, PadPaste, ReadError, Severity};
use std::collections::BTreeMap;

/// Makes the copper follow the layers' new roles. `board.layers` holds the new ones and `original`
/// the ones the board was read with. Pads follow [`crate::map_pad_roles_tracked_with_unplaced`]. A track, an arc, or a
/// region on a layer that is no longer copper becomes a drawing on that layer, without its net.
/// What the board keeps of a pad's paste and of a via's rings goes with it.
pub fn map_copper_roles(
    board: &mut Board,
    original: &[Layer],
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let kept = crate::map_pad_roles_tracked_with_unplaced(
        &mut board.copper,
        &mut board.graphics,
        original,
        &board.layers,
        &board.unplaced_copper,
        notes,
    )?
    .kept;
    let mut omit = |count: usize, what: &str| {
        if count > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!("{count} {what}"),
            });
        }
    };
    // Paste is kept by copper index. A mapping may split a pad or move it off its layer, and
    // then we do not know where its paste belongs. Pads that stay as they are keep it.
    let mut stated = std::mem::take(&mut board.pad_paste);
    let mut paste: BTreeMap<usize, PadPaste> = kept
        .iter()
        .filter_map(|(from, to)| stated.remove(from).map(|paste| (*to, paste)))
        .collect();
    omit(
        stated.len(),
        "pad(s) that the layer mapping changes: their solder paste was omitted",
    );
    let mut stated = std::mem::take(&mut board.via_rings);
    let mut rings: BTreeMap<usize, Vec<(usize, f64)>> = kept
        .iter()
        .filter_map(|(from, to)| stated.remove(from).map(|rings| (*to, rings)))
        .collect();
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
            if let Some(paste) = paste.remove(&index) {
                board.pad_paste.insert(retained.len(), paste);
            }
            if let Some(rings) = rings.remove(&index) {
                board.via_rings.insert(retained.len(), rings);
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
    omit(
        unmapped,
        "pads or vias omitted: their copper layer is mapped to a non-copper role",
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Side};

    fn layers() -> Vec<Layer> {
        [Side::Top, Side::Bottom]
            .into_iter()
            .map(|side| Layer {
                name: format!("{side:?}"),
                kind: LayerKind::Copper,
                side: Some(side),
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            })
            .collect()
    }

    #[test]
    fn rings_follow_a_via_when_a_track_becomes_artwork() {
        let original = layers();
        let via = CopperItem::Via {
            protection: Default::default(),
            net: Some("GND".into()),
            at: Point { x: 1.0, y: 2.0 },
            diameter: 0.8,
            drill: 0.3,
            tented: [Some(true); 2],
            mask_expansion: [None; 2],
            layers: None,
        };
        let mut board = Board {
            layers: original.clone(),
            copper: vec![
                CopperItem::Track {
                    layer: 0,
                    from: Point::default(),
                    to: Point { x: 2.0, y: 0.0 },
                    width: 0.2,
                    net: Some("GND".into()),
                },
                via.clone(),
            ],
            via_rings: BTreeMap::from([(1, vec![(0, 0.8), (1, 0.6)])]),
            ..Board::default()
        };
        let before = board.clone();
        map_copper_roles(&mut board, &original, &mut Vec::new()).unwrap();
        assert_eq!(board, before);
        board.layers[0].kind = LayerKind::Silkscreen;
        map_copper_roles(&mut board, &original, &mut Vec::new()).unwrap();
        assert_eq!(board.copper, vec![via]);
        assert_eq!(
            board.via_rings,
            BTreeMap::from([(0, vec![(0, 0.8), (1, 0.6)])])
        );
        assert!(matches!(
            board.graphics.as_slice(),
            [Graphic::Line { layer: 0, .. }]
        ));
    }
}
