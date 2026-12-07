//! The `layers` listing for Altium: every layer `/Board6/Data` names that a board uses, what the
//! reader draws it as with no mapping, and how many objects lie on it.
//!
//! A layer is listed when it is in the V9 stack (`V9_STACK_LAYERn_NAME`: the copper, overlay,
//! solder and paste layers), when it is Multi-Layer, when it is a mechanical layer that is
//! switched on (`LAYERnMECHENABLED=TRUE`, tests/boards/README.txt, "objects on mechanical
//! layers") or typed (`LAYERnMECHKIND`), or when anything lies on it. The unused signal and plane
//! layers Altium names on every board (`Mid-Layer 1` to `Mid-Layer 30`, `Internal Plane 3`, ...)
//! are left out unless something lies on them. Counting walks the same records the reader reads,
//! by their layer byte; vias reuse the reader's resolved spans and regions need geometry for framing.

use board_model::{
    copper_number, DrawnAs, Layer, LayerCounts, LayerKind, LayerListing, LayerPurpose, Side,
};

use super::{
    is_overlay, read_u32, solder_mask_side, CopperLayers, INTERNAL_PLANES, KEEPOUT_LAYER,
    MAX_RECORDS, PAD_BLOCKS, PAD_GEOMETRY_BLOCK, PAD_RECORD,
};
use crate::board::Properties;

/// The layer byte of each pad of `/Pads6/Data` (its geometry block's byte 0), framed as
/// [`super::pads`] frames them. Stops at an unknown record type, as that does.
pub(crate) fn pad_layers(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut found = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        if found.len() >= MAX_RECORDS {
            return Err(format!("/Pads6/Data has more than {MAX_RECORDS} records"));
        }
        if data.get(at).copied() != Some(PAD_RECORD) {
            break;
        }
        let mut cursor = at + 1;
        let mut layer = None;
        for block in 0..PAD_BLOCKS {
            let len = read_u32(data, cursor).ok_or("pad block length cut short")?;
            let start = cursor + 4;
            let end = start
                .checked_add(len)
                .filter(|&e| e <= data.len())
                .ok_or("pad block is longer than the stream")?;
            if block == PAD_GEOMETRY_BLOCK {
                layer = data.get(start..end).and_then(|g| g.first()).copied();
            }
            cursor = end;
        }
        at = cursor;
        found.push(layer.ok_or("pad geometry block is empty")?);
    }
    Ok(found)
}

/// Object counts by layer byte.
pub(crate) struct Tally([LayerCounts; 256]);

impl Default for Tally {
    fn default() -> Self {
        Self([LayerCounts::default(); 256])
    }
}

impl Tally {
    pub(crate) fn count_vias(&mut self, data: &[u8], layers: &CopperLayers) -> Result<(), String> {
        let mut notes = Vec::new();
        let vias = super::vias(data, layers, &mut Vec::new(), &mut notes)?;
        for via in vias {
            if let board_model::CopperItem::Via { layers: span, .. } = via {
                for (number, name) in layers.names.iter().enumerate() {
                    let Ok(number) = u8::try_from(number) else {
                        continue;
                    };
                    let Some(index) = layers.by_number.get(usize::from(number)).copied().flatten()
                    else {
                        continue;
                    };
                    if name.as_deref() != Some("Multi-Layer")
                        && layers
                            .layers
                            .get(index)
                            .is_some_and(|l| l.position.is_some())
                        && span.is_none_or(|(a, b)| (a..=b).contains(&index))
                    {
                        self.add(number, |c| &mut c.vias);
                    }
                }
            }
        }
        for body in super::records(data, 0x03, "/Vias6/Data", &mut notes)? {
            if body.first() == Some(&74) {
                self.add(74, |c| &mut c.vias);
            }
        }
        Ok(())
    }

    /// Counts one object on layer byte `layer`.
    pub(crate) fn add(&mut self, layer: u8, what: fn(&mut LayerCounts) -> &mut usize) {
        if let Some(counts) = self.0.get_mut(usize::from(layer)) {
            let count = what(counts);
            *count = count.saturating_add(1);
        }
    }

    pub(crate) fn get(&self, layer: u8) -> LayerCounts {
        self.0.get(usize::from(layer)).copied().unwrap_or_default()
    }
}

/// A side from a layer name that starts with `Top` or `Bottom`.
fn side_by_name(name: &str) -> Option<Side> {
    if name.starts_with("Top") {
        Some(Side::Top)
    } else if name.starts_with("Bottom") {
        Some(Side::Bottom)
    } else {
        None
    }
}

impl CopperLayers {
    /// What the reader draws layer byte `number` as with no mapping, and the side it has.
    fn drawn_as(&self, number: u8, name: &str) -> (DrawnAs, Option<Side>) {
        if name == KEEPOUT_LAYER {
            return (DrawnAs::LeftOut, None);
        }
        if let Some(layer) = self
            .by_number
            .get(usize::from(number))
            .copied()
            .flatten()
            .and_then(|i| self.layers.get(i))
        {
            if name == "Multi-Layer" {
                return (DrawnAs::AllCopper, None);
            }
            return (
                DrawnAs::Copper(copper_number(&self.layers, name)),
                layer.side,
            );
        }
        if let Some(side) = solder_mask_side(name) {
            return (DrawnAs::Mask(side), Some(side));
        }
        if is_overlay(name) {
            let side = side_by_name(name);
            return (DrawnAs::Silkscreen(side), side);
        }
        let side = self
            .mech(number)
            .map_or_else(|| side_by_name(name), |m| m.side);
        (DrawnAs::LeftOut, side)
    }

    /// Every layer the board uses, stack layers first in stack order, then the others by layer
    /// byte. Each name once.
    pub(crate) fn listing(&self, board: &Properties, tally: &Tally) -> Vec<LayerListing> {
        let mut stack: Vec<&str> = Vec::new();
        for n in 0..10_000usize {
            let Some(name) = board.get(&format!("V9_STACK_LAYER{n}_NAME")) else {
                break;
            };
            stack.push(name);
        }
        let mut chosen: Vec<(usize, u8, &str)> = Vec::new();
        for (number, name) in self.names.iter().enumerate() {
            let (Ok(number), Some(name)) = (u8::try_from(number), name.as_deref()) else {
                continue;
            };
            let in_stack = stack.iter().position(|s| *s == name);
            let enabled = board
                .get(&format!("LAYER{number}MECHENABLED"))
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("TRUE"));
            let used = in_stack.is_some()
                || name == "Multi-Layer"
                || enabled
                || self.mech(number).is_some()
                || tally.get(number).total() > 0;
            if used && !chosen.iter().any(|(_, _, n)| *n == name) {
                chosen.push((in_stack.unwrap_or(usize::MAX), number, name));
            }
        }
        chosen.sort_by_key(|(order, number, _)| (*order, *number));
        chosen
            .into_iter()
            .map(|(_, number, name)| {
                let (drawn_as, side) = self.drawn_as(number, name);
                let mech = self.mech(number);
                let plane =
                    INTERNAL_PLANES.contains(&number) && matches!(drawn_as, DrawnAs::Copper(_));
                LayerListing {
                    name: name.to_string(),
                    drawn_as,
                    side,
                    kind: mech
                        .map(|m| m.kind.clone())
                        .or_else(|| plane.then(|| "plane".to_string())),
                    pair: mech.and_then(|m| m.pair).map(|p| self.name(p)),
                    user_name: None,
                    purpose: mech.map(|m| LayerPurpose::from_words(&m.kind)),
                    role_source: None,
                    counts: tally.get(number),
                }
            })
            .collect()
    }

    /// Completes `layers` once everything is read: every layer [`Self::listing`] lists that is
    /// not there yet is added after the others, as [`LayerKind::Other`], so no index a board item
    /// uses moves; then every layer the file names gets its object counts (`None` without a
    /// tally), its purpose from its mechanical layer type and the index of the other layer of its
    /// pair.
    pub(crate) fn complete(&mut self, board: &Properties, tally: Option<&Tally>) {
        let none = Tally::default();
        for listed in self.listing(board, tally.unwrap_or(&none)) {
            if !self.layers.iter().any(|l| l.name == listed.name) {
                self.layers.push(Layer {
                    name: listed.name,
                    kind: LayerKind::Other,
                    side: listed.side,
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                });
            }
        }
        let number_of = |names: &[Option<String>], name: &str| {
            names
                .iter()
                .position(|n| n.as_deref() == Some(name))
                .and_then(|n| u8::try_from(n).ok())
        };
        let mut pairs = Vec::new();
        for index in 0..self.layers.len() {
            let Some(name) = self.layers.get(index).map(|l| l.name.clone()) else {
                continue;
            };
            let Some(number) = number_of(&self.names, &name) else {
                continue;
            };
            if let Some(other) = self.mech_pairs.get(usize::from(number)).copied().flatten() {
                pairs.push((index, self.name(other)));
            }
            let purpose = self.mech(number).map(|m| LayerPurpose::from_words(&m.kind));
            if let Some(layer) = self.layers.get_mut(index) {
                layer.counts = tally.map(|t| t.get(number));
                layer.purpose = purpose;
            }
        }
        for (index, other) in pairs {
            let pair = self.layers.iter().position(|l| l.name == other);
            if let Some(layer) = self.layers.get_mut(index) {
                layer.pair = pair;
            }
        }
    }
}
