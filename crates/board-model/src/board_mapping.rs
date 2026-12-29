//! What a layer mapping does to a board that is already read: copper, mask openings, drawings, and
//! what is said of them follow the roles that their layers get. The readers that apply a mapping
//! after the read share these rules, which are those of docs/layer-mapping.md.
use crate::{
    english_list,
    item_places::{each_layer, follow, part_name, List},
    map_pad_roles_tracked_with_unplaced, mask_reaches,
    source_shorts::{printable, touching_nets},
    unsay_tenting, Board, Conjunction, CopperItem, Graphic, Layer, LayerKind, LayerMap,
    MappedItems, MarkedItem, MaskOpening, Note, PadPaste, Point, Pour, ReadError, Severity, Side,
    MAX_MASK_REACH_TESTS,
};
use std::collections::{BTreeMap, BTreeSet};

/// The most zones that get a note of their own.
const MOST_NAMED_ZONES: usize = 20;

/// What [`map_board`] changed, for [`settle_layers`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MappedBoard {
    /// The layers before the mapping, with those added for mask openings.
    pub original: Vec<Layer>,
    /// The layers, as indexes into [`Board::layers`], whose role the mapping changed.
    pub changed: BTreeSet<usize>,
    /// Mapped layers whose drawings stay as courtyards instead of being omitted.
    pub retained_drawings: BTreeSet<usize>,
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
    /// Mapped layers explicitly retained as courtyards, even though their kind is `Other`.
    pub retained_drawings: BTreeSet<usize>,
    /// Whether filled drawings on a solder mask layer become its openings. A reader whose own mask
    /// drawings are openings says so; otherwise they stay drawings on that layer.
    pub areas_are_openings: bool,
    /// Whether the reader took the tenting of vias from the mask layers. It then follows them, and
    /// a drawing on a new mask takes it back. Otherwise a via states it and keeps it.
    pub tenting_from_masks: bool,
    /// Whether the board is for a design file. A pad on all copper that the mapping splits then
    /// keeps its paste on each face whose own layer keeps its role.
    pub design: bool,
    /// Whether a pad that moves to the other face takes its paste there, and one that moves to
    /// an inner layer has none. Otherwise a pad that moves loses the setting, with a note.
    pub paste_moves: bool,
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
    let before = board.copper.len();
    let after = map_pad_roles_tracked_with_unplaced(
        &mut board.copper,
        &mut board.graphics,
        original,
        &board.layers,
        &board.unplaced_copper,
        notes,
    )?;
    follow_copper(board, before, &after, original, rules, notes);
    copper_to_artwork(board, notes);
    if rules.tenting_from_masks {
        tenting_follows_masks(board, original, notes);
    }
    let layers = std::mem::take(&mut board.layers);
    let open = |_: usize| rules.areas_are_openings;
    let dropped = sift_graphics(board, &layers, open, |layer| {
        let drawn = layers
            .get(layer)
            .is_some_and(|l| l.kind != LayerKind::Other);
        drawn
            || rules.retained_drawings.contains(&layer)
            || !rules.mapped.contains(&layer) && rules.keeps_drawings.contains(&layer)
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
    let rules = RoleRules {
        tenting_from_masks: true,
        ..RoleRules::default()
    };
    map_board_by(board, masks, map, rules, notes)
}

/// [`map_board`] by the reader's own `rules`, of which only the last three count. `extra` holds
/// layers of the file that are not in [`Board::layers`], the masks among them.
pub(crate) fn map_board_by(
    board: &mut Board,
    extra: &[Layer],
    map: &LayerMap,
    rules: RoleRules,
    notes: &mut Vec<Note>,
) -> Result<MappedBoard, ReadError> {
    let known = board.layers.len();
    let mut original = board.layers.clone();
    let mut sources = original.clone();
    sources.extend(extra.iter().cloned());
    let mut resolved = map.resolve(&sources, notes)?;
    // The added layers follow in the file's order, whatever the order of the entries.
    resolved.sort_by_key(|(index, _)| *index);
    let retained_sources = map.retained_drawings(&sources);
    let mut retained_drawings = BTreeSet::new();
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
        if retained_sources.contains(&index) {
            retained_drawings.insert(if index < known {
                index
            } else {
                board.layers.len()
            });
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
    // The layers that keep their role are at hand while the rules apply, and gone afterwards.
    let used = board.layers.len();
    for (index, layer) in sources.iter().enumerate().skip(known) {
        if !added.contains(&index) {
            original.push(layer.clone());
            board.layers.push(layer.clone());
        }
    }
    // Of two masks on one side, a mapped one comes first.
    let place = |side: Side| {
        let mut all = changed.iter().copied().chain(0..original.len());
        all.find(|i| mask_side(&original, *i) == Some(side))
    };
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
        retained_drawings: retained_drawings.clone(),
        areas_are_openings: false,
        ..rules
    };
    apply_roles(board, &original, &rules, notes)?;
    board.layers.truncate(used);
    original.truncate(used);
    Ok(MappedBoard {
        original,
        changed,
        retained_drawings,
    })
}

/// Moves the openings of the mapped masks: to the face that their layer is the mask of now, or to
/// filled drawings, which can take any role.
fn move_openings(board: &mut Board, rules: &RoleRules) {
    let mut places = rules.openings.iter().copied();
    let mut now = Vec::with_capacity(board.mask_openings.len());
    for (index, mut opening) in std::mem::take(&mut board.mask_openings)
        .into_iter()
        .enumerate()
    {
        let layer = places.next().flatten();
        let mapped = layer.filter(|l| rules.mapped.contains(l));
        let side = mapped.and_then(|l| mask_side(&board.layers, l));
        match (mapped, side) {
            (Some(layer), None) => {
                now.push(Some(MarkedItem::Graphic(board.graphics.len())));
                let owner = part_name(board, board.marks.part_mask_openings.get(&index));
                board.graphics.push(Graphic::Area {
                    layer,
                    contour: opening.contour,
                    holes: opening.holes,
                    owner,
                });
            }
            (_, side) => {
                opening.side = side.unwrap_or(opening.side);
                now.push(Some(MarkedItem::MaskOpening(board.mask_openings.len())));
                board.mask_openings.push(opening);
            }
        }
    }
    follow(board, List::MaskOpenings, &now);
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

/// Whether a layer keeps its role.
fn stays(original: &[Layer], layers: &[Layer], index: usize) -> bool {
    original.get(index) == layers.get(index)
}

/// The paste of the pads that the mapping changed and that we know the place of, by the rules of
/// the reader: the index each pad had, the one it has now, and its paste. The second list holds the
/// pads that are done with their paste.
fn carried_paste(
    board: &Board,
    after: &MappedItems,
    original: &[Layer],
    rules: &RoleRules,
) -> (Vec<(usize, usize, PadPaste)>, BTreeSet<usize>) {
    let mut carried = Vec::new();
    let mut done = BTreeSet::new();
    if rules.paste_moves {
        for (from, to) in &after.moved {
            let Some(paste) = board.pad_paste.get(from) else {
                continue;
            };
            let Some(CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. }) =
                board.copper.get(*to)
            else {
                continue;
            };
            let Some(layer) = board.layers.get(*layer) else {
                continue;
            };
            if layer.side.is_some() {
                carried.push((*from, *to, *paste));
                done.insert(*from);
            } else if layer.position.is_some() {
                // There is no paste inside the board.
                done.insert(*from);
            }
        }
    }
    if rules.design {
        let mut left: BTreeMap<usize, [bool; 2]> = BTreeMap::new();
        for (from, to, layer) in &after.pieces {
            let Some(paste) = board.hole_paste.get(from) else {
                continue;
            };
            let [top, bottom] = left
                .entry(*from)
                .or_insert_with(|| paste.map(|face| face.is_some()));
            let [on_top, on_bottom] = paste;
            let (open, paste) = match original.get(*layer).and_then(|l| l.side) {
                Some(Side::Top) => (top, on_top),
                Some(Side::Bottom) => (bottom, on_bottom),
                None => continue,
            };
            if let Some(paste) = paste.filter(|_| stays(original, &board.layers, *layer)) {
                carried.push((*from, *to, paste));
                *open = false;
            }
        }
        let whole = left.iter().filter(|(_, faces)| **faces == [false; 2]);
        done.extend(whole.map(|(from, _)| *from));
    }
    (carried, done)
}

/// Lets what the board keeps of its copper follow the pads. A mapping may split a pad or move it
/// off its layer, and then we may not know where its paste belongs. A pad that stays as it is keeps
/// its paste. How a pour joins a pad holds on any copper layer, so it goes with every part of the
/// pad that is still a pad. `before` is how many items of copper there were.
fn follow_copper(
    board: &mut Board,
    before: usize,
    after: &MappedItems,
    original: &[Layer],
    rules: &RoleRules,
    notes: &mut Vec<Note>,
) {
    let MappedItems {
        kept,
        moved,
        pieces,
    } = after;
    let stayed: Vec<(usize, usize)> = kept.iter().chain(moved).copied().collect();
    let mut now = vec![None; before];
    for (from, to) in &stayed {
        if let Some(place) = now.get_mut(*from) {
            *place = Some(MarkedItem::Copper(*to));
        }
    }
    follow(board, List::Copper, &now);
    let (carried, done) = carried_paste(board, after, original, rules);
    let by_footprint = board.footprint_paste.clone();
    let still: BTreeSet<usize> = kept.iter().map(|(from, _)| *from).collect();
    let pads = board.pad_paste.keys().chain(board.hole_paste.keys());
    let lost = pads
        .filter(|from| !still.contains(from) && !done.contains(from))
        .count();
    rekey(&mut board.pad_paste, kept);
    rekey(&mut board.hole_paste, kept);
    rekey(&mut board.via_rings, kept);
    rekey_set(&mut board.footprint_paste, kept);
    rekey_set(&mut board.footprint_mask, &stayed);
    rekey_set(&mut board.further_layers, &stayed);
    for (from, to, paste) in carried {
        board.pad_paste.insert(to, paste);
        if by_footprint.contains(&from) {
            board.footprint_paste.insert(to);
        }
    }
    let joins = std::mem::take(&mut board.zone_settings.pads);
    let parts = pieces.iter().map(|(from, to, _)| (from, to));
    let places = stayed.iter().map(|(from, to)| (from, to)).chain(parts);
    board.zone_settings.pads = places
        .filter_map(|(from, to)| Some((*to, *joins.get(from)?)))
        .collect();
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
    let mut now = Vec::with_capacity(board.copper.len());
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
        let part = || part_name(board, board.marks.part_copper.get(&from));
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
                owner: part(),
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
                owner: part(),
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
                owner: part(),
            },
            item => {
                kept.push((from, copper.len()));
                now.push(Some(MarkedItem::Copper(copper.len())));
                copper.push(item);
                continue;
            }
        };
        if had_net {
            nets = nets.saturating_add(1);
        }
        now.push(Some(MarkedItem::Graphic(board.graphics.len())));
        board.graphics.push(graphic);
    }
    board.copper = copper;
    follow(board, List::Copper, &now);
    // Pads and vias stay, so nothing kept by their index is lost.
    rekey(&mut board.pad_paste, &kept);
    rekey(&mut board.hole_paste, &kept);
    rekey(&mut board.via_rings, &kept);
    rekey_set(&mut board.footprint_paste, &kept);
    rekey_set(&mut board.footprint_mask, &kept);
    rekey_set(&mut board.further_layers, &kept);
    rekey(&mut board.zone_settings.pads, &kept);
    if nets > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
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

/// Keeps the drawings on the layers that `keeps` takes, with their line patterns. The filled ones on
/// a solder mask that `open` takes become its openings. Returns how many drawings were not kept.
fn sift_graphics(
    board: &mut Board,
    layers: &[Layer],
    open: impl Fn(usize) -> bool,
    keeps: impl Fn(usize) -> bool,
) -> usize {
    let mut patterns = std::mem::take(&mut board.appearance.line_styles);
    // Only a design says which part an opening is of; of two parts with one name, the first counts.
    let mut parts = BTreeMap::new();
    if board.marks != Default::default() {
        for (index, part) in board.components.iter().enumerate() {
            if !part.designator.is_empty() {
                parts.entry(part.designator.clone()).or_insert(index);
            }
        }
    }
    let mut opened = Vec::new();
    let mut graphics = Vec::with_capacity(board.graphics.len());
    let mut now = Vec::with_capacity(board.graphics.len());
    let mut dropped = 0usize;
    for (index, mut graphic) in std::mem::take(&mut board.graphics).into_iter().enumerate() {
        let layer = *graphic_layer(&mut graphic);
        if !keeps(layer) {
            dropped = dropped.saturating_add(1);
            now.push(None);
            continue;
        }
        match (graphic, mask_side(layers, layer).filter(|_| open(layer))) {
            (
                Graphic::Area {
                    contour,
                    holes,
                    owner,
                    ..
                },
                Some(side),
            ) => {
                let at = board.mask_openings.len();
                now.push(Some(MarkedItem::MaskOpening(at)));
                if let Some(part) = owner.and_then(|name| parts.get(&name).copied()) {
                    opened.push((at, part));
                }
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
                now.push(Some(MarkedItem::Graphic(graphics.len())));
                graphics.push(graphic);
            }
        }
    }
    board.graphics = graphics;
    follow(board, List::Graphics, &now);
    board.marks.part_mask_openings.extend(opened);
    dropped
}

/// Puts what a mapping moved onto the layers that hold those roles, and gives every layer its own
/// role back. A package only asks for a layer's role, but a design file has one layer for each
/// place in the stack: after `F.Cu=copper-2`, the front copper lies on the back layer and the
/// front layer is empty. A role that no layer holds gets a layer named after it. Filled drawings
/// that move to a solder mask become its openings.
///
/// - Zones, keepout areas, texts, and dimensions go with their layer. A zone loses the layers that
///   are copper no more, and one without any other layer is omitted, with a note that names it.
/// - The texts of a layer that is left out are omitted, with a note.
/// - Two copper layers may come to one place, and are then one layer. When copper of two nets
///   touches there, a warning names them.
pub fn settle_layers(
    board: &mut Board,
    mapped: &MappedBoard,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let mut home = BTreeMap::new();
    let mut gone = BTreeSet::new();
    let mut layers = mapped.original.clone();
    for index in &mapped.changed {
        let Some(target) = board.layers.get(*index) else {
            continue;
        };
        let retained = mapped.retained_drawings.contains(index);
        if target.kind == LayerKind::Other && !retained {
            gone.insert(*index);
            continue;
        }
        let same = |(at, l): (usize, &Layer)| {
            let kind = if is_copper(target) {
                is_copper(l) && !crate::all_copper(&layers, &board.unplaced_copper, at)
            } else {
                l.kind == target.kind
            };
            kind && l.side == target.side
                && l.position == target.position
                && (!retained || l.purpose == target.purpose)
        };
        let at = match layers.iter().enumerate().position(same) {
            Some(at) => at,
            None => {
                layers.push(Layer {
                    name: role_name(target),
                    purpose: target.purpose.clone().filter(|_| retained),
                    pair: None,
                    counts: None,
                    ..target.clone()
                });
                layers.len().saturating_sub(1)
            }
        };
        home.insert(*index, at);
    }
    board.layers = layers;
    leave_out_texts(board, &gone, notes);
    let ends = |layer: usize| {
        let was_copper = mapped.original.get(layer).is_some_and(is_copper);
        match home.get(&layer) {
            _ if !was_copper => Some(layer),
            Some(to) => Some(*to).filter(|to| board.layers.get(*to).is_some_and(is_copper)),
            None => Some(layer).filter(|layer| !gone.contains(layer)),
        }
    };
    // The place of each copper layer after the mapping, for what may lie on several.
    let ends: Vec<Option<usize>> = (0..board.layers.len()).map(ends).collect();
    move_pours(board, &ends, notes);
    move_keepouts(board, &ends, notes);
    move_layers(board, &home, &gone, notes)?;
    let homes: BTreeSet<usize> = home.values().copied().collect();
    let layers = board.layers.clone();
    sift_graphics(board, &layers, |layer| homes.contains(&layer), |_| true);
    Ok(())
}

/// Omits the texts of the layers that a mapping leaves out.
fn leave_out_texts(board: &mut Board, gone: &BTreeSet<usize>, notes: &mut Vec<Note>) {
    if !board.texts.iter().any(|text| gone.contains(&text.layer)) {
        return;
    }
    let mut now = Vec::with_capacity(board.texts.len());
    let mut texts = Vec::with_capacity(board.texts.len());
    for text in std::mem::take(&mut board.texts) {
        if gone.contains(&text.layer) {
            now.push(None);
        } else {
            now.push(Some(MarkedItem::Text(texts.len())));
            texts.push(text);
        }
    }
    let omitted = now.len().saturating_sub(texts.len());
    board.texts = texts;
    follow(board, List::Texts, &now);
    notes.push(Note {
        severity: Severity::Dropped,
        message: format!("{omitted} mapped text(s) omitted by layer role"),
    });
}

/// What a note calls a zone: its name, its net, or neither.
fn zone_name(pour: &Pour, name: Option<&str>) -> String {
    let net = pour.net.as_deref().filter(|net| !net.is_empty());
    match (name.filter(|name| !name.is_empty()), net) {
        (Some(name), Some(net)) => {
            format!("the zone {} of net {}", printable(name), printable(net))
        }
        (Some(name), None) => format!("the zone {}", printable(name)),
        (None, Some(net)) => format!("the zone of net {}", printable(net)),
        (None, None) => "the zone without a net".into(),
    }
}

/// Lets the zones follow their copper layers. `ends` has the place of each layer, or `None` for one
/// that is copper no more.
fn move_pours(board: &mut Board, ends: &[Option<usize>], notes: &mut Vec<Note>) {
    let end = |layer: usize| ends.get(layer).copied().unwrap_or(Some(layer));
    let mut settings = std::mem::take(&mut board.zone_settings.pours);
    let mut said = std::mem::take(&mut board.zone_settings.notes);
    let mut now = Vec::with_capacity(board.pours.len());
    let mut pours = Vec::with_capacity(board.pours.len());
    let mut named = 0usize;
    let mut more = 0usize;
    for (index, mut pour) in std::mem::take(&mut board.pours).into_iter().enumerate() {
        let own = settings.remove(&index);
        let words = said.remove(&index);
        let names = |layers: &[usize]| {
            let names: Vec<String> = layers
                .iter()
                .filter_map(|l| board.layers.get(*l))
                .map(|l| printable(&l.name))
                .collect();
            english_list(&names, Conjunction::And)
        };
        let (stay, lost): (Vec<usize>, Vec<usize>) =
            pour.layers.iter().partition(|l| end(**l).is_some());
        if !lost.is_empty() {
            let name = own.as_ref().and_then(|own| own.name.as_deref());
            let zone = zone_name(&pour, name);
            let message = if stay.is_empty() {
                format!(
                    "{zone} on {} was omitted: no layer of it is copper after the layer mapping",
                    names(&lost)
                )
            } else {
                format!(
                    "{zone} was omitted on {}, which the layer mapping takes from the copper; it \
                     stays on {}",
                    names(&lost),
                    names(&stay)
                )
            };
            if named < MOST_NAMED_ZONES {
                named = named.saturating_add(1);
                notes.push(Note {
                    severity: Severity::Dropped,
                    message,
                });
            } else {
                more = more.saturating_add(1);
            }
            if stay.is_empty() {
                now.push(None);
                continue;
            }
        }
        pour.layers = stay.into_iter().filter_map(end).collect();
        let at = pours.len();
        if let Some(own) = own {
            board.zone_settings.pours.insert(at, own);
        }
        if let Some(words) = words {
            board.zone_settings.notes.insert(at, words);
        }
        now.push(Some(MarkedItem::Pour(at)));
        pours.push(pour);
    }
    board.pours = pours;
    follow(board, List::Pours, &now);
    if more > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{more} more zone(s) were omitted on layers that are copper no more after the \
                 layer mapping"
            ),
        });
    }
}

/// Lets the keepout areas follow their copper layers, as [`move_pours`] does for the zones. An area
/// that names no layer stays as it is.
fn move_keepouts(board: &mut Board, ends: &[Option<usize>], notes: &mut Vec<Note>) {
    let mut now = Vec::with_capacity(board.keepouts.len());
    let mut keepouts = Vec::with_capacity(board.keepouts.len());
    let mut changed = 0usize;
    for mut keepout in std::mem::take(&mut board.keepouts) {
        let mut layers = Vec::with_capacity(keepout.layers.len());
        let mut lost = false;
        for layer in &keepout.layers {
            match ends.get(*layer).copied().unwrap_or(Some(*layer)) {
                Some(to) if !layers.contains(&to) => layers.push(to),
                Some(_) => {}
                None => lost = true,
            }
        }
        changed = changed.saturating_add(usize::from(lost));
        if lost && layers.is_empty() {
            now.push(None);
            continue;
        }
        keepout.layers = layers;
        now.push(Some(MarkedItem::Keepout(keepouts.len())));
        keepouts.push(keepout);
    }
    board.keepouts = keepouts;
    follow(board, List::Keepouts, &now);
    if changed > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{changed} keepout area(s) were omitted on layers that are copper no more after \
                 the layer mapping"
            ),
        });
    }
}

/// Moves everything on the layers that `home` names, by index, to the layers it gives. Where copper
/// of several layers comes to one place, a warning names two nets that touch there and did not
/// before.
/// `gone` holds the layers whose copper a mapping took away.
pub fn move_layers(
    board: &mut Board,
    home: &BTreeMap<usize, usize>,
    gone: &BTreeSet<usize>,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let copper = |board: &Board, layer: usize| board.layers.get(layer).is_some_and(is_copper);
    let mut joins: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (from, to) in home {
        if copper(board, *from) && copper(board, *to) {
            joins.entry(*to).or_default().insert(*from);
        }
    }
    for (to, from) in &mut joins {
        if !home.contains_key(to) && !gone.contains(to) {
            from.insert(*to);
        }
    }
    joins.retain(|_, from| from.len() > 1);
    let sources: BTreeSet<usize> = joins.values().flatten().copied().collect();
    let all = BTreeSet::new();
    let (before, mut complete) = if joins.is_empty() {
        Default::default()
    } else {
        touching_nets(board, &sources, &all)
    };
    each_layer(board, |layer| {
        if let Some(to) = home.get(layer) {
            *layer = *to;
        }
    });
    let any = !joins.is_empty();
    for (to, from) in joins {
        let (after, whole) = touching_nets(board, &BTreeSet::from([to]), &all);
        complete &= whole;
        let short = after.iter().find(|(nets, _)| !before.contains_key(nets));
        if let Some(((first, second), (_, at))) = short {
            notes.push(joined_short(board, &from, [first, second], *at));
        }
    }
    if any && !complete {
        notes.push(Note {
            severity: Severity::Warning,
            message: "the layer mapping joins copper layers; whether that shorts two nets was not \
                      checked completely: the board has more copper than this check compares, or \
                      copper with a shape it cannot compare"
                .into(),
        });
    }
    Ok(())
}

/// The warning for copper layers that are one now and short two nets.
fn joined_short(board: &Board, from: &BTreeSet<usize>, nets: [&str; 2], at: Point) -> Note {
    let names: Vec<String> = from
        .iter()
        .filter_map(|l| board.layers.get(*l))
        .map(|l| printable(&l.name))
        .collect();
    let nets = nets.map(printable);
    Note {
        severity: Severity::Warning,
        message: format!(
            "layer mapping: {} are one copper layer now, and copper of the nets {} touches there, \
             at X {:.3} mm and Y {:.3} mm (Y up), which shorts them. Give one of these layers \
             another role, or `none`",
            english_list(&names, Conjunction::And),
            english_list(&nets, Conjunction::And),
            at.x,
            at.y
        ),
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
        LayerKind::Other if layer.purpose == Some(crate::LayerPurpose::Courtyard) => "courtyard",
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
        settle_layers(&mut board, &changes, &mut Vec::new()).unwrap();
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
        settle_layers(&mut board, &changes, &mut Vec::new()).unwrap();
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
        settle_layers(&mut board, &changes, &mut Vec::new()).unwrap();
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
        settle_layers(&mut board, &changes, &mut Vec::new()).unwrap();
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
