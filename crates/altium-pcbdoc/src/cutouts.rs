//! Polygon pour cutouts: regions of `/Regions6/Data` with `KIND=1` (`pour-cutouts` test board).
//!
//! A cutout takes copper from every pour on its layer, whatever the net, and one on Multi-Layer
//! from the pours on all copper layers. The copper ends at the cutout's edge. The saved copper
//! already has the hole, but a program that fills the pours again needs the area, so it is also a
//! [`Keepout`] of poured copper. See `docs/altium-region-nets.md`.

use crate::board::{OtherRegion, UnreadRegions};
use crate::copper::CopperLayers;
use crate::layer_number::MULTI_LAYER;
use board_model::{Keepout, Note, Severity};
use std::collections::BTreeSet;

/// The layer bytes of Top Layer, the 30 mid layers, and Bottom Layer.
const SIGNAL_LAYERS: std::ops::RangeInclusive<u8> = 1..=32;

/// The copper layers that a cutout with this layer byte is on, as indexes into the board's layers.
/// A plane is no pour, so Multi-Layer does not name it here.
fn layers_of(number: u8, layers: &CopperLayers) -> Vec<usize> {
    if number == MULTI_LAYER {
        let found: BTreeSet<usize> = SIGNAL_LAYERS
            .filter_map(|n| layers.copper_index(n))
            .collect();
        found.into_iter().collect()
    } else {
        layers.copper_index(number).into_iter().collect()
    }
}

/// Whether the region is a pour cutout on a copper layer.
pub(crate) fn is_cutout(region: &OtherRegion, layers: &CopperLayers) -> bool {
    region.kind.as_deref().map(str::trim) == Some("1")
        && !region.keepout
        && !layers_of(region.layer, layers).is_empty()
}

/// Gives each cutout as a keepout of poured copper. Returns the layers on which a region that is
/// not readable may be a cutout.
pub(crate) fn read(
    regions: &[OtherRegion],
    unread: &UnreadRegions,
    layers: &mut CopperLayers,
    notes: &mut Vec<Note>,
) -> BTreeSet<usize> {
    let mut count = 0usize;
    let mut unsure = BTreeSet::new();
    for region in regions {
        if region.kind.is_none() && !region.poured && !region.keepout {
            unsure.extend(layers_of(region.layer, layers));
        }
        if !is_cutout(region, layers) {
            continue;
        }
        count = count.saturating_add(1);
        let on = layers_of(region.layer, layers);
        layers.keepouts.push(Keepout {
            contour: region.contour.clone(),
            holes: region.holes.clone(),
            layers: on,
            tracks: Some(false),
            vias: Some(false),
            pads: Some(false),
            pours: Some(true),
            parts: Some(false),
            owner: None,
            name: None,
        });
    }
    // A piece of a pour names its polygon; a cutout does not.
    for region in unread.first.iter().filter(|r| r.polygon_index.is_none()) {
        unsure.extend(layers_of(region.layer, layers));
    }
    if unread.count > unread.first.len() {
        unsure.extend(layers_of(MULTI_LAYER, layers));
    }
    if count > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{count} polygon pour cutout(s) read as areas that poured copper keeps out of"
            ),
        });
    }
    unsure
}
