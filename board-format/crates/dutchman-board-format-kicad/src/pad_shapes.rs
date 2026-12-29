//! Footprint pads, their solder mask and paste, and standalone holes, in the forms of our CC0
//! KiCad 10 boards. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
//!
//! A KiCad pad has one frame: its hole sits at the pad position, the copper is moved off it by the
//! drill offset, and every layer turns with the pad. We pick that frame for each pad, so a hole
//! off the pad center, an offset shape, and a turned slot all keep their exact place.
use super::sizes::{ring, Bored};
use super::unused_layers::{self, Joins, Place};
use super::{dropped, point, quoted, Growth};
use crate::numbers::HALF_TURN;
use dutchman_board_core::{Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::{
    object_path, pad_net_path, pad_path, point_in_polygon, sample_path, Board, Component, Corner,
    Curve, CurveUse, Document, Drill, DrillProfile, DrillSpan, Inheritance, LayerKind, LayerShape,
    Margin, NetRef, Pad, Path, Plating, Point, Shape, ShapeOp, Side, ThermalMode,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

mod abutting;
mod apart;
mod spokes;

/// Lengths closer than this are equal, millimeters, and angles, degrees.
const SAME: f64 = 1e-9;
/// The least room, in millimeters, that the anchor of a custom pad needs inside the copper.
const ANCHOR_ROOM: f64 = 0.002;
/// Straight pieces an arc is sampled with when we look for a point inside the copper.
const SAMPLES: usize = 64;
/// The most contours of one custom shape we search for that point.
const SEARCHED: usize = 16;
/// The layers of a pad that has copper on every copper layer.
const ALL_COPPER: &str = "\"*.Cu\"";
/// KiCad's name for the two outer copper layers. A plated pad on it has copper on every layer, as
/// one on [`ALL_COPPER`] has: KiCad 10.0.9 plots both alike (`k10-pad-layers`).
const OUTER_COPPER: &str = "\"F&B.Cu\"";

/// Whether the document says that its source named the two outer copper layers for this pad.
pub(super) fn names_outer_copper(pad: &Pad) -> bool {
    !pad.drills.is_empty()
        && pad
            .attributes
            .get("kicad.pad_layers")
            .is_some_and(|v| v == "F&B.Cu")
}

/// The copper, mask, and paste layers of a board by side, in ID order. We find them once,
/// because every pad asks for them.
pub(super) struct Layers<'a> {
    angles: spokes::Angles,
    board: &'a Board,
    /// The copper layers and their KiCad names, from the top down.
    stack: &'a [(String, String)],
    joins: Joins<'a>,
    fills: apart::Fills<'a>,
    copper: BTreeMap<Side, Vec<&'a String>>,
    mask: BTreeMap<Side, Vec<&'a String>>,
    /// The paste layers of both faces.
    paste: Vec<(&'a String, Side)>,
    /// The mask margin of the board: the one its pads and vias take from the board's rule, else
    /// see `mask_settings::board_margin`.
    mask_margin: f64,
    /// What the pads and vias take from the board's rule.
    rule: Shared,
    /// How many layers one pad may look at.
    looked_at: u64,
}

impl<'a> Layers<'a> {
    pub(super) fn new(
        board: &'a Board,
        stack: &'a [(String, String)],
        budget: &dutchman_board_core::Budget,
    ) -> Result<Layers<'a>, Refusal> {
        let mut layers = Layers {
            angles: spokes::Angles::default(),
            board,
            stack,
            joins: Joins::new(board),
            fills: apart::Fills::new(board),
            copper: BTreeMap::new(),
            mask: BTreeMap::new(),
            paste: Vec::new(),
            mask_margin: 0.0,
            rule: Shared::default(),
            looked_at: 0,
        };
        layers.rule = Shared::of_board_rule(board);
        layers.mask_margin = layers
            .rule
            .mask
            .map_or_else(|| super::mask_settings::board_margin(board, stack), num);
        for (id, layer) in &board.layers {
            match layer.kind {
                // KiCad has no place for an inner layer that is not in the stack.
                LayerKind::Copper
                    if layer.side == Side::Internal
                        && !stack.is_empty()
                        && !stack.iter().any(|(listed, _)| listed == id) =>
                {
                    continue;
                }
                LayerKind::Copper => layers.copper.entry(layer.side).or_default().push(id),
                LayerKind::SolderMask => layers.mask.entry(layer.side).or_default().push(id),
                LayerKind::Paste if matches!(layer.side, Side::Top | Side::Bottom) => {
                    layers.paste.push((id, layer.side));
                }
                _ => continue,
            }
            layers.looked_at += 1;
        }
        layers.angles = spokes::Angles::new(&layers, &mut WorkMeter::new(budget))?;
        Ok(layers)
    }

    pub(super) fn mask_margin(&self) -> f64 {
        self.mask_margin
    }

    pub(super) fn kept_angles(&self) -> &BTreeSet<String> {
        &self.angles.kept
    }

    /// The paste margin and ratio of the board's rule, when it has one for every pad that takes it.
    pub(super) fn paste_rule(&self) -> Option<(f64, f64)> {
        self.rule.paste
    }

    /// Whether an inner copper layer has a track, a zone, or a filled area.
    fn inner_copper(&self) -> bool {
        let inner = self.copper(Side::Internal);
        let board = self.board;
        let on = |id: &String| inner.contains(&id);
        board.copper_regions.values().any(|area| on(&area.layer))
            || board.zones.values().any(|zone| zone.layers.iter().any(&on))
            || board.routes.values().any(|route| on(&route.layer))
    }

    pub(super) fn joins(&self) -> &Joins<'a> {
        &self.joins
    }

    /// The copper layers under a drilled pad, from the top down. The padstack of a part on the
    /// bottom side is described as if the part were on top, so its layers change places.
    fn places(&self, pad: &Pad, flip: Flip) -> Vec<Place<'_>> {
        let own: Vec<&String> = self.stack.iter().map(|(id, _)| id).collect();
        let place = |(i, (id, name)): (usize, &'a (String, String))| {
            let described = if flip.bottom {
                own.iter().rev().nth(i)
            } else {
                own.get(i)
            };
            let shape = described.and_then(|id| pad.padstack.layers.get(*id));
            Place {
                id,
                name,
                ring: shape != Some(&LayerShape::NoCopper),
            }
        };
        self.stack.iter().enumerate().map(place).collect()
    }

    /// The quoted KiCad names of the layers on which a drilled pad has copper, from the front
    /// down. `groups` holds those layers as the front of the board, the inside, and the back.
    fn named(
        &self,
        pad: &Pad,
        flip: Flip,
        groups: &[Vec<Member<'_>>; 3],
    ) -> Result<Vec<String>, &'static str> {
        let [front, inner, back] = groups;
        let mut names = Vec::new();
        if !front.is_empty() {
            names.push("\"F.Cu\"".to_string());
        }
        let places = self.places(pad, flip);
        let inside = places
            .iter()
            .take(places.len().saturating_sub(1))
            .skip(1)
            .filter(|place| place.ring);
        let before = names.len();
        names.extend(inside.map(|place| format!("\"{}\"", place.name)));
        // Without a stack the file has no inner layer to name.
        if names.len().saturating_sub(before) != inner.len() {
            return Err(
                "KiCad has no names for the inner copper layers of this pad, so the pad is \
                 missing from the new file",
            );
        }
        if !back.is_empty() {
            names.push("\"B.Cu\"".to_string());
        }
        Ok(names)
    }

    fn copper(&self, side: Side) -> &[&'a String] {
        self.copper.get(&side).map_or(&[], Vec::as_slice)
    }

    fn mask(&self, side: Side) -> &[&'a String] {
        self.mask.get(&side).map_or(&[], Vec::as_slice)
    }

    /// Whether one KiCad pad without a hole can hold this pad on every copper layer: one shape on
    /// all of them, the same mask setting on both faces, and nothing about paste.
    fn one_on_all_copper(&self, pad: &Pad) -> bool {
        let stack = &pad.padstack;
        let (top, bottom) = (self.copper(Side::Top), self.copper(Side::Bottom));
        let mut copper = top
            .iter()
            .chain(self.copper(Side::Internal))
            .chain(bottom)
            .map(|id| stack.layers.get(*id));
        let first = copper.next().flatten();
        let alike = !top.is_empty()
            && !bottom.is_empty()
            // Without a stack the file has no inner copper layers to put the shape on.
            && (self.copper(Side::Internal).is_empty() || !self.stack.is_empty())
            && matches!(first, Some(LayerShape::Shape { .. }))
            && copper.all(|shape| shape == first);
        // The margin a face states, or `None` when its mask has an opening or a cover of its own.
        let mask = |side: Side| {
            let ids = self.mask(side);
            if ids
                .iter()
                .any(|id| stack.layers.contains_key(*id) || stack.tenting.get(*id) == Some(&true))
            {
                return None;
            }
            let margin = ids.iter().find_map(|id| stack.margins.get(*id));
            Some(margin.map(|m| (m.absolute, m.ratio, m.inherited_from.is_some())))
        };
        let pasted = self
            .paste
            .iter()
            .any(|(id, _)| stack.layers.contains_key(*id) || stack.margins.contains_key(*id));
        alike && !pasted && mask(Side::Top).is_some() && mask(Side::Top) == mask(Side::Bottom)
    }
}

/// What pads take from one shared setting of the board or of a footprint: the mask margin, and
/// the paste margin with its ratio. `None` when no pad takes it, or when pads that do disagree,
/// so that we cannot tell what the setting is.
#[derive(Clone, Copy, Default)]
pub(super) struct Shared {
    mask: Option<f64>,
    paste: Option<(f64, f64)>,
}

/// Whether every board of the document has the mask expansion and the paste margin of its rule as
/// settings of its own.
pub(super) fn board_rules(document: &Document) -> (bool, bool) {
    document
        .boards
        .values()
        .map(Shared::of_board_rule)
        .fold((true, true), |(mask, paste), rule| {
            (mask && rule.mask.is_some(), paste && rule.paste.is_some())
        })
}

/// Whether a note of the document says that a board rule was applied to each pad, and the KiCad
/// board has that rule as its own setting, so that nothing of it is flattened there. `rules` gives
/// [`board_rules`].
pub(super) fn keeps_the_rule(note: &Note, rules: impl FnOnce() -> (bool, bool)) -> bool {
    if note.code != "target.intent_flattened" {
        return false;
    }
    let [path] = note.field_paths.as_slice() else {
        return false;
    };
    match path.as_str() {
        "/solder_mask_expansion" => rules().0,
        "/pad_paste" => rules().1,
        _ => false,
    }
}

/// Keeps `value` while every value seen is the same.
fn agree<T: Copy + PartialEq>(seen: &mut Option<Option<T>>, value: T) {
    match seen {
        None => *seen = Some(Some(value)),
        Some(kept) if *kept != Some(value) => *kept = None,
        Some(_) => {}
    }
}

impl Shared {
    /// What the pads and vias of a board take from its rule.
    pub(super) fn of_board_rule(board: &Board) -> Shared {
        let pads = board.footprints.values().flat_map(|f| f.pads.values());
        let margins = pads
            .map(|pad| &pad.padstack)
            .chain(board.vias.values().map(|via| &via.padstack))
            .flat_map(|stack| &stack.margins);
        Shared::of(board, margins, Inheritance::BoardRule)
    }

    /// What the margins that come from `from` say.
    fn of<'m>(
        board: &Board,
        margins: impl Iterator<Item = (&'m String, &'m Margin)>,
        from: Inheritance,
    ) -> Shared {
        let (mut mask, mut paste) = (None, None);
        for (id, margin) in margins {
            if margin.inherited_from != Some(from) {
                continue;
            }
            let Some(absolute) = margin.absolute else {
                continue;
            };
            match board.layers.get(id).map(|layer| layer.kind) {
                Some(LayerKind::SolderMask) => agree(&mut mask, absolute),
                Some(LayerKind::Paste) => {
                    agree(&mut paste, (absolute, margin.ratio.unwrap_or(0.0)));
                }
                _ => {}
            }
        }
        Shared {
            mask: mask.flatten(),
            paste: paste.flatten(),
        }
    }
}

/// Whether a pad that writes nothing gets `value`: from its footprint when it takes it from
/// there, or from the board when its footprint sets nothing.
fn follows<T: PartialEq>(
    from: Inheritance,
    value: &T,
    footprint: Option<&T>,
    board: Option<&T>,
) -> bool {
    match from {
        Inheritance::Footprint => footprint == Some(value),
        Inheritance::BoardRule => footprint.is_none() && board == Some(value),
        Inheritance::Instance => false,
    }
}

/// What the pad says about the zones around it: its clearance and its connection. KiCad has one
/// connection for a pad, on every layer. A pad that `away` already names gets no second one.
fn zone_tokens(
    layers: &Layers,
    pad: &Pad,
    away: bool,
    notes: &mut Vec<Note>,
    path: &str,
) -> String {
    let mut out = String::new();
    let length = |v: &f64| v.is_finite() && *v >= 0.0;
    if let Some(clearance) = pad.padstack.clearance.filter(length) {
        out.push_str(&format!(" (clearance {clearance})"));
    }
    let mut stated = pad.padstack.thermal.values();
    let Some(thermal) = stated.next() else {
        return out;
    };
    if stated.any(|other| other != thermal) {
        note(
            notes,
            "target.feature_dropped",
            &format!("{path}/padstack/thermal"),
            "This pad joins zones in different ways on different layers. KiCad allows one way \
             per pad, so the setting is left out. Check how it joins",
        );
        return out;
    }
    let before = out.len();
    let connection = match thermal.mode {
        ThermalMode::None => Some("0"),
        ThermalMode::Relief => Some("1"),
        ThermalMode::Solid => Some("2"),
        ThermalMode::Inherit => pad
            .attributes
            .get("kicad.zone_connect")
            .filter(|v| *v == "3")
            .map(|_| "3"),
    };
    match connection {
        Some(connection) if !away => out.push_str(&format!(" (zone_connect {connection})")),
        Some(connection) if connection != "0" => note(
            notes,
            "target.feature_dropped",
            &format!("{path}/padstack/thermal"),
            "No zone joins this pad in the new file, so its own zone setting is left out",
        ),
        _ => {}
    }
    if let Some(width) = thermal.spoke_width.filter(length) {
        out.push_str(&format!(" (thermal_bridge_width {width})"));
    }
    if let Some(angle) = thermal.spoke_angle.filter(|a| a.is_finite()) {
        out.push_str(&format!(" (thermal_bridge_angle {angle})"));
    }
    if let Some(gap) = thermal.gap.filter(length) {
        out.push_str(&format!(" (thermal_gap {gap})"));
    }
    if thermal.spoke_count.is_some() {
        note(
            notes,
            "target.feature_dropped",
            &format!("{path}/padstack/thermal"),
            "KiCad has no number of spokes on a pad",
        );
    }
    // A way stated for some of the pad's copper layers reaches the others too.
    let elsewhere = [Side::Top, Side::Internal, Side::Bottom]
        .into_iter()
        .flat_map(|side| layers.copper(side))
        .any(|id| {
            matches!(pad.padstack.layers.get(*id), Some(LayerShape::Shape { .. }))
                && !pad.padstack.thermal.contains_key(*id)
        });
    if elsewhere && out.len() > before {
        note(
            notes,
            "target.intent_flattened",
            &format!("{path}/padstack/thermal"),
            "This pad says how zones join it on some of its copper layers only. KiCad has one \
             way per pad, so it is used on the other layers too. Check how the pad joins there",
        );
    }
    out
}

/// Writes every pad of one placed footprint, then the mask openings drawn for them.
pub(super) fn write_pads(
    layers: &Layers,
    component: &Component,
    pads: &BTreeMap<String, Pad>,
    (growth, meter): (&mut Growth, &mut WorkMeter),
    output: &mut String,
    notes: &mut Vec<Note>,
    // The path of the board, and the ID of the part.
    (board_path, part): (&str, &str),
) -> Result<(), Refusal> {
    let board = layers.board;
    let placement = &component.placement;
    let flip = flip_for(component);
    // The footprint keeps a setting that its pads take from it, so one change there reaches them.
    let shared = Shared::of(
        board,
        pads.values().flat_map(|pad| &pad.padstack.margins),
        Inheritance::Footprint,
    );
    if let Some(margin) = shared.mask {
        output.push_str(&format!("(solder_mask_margin {})\n", num(margin)));
    }
    if let Some((margin, ratio)) = shared.paste {
        output.push_str(&format!("(solder_paste_margin {})\n", num(margin)));
        // A footprint without a ratio takes the board's.
        if ratio != layers.rule.paste.map_or(0.0, |(_, ratio)| ratio) {
            output.push_str(&format!("(solder_paste_margin_ratio {})\n", num(ratio)));
        }
    }
    let mut drawn = String::new();
    let mut locked = Vec::new();
    let grown = abutting::growth(board, component, pads, meter)?;
    for (id, pad) in super::in_order(pads) {
        let path = pad_path(board_path, &component.footprint, id);
        // One footprint may be placed many times, so its shapes are paid for each time.
        meter.spend(work(pad).saturating_add(layers.looked_at))?;
        growth.budget.check(
            "max_output_bytes",
            growth.budget.max_output_bytes,
            output.len().saturating_add(drawn.len()) as u64,
        )?;
        growth.report(notes)?;
        let parts = match build(layers, pad, flip) {
            Ok(parts) => parts,
            Err(reason) => {
                note(notes, "target.feature_dropped", &path, reason);
                continue;
            }
        };
        let net = component.pad_nets.get(id);
        let net_name = match net {
            Some(NetRef::Net { id }) => board
                .nets
                .get(id)
                .map(|net| format!(" (net {})", quoted(&net.net_name))),
            Some(NetRef::Unconnected) => None,
            _ => {
                super::unknown_net(notes, pad_net_path(board_path, part, id));
                None
            }
        }
        .unwrap_or_default();
        if pad.drills.is_empty() {
            surface_notes(layers, pad, &parts, notes, &path);
        }
        let more = grown.get(id.as_str()).copied().unwrap_or(0.0);
        if more > 0.0 {
            note(
                notes,
                "target.intent_flattened",
                &format!("{path}/padstack/layers"),
                "This pad barely touches another pad of its net, so it is a few millionths of a \
                 millimeter larger in the new file to stay connected",
            );
        }
        let away = layers
            .fills
            .keep_away(layers.stack, component, (id.as_str(), pad), flip);
        if away {
            note(
                notes,
                "target.intent_flattened",
                &format!("{path}/zone_connection"),
                "The saved copper of a zone on this pad's net does not touch the pad, so the \
                 pad is set to join no zone in the new file. A new fill will not connect it",
            );
        }
        let joined = if away { " (zone_connect 0)" } else { "" };
        let zones = zone_tokens(layers, pad, away, notes, &path);
        let angles = layers.angles.get(part, id);
        for (i, built) in parts.iter().enumerate() {
            let opening = openings((layers, shared), pad, flip, built, notes, &path);
            let unused = if built.bare && built.kind == "thru_hole" {
                NO_RINGS.to_string()
            } else if built.rings {
                let places = layers.places(pad, flip);
                let field = format!("{path}/padstack/layers");
                let out = (&mut growth.held, &mut *notes);
                unused_layers::tokens(&places, &layers.joins, net, out, &field)
            } else {
                String::new()
            };
            drawn.push_str(&opening.drawn);
            let at = flip.apply(add(pad.position, turned(built.origin, pad.rotation)));
            if let Some(bored) = &built.bored {
                let on_board = add(placement.position, turned(at, placement.rotation));
                growth.sizes.bored(on_board, bored);
            }
            output.push_str(&format!(
                "(pad {} {} {} (size {} {}) (layers {}{}){unused}{}{} (at {} {})",
                quoted(pad.number.as_deref().unwrap_or_default()),
                built.kind,
                built.copper.name,
                num(built.copper.width + more),
                num(built.copper.height + more),
                built.layers,
                opening.layers,
                built.drill,
                built.copper.extra,
                place(at),
                num(one_turn(
                    placement.rotation,
                    flip.sign() * one_turn(pad.rotation, built.turn)
                )),
            ));
            if pad.locked == Some(true) {
                output.push_str(" (locked yes)");
            }
            output.push_str(&opening.margins);
            output.push_str(&net_name);
            output.push_str(joined);
            output.push_str(&zones);
            if let Some(Some(angle)) = angles.get(i) {
                output.push_str(&format!(" (thermal_bridge_angle {angle})"));
            }
            output.push_str(&built.stack);
            output.push_str(")\n");
        }
        if pad.locked == Some(true) {
            locked.push(format!("{path}/locked"));
        }
        let numbered = pad.number.as_ref().is_some_and(|n| !n.is_empty());
        if pad.number.is_none() {
            dropped(notes, &format!("{path}/number"));
        } else if numbered && parts.iter().any(|built| built.kind == "np_thru_hole") {
            note(
                notes,
                "target.feature_dropped",
                &format!("{path}/number"),
                "KiCad drops the number of an unplated pad when it saves the file",
            );
        }
        if parts.iter().any(|built| length(built.origin) > SAME) {
            note(
                notes,
                "target.intent_flattened",
                &format!("{path}/position"),
                "The pad's center point moves to its hole or into its copper. The copper keeps \
                 its shape and place",
            );
        }
        for (layer, size) in parts.iter().flat_map(|built| &built.approximated) {
            note(
                notes,
                "geometry.approximated",
                &object_path(&path, "padstack/layers", layer),
                &format!(
                    "KiCad cannot take this copper shape, so the pad gets a smaller round \
                     piece, {} mm across, inside the old shape. Check the pad there",
                    num(*size)
                ),
            );
        }
        if parts.iter().any(|built| built.listed) {
            note(
                notes,
                "target.intent_flattened",
                &format!("{path}/padstack/layers"),
                "For an unplated pad, KiCad joins copper only on its front layer. Its copper on \
                 other layers is not checked for connections",
            );
        }
        if parts.iter().any(|built| built.half.is_some()) {
            note(
                notes,
                "target.intent_flattened",
                &format!("{path}/padstack/layers"),
                "This unplated pad's back ring is a pad of its own in the new file. KiCad lists \
                 an open connection between the two, which the hole does not join",
            );
        }
        if parts.iter().any(|built| built.unknown_copper) {
            note(
                notes,
                "target.feature_dropped",
                &format!("{path}/padstack/layers"),
                "We do not know the copper around this hole on some layers, so those layers \
                 have none. Check the pad there",
            );
        }
    }
    if !locked.is_empty() {
        let message = "KiCad reads the lock of a pad and drops it when it saves the file";
        let mut lost = Note::new("target.feature_dropped", Stage::Encode, message);
        lost.count = locked.len() as u64;
        lost.field_paths = locked;
        notes.push(lost);
    }
    output.push_str(&drawn);
    Ok(())
}

/// Notes what becomes of the copper of a pad without a hole on more than one layer.
fn surface_notes(layers: &Layers, pad: &Pad, parts: &[Built], notes: &mut Vec<Note>, path: &str) {
    if parts.len() > 1 {
        note(
            notes,
            "target.intent_flattened",
            &format!("{path}/padstack/layers"),
            "The pad has copper on both faces and no hole, so it becomes two KiCad pads with the same number and net",
        );
    }
    if parts.iter().any(|built| built.layers == ALL_COPPER) {
        return;
    }
    for id in layers.copper(Side::Internal) {
        if matches!(pad.padstack.layers.get(*id), Some(LayerShape::Shape { .. })) {
            note(
                notes,
                "target.feature_dropped",
                &object_path(path, "padstack/layers", id),
                "A pad without a hole can sit only on an outer layer in KiCad, so its copper on \
                 this inner layer is missing",
            );
        }
    }
}

/// The work of writing one pad, by the number of corners and contours in its shapes.
fn work(pad: &Pad) -> u64 {
    let shape = |s: &LayerShape| match parts(s) {
        Some((Shape::Polygon { points }, ..)) => points.len(),
        Some((Shape::Custom { operations }, ..)) => {
            // Shapes of two layers are compared whole, with holes that are never written.
            let contours = operations
                .iter()
                .flat_map(|o| std::iter::once(&o.region.outer).chain(&o.region.holes));
            let pieces: usize = contours.map(Vec::len).sum();
            pieces.saturating_mul(operations.len().clamp(1, SEARCHED))
        }
        _ => 1,
    };
    let total = pad.padstack.layers.values().map(shape);
    let settings = pad.padstack.tenting.len() + pad.padstack.margins.len();
    total.fold(1 + settings as u64, |sum: u64, n| {
        sum.saturating_add(n as u64)
    })
}

/// Writes the holes that belong to no footprint, each as an unplated pad KiCad drills. A KiCad
/// hole needs a footprint around it; its name is ours and its reference stays empty.
pub(super) fn write_board_drills(
    layers: &Layers,
    growth: &mut Growth,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    let board = layers.board;
    for (i, drill) in board.drills.iter().enumerate() {
        growth.check(output, notes)?;
        let path = format!("{path}/drills/{i}");
        let bore = match bore(board, drill) {
            Ok(bore) if drill.plating == Plating::Unplated => bore,
            Ok(_) => {
                note(
                    notes,
                    "target.feature_dropped",
                    &path,
                    "A plated hole that has no pad is missing from the new file. Add it as a \
                     pad in KiCad",
                );
                continue;
            }
            Err(reason) => {
                note(notes, "target.feature_dropped", &path, reason);
                continue;
            }
        };
        growth.sizes.bored(drill.offset, &bore.bored(None));
        let (copper, turn) = bare_hole(&bore);
        output.push_str(&format!(
            "(footprint \"neutral:board_drill\" (layer \"F.Cu\") (at {})\n(property \"Reference\" \"\")\n(attr {})\n(pad \"\" np_thru_hole {} (size {} {}) (layers \"*.Cu\"{}){}{} (at 0 0 {}))\n)\n",
            place(drill.offset),
            super::fit::NOT_A_PART.join(" "),
            copper.name,
            num(copper.width),
            num(copper.height),
            all_masks(layers),
            bore.token(turn, Point::default()),
            // The margin of the board must not reach a pad that states none.
            if layers.mask_margin != 0.0 && !all_masks(layers).is_empty() {
                " (solder_mask_margin 0)"
            } else {
                ""
            },
            num(turn),
        ));
        note(
            notes,
            "target.intent_flattened",
            &path,
            "This separate hole becomes an added part with one unplated pad and no label. Do \
             not count it as a real part",
        );
        if drill.size_meaning.is_some() {
            dropped(notes, &format!("{path}/size_meaning"));
        }
    }
    Ok(())
}

/// The layer table entries of the mask and paste layers the board has.
pub(super) fn mask_table(board: &Board) -> String {
    [
        (LayerKind::SolderMask, Side::Top, 1, "F.Mask"),
        (LayerKind::SolderMask, Side::Bottom, 3, "B.Mask"),
        (LayerKind::Paste, Side::Top, 13, "F.Paste"),
        (LayerKind::Paste, Side::Bottom, 15, "B.Paste"),
    ]
    .into_iter()
    .filter(|(kind, side, ..)| has_layer(board, *kind, *side))
    .map(|(_, _, number, name)| format!("({number} \"{name}\" user) "))
    .collect()
}

fn has_layer(board: &Board, kind: LayerKind, side: Side) -> bool {
    board
        .layers
        .values()
        .any(|l| l.kind == kind && l.side == side)
}

fn all_masks(layers: &Layers) -> &'static str {
    let has = |side| !layers.mask(side).is_empty();
    match (has(Side::Top), has(Side::Bottom)) {
        (true, true) => " \"*.Mask\"",
        (true, false) => " \"F.Mask\"",
        (false, true) => " \"B.Mask\"",
        (false, false) => "",
    }
}

fn note(notes: &mut Vec<Note>, code: &str, path: &str, message: &str) {
    notes.push(Note::new(code, Stage::Encode, message).with_path(path));
}

// ----- numbers and frames -----

/// The sum of two angles within one turn. It keeps its sign, so -90 stays -90, and 450 becomes 90.
/// We bring each angle into one turn first, which is exact, so finite angles have a finite sum.
pub(super) fn one_turn(a: f64, b: f64) -> f64 {
    (a % 360.0 + b % 360.0) % 360.0
}

/// A computed number without rounding noise: a millionth of a micrometer, and no negative zero.
pub(super) fn num(value: f64) -> f64 {
    let rounded = (value * 1e9).round() / 1e9;
    if rounded == 0.0 {
        0.0
    } else if rounded.is_finite() {
        rounded
    } else {
        value
    }
}

fn place(p: Point) -> String {
    point(Point::new(num(p.x), num(p.y)))
}

fn add(a: Point, b: Point) -> Point {
    Point::new(a.x + b.x, a.y + b.y)
}

fn sub(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

fn length(p: Point) -> f64 {
    p.x.hypot(p.y)
}

/// How many quarter turns an angle is, when it is a whole number of them.
fn quarters(degrees: f64) -> Option<u8> {
    let turn = degrees.rem_euclid(360.0);
    [(0.0, 0), (90.0, 1), (180.0, 2), (270.0, 3), (360.0, 0)]
        .into_iter()
        .find(|(angle, _)| (turn - angle).abs() <= SAME)
        .map(|(_, n)| n)
}

fn quarter_turned(p: Point, quarters: u8) -> Point {
    match quarters {
        1 => Point::new(-p.y, p.x),
        2 => Point::new(-p.x, -p.y),
        3 => Point::new(p.y, -p.x),
        _ => p,
    }
}

fn turned(p: Point, degrees: f64) -> Point {
    if let Some(n) = quarters(degrees) {
        return quarter_turned(p, n);
    }
    let (s, c) = (degrees % 360.0).to_radians().sin_cos();
    Point::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

/// How a placement reflects the footprint before turning it: KiCad stores the reflected numbers.
#[derive(Clone, Copy)]
struct Flip {
    mirror: bool,
    bottom: bool,
}

fn flip_for(component: &Component) -> Flip {
    Flip {
        mirror: component.placement.mirror == Some(true),
        bottom: component.placement.side == Side::Bottom,
    }
}

impl Flip {
    fn apply(self, p: Point) -> Point {
        Point::new(
            if self.mirror { -p.x } else { p.x },
            if self.bottom { -p.y } else { p.y },
        )
    }

    /// The sign an angle takes when the footprint is reflected.
    fn sign(self) -> f64 {
        if self.mirror == self.bottom {
            1.0
        } else {
            -1.0
        }
    }

    /// The board side a footprint-local side ends up on.
    fn front(self, local: Side) -> bool {
        (local == Side::Top) != self.bottom
    }
}

// ----- holes -----

struct Bore {
    /// The size along the hole's own x axis, then across it.
    long: f64,
    wide: f64,
    slot: bool,
    rotation: f64,
}

impl Bore {
    /// The size of the hole along the x and y axes of a pad turned by `turn`.
    fn sides(&self, turn: f64) -> (f64, f64) {
        let upright = quarters(one_turn(self.rotation, -turn)).is_some_and(|n| n % 2 == 1);
        if self.slot && upright {
            (self.wide, self.long)
        } else {
            (self.long, self.wide)
        }
    }

    /// The hole as KiCad's board minimums see it, with the narrowest copper around it.
    fn bored(&self, ring: Option<f64>) -> Bored {
        Bored {
            size: self.long.min(self.wide),
            round: !self.slot,
            ring,
        }
    }

    /// The narrowest copper around the hole in a pad of these shapes turned by `turn`. Only when
    /// all have straight or round sides around their middle, and the hole is in that middle.
    fn ring<'c>(&self, copper: impl Iterator<Item = &'c Copper>, turn: f64) -> Option<f64> {
        let (x, y) = self.sides(turn);
        copper
            .map(|c| {
                let simple =
                    !c.chamfered && matches!(c.name, "circle" | "oval" | "rect" | "roundrect");
                simple.then(|| ring(c.width, x).min(ring(c.height, y)))
            })
            .reduce(|a, b| Some(a?.min(b?)))
            .flatten()
    }

    /// The `drill` token in a pad turned by `turn`, with the copper `offset` off the hole. The
    /// caller keeps a slot on an axis of the pad.
    fn token(&self, turn: f64, offset: Point) -> String {
        let (x, y) = self.sides(turn);
        let size = if self.slot {
            format!("oval {} {}", num(x), num(y))
        } else {
            format!("{}", num(x))
        };
        if length(offset) <= SAME {
            format!(" (drill {size})")
        } else {
            format!(" (drill {size} (offset {}))", place(offset))
        }
    }
}

fn bore(board: &Board, drill: &Drill) -> Result<Bore, &'static str> {
    if drill.backdrill.is_some() {
        return Err(
            "We cannot write a back-drilled hole to KiCad yet, so it is left out. Tell the board \
         maker about it",
        );
    }
    let through = match &drill.span {
        DrillSpan::Through => true,
        DrillSpan::Layers { start, end } => {
            let side = |id: &String| {
                board
                    .layers
                    .get(id)
                    .filter(|l| l.kind == LayerKind::Copper)
                    .map(|l| l.side)
            };
            matches!(
                (side(start), side(end)),
                (Some(Side::Top), Some(Side::Bottom)) | (Some(Side::Bottom), Some(Side::Top))
            )
        }
        _ => false,
    };
    if !through {
        return Err("Only holes through the whole board can be written here, so this hole is left out. Tell \
         the board maker about it");
    }
    match &drill.profile {
        DrillProfile::Round { diameter } => Ok(Bore {
            long: *diameter,
            wide: *diameter,
            slot: false,
            rotation: 0.0,
        }),
        DrillProfile::Slot {
            width,
            length,
            rotation,
        } => Ok(Bore {
            long: *length,
            wide: *width,
            slot: true,
            rotation: *rotation,
        }),
        DrillProfile::Square { .. } => Err(
            "This hole is square, and KiCad has only round holes and slots, so it is left out with any copper around it",
        ),
        DrillProfile::Custom { .. } => Err(
            "This hole has an outline of its own, and KiCad has only round holes and slots, so it is left out with any copper around it",
        ),
    }
}

/// Whether this copper is a circle or an oval about the hole's middle and no wider than the
/// hole, so that drilling leaves nothing of it.
fn within_hole(shape: &LayerShape, hole: Point, bore: &Bore) -> bool {
    let Some((shape, offset, _)) = parts(shape) else {
        return true;
    };
    let across = match shape {
        Shape::Circle { diameter } => *diameter,
        Shape::Oval { width, height } => width.max(*height),
        _ => return false,
    };
    length(sub(offset, hole)) <= SAME && across <= bore.wide + SAME
}

/// An unplated hole without copper: KiCad gives such a pad the size of its hole.
fn bare_hole(bore: &Bore) -> (Copper, f64) {
    let copper = Copper {
        name: if bore.slot { "oval" } else { "circle" },
        width: bore.long,
        height: bore.wide,
        extra: String::new(),
        chamfered: false,
    };
    (copper, bore.rotation)
}

// ----- pad copper -----

/// A pad shape as KiCad writes it.
#[derive(Clone, PartialEq)]
struct Copper {
    name: &'static str,
    width: f64,
    height: f64,
    extra: String,
    chamfered: bool,
}

struct Built<'a> {
    kind: &'static str,
    copper: Copper,
    /// Quoted copper layer names.
    layers: Cow<'static, str>,
    drill: String,
    bored: Option<Bored>,
    /// The `padstack` token when layers differ.
    stack: String,
    /// The KiCad pad position and turn in the neutral pad's own frame.
    origin: Point,
    turn: f64,
    /// The footprint-local side of a pad without a hole, and its copper there.
    face: Side,
    own: Option<&'a LayerShape>,
    /// Whether the pad is a plated hole with rings on both faces, and maybe not in between.
    rings: bool,
    /// Whether the pad is a hole without copper, and whether some copper layer is not described.
    bare: bool,
    unknown_copper: bool,
    /// The layers that get a simpler shape than the document draws, with its size across.
    approximated: Vec<(&'a String, f64)>,
    /// Whether the pad is an unplated one that names two or more of its copper layers one by
    /// one, because others have no copper.
    listed: bool,
    /// For one of the two pads that stand for an unplated pad with a ring on the back, its
    /// footprint-local side: it writes the mask and paste of that side only.
    half: Option<Side>,
}

/// The tokens that keep KiCad from drawing a ring on any layer.
const NO_RINGS: &str = " (remove_unused_layers yes) (keep_end_layers no) (zone_layer_connections)";

fn parts(shape: &LayerShape) -> Option<(&Shape, Point, f64)> {
    match shape {
        LayerShape::Shape {
            shape,
            offset,
            rotation,
        } => Some((shape, *offset, *rotation)),
        LayerShape::NoCopper => None,
    }
}

/// The KiCad pads that one pad becomes: one, or one for each face when it has copper on both and
/// no hole.
fn build<'a>(layers: &Layers, pad: &'a Pad, flip: Flip) -> Result<Vec<Built<'a>>, &'static str> {
    let bore = match pad.drills.as_slice() {
        [] => None,
        [drill] => Some((drill, bore(layers.board, drill)?)),
        _ => return Err("A KiCad pad has one hole"),
    };
    // Copper by footprint-local side. A copper layer without a side is on a side that is not
    // known, so its copper is never written on the others.
    let on = |side: Side| {
        layers
            .copper(side)
            .iter()
            .map(|id| pad.padstack.layers.get(*id))
            .collect::<Vec<_>>()
    };
    let (top, inner, bottom) = (on(Side::Top), on(Side::Internal), on(Side::Bottom));
    let physical = || top.iter().chain(&inner).chain(&bottom);
    let copper: Vec<&LayerShape> = physical()
        .filter_map(|s| *s)
        .filter(|s| parts(s).is_some())
        .collect();
    if on(Side::None).iter().flatten().any(|s| parts(s).is_some()) {
        return Err("This pad has copper on a layer that may be on either side, so the pad is missing from \
         the new file");
    }
    let Some((drill, bore)) = bore else {
        if copper.is_empty() {
            return Err("The pad has no copper and no hole");
        }
        let mut faces = Vec::new();
        for (face, shapes) in [(Side::Top, &top), (Side::Bottom, &bottom)] {
            let mut drawn = shapes
                .iter()
                .copied()
                .flatten()
                .filter(|s| parts(s).is_some());
            match (drawn.next(), drawn.next()) {
                (Some(only), None) => faces.push(surface_pad(only, face, flip)?),
                (None, _) => {}
                _ => return Err(
                    "A pad without a hole can have only one shape on each side in KiCad, so this \
                 pad is left out or changed",
                ),
            }
        }
        if faces.is_empty() {
            return Err("Inner copper of a pad without a hole is missing from the new file");
        }
        if layers.one_on_all_copper(pad) {
            faces.truncate(1);
            for whole in &mut faces {
                whole.layers = ALL_COPPER.into();
            }
        }
        return Ok(faces);
    };
    let kind = match drill.plating {
        Plating::Plated => "thru_hole",
        Plating::Unplated => "np_thru_hole",
        Plating::Unknown => {
            return Err("We do not know whether this hole is plated, so this is left out")
        }
    };
    if copper.is_empty() {
        let (copper, turn) = bare_hole(&bore);
        return Ok(vec![Built {
            kind,
            copper,
            layers: ALL_COPPER.into(),
            drill: bore.token(turn, Point::default()),
            bored: Some(bore.bored(None)),
            stack: String::new(),
            origin: drill.offset,
            turn,
            face: Side::Top,
            own: None,
            rings: false,
            bare: true,
            unknown_copper: physical().any(|s| s.is_none()),
            approximated: Vec::new(),
            listed: false,
            half: None,
        }]);
    }
    // A plated pad may lack copper only on inner layers. An unplated one may lack it on any layer
    // when the document says what every layer has.
    let ringed = |s: &&Option<&LayerShape>| s.is_some_and(|s| parts(s).is_some());
    let missing = physical().filter(|s| !ringed(s)).count();
    let removed = inner
        .iter()
        .flatten()
        .filter(|s| parts(s).is_none())
        .count();
    let outer_only = drill.plating == Plating::Unplated
        && !inner.is_empty()
        && inner.iter().filter(ringed).count() == 0
        && [&top, &bottom]
            .iter()
            .all(|face| !face.is_empty() && face.iter().filter(ringed).count() == face.len());
    let some_layers = drill.plating == Plating::Unplated
        && !outer_only
        && missing > 0
        && physical().all(|s| s.is_some());
    if !outer_only
        && !some_layers
        && (missing != removed || (missing > 0 && drill.plating != Plating::Plated))
    {
        return Err("KiCad needs a known shape for this drilled pad on every copper layer. The pad does not \
         give that, so it is missing from the new file");
    }
    // KiCad's own shape is the one on the front copper of the board, whatever side the part is on.
    let members = |side: Side| -> Vec<Member<'a>> {
        // The ID as the pad has it, which lives as long as the pad does.
        let drawn = |id: &&String| {
            let (id, shape) = pad.padstack.layers.get_key_value(*id)?;
            parts(shape).map(|_| (id, shape))
        };
        layers.copper(side).iter().filter_map(drawn).collect()
    };
    let (front, far) = if flip.bottom {
        (Side::Bottom, Side::Top)
    } else {
        (Side::Top, Side::Bottom)
    };
    let mut groups = [members(front), members(Side::Internal), members(far)];
    // KiCad writes `*.Cu` for an unplated pad on `F&B.Cu` when it saves the board, and then draws
    // the ring on the inner layers too. Where those have copper the ring would short it, so the
    // back gets a pad of its own without a hole. Copper inside the hole is drilled away: without
    // a ring past it there is nothing to keep off the inner layers.
    let past = |group: &[Member<'_>]| {
        group
            .first()
            .is_some_and(|&(_, shape)| !within_hole(shape, drill.offset, &bore))
    };
    let split = outer_only && layers.inner_copper() && (past(&groups[0]) || past(&groups[2]));
    let mut apart = None;
    if split {
        let ringed = past(&groups[2]);
        apart = std::mem::take(&mut groups[2])
            .first()
            .filter(|_| ringed)
            .map(|&(_, shape)| shape);
    }
    // The front-local side of each pad of a split pair, which each write their own mask and paste.
    let halves = apart.map(|_| (front, far));
    // Of a split pair, this pad is the front ring alone. The inner layers have no copper, also
    // where the pad says nothing about them.
    let named = if split {
        Some(vec!["\"F.Cu\"".to_string()])
    } else if some_layers {
        Some(layers.named(pad, flip, &groups)?)
    } else {
        None
    };
    let hole = Holed {
        at: drill.offset,
        bore: &bore,
        flip,
    };
    let Stacked {
        copper,
        others: [middle, back],
        center,
        turn,
        approximated,
    } = hole.stacked(&groups)?;
    let origin = drill.offset;
    let mut stack = String::new();
    let mut others = Vec::new();
    if middle != copper || back != copper {
        stack.push_str(" (padstack (mode front_inner_back)");
        for (name, e) in ["Inner", "B.Cu"].into_iter().zip([&middle, &back]) {
            stack.push_str(&format!(
                " (layer \"{name}\" (shape {}) (size {} {}){})",
                e.name,
                num(e.width),
                num(e.height),
                e.extra
            ));
        }
        stack.push(')');
        others = vec![middle, back];
    }
    let moved = flip.apply(turned(sub(center, origin), -turn));
    let measured = drill.plating == Plating::Plated && length(moved) <= SAME;
    let ring = measured
        .then(|| bore.ring(std::iter::once(&copper).chain(&others), turn))
        .flatten();
    let both_faces = [&top, &bottom]
        .iter()
        .all(|face| !face.is_empty() && face.iter().filter(ringed).count() == face.len());
    let mut built = vec![Built {
        kind,
        copper,
        listed: named.as_ref().is_some_and(|names| names.len() > 1),
        layers: match named {
            Some(names) => names.join(" ").into(),
            None if outer_only || (both_faces && names_outer_copper(pad)) => OUTER_COPPER.into(),
            None => ALL_COPPER.into(),
        },
        drill: bore.token(turn, moved),
        bored: Some(bore.bored(ring)),
        stack,
        origin,
        turn,
        face: Side::Top,
        own: None,
        rings: drill.plating == Plating::Plated,
        bare: false,
        unknown_copper: outer_only && inner.iter().any(Option::is_none),
        approximated,
        half: halves.map(|(front, _)| front),
    }];
    if let Some(shape) = apart {
        let mut other = surface_pad(shape, far, flip)?;
        other.half = halves.map(|(_, back)| back);
        built.push(other);
    }
    Ok(built)
}

// ----- copper of a drilled pad -----

/// A layer with copper, by ID.
type Member<'a> = (&'a String, &'a LayerShape);

const NO_COPPER_AROUND: &str =
    "The copper of this pad does not surround its hole in a way KiCad can hold, so the pad is \
     missing from the new file";

/// The copper of a drilled pad as KiCad holds it.
struct Stacked<'a> {
    /// The front shape.
    copper: Copper,
    /// The inner and back shapes, about the same middle.
    others: [Copper; 2],
    /// The middle of the copper in the neutral pad's frame, and the KiCad pad's turn in it.
    center: Point,
    turn: f64,
    approximated: Vec<(&'a String, f64)>,
}

struct Holed<'b> {
    /// The middle of the hole in the neutral pad's frame.
    at: Point,
    bore: &'b Bore,
    flip: Flip,
}

impl Holed<'_> {
    /// The front, inner, and back copper of the board in KiCad's forms: exact where KiCad has a
    /// form for it, else round copper about the hole that lies within it. A layer group without
    /// copper takes the front shape; KiCad draws no ring there.
    fn stacked<'a>(&self, groups: &[Vec<Member<'a>>; 3]) -> Result<Stacked<'a>, &'static str> {
        let [front, inner, back] = groups;
        let main = [front, back, inner]
            .into_iter()
            .find(|g| !g.is_empty())
            .ok_or("The pad has no copper")?;
        // One shape for the layers of a group, when they all have the same.
        let same = |group: &[Member<'a>]| {
            let &(_, first) = group.first()?;
            group.iter().all(|(_, s)| *s == first).then_some(first)
        };
        let mut approximated = Vec::new();
        let exact = same(main).and_then(|shape| Some((shape, self.alone(shape)?)));
        let (main_shape, (copper, center, turn), simpler) = match exact {
            Some((shape, placed)) => (shape.clone(), placed, false),
            None => {
                let shape = self.inscribed(main)?;
                let placed = self.alone(&shape).ok_or(NO_COPPER_AROUND)?;
                (shape, placed, true)
            }
        };
        if simpler {
            note_simpler(&mut approximated, main, &main_shape);
        }
        let mut others = [copper.clone(), copper.clone()];
        for (group, other) in [inner, back].into_iter().zip(&mut others) {
            if group.is_empty() || std::ptr::eq(group, main) {
                continue;
            }
            let exact = same(group).and_then(|shape| {
                if *shape == main_shape {
                    Some(copper.clone())
                } else {
                    self.beside(shape, turn, center)
                }
            });
            *other = match exact {
                Some(exact) => exact,
                None => {
                    let shape = self.inscribed(group)?;
                    let beside = self.beside(&shape, turn, center).ok_or(
                        "The copper of one layer does not reach the middle of the front copper, \
                         so the pad is left out",
                    )?;
                    note_simpler(&mut approximated, group, &shape);
                    beside
                }
            };
        }
        Ok(Stacked {
            copper,
            others,
            center,
            turn,
            approximated,
        })
    }

    /// The KiCad form of the shape that gives the pad its middle and its turn.
    fn alone(&self, layer: &LayerShape) -> Option<(Copper, Point, f64)> {
        let (shape, offset, rotation) = parts(layer)?;
        // A slot lies on an axis of its KiCad pad, so a turned slot gives the pad its angle.
        let bore = self.bore;
        let turn = if bore.slot && quarters(one_turn(bore.rotation, -rotation)).is_none() {
            bore.rotation
        } else {
            rotation
        };
        if let Some(copper) = plain(shape, one_turn(rotation, -turn), self.flip) {
            return Some((copper, offset, turn));
        }
        let hole = turned(sub(self.at, offset), -rotation);
        let (copper, anchor) = custom(shape, one_turn(rotation, -turn), self.flip, hole).ok()?;
        Some((copper, add(offset, turned(anchor, rotation)), turn))
    }

    /// The KiCad form of the shape of another layer of a pad whose copper has its middle at
    /// `center`. A shape about another point is drawn around an anchor at `center`.
    fn beside(&self, layer: &LayerShape, turn: f64, center: Point) -> Option<Copper> {
        let (shape, offset, rotation) = parts(layer)?;
        let angle = one_turn(rotation, -turn);
        if length(sub(offset, center)) <= SAME {
            if let Some(copper) = plain(shape, angle, self.flip) {
                return Some(copper);
            }
        }
        let wanted = turned(sub(center, offset), -rotation);
        let (copper, anchor) = custom(shape, angle, self.flip, wanted).ok()?;
        (length(sub(anchor, wanted)) <= SAME).then_some(copper)
    }

    /// The largest circle about the hole, or the largest oval along a slot, that lies within all
    /// these shapes. It is an error when none of them leaves a ring around the hole.
    fn inscribed(&self, group: &[Member]) -> Result<LayerShape, &'static str> {
        /// Points on the axis of a slot where we measure the room.
        const STEPS: u32 = 64;
        let bore = self.bore;
        let straight = if bore.slot {
            (bore.long - bore.wide).max(0.0)
        } else {
            0.0
        };
        let steps = if straight > 0.0 { STEPS } else { 0 };
        let mut radius = f64::INFINITY;
        for (_, layer) in group {
            let (shape, offset, rotation) = parts(layer).ok_or(NO_COPPER_AROUND)?;
            let around = Around::new(shape).ok_or(NO_COPPER_AROUND)?;
            for i in 0..=steps {
                let along = straight * (f64::from(i) / f64::from(steps.max(1)) - 0.5);
                let along = if steps == 0 { 0.0 } else { along };
                let at = add(self.at, turned(Point::new(along, 0.0), bore.rotation));
                let depth = around.depth(turned(sub(at, offset), -rotation));
                radius = radius.min(depth.ok_or(NO_COPPER_AROUND)?);
            }
        }
        // Between two points of the axis the edge is at most half a step nearer.
        radius -= straight / f64::from(STEPS) / 2.0;
        // Whole millionths of a millimeter, rounded down, so the copper stays inside.
        radius = (radius * 1e6).floor() / 1e6;
        if !(radius.is_finite() && radius > bore.wide / 2.0) {
            return Err(NO_COPPER_AROUND);
        }
        let shape = if straight > 0.0 {
            Shape::Oval {
                width: straight + radius * 2.0,
                height: radius * 2.0,
            }
        } else {
            Shape::Circle {
                diameter: radius * 2.0,
            }
        };
        Ok(LayerShape::Shape {
            shape,
            offset: self.at,
            rotation: if straight > 0.0 { bore.rotation } else { 0.0 },
        })
    }
}

/// Records the layers of `group` that get `written` in place of their own shape.
fn note_simpler<'a>(
    approximated: &mut Vec<(&'a String, f64)>,
    group: &[Member<'a>],
    written: &LayerShape,
) {
    let size = match parts(written) {
        Some((Shape::Circle { diameter }, ..)) => *diameter,
        Some((Shape::Oval { height, .. }, ..)) => *height,
        _ => return,
    };
    let changed = group.iter().filter(|(_, s)| *s != written);
    approximated.extend(changed.map(|(id, _)| (*id, size)));
}

/// The edges of one shape's copper, to measure how far a point lies inside it.
struct Around {
    /// The areas whose union is the copper: an outer contour and its holes, sampled and exact.
    areas: Vec<(Vec<Path>, Vec<Vec<Point>>)>,
}

impl Around {
    /// `None` for a shape we cannot measure: a difference, a fill rule, or curves other than
    /// lines and circular arcs.
    fn new(shape: &Shape) -> Option<Around> {
        let contours: Vec<Vec<Path>> = match shape {
            Shape::Custom { operations } => operations
                .iter()
                .map(|o| {
                    let union = o.op == ShapeOp::Union && o.region.fill_rule.is_none();
                    union.then(|| {
                        let outer = std::iter::once(&o.region.outer);
                        outer.chain(&o.region.holes).cloned().collect()
                    })
                })
                .collect::<Option<_>>()?,
            shape => outline(shape)?.into_iter().map(|path| vec![path]).collect(),
        };
        let measured =
            |used: &CurveUse| matches!(used.curve, Curve::Line { .. }) || circular(used).is_some();
        if !contours.iter().flatten().flatten().all(measured) {
            return None;
        }
        let areas = contours.into_iter().map(|paths| {
            let sampled = paths.iter().map(|p| sample_path(p, SAMPLES)).collect();
            (paths, sampled)
        });
        Some(Around {
            areas: areas.collect(),
        })
    }

    /// The distance from `p` to the edge of the copper around it. `None` outside the copper.
    fn depth(&self, p: Point) -> Option<f64> {
        let mut most: Option<f64> = None;
        for (paths, sampled) in &self.areas {
            let mut inside = sampled.iter().map(|points| point_in_polygon(p, points));
            if inside.next() != Some(true) || inside.any(|hole| hole) {
                continue;
            }
            let edges = paths.iter().flatten();
            let edge = edges
                .map(|used| distance(p, used))
                .try_fold(f64::INFINITY, |least, d| d.map(|d| least.min(d)))?;
            if edge.is_finite() {
                most = Some(most.map_or(edge, |m| m.max(edge)));
            }
        }
        most
    }
}

/// A pad without a hole on one footprint-local face. A custom shape sits at its copper. A KiCad part may hold a pad on the face it is not on: the pad's place,
/// turn, and shape are written the same way, and only its layers change.
fn surface_pad(only: &LayerShape, face: Side, flip: Flip) -> Result<Built<'_>, &'static str> {
    let Some((shape, offset, turn)) = parts(only) else {
        return Err("The pad has no copper");
    };
    let mut drill = String::new();
    let (copper, origin) = match plain(shape, 0.0, flip) {
        // A shape off the pad's position is KiCad's drill offset, which a pad without a hole has
        // too: the pad keeps its position, which the netlist states, and the copper is set off.
        Some(copper) => {
            if length(offset) > SAME {
                let moved = flip.apply(turned(offset, -turn));
                drill = format!(" (drill (offset {}))", place(moved));
            }
            (copper, Point::default())
        }
        None => {
            let center = turned(sub(Point::default(), offset), -turn);
            let (copper, anchor) = custom(shape, 0.0, flip, center)?;
            // The pad center itself, without rounding noise, when the copper covers it.
            let origin = if anchor == center {
                Point::default()
            } else {
                add(offset, turned(anchor, turn))
            };
            (copper, origin)
        }
    };
    Ok(Built {
        kind: "smd",
        copper,
        layers: if flip.front(face) {
            "\"F.Cu\"".into()
        } else {
            "\"B.Cu\"".into()
        },
        drill,
        bored: None,
        stack: String::new(),
        origin,
        turn,
        face,
        own: Some(only),
        rings: false,
        bare: false,
        unknown_copper: false,
        approximated: Vec::new(),
        listed: false,
        half: None,
    })
}

const CORNERS: [(Corner, f64, f64, &str); 4] = [
    (Corner::TopLeft, -1.0, 1.0, "top_left"),
    (Corner::TopRight, 1.0, 1.0, "top_right"),
    (Corner::BottomLeft, -1.0, -1.0, "bottom_left"),
    (Corner::BottomRight, 1.0, -1.0, "bottom_right"),
];

fn has_corner(corners: &Option<BTreeSet<Corner>>, corner: Corner) -> bool {
    corners.as_ref().is_none_or(|set| set.contains(&corner))
}

/// A shape KiCad has a name for, after `turn` degrees and the reflection. `None` when it has none.
fn plain(shape: &Shape, turn: f64, flip: Flip) -> Option<Copper> {
    if let Shape::Circle { diameter } = shape {
        return Some(Copper {
            name: "circle",
            width: *diameter,
            height: *diameter,
            extra: String::new(),
            chamfered: false,
        });
    }
    let turn = quarters(turn)?;
    let mut chamfered = false;
    let (name, width, height, extra) = match shape {
        Shape::Oval { width, height } => ("oval", *width, *height, String::new()),
        Shape::Rectangle { width, height } => ("rect", *width, *height, String::new()),
        Shape::RoundedRectangle {
            width,
            height,
            corner_radius,
            corner_radius_ratio,
            corners,
        } => {
            let round = CORNERS.iter().filter(|c| has_corner(corners, c.0)).count();
            if round == 0 {
                ("rect", *width, *height, String::new())
            } else {
                let ratio = corner_radius_ratio
                    .or_else(|| corner_radius.map(|r| r / width.min(*height)))?;
                // KiCad rounds all four corners or cuts some; it has no square ones among them.
                if round != 4 {
                    return None;
                }
                let extra = format!(" (roundrect_rratio {})", num(ratio));
                ("roundrect", *width, *height, extra)
            }
        }
        Shape::ChamferedRectangle {
            width,
            height,
            chamfer,
            corners,
        } => {
            let cut: Vec<Point> = CORNERS
                .iter()
                .filter(|c| has_corner(corners, c.0))
                .map(|(_, x, y, _)| flip.apply(quarter_turned(Point::new(*x, *y), turn)))
                .collect();
            let ratio = chamfer / width.min(*height);
            if cut.is_empty() {
                ("rect", *width, *height, String::new())
            } else if ratio <= 0.5 {
                chamfered = true;
                let names: String = CORNERS
                    .iter()
                    .filter(|(_, x, y, _)| cut.contains(&Point::new(*x, *y)))
                    .map(|(.., name)| format!(" {name}"))
                    .collect();
                let extra = format!(
                    " (roundrect_rratio 0) (chamfer_ratio {}) (chamfer{names})",
                    num(ratio)
                );
                ("roundrect", *width, *height, extra)
            } else {
                return None;
            }
        }
        Shape::Trapezoid {
            width,
            top_width,
            height,
        } => {
            // KiCad's size is the mean width. A positive second delta widens the bottom edge, a
            // positive first one the left edge.
            let delta = (width - top_width) / 2.0;
            let (x, y) = match turn {
                1 => (-delta, 0.0),
                2 => (0.0, -delta),
                3 => (delta, 0.0),
                _ => (0.0, delta),
            };
            let extra = format!(
                " (rect_delta {} {})",
                num(if flip.mirror { -x } else { x }),
                num(if flip.bottom { -y } else { y })
            );
            // Each half is exact, and the sum of two halves never overflows.
            ("trapezoid", width / 2.0 + top_width / 2.0, *height, extra)
        }
        _ => return None,
    };
    let (width, height) = if turn % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    };
    Some(Copper {
        name,
        width,
        height,
        extra,
        chamfered,
    })
}

/// A shape drawn as polygons around an anchor. The anchor is copper too, so it lies inside the
/// shape: at `wanted` when there is room, else where the copper is widest. Returns the anchor in
/// the shape's frame.
fn custom(
    shape: &Shape,
    turn: f64,
    flip: Flip,
    wanted: Point,
) -> Result<(Copper, Point), &'static str> {
    const CURVES: &str =
        "This pad shape has holes, cuts, or curves that KiCad cannot draw, so it is missing \
         from the new file";
    let paths = outline(shape).ok_or(CURVES)?;
    let (anchor, room) = inside(&paths, wanted)
        .ok_or("This pad shape is too thin for KiCad, so it is missing from the new file")?;
    let mut extra = String::from(" (options (clearance outline) (anchor circle)) (primitives");
    // A contour that is the anchor's own circle is there already. As a primitive too, it would
    // be in the pad twice after a read, and once more after each further trip. A pad of nothing
    // else keeps it, so that its list of primitives is not empty.
    let more = paths.iter().any(|p| !is_circle(p, anchor, room / 2.0));
    for path in &paths {
        if more && is_circle(path, anchor, room / 2.0) {
            continue;
        }
        let points = corners(path, |p| flip.apply(turned(sub(p, anchor), turn))).ok_or(CURVES)?;
        extra.push_str(&format!(" (gr_poly {points} (width 0) (fill yes))"));
    }
    extra.push(')');
    // Half the free radius keeps the anchor inside the copper with room to spare. Whole
    // nanometers, so that the size found again from the rounded points is the same.
    let room = (room * 1e6).round() / 1e6;
    let copper = Copper {
        name: "custom",
        width: room,
        height: room,
        extra,
        chamfered: false,
    };
    Ok((copper, anchor))
}

// ----- outlines -----

enum Cut {
    Round(f64),
    Straight(f64),
}

/// The closed contours whose union is the shape, in its own frame.
fn outline(shape: &Shape) -> Option<Vec<Path>> {
    let line = |a: Point, b: Point| CurveUse::new(Curve::Line { start: a, end: b });
    let polygon = |points: &[Point]| -> Path {
        let ends = points.iter().cycle().skip(1);
        points.iter().zip(ends).map(|(a, b)| line(*a, *b)).collect()
    };
    let one = |path: Path| Some(vec![path]);
    match shape {
        Shape::Circle { diameter } => one(vec![CurveUse::new(Curve::Circle {
            center: Point::default(),
            radius: diameter / 2.0,
        })]),
        Shape::Oval { width, height } => one(cut_rectangle(*width, *height, |_| {
            Cut::Round(width.min(*height) / 2.0)
        })?),
        Shape::Rectangle { width, height } => {
            one(cut_rectangle(*width, *height, |_| Cut::Straight(0.0))?)
        }
        Shape::RoundedRectangle {
            width,
            height,
            corner_radius,
            corner_radius_ratio,
            corners,
        } => {
            let side = width.min(*height);
            let radius = corner_radius_ratio.map(|r| r * side).or(*corner_radius)?;
            one(cut_rectangle(*width, *height, |c| {
                Cut::Round(if has_corner(corners, c) { radius } else { 0.0 })
            })?)
        }
        Shape::ChamferedRectangle {
            width,
            height,
            chamfer,
            corners,
        } => one(cut_rectangle(*width, *height, |c| {
            Cut::Straight(if has_corner(corners, c) {
                *chamfer
            } else {
                0.0
            })
        })?),
        Shape::Trapezoid {
            width,
            top_width,
            height,
        } => {
            let (b, t, h) = (width / 2.0, top_width / 2.0, height / 2.0);
            one(polygon(&[
                Point::new(-b, -h),
                Point::new(b, -h),
                Point::new(t, h),
                Point::new(-t, h),
            ]))
        }
        Shape::Polygon { points } => one(polygon(points)),
        Shape::Custom { operations } => operations
            .iter()
            .map(|o| {
                let whole = o.op == ShapeOp::Union
                    && o.region.holes.is_empty()
                    && o.region.fill_rule.is_none();
                whole.then(|| o.region.outer.clone())
            })
            .collect(),
    }
}

/// A rectangle around the origin with its corners cut, counterclockwise. `None` when two cuts
/// overlap on an edge.
fn cut_rectangle(width: f64, height: f64, cut: impl Fn(Corner) -> Cut) -> Option<Path> {
    let size = |c: &Cut| match c {
        Cut::Round(r) | Cut::Straight(r) => *r,
    };
    let corners = [
        (Corner::BottomLeft, -1.0, -1.0, 180.0),
        (Corner::BottomRight, 1.0, -1.0, 270.0),
        (Corner::TopRight, 1.0, 1.0, 0.0),
        (Corner::TopLeft, -1.0, 1.0, 90.0),
    ]
    .map(|(c, x, y, angle)| (cut(c), x, y, angle));
    // The first edge runs along the bottom, the next one up the right side, and so on.
    let edges = [width, height, width, height];
    let next = corners.iter().cycle().skip(1);
    for ((a, b), edge) in corners.iter().zip(next).zip(edges) {
        if size(&a.0) + size(&b.0) > edge + SAME {
            return None;
        }
    }
    let line = |a: Point, b: Point| CurveUse::new(Curve::Line { start: a, end: b });
    let pieces = corners.each_ref().map(|(cut, x, y, angle)| {
        let d = size(cut);
        let at = Point::new(x * width / 2.0, y * height / 2.0);
        let (along_x, along_y) = (
            Point::new(at.x - x * d, at.y),
            Point::new(at.x, at.y - y * d),
        );
        // At the bottom left and top right corners we arrive along the vertical edge.
        let (from, to) = if x == y {
            (along_y, along_x)
        } else {
            (along_x, along_y)
        };
        let piece = match cut {
            _ if d <= SAME => None,
            Cut::Straight(_) => Some(line(from, to)),
            Cut::Round(radius) => Some(CurveUse::new(Curve::Arc {
                center: Point::new(at.x - x * d, at.y - y * d),
                radius: *radius,
                start_angle: *angle,
                sweep: 90.0,
            })),
        };
        (from, piece, to)
    });
    let mut path = Vec::new();
    let next = pieces.iter().cycle().skip(1);
    for ((_, piece, to), (from, ..)) in pieces.iter().zip(next) {
        path.extend(piece.clone());
        if length(sub(*from, *to)) > SAME {
            path.push(line(*to, *from));
        }
    }
    Some(path)
}

/// The center, radius, start angle, and signed sweep of a circular piece, after trimming.
fn circular(used: &CurveUse) -> Option<(Point, f64, f64, f64)> {
    let (a, b) = used.effective_interval()?;
    match &used.curve {
        Curve::Arc {
            center,
            radius,
            start_angle,
            sweep,
        } => Some((*center, *radius, start_angle + sweep * a, sweep * (b - a))),
        Curve::Circle { center, radius } => Some((*center, *radius, 360.0 * a, 360.0 * (b - a))),
        _ => None,
    }
}

/// Whether a closed contour is the circle of this radius about this point, to a nanometer.
fn is_circle(path: &[CurveUse], center: Point, radius: f64) -> bool {
    const UNIT: f64 = 1e-6;
    let mut around = 0.0;
    let on_it = path.iter().all(|used| {
        circular(used).is_some_and(|(c, r, _, sweep)| {
            around += sweep.abs();
            length(sub(c, center)) <= UNIT && (r - radius).abs() <= UNIT
        })
    });
    on_it && around >= 360.0 - UNIT
}

/// A closed contour as a KiCad `pts` list with every corner moved by `map`, which must not bend
/// anything. `None` for a curve KiCad's list cannot hold.
fn corners(path: &[CurveUse], map: impl Fn(Point) -> Point) -> Option<String> {
    // No test board shows an arc of more than half a turn, so we write two shorter ones.
    let halves = |used: &CurveUse| match circular(used) {
        Some((.., sweep)) if sweep.abs() > HALF_TURN => 2u32,
        _ => 1,
    };
    let pieces: u32 = path.iter().map(halves).sum();
    let mut out = String::from("(pts");
    let mut last: Option<Point> = None;
    for used in path {
        let (a, b) = used.effective_interval()?;
        let (a, b) = if used.reversed { (b, a) } else { (a, b) };
        let start = used.curve.point_at(a)?;
        if matches!(used.curve, Curve::Line { .. }) {
            // An arc before this line already ends here.
            if last.is_none_or(|p| length(sub(p, start)) > SAME) {
                out.push_str(&format!(" (xy {})", place(map(start))));
            }
            last = None;
            continue;
        }
        circular(used)?;
        // A list needs three entries, so a contour of one or two arcs gets shorter ones.
        let count = halves(used) * if pieces < 3 { 2 } else { 1 };
        for i in 0..count {
            let at = |k: f64| used.curve.point_at(a + (b - a) * k / f64::from(count));
            let i = f64::from(i);
            let end = at(i + 1.0)?;
            out.push_str(&format!(
                " (arc (start {}) (mid {}) (end {}))",
                place(map(at(i)?)),
                place(map(at(i + 0.5)?)),
                place(map(end))
            ));
            last = Some(end);
        }
    }
    out.push(')');
    Some(out)
}

/// The distance from a point to one piece of a contour.
fn distance(p: Point, used: &CurveUse) -> Option<f64> {
    let (from, to) = used.endpoints()?;
    let ends = p.distance(from).min(p.distance(to));
    if let Some((center, radius, start, sweep)) = circular(used) {
        let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
        let along = ((angle - start) * sweep.signum()).rem_euclid(360.0);
        return Some(if along <= sweep.abs() {
            (p.distance(center) - radius).abs()
        } else {
            ends
        });
    }
    let (d, q) = (sub(to, from), sub(p, from));
    let square = d.x * d.x + d.y * d.y;
    if square <= 0.0 {
        return Some(ends);
    }
    let t = ((q.x * d.x + q.y * d.y) / square).clamp(0.0, 1.0);
    Some(p.distance(Point::new(from.x + d.x * t, from.y + d.y * t)))
}

/// A point inside the copper and its distance to the edge of the contour around it.
fn inside(paths: &[Path], wanted: Point) -> Option<(Point, f64)> {
    let sampled: Vec<(&Path, Vec<Point>, f64)> = paths
        .iter()
        .map(|path| {
            // How far the sampled chords can lie off the arcs: 1 - cos(half a step), rounded up.
            let step = (360.0 / SAMPLES as f64 / 2.0).to_radians();
            let sag = path
                .iter()
                .filter_map(circular)
                .map(|(_, radius, ..)| radius * (1.0 - step.cos()) * 1.01)
                .fold(0.0, f64::max);
            (path, sample_path(path, SAMPLES), sag)
        })
        .collect();
    let room = |p: Point| {
        sampled
            .iter()
            .filter(|(_, points, _)| point_in_polygon(p, points))
            .filter_map(|(path, _, sag)| {
                let edge = path
                    .iter()
                    .map(|used| distance(p, used))
                    .try_fold(f64::INFINITY, |least, d| d.map(|d| least.min(d)))?;
                (edge.is_finite() && edge > ANCHOR_ROOM.max(*sag)).then_some(edge)
            })
            .fold(None, |best: Option<f64>, d| {
                Some(best.map_or(d, |b| b.max(d)))
            })
    };
    if let Some(edge) = room(wanted) {
        return Some((wanted, edge));
    }
    let mut best: Option<(Point, f64)> = None;
    for (_, points, _) in sampled.iter().take(SEARCHED) {
        let low = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let high = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        for i in 1..16u32 {
            let y = low + (high - low) * f64::from(i) / 16.0;
            let mut crossings: Vec<f64> = points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .filter(|(a, b)| (a.y > y) != (b.y > y))
                .map(|(a, b)| (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x)
                .collect();
            crossings.sort_by(f64::total_cmp);
            // Only the widest run of each line is measured, so the work stays in step with the
            // number of corners.
            let widest = crossings
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[left, right]| (left, right))
                .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
            let Some((left, right)) = widest else {
                continue;
            };
            let p = Point::new((left + right) / 2.0, y);
            if let Some(edge) = room(p) {
                if best.is_none_or(|(_, found)| edge > found) {
                    best = Some((p, edge));
                }
            }
        }
    }
    best
}

// ----- solder mask and paste -----

#[derive(Default)]
struct Openings {
    /// Mask and paste layer names for the pad, each with a space before it.
    layers: String,
    margins: String,
    /// Openings drawn beside the pad.
    drawn: String,
}

fn openings(
    (layers, shared): (&Layers, Shared),
    pad: &Pad,
    flip: Flip,
    built: &Built,
    notes: &mut Vec<Note>,
    path: &str,
) -> Openings {
    let mut out = Openings::default();
    let drilled = built.kind != "smd";
    let sides = match built.half {
        Some(side) => vec![side],
        None if drilled || built.layers == ALL_COPPER => vec![Side::Top, Side::Bottom],
        None => vec![built.face],
    };
    let mut open = Vec::new();
    let mut margins: Vec<(String, Option<f64>)> = Vec::new();
    let mut from_elsewhere = Vec::new();
    for side in sides {
        match mask_side(
            layers,
            pad,
            flip,
            side,
            built.bare && built.kind == "np_thru_hole",
            &mut out.drawn,
            notes,
            path,
        ) {
            Mask::Closed => {}
            Mask::Open => open.push(flip.front(side)),
            Mask::Margin(field, value, inherited) => {
                open.push(flip.front(side));
                margins.push((field, value));
                if let Some((from, path)) = inherited {
                    from_elsewhere.push((flip.front(side), from, path, value));
                }
            }
        }
    }
    out.layers
        .push_str(match (open.contains(&true), open.contains(&false)) {
            (true, true) => " \"*.Mask\"",
            (true, false) => " \"F.Mask\"",
            (false, true) => " \"B.Mask\"",
            (false, false) => "",
        });
    // One KiCad value serves both sides.
    let known: Vec<f64> = margins.iter().filter_map(|(_, m)| *m).collect();
    let common = known
        .first()
        .copied()
        .filter(|first| known.iter().all(|m| m == first));
    // What the pad gets when it states no margin.
    let unstated = shared.mask.map_or(layers.mask_margin, num);
    if let Some(margin) = common {
        let followed = from_elsewhere.len() == margins.len()
            && from_elsewhere.iter().all(|(_, from, _, value)| {
                *value == common
                    && follows(
                        *from,
                        &margin,
                        shared.mask.as_ref(),
                        layers.rule.mask.as_ref(),
                    )
            });
        if !followed {
            out.margins
                .push_str(&format!(" (solder_mask_margin {})", num(margin)));
            for (front, _, path, value) in from_elsewhere {
                if value == common {
                    inherited(notes, &path, INHERITED_MASK, front);
                }
            }
        }
    } else if unstated != 0.0 && !open.is_empty() {
        // A shared margin must not reach a pad that states none: this one keeps what KiCad gave it
        // without one.
        out.margins.push_str(" (solder_mask_margin 0)");
    }
    for (field, margin) in &margins {
        let message = match (margin, common) {
            (Some(_), Some(_)) => continue,
            (None, Some(_)) => {
                "A KiCad pad has one solder mask margin for both sides, so this side uses the \
                 other one. Check the opening"
            }
            (Some(_), None) => {
                "A KiCad pad has one solder mask margin for both sides, and the two of this pad \
                 differ, so neither is written: the mask opens just to the edge of the copper on \
                 both. Check the openings"
            }
            (None, None) => {
                "The original does not say how far the solder mask opens past the copper of \
                 this pad, so the mask opens just to the edge of the copper. Check the opening"
            }
        };
        note(notes, "target.feature_dropped", field, message);
    }
    if drilled || built.half.is_some() {
        holed_paste((layers, shared), pad, flip, built, &mut out, notes, path);
    } else {
        // A pad with copper on both faces has a KiCad pad for the settings of each.
        let has_copper = |side: Side| {
            layers
                .copper(side)
                .iter()
                .any(|id| matches!(pad.padstack.layers.get(*id), Some(LayerShape::Shape { .. })))
        };
        if !(has_copper(Side::Top) && has_copper(Side::Bottom)) {
            super::mask_settings::far_side(layers.board, pad, built.face, notes, path);
            for (id, side) in &layers.paste {
                let own = pad.padstack.margins.get(*id);
                let drawn = pad.padstack.layers.get(*id);
                if *side != built.face
                    && (own.is_some_and(|m| m.inherited_from.is_none())
                        || matches!(drawn, Some(LayerShape::Shape { .. })))
                {
                    note(
                        notes,
                        "target.feature_dropped",
                        &object_path(path, "padstack/layers", id),
                        "The pad has no copper on this side, so its paste there is not written",
                    );
                }
            }
        }
        paste((layers, shared), pad, flip, built, &mut out, notes, path);
    }
    out
}

enum Mask {
    Closed,
    Open,
    /// Open, with the field path of the margin, its value when it is known, and, for an inherited
    /// one, where it comes from and the path that says so.
    Margin(String, Option<f64>, Option<(Inheritance, String)>),
}

/// What the mask does over the pad on one footprint-local side. A drawn opening wins over a
/// margin, and a tented pad has neither.
#[allow(clippy::too_many_arguments)]
fn mask_side(
    layers: &Layers,
    pad: &Pad,
    flip: Flip,
    side: Side,
    bare: bool,
    drawn: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Mask {
    let stack = &pad.padstack;
    let ids = layers.mask(side);
    let stated = ids.iter().find(|id| {
        stack.tenting.contains_key(**id)
            || stack.layers.contains_key(**id)
            || stack.margins.contains_key(**id)
    });
    let Some(&id) = stated else {
        // The mask over a hole without copper opens the hole alone, as on our boards.
        if bare {
            return if ids.is_empty() {
                Mask::Closed
            } else {
                Mask::Open
            };
        }
        note(
            notes,
            "target.feature_dropped",
            &format!("{path}/padstack/margins"),
            if side == Side::Top {
                "We do not know whether the solder mask opens over the front of this pad, so it \
                 stays covered there. Check it before you make the board"
            } else {
                "We do not know whether the solder mask opens over the back of this pad, so it \
                 stays covered there. Check it before you make the board"
            },
        );
        return Mask::Closed;
    };
    let shape = stack.layers.get(id);
    let margin = stack.margins.get(id);
    let shape_path = object_path(path, "padstack/layers", id);
    let margin_path = format!("{path}/padstack/margins/{id}");
    let tented = stack.tenting.get(id).copied();
    if tented == Some(true) || shape.is_some() {
        // A covered pad opens nothing with or without its margin.
        if margin.is_some() && tented != Some(true) {
            note(
                notes,
                "target.feature_dropped",
                &margin_path,
                "The mask opening is drawn, so its margin is not written",
            );
        }
        let Some((shape, offset, rotation)) = shape.and_then(parts) else {
            return Mask::Closed;
        };
        if tented == Some(true) {
            note(
                notes,
                "target.feature_dropped",
                &shape_path,
                "The pad is tented, so its drawn mask opening is not written",
            );
            return Mask::Closed;
        }
        let map = |p: Point| {
            let local = turned(add(offset, turned(p, rotation)), pad.rotation);
            flip.apply(add(pad.position, local))
        };
        let layer = if flip.front(side) { "F.Mask" } else { "B.Mask" };
        match drawing(shape, map, layer) {
            Some(tokens) => {
                drawn.push_str(&tokens);
                note(
                    notes,
                    "target.intent_flattened",
                    &shape_path,
                    "The solder mask opening is now a separate drawing, so it does not change \
                     when you change the pad",
                );
            }
            None => note(
                notes,
                "target.feature_dropped",
                &shape_path,
                "This solder mask opening has holes, cuts, or curves that KiCad cannot draw, so \
                 it is missing from the new file",
            ),
        }
        return Mask::Closed;
    }
    let Some(margin) = margin else {
        // A path to the margins: the entry of this side is not there.
        return Mask::Margin(format!("{path}/padstack/margins"), None, None);
    };
    if margin.ratio.is_some() {
        dropped(notes, &format!("{margin_path}/ratio"));
    }
    let inherited = margin
        .inherited_from
        .map(|from| (from, format!("{margin_path}/inherited_from")));
    Mask::Margin(
        format!("{margin_path}/absolute"),
        margin.absolute,
        inherited,
    )
}

/// The notes of margins that a pad inherits and states itself in KiCad: on the mask of the front
/// and the back, then on the paste.
const INHERITED_MASK: [&str; 2] = [
    "The front solder mask margin came from a shared setting and is now set on each pad. The \
     openings are the same",
    "The back solder mask margin came from a shared setting and is now set on each pad. The \
     openings are the same",
];
const INHERITED_PASTE: [&str; 2] = [
    "The front solder paste margin came from a shared setting and is now set on each pad. The \
     openings are the same",
    "The back solder paste margin came from a shared setting and is now set on each pad. The \
     openings are the same",
];

fn inherited(notes: &mut Vec<Note>, path: &str, messages: [&str; 2], front: bool) {
    let [on_front, on_back] = messages;
    let message = if front { on_front } else { on_back };
    note(notes, "target.intent_flattened", path, message);
}

/// Makes one counted note of each kind of inherited margin, out of the note of each pad.
pub(super) fn count_inherited(notes: &mut Vec<Note>) {
    for message in INHERITED_MASK.into_iter().chain(INHERITED_PASTE) {
        let paths: Vec<String> = notes
            .iter()
            .filter(|n| n.message == message)
            .flat_map(|n| n.field_paths.iter().cloned())
            .collect();
        if paths.len() < 2 {
            continue;
        }
        notes.retain(|n| n.message != message);
        let mut counted = Note::new("target.intent_flattened", Stage::Encode, message);
        counted.count = paths.len() as u64;
        counted.field_paths = paths;
        notes.push(counted);
    }
}

/// The paste over a pad with a hole (pin in paste): the paste layer of each side whose opening
/// is the copper KiCad has there with a margin. A KiCad pad has one margin for both sides.
fn holed_paste(
    (layers, shared): (&Layers, Shared),
    pad: &Pad,
    flip: Flip,
    built: &Built,
    out: &mut Openings,
    notes: &mut Vec<Note>,
    path: &str,
) {
    let stack = &pad.padstack;
    let mut common = None;
    // Whether the front and the back of the board name their paste layer.
    let mut named = [false; 2];
    // The sides whose margin is inherited: front, origin, path, and value.
    let mut taken = Vec::new();
    let sides = [Side::Top, Side::Bottom];
    for side in sides
        .into_iter()
        .filter(|&side| built.half.is_none_or(|half| half == side))
    {
        let stated = layers
            .paste
            .iter()
            .filter(|(_, on)| *on == side)
            .map(|(id, _)| *id)
            .find(|id| stack.layers.contains_key(*id) || stack.margins.contains_key(*id));
        let Some(id) = stated else {
            continue;
        };
        let margin = stack.margins.get(id);
        let layer_path = object_path(path, "padstack/layers", id);
        let margin_path = format!("{path}/padstack/margins/{id}");
        let drawn = stack.layers.get(id);
        if drawn.is_some() && margin.is_some() {
            note(
                notes,
                "target.feature_dropped",
                &margin_path,
                "The paste opening is drawn or absent, so its margin is not written",
            );
        }
        if drawn == Some(&LayerShape::NoCopper) {
            continue;
        }
        let copper = layers.copper(side).iter().find_map(|copper| {
            let shape = stack.layers.get(*copper)?;
            parts(shape).map(|_| (*copper, shape))
        });
        let follows = copper.is_some_and(|(copper, shape)| {
            !built.bare
                && !built.approximated.iter().any(|(id, _)| *id == copper)
                && drawn.is_none_or(|drawn| drawn == shape)
        });
        if !follows {
            note(
                notes,
                "target.feature_dropped",
                &layer_path,
                "Solder paste of its own shape on a drilled pad is left out. Check the paste \
                 there",
            );
            continue;
        }
        if drawn.is_none() && unmeasured_ratio(built, margin) {
            note(notes, "target.feature_dropped", &margin_path, CUSTOM_RATIO);
            continue;
        }
        // The margin in millimeters and the ratio.
        let value = match margin.filter(|_| drawn.is_none()) {
            Some(margin) => {
                if margin.absolute.is_none() {
                    dropped(notes, &format!("{margin_path}/absolute"));
                    if margin.ratio.is_some() {
                        dropped(notes, &format!("{margin_path}/ratio"));
                    }
                }
                margin.absolute.map(|a| (a, margin.ratio.unwrap_or(0.0)))
            }
            None => Some((0.0, 0.0)),
        };
        if let Some(value) = value {
            if *common.get_or_insert(value) != value {
                note(
                    notes,
                    "target.feature_dropped",
                    &layer_path,
                    "A KiCad pad has one paste margin for both sides, so the paste setting of \
                     this side is left out. Check it",
                );
                continue;
            }
        }
        let front = flip.front(side);
        let [on_front, on_back] = &mut named;
        *(if front { on_front } else { on_back }) = true;
        if let Some(from) = margin
            .filter(|_| drawn.is_none())
            .and_then(|m| m.inherited_from)
        {
            let path = format!("{margin_path}/inherited_from");
            taken.push((front, from, path, value));
        }
    }
    for (named, layer) in named.into_iter().zip([" \"F.Paste\"", " \"B.Paste\""]) {
        if named {
            out.layers.push_str(layer);
        }
    }
    let sides_named = named.iter().filter(|named| **named).count();
    if sides_named == 0 {
        return;
    }
    let unstated = shared.paste.or(layers.rule.paste).unwrap_or((0.0, 0.0));
    // A drawn opening is the copper itself, which is a margin of zero.
    let Some(value) = common else {
        keep_unstated(out, unstated);
        return;
    };
    let followed = taken.len() == sides_named
        && taken.iter().all(|(_, from, _, own)| {
            *own == common
                && follows(
                    *from,
                    &value,
                    shared.paste.as_ref(),
                    layers.rule.paste.as_ref(),
                )
        });
    if !followed {
        push_paste(out, value, unstated);
        for (front, _, path, _) in taken {
            inherited(notes, &path, INHERITED_PASTE, front);
        }
    }
}

const CUSTOM_RATIO: &str =
    "We do not know how KiCad sizes paste by a share of the pad on a custom shape, so this pad \
     gets no solder paste. Add it there";

/// Whether the margin has a ratio and the pad is a custom shape, on which we have not measured one.
fn unmeasured_ratio(built: &Built, margin: Option<&Margin>) -> bool {
    built.copper.name == "custom" && margin.and_then(|m| m.ratio).is_some_and(|r| r != 0.0)
}

/// The pad's own paste margin and ratio, a fraction of its size along each axis. A ratio of zero
/// is written only to keep a shared one, in `unstated`, off the pad.
fn push_paste(out: &mut Openings, (margin, ratio): (f64, f64), unstated: (f64, f64)) {
    out.margins
        .push_str(&format!(" (solder_paste_margin {})", num(margin)));
    if ratio != 0.0 || unstated.1 != 0.0 {
        out.margins
            .push_str(&format!(" (solder_paste_margin_ratio {})", num(ratio)));
    }
}

/// Keeps a shared setting off a pad whose paste is its copper.
fn keep_unstated(out: &mut Openings, unstated: (f64, f64)) {
    if unstated != (0.0, 0.0) {
        push_paste(out, (0.0, 0.0), unstated);
    }
}

/// A shape as filled footprint drawings without a stroke.
fn drawing(shape: &Shape, map: impl Fn(Point) -> Point, layer: &str) -> Option<String> {
    let end = format!("(stroke (width 0) (type default)) (fill yes) (layer \"{layer}\"))\n");
    if let Shape::Circle { diameter } = shape {
        let center = map(Point::default());
        let edge = Point::new(center.x + diameter / 2.0, center.y);
        return Some(format!(
            "(fp_circle (center {}) (end {}) {end}",
            place(center),
            place(edge)
        ));
    }
    let mut out = String::new();
    for path in outline(shape)? {
        out.push_str(&format!("(fp_poly {} {end}", corners(&path, &map)?));
    }
    Some(out)
}

/// The paste over a surface pad: a layer name, and the pad's own margin when it is known.
fn paste(
    (layers, shared): (&Layers, Shared),
    pad: &Pad,
    flip: Flip,
    built: &Built,
    out: &mut Openings,
    notes: &mut Vec<Note>,
    path: &str,
) {
    let stack = &pad.padstack;
    let stated = layers
        .paste
        .iter()
        .filter(|(_, side)| *side == built.face)
        .map(|(id, _)| *id)
        .find(|id| stack.layers.contains_key(*id) || stack.margins.contains_key(*id));
    let Some(id) = stated else {
        note(
            notes,
            "target.feature_dropped",
            &format!("{path}/padstack/margins"),
            "We do not know whether this pad gets solder paste, so it gets none. Check it \
             before you order a stencil",
        );
        return;
    };
    let margin = stack.margins.get(id);
    let margin_path = format!("{path}/padstack/margins/{id}");
    if let Some(shape) = stack.layers.get(id) {
        if margin.is_some() {
            note(
                notes,
                "target.feature_dropped",
                &margin_path,
                "The paste opening is drawn or absent, so its margin is not written",
            );
        }
        if *shape == LayerShape::NoCopper {
            return;
        }
        if Some(shape) != built.own {
            note(
                notes,
                "target.feature_dropped",
                &object_path(path, "padstack/layers", id),
                "This pad's solder paste has its own shape, which we cannot write, so it gets \
                 no paste. Add it there",
            );
            return;
        }
    }
    if !stack.layers.contains_key(id) && unmeasured_ratio(built, margin) {
        note(notes, "target.feature_dropped", &margin_path, CUSTOM_RATIO);
        return;
    }
    out.layers.push_str(if flip.front(built.face) {
        " \"F.Paste\""
    } else {
        " \"B.Paste\""
    });
    let unstated = shared.paste.or(layers.rule.paste).unwrap_or((0.0, 0.0));
    let Some(margin) = margin.filter(|_| !stack.layers.contains_key(id)) else {
        keep_unstated(out, unstated);
        return;
    };
    match margin.absolute {
        Some(absolute) => {
            let value = (absolute, margin.ratio.unwrap_or(0.0));
            if let Some(from) = margin.inherited_from {
                if follows(
                    from,
                    &value,
                    shared.paste.as_ref(),
                    layers.rule.paste.as_ref(),
                ) {
                    return;
                }
                let path = format!("{margin_path}/inherited_from");
                inherited(notes, &path, INHERITED_PASTE, flip.front(built.face));
            }
            push_paste(out, value, unstated);
        }
        None => {
            dropped(notes, &format!("{margin_path}/absolute"));
            if margin.ratio.is_some() {
                dropped(notes, &format!("{margin_path}/ratio"));
            }
            keep_unstated(out, unstated);
        }
    }
}
