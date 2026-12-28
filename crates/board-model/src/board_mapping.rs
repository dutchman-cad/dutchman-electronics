//! What a layer mapping does to a board that is already read: copper, mask openings, drawings, and
//! what is said of them follow the roles that their layers get. The readers that apply a mapping
//! after the read share these rules, which are those of docs/layer-mapping.md.
use crate::{
    map_pad_roles_tracked_with_unplaced, mask_reaches, unsay_tenting, Board, CopperItem, Graphic,
    Layer, LayerKind, LayerMap, MappedItems, MaskOpening, Note, ReadError, Severity, Side,
    MAX_MASK_REACH_TESTS,
};
use std::collections::{BTreeMap, BTreeSet};

/// What [`map_board`] changed, for [`settle_layers`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MappedBoard {
    /// The layers before the mapping, with those added for mask openings.
    pub original: Vec<Layer>,
    /// The layers, as indexes into [`Board::layers`], whose role the mapping changed.
    pub changed: BTreeSet<usize>,
}

/// What a reader says of its board for [`apply_roles`]. Layers are indexes into [`Board::layers`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoleRules {
    /// The layers that the mapping names. One that keeps its role may be among them or not.
    pub mapped: BTreeSet<usize>,
    /// The layer of each opening in [`Board::mask_openings`], in their order. An opening without
    /// one stays as it is.
    pub openings: Vec<Option<usize>>,
    /// The layers without a role whose drawings the reader keeps, as for a design. A layer that
    /// the mapping leaves out is never one of them.
    pub keeps_drawings: BTreeSet<usize>,
    /// Whether filled drawings on a solder mask layer become its openings. A reader whose own mask
    /// drawings are openings says so; otherwise they stay drawings on that layer.
    pub areas_are_openings: bool,
    /// Whether the reader took the tenting of vias from the mask layers. It then follows them, and
    /// a drawing on a new mask takes it back. Otherwise a via states it and keeps it.
    pub tenting_from_masks: bool,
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

/// The face whose solder mask a layer is.
fn mask_side(layers: &[Layer], index: usize) -> Option<Side> {
    layers
        .get(index)
        .filter(|l| l.kind == LayerKind::SolderMask)
        .and_then(|l| l.side)
}

/// Makes what is on the layers follow their new roles. [`Board::layers`] holds the new ones, and
/// `original` those that the board was read with.
///
/// - The openings of a mask move with it to the other face, or become filled drawings.
/// - Pads follow [`crate::map_pad_roles`], and vias stay as they are.
/// - Tracks, arcs, and regions on a layer that is no longer copper become drawings without a net.
/// - Drawings on copper stay drawings: they have no net, and the board says so.
/// - Drawings on a layer without a role are omitted, but for those that the reader keeps.
pub fn apply_roles(
    board: &mut Board,
    original: &[Layer],
    rules: &RoleRules,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    move_openings(board, rules);
    let artwork_on_copper = original
        .iter()
        .zip(&board.layers)
        .any(|(old, new)| !is_copper(old) && is_copper(new));
    if artwork_on_copper {
        // Copper mapped from artwork has no net of its own.
        board.nets_stated = false;
    }
    let after = map_pad_roles_tracked_with_unplaced(
        &mut board.copper,
        &mut board.graphics,
        original,
        &board.layers,
        &board.unplaced_copper,
        notes,
    )?;
    follow_copper(board, &after, notes);
    copper_to_artwork(board, notes);
    if rules.tenting_from_masks {
        tenting_follows_masks(board, original, notes);
    }
    let layers = std::mem::take(&mut board.layers);
    let dropped = sift_graphics(board, &layers, rules.areas_are_openings, |layer| {
        let drawn = layers
            .get(layer)
            .is_some_and(|l| l.kind != LayerKind::Other);
        drawn || !rules.mapped.contains(&layer) && rules.keeps_drawings.contains(&layer)
    });
    board.layers = layers;
    if dropped > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{dropped} mapped artwork objects omitted by layer role"),
        });
    }
    Ok(())
}

/// Applies `map` to a board that is read whole. `masks` are the solder mask layers of the file
/// that are not in [`Board::layers`] and whose drawings are in [`Board::mask_openings`]; one is
/// added to the board's layers when the mapping gives it another role, and all openings of its side
/// move with it. The other rules are those of [`apply_roles`]; every drawing of a layer that the
/// mapping does not name stays.
///
/// A layer that keeps its role changes nothing.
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
    let mut added = BTreeSet::new();
    for (index, target) in resolved {
        let Some(source) = sources.get(index) else {
            continue;
        };
        // A layer that is only a drawing by itself has this kind too, and `none` omits it.
        if *source == target && target.kind != LayerKind::Other {
            continue;
        }
        if index < known {
            if let Some(layer) = board.layers.get_mut(index) {
                *layer = target;
            }
            changed.insert(index);
        } else {
            changed.insert(board.layers.len());
            added.insert(index);
            original.push(source.clone());
            board.layers.push(target);
        }
    }
    // The masks that keep their role are at hand while the rules apply, and gone afterwards.
    let used = board.layers.len();
    for (index, mask) in sources.iter().enumerate().skip(known) {
        if !added.contains(&index) {
            original.push(mask.clone());
            board.layers.push(mask.clone());
        }
    }
    // Of two masks on one side, a mapped one comes first.
    let place =
        |side: Side| (known..original.len()).find(|i| mask_side(&original, *i) == Some(side));
    let (top, bottom) = (place(Side::Top), place(Side::Bottom));
    let rules = RoleRules {
        openings: board
            .mask_openings
            .iter()
            .map(|opening| match opening.side {
                Side::Top => top,
                Side::Bottom => bottom,
            })
            .collect(),
        keeps_drawings: (0..used).collect(),
        mapped: changed.clone(),
        areas_are_openings: false,
        tenting_from_masks: true,
    };
    apply_roles(board, &original, &rules, notes)?;
    board.layers.truncate(used);
    original.truncate(used);
    Ok(MappedBoard { original, changed })
}

/// Moves the openings of the mapped masks: to the face that their layer is the mask of now, or to
/// filled drawings, which can take any role.
fn move_openings(board: &mut Board, rules: &RoleRules) {
    let mut places = rules.openings.iter().copied();
    for mut opening in std::mem::take(&mut board.mask_openings) {
        let layer = places.next().flatten();
        let Some(layer) = layer.filter(|l| rules.mapped.contains(l)) else {
            board.mask_openings.push(opening);
            continue;
        };
        if let Some(side) = mask_side(&board.layers, layer) {
            opening.side = side;
            board.mask_openings.push(opening);
        } else {
            board.graphics.push(Graphic::Area {
                layer,
                contour: opening.contour,
                holes: opening.holes,
                owner: None,
            });
        }
    }
}

/// Moves what is kept by the index of an item to where the item is now. Returns how many lost
/// their item.
fn rekey<T>(kept_by: &mut BTreeMap<usize, T>, places: &[(usize, usize)]) -> usize {
    let mut old = std::mem::take(kept_by);
    *kept_by = places
        .iter()
        .filter_map(|(from, to)| old.remove(from).map(|value| (*to, value)))
        .collect();
    old.len()
}

fn rekey_set(kept_by: &mut BTreeSet<usize>, places: &[(usize, usize)]) {
    *kept_by = places
        .iter()
        .filter(|(from, _)| kept_by.contains(from))
        .map(|(_, to)| *to)
        .collect();
}

/// Lets what the board keeps of its copper follow the pads. A mapping may split a pad or move it
/// off its layer, and then we do not know where its paste belongs. A pad that stays as it is keeps
/// its paste.
fn follow_copper(board: &mut Board, after: &MappedItems, notes: &mut Vec<Note>) {
    let MappedItems { kept, moved } = after;
    let stayed: Vec<(usize, usize)> = kept.iter().chain(moved).copied().collect();
    let lost = rekey(&mut board.pad_paste, kept).saturating_add(rekey(&mut board.hole_paste, kept));
    rekey(&mut board.via_rings, kept);
    rekey_set(&mut board.footprint_paste, kept);
    rekey_set(&mut board.footprint_mask, &stayed);
    rekey_set(&mut board.further_layers, &stayed);
    if lost > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{lost} pad(s) that the layer mapping changes: their solder paste was omitted"
            ),
        });
    }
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
    // Pads and vias stay, so nothing kept by their index is lost.
    rekey(&mut board.pad_paste, &kept);
    rekey(&mut board.hole_paste, &kept);
    rekey(&mut board.via_rings, &kept);
    rekey_set(&mut board.footprint_paste, &kept);
    rekey_set(&mut board.footprint_mask, &kept);
    rekey_set(&mut board.further_layers, &kept);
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

/// Lets what is said of via tenting follow the masks it was read from. It turns with two masks that
/// change places, and is unknown on a side whose mask changes in another way.
fn tenting_follows_masks(board: &mut Board, original: &[Layer], notes: &mut Vec<Note>) {
    let masks = |layers: &[Layer], side: Side| -> Vec<usize> {
        (0..layers.len())
            .filter(|i| mask_side(layers, *i) == Some(side))
            .collect()
    };
    let sides = [Side::Top, Side::Bottom];
    let before = sides.map(|side| masks(original, side));
    let now = sides.map(|side| masks(&board.layers, side));
    if before != now {
        let mut sources = [Some(0), Some(1)];
        for (side, source) in sources.iter_mut().enumerate() {
            let masks = now.get(side);
            if masks != before.get(side) {
                *source = before
                    .iter()
                    .position(|old| !old.is_empty() && Some(old) == masks);
            }
        }
        let mut unknown = 0usize;
        for item in &mut board.copper {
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
        if unknown > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{unknown} via tenting side(s) omitted: the layer mapping changes the solder \
                     mask"
                ),
            });
        }
    }
    let reaches = mask_reaches(board, |index| mask_side(original, index).is_none());
    unsay_drawn_over(board, &reaches, notes);
}

/// Takes back what is said of the tenting of vias that something drawn on the mask may open, with a
/// note.
pub fn unsay_drawn_over(board: &mut Board, reaches: &[crate::MaskReach], notes: &mut Vec<Note>) {
    let unsaid = unsay_tenting(&mut board.copper, reaches, MAX_MASK_REACH_TESTS);
    if unsaid > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{unsaid} via tenting side(s) omitted: a drawn area or line on the solder mask may \
                 lie over the via"
            ),
        });
    }
}

/// Keeps the drawings on the layers that `keeps` takes, with their line patterns. With `open`, the
/// filled ones on a solder mask become its openings. Returns how many drawings were not kept.
fn sift_graphics(
    board: &mut Board,
    layers: &[Layer],
    open: bool,
    keeps: impl Fn(usize) -> bool,
) -> usize {
    let mut patterns = std::mem::take(&mut board.appearance.line_styles);
    let mut graphics = Vec::with_capacity(board.graphics.len());
    let mut dropped = 0usize;
    for (index, mut graphic) in std::mem::take(&mut board.graphics).into_iter().enumerate() {
        let layer = *graphic_layer(&mut graphic);
        if !keeps(layer) {
            dropped = dropped.saturating_add(1);
            continue;
        }
        match (graphic, mask_side(layers, layer).filter(|_| open)) {
            (Graphic::Area { contour, holes, .. }, Some(side)) => {
                board.mask_openings.push(MaskOpening {
                    side,
                    contour,
                    holes,
                });
            }
            (graphic, _) => {
                if let Some(pattern) = patterns.remove(&index) {
                    board.appearance.line_styles.insert(graphics.len(), pattern);
                }
                graphics.push(graphic);
            }
        }
    }
    board.graphics = graphics;
    dropped
}

/// Puts what a mapping moved onto the layers that hold those roles, and gives every layer its own
/// role back. A package only asks for a layer's role, but a design file has one layer for each
/// place in the stack: after `F.Cu=copper-2`, the front copper lies on the back layer and the
/// front layer is empty. A role that no layer holds gets a layer named after it. Filled drawings on
/// a solder mask become its openings.
pub fn settle_layers(board: &mut Board, mapped: &MappedBoard) {
    let mut home = BTreeMap::new();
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
    for graphic in &mut board.graphics {
        place(graphic_layer(graphic));
    }
    sift_graphics(board, &layers, true, |_| true);
    board.layers = layers;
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
    use crate::{Contour, PadPaste, PadShape, Point, StackPosition};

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
            && n.message == "1 mapped artwork objects omitted by layer role"));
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
        let (board, _, _) = mapped("F.MASK=mask-bottom");
        assert!(matches!(
            board.mask_openings.as_slice(),
            [MaskOpening {
                side: Side::Bottom,
                ..
            }]
        ));
        assert!(board.graphics.is_empty());
        let (mut board, changes, _) = mapped("F.CU=mask-bottom");
        settle_layers(&mut board, &changes);
        assert_eq!(board.layers.last().unwrap().name, "mask-bottom");
        assert!(matches!(
            board.graphics.as_slice(),
            [Graphic::Line { layer: 3, .. }]
        ));
    }

    /// The via of [`board`] with a tented top and an open bottom, which both masks say.
    fn tented(text: &str) -> (Option<[Option<bool>; 2]>, usize, Vec<Note>) {
        let mut board = board();
        for item in &mut board.copper {
            if let CopperItem::Via { tented, .. } = item {
                *tented = [Some(true), Some(false)];
            }
        }
        let masks = [
            layer("F.MASK", LayerKind::SolderMask, Side::Top, None),
            layer("B.MASK", LayerKind::SolderMask, Side::Bottom, None),
        ];
        let mut notes = Vec::new();
        let map = LayerMap::parse(text).unwrap();
        map_board(&mut board, &masks, &map, &mut notes).unwrap();
        let tented = board.copper.iter().find_map(|item| match item {
            CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        });
        (tented, board.layers.len(), notes)
    }

    #[test]
    fn tenting_follows_the_masks() {
        let (same, layers, _) = tented("F.CU=copper-1");
        assert_eq!((same, layers), (Some([Some(true), Some(false)]), 3));
        let (turned, layers, _) = tented("F.MASK=mask-bottom\nB.MASK=mask-top");
        assert_eq!((turned, layers), (Some([Some(false), Some(true)]), 5));
        // The bottom has two masks now, and the top none.
        let (lost, layers, notes) = tented("F.MASK=mask-bottom");
        assert_eq!((lost, layers), (Some([None, None]), 4));
        assert!(notes.iter().any(|n| n.message
            == "2 via tenting side(s) omitted: the layer mapping changes the solder mask"));
        let (front, _, _) = tented("F.MASK=none");
        assert_eq!(front, Some([None, Some(false)]));
    }

    #[test]
    fn a_pad_that_changes_loses_its_paste_and_the_others_keep_theirs() {
        let mut board = board();
        let pad = |layer| CopperItem::Pad {
            number: None,
            net: None,
            layer,
            at: Point::default(),
            shape: PadShape::Rectangle,
            size_x: 1.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            bottom: None,
            inner: Vec::new(),
            hole: None,
            plated: false,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        };
        // After the two tracks and the via.
        board.copper.extend([pad(0), pad(1)]);
        board.pad_paste = [(3, PadPaste::Rule(0.0)), (4, PadPaste::Own(0.1))]
            .into_iter()
            .collect();
        let mut notes = Vec::new();
        let map = LayerMap::parse("F.CU=silkscreen-top").unwrap();
        map_board(&mut board, &[], &map, &mut notes).unwrap();
        // The front's track and pad are drawings now: B.CU's track, the via, and its pad are left.
        assert_eq!(board.copper.len(), 3);
        assert_eq!(
            board.pad_paste.into_iter().collect::<Vec<_>>(),
            [(2, PadPaste::Own(0.1))]
        );
        assert!(notes.iter().any(|n| n.message
            == "1 pad(s) that the layer mapping changes: their solder paste was omitted"));
    }
}
