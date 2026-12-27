//! A layer mapping applied to a board that is already read: artwork moves to the roles its layers
//! get, by the rules our KiCad and Circuit JSON readers follow.
use crate::{
    map_pad_roles_tracked, Board, CopperItem, Graphic, Layer, LayerKind, LayerMap, MaskOpening,
    Note, ReadError, Severity,
};
use std::collections::BTreeSet;

/// What [`map_board`] changed, for [`settle_layers`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MappedBoard {
    /// The layers before the mapping, with those added for mask openings.
    pub original: Vec<Layer>,
    /// The layers, as indexes into [`Board::layers`], whose role the mapping changed.
    pub changed: BTreeSet<usize>,
}

fn is_copper(layer: &Layer) -> bool {
    matches!(layer.kind, LayerKind::Copper | LayerKind::Plane)
}

fn graphic_layer(graphic: &mut Graphic) -> &mut usize {
    let (Graphic::Line { layer, .. }
    | Graphic::Arc { layer, .. }
    | Graphic::Path { layer, .. }
    | Graphic::Area { layer, .. }) = graphic;
    layer
}

/// Applies `map` to a board that is read whole. `masks` are the solder mask layers of the file
/// whose drawings are in [`Board::mask_openings`]; one is added to the board's layers when the
/// mapping gives it another role, and all openings of its side move with it.
///
/// Pads follow [`crate::map_pad_roles`] and vias stay as they are. A layer that keeps its role
/// changes nothing. What lies on a layer that the mapping leaves out is omitted, with a note.
pub fn map_board(
    board: &mut Board,
    masks: &[Layer],
    map: &LayerMap,
    notes: &mut Vec<Note>,
) -> Result<MappedBoard, ReadError> {
    let known = board.layers.len();
    let mut original = board.layers.clone();
    let mut sources = original.clone();
    sources.extend(masks.iter().cloned());
    let mut resolved = map.resolve(&sources, notes)?;
    // The added layers follow in the file's order, whatever the order of the entries.
    resolved.sort_by_key(|(index, _)| *index);
    let mut changed = BTreeSet::new();
    let mut left_out = BTreeSet::new();
    let mut openings = Vec::new();
    for (index, target) in resolved {
        let Some(source) = sources.get(index) else {
            continue;
        };
        let leaves = target.kind == LayerKind::Other;
        // A layer that is only a drawing by itself has this kind too, and `none` omits it.
        if *source == target && !leaves {
            continue;
        }
        let at = if index < known {
            if let Some(layer) = board.layers.get_mut(index) {
                *layer = target;
            }
            index
        } else {
            openings.push((source.side, board.layers.len()));
            original.push(source.clone());
            board.layers.push(target);
            board.layers.len().saturating_sub(1)
        };
        changed.insert(at);
        if leaves {
            left_out.insert(at);
        }
    }
    // Mask openings become filled artwork, which can take any role.
    for opening in std::mem::take(&mut board.mask_openings) {
        let to = openings
            .iter()
            .find(|(side, _)| *side == Some(opening.side))
            .map(|(_, layer)| *layer);
        match to {
            Some(layer) => board.graphics.push(Graphic::Area {
                layer,
                contour: opening.contour,
                holes: opening.holes,
                owner: None,
            }),
            None => board.mask_openings.push(opening),
        }
    }
    let artwork_on_copper = changed.iter().any(|i| {
        original.get(*i).is_some_and(|l| !is_copper(l))
            && board.layers.get(*i).is_some_and(is_copper)
    });
    if artwork_on_copper {
        // Copper mapped from artwork has no net of its own.
        board.nets_stated = false;
    }
    let kept = map_pad_roles_tracked(
        &mut board.copper,
        &mut board.graphics,
        &original,
        &board.layers,
        notes,
    )?;
    rekey_rings(board, &kept);
    copper_to_artwork(board, notes);
    let before = board.graphics.len();
    board
        .graphics
        .retain_mut(|g| !left_out.contains(graphic_layer(g)));
    let omitted = before.saturating_sub(board.graphics.len());
    if omitted > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{omitted} drawing(s) on layers left out were omitted (mapping)"),
        });
    }
    Ok(MappedBoard { original, changed })
}

/// Moves the ring sizes to where their vias are now.
fn rekey_rings(board: &mut Board, kept: &[(usize, usize)]) {
    let mut rings = std::mem::take(&mut board.via_rings);
    board.via_rings = kept
        .iter()
        .filter_map(|(from, to)| rings.remove(from).map(|r| (*to, r)))
        .collect();
}

/// Turns tracks, arcs, and regions on layers that are copper no more into drawings.
fn copper_to_artwork(board: &mut Board, notes: &mut Vec<Note>) {
    let mut copper = Vec::with_capacity(board.copper.len());
    let mut kept = Vec::new();
    let mut nets = 0usize;
    for (from, item) in std::mem::take(&mut board.copper).into_iter().enumerate() {
        let layer = match &item {
            CopperItem::Track { layer, .. }
            | CopperItem::TrackArc { layer, .. }
            | CopperItem::Region { layer, .. } => Some(*layer),
            _ => None,
        };
        let moves = layer
            .and_then(|l| board.layers.get(l))
            .is_some_and(|l| !is_copper(l));
        let had_net = item.net().is_some();
        let graphic = match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } if moves => Graphic::Line {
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
            } if moves => Graphic::Arc {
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
            } if moves => Graphic::Area {
                layer,
                contour,
                holes,
                owner: None,
            },
            item => {
                kept.push((from, copper.len()));
                copper.push(item);
                continue;
            }
        };
        if had_net {
            nets = nets.saturating_add(1);
        }
        board.graphics.push(graphic);
    }
    board.copper = copper;
    rekey_rings(board, &kept);
    if nets > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "the nets of {nets} track(s) and filled area(s) were omitted: their layer is no \
                 longer copper (mapping)"
            ),
        });
    }
}

/// Puts what a mapping moved onto the layers that hold those roles, and gives every layer its own
/// role back. A package only asks for a layer's role, but a design file has one layer for each
/// place in the stack: after `F.Cu=copper-2`, the front copper lies on the back layer and the
/// front layer is empty. A role that no layer holds gets a layer named after it.
pub fn settle_layers(board: &mut Board, mapped: &MappedBoard) {
    let mut home = std::collections::BTreeMap::new();
    let mut layers = mapped.original.clone();
    for index in &mapped.changed {
        let Some(target) = board.layers.get(*index) else {
            continue;
        };
        if target.kind == LayerKind::Other {
            continue;
        }
        let same = |l: &Layer| {
            let kind = l.kind == target.kind || is_copper(l) && is_copper(target);
            kind && l.side == target.side && l.position == target.position
        };
        let at = match layers.iter().position(same) {
            Some(at) => at,
            None => {
                layers.push(Layer {
                    name: role_name(target),
                    purpose: None,
                    pair: None,
                    counts: None,
                    ..target.clone()
                });
                layers.len().saturating_sub(1)
            }
        };
        home.insert(*index, at);
    }
    let place = |layer: &mut usize| {
        if let Some(to) = home.get(layer) {
            *layer = *to;
        }
    };
    for item in &mut board.copper {
        match item {
            CopperItem::Track { layer, .. }
            | CopperItem::TrackArc { layer, .. }
            | CopperItem::Region { layer, .. }
            | CopperItem::Pad { layer, .. }
            | CopperItem::PolygonPad { layer, .. } => place(layer),
            CopperItem::Via { .. } => {}
        }
    }
    for text in &mut board.texts {
        place(&mut text.layer);
    }
    board.layers = layers;
    for mut graphic in std::mem::take(&mut board.graphics) {
        place(graphic_layer(&mut graphic));
        let side = board
            .layers
            .get(*graphic_layer(&mut graphic))
            .filter(|l| l.kind == LayerKind::SolderMask)
            .and_then(|l| l.side);
        // A filled drawing on the solder mask is an opening of it.
        match (graphic, side) {
            (Graphic::Area { contour, holes, .. }, Some(side)) => {
                board.mask_openings.push(MaskOpening {
                    side,
                    contour,
                    holes,
                });
            }
            (graphic, _) => board.graphics.push(graphic),
        }
    }
}

/// The name of a layer made for a role, as a mapping writes the role.
fn role_name(layer: &Layer) -> String {
    let kind = match layer.kind {
        LayerKind::Copper | LayerKind::Plane => "copper",
        LayerKind::Silkscreen => "silkscreen",
        LayerKind::SolderMask => "mask",
        LayerKind::Paste => "paste",
        LayerKind::Outline => "outline",
        LayerKind::Other => "drawing",
    };
    match layer.side {
        Some(crate::Side::Top) => format!("{kind}-top"),
        Some(crate::Side::Bottom) => format!("{kind}-bottom"),
        None => kind.to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::{Contour, Point, Side, StackPosition};

    fn layer(name: &str, kind: LayerKind, side: Side, depth: Option<f64>) -> Layer {
        Layer {
            name: name.into(),
            kind,
            side: Some(side),
            position: depth.map(|depth| StackPosition {
                depth,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        }
    }

    fn track(layer: usize, x: f64) -> CopperItem {
        CopperItem::Track {
            layer,
            from: Point { x, y: 0.0 },
            to: Point { x, y: 5.0 },
            width: 0.25,
            net: Some(format!("N{layer}")),
        }
    }

    fn via() -> CopperItem {
        CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x: 9.0, y: 9.0 },
            diameter: 0.8,
            drill: 0.4,
            tented: [None; 2],
            mask_expansion: [None; 2],
            layers: None,
        }
    }

    /// Two copper layers with a track each, a via with a ring of its own size, and one opening of
    /// the top mask.
    fn board() -> Board {
        Board {
            layers: vec![
                layer("F.CU", LayerKind::Copper, Side::Top, Some(0.0)),
                layer("B.CU", LayerKind::Copper, Side::Bottom, Some(1.5)),
                layer("F.SILKSCREEN", LayerKind::Silkscreen, Side::Top, None),
            ],
            copper: vec![track(0, 1.0), track(1, 2.0), via()],
            via_rings: [(2, vec![(1, 0.7)])].into_iter().collect(),
            mask_openings: vec![MaskOpening {
                side: Side::Top,
                contour: Contour {
                    segments: Vec::new(),
                },
                holes: Vec::new(),
            }],
            nets_stated: true,
            ..Board::default()
        }
    }

    fn mask() -> [Layer; 1] {
        [layer("F.MASK", LayerKind::SolderMask, Side::Top, None)]
    }

    fn mapped(text: &str) -> (Board, MappedBoard, Vec<Note>) {
        let mut board = board();
        let mut notes = Vec::new();
        let map = LayerMap::parse(text).unwrap();
        let mapped = map_board(&mut board, &mask(), &map, &mut notes).unwrap();
        (board, mapped, notes)
    }

    #[test]
    fn a_mapping_to_the_same_roles_changes_nothing() {
        let (mapped, changes, _) =
            mapped("F.CU=copper-1\nB.CU=copper-2\nF.SILKSCREEN=silkscreen-top\nF.MASK=mask-top");
        assert_eq!(mapped, board());
        assert!(changes.changed.is_empty());
    }

    #[test]
    fn swapped_copper_settles_on_the_other_layer() {
        let (mut board, changes, _) = mapped("F.CU=copper-2\nB.CU=copper-1");
        assert_eq!(board.layers[0].side, Some(Side::Bottom));
        assert_eq!(board.layers[1].side, Some(Side::Top));
        assert_eq!(board.copper, self::board().copper);
        assert!(board.nets_stated);
        settle_layers(&mut board, &changes);
        assert_eq!(board.layers, self::board().layers);
        assert_eq!(
            board.copper.iter().filter_map(line).collect::<Vec<_>>(),
            [(1, 1.0), (0, 2.0)]
        );
    }

    fn line(item: &CopperItem) -> Option<(usize, f64)> {
        match item {
            CopperItem::Track { layer, from, .. } => Some((*layer, from.x)),
            _ => None,
        }
    }

    #[test]
    fn a_copper_layer_left_out_takes_its_tracks_and_leaves_the_vias() {
        let (mut board, changes, notes) = mapped("F.CU=none");
        assert_eq!(board.copper.iter().filter_map(line).count(), 1);
        assert!(board.graphics.is_empty());
        assert!(notes.iter().any(|n| n.severity == Severity::Dropped
            && n.message == "1 drawing(s) on layers left out were omitted (mapping)"));
        // The via is the second item now, and its ring size went with it.
        assert_eq!(board.via_rings.keys().copied().collect::<Vec<_>>(), [1]);
        settle_layers(&mut board, &changes);
        assert_eq!(board.layers, self::board().layers);
    }

    #[test]
    fn copper_and_mask_openings_become_artwork_and_back() {
        let (mut board, changes, _) = mapped("F.CU=silkscreen-top\nF.MASK=copper-1");
        assert!(board.mask_openings.is_empty());
        assert!(!board.nets_stated, "artwork on copper has no net");
        assert_eq!(board.graphics.len(), 2);
        assert_eq!(board.layers[0].kind, LayerKind::Silkscreen);
        assert_eq!(board.layers[3].kind, LayerKind::Copper);
        settle_layers(&mut board, &changes);
        assert!(matches!(
            board.graphics.as_slice(),
            [
                Graphic::Area { layer: 0, .. },
                Graphic::Line { layer: 2, .. }
            ]
        ));
        let (mut board, changes, _) = mapped("F.CU=mask-bottom");
        settle_layers(&mut board, &changes);
        assert_eq!(board.layers.last().unwrap().name, "mask-bottom");
        assert!(matches!(
            board.graphics.as_slice(),
            [Graphic::Line { layer: 3, .. }]
        ));
    }
}
