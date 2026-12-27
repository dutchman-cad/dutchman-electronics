//! The pads of the parts, each pad once.
//!
//! Some readers give a pad that goes through the board as one item for each copper layer. We take
//! the one on the face that its part stands on.

use std::collections::BTreeMap;

use board_model::{Board, CopperItem, Point, Side};

use super::formats;

/// What tells a pad apart from the others of the board.
#[derive(Clone, Copy)]
pub(super) struct Pad<'a> {
    pub owner: Option<&'a str>,
    pub number: Option<&'a str>,
    pub net: Option<&'a str>,
    pub at: Point,
    pub layer: usize,
    pub drilled: bool,
}

impl<'a> Pad<'a> {
    pub fn of(item: &'a CopperItem) -> Option<Self> {
        let (CopperItem::Pad {
            owner,
            number,
            net,
            at,
            layer,
            hole,
            ..
        }
        | CopperItem::PolygonPad {
            owner,
            number,
            net,
            at,
            layer,
            hole,
            ..
        }) = item
        else {
            return None;
        };
        Some(Self {
            owner: owner.as_deref(),
            number: number.as_deref(),
            net: net.as_deref(),
            at: *at,
            layer: *layer,
            drilled: hole.is_some(),
        })
    }

    /// The same part, number, and place, to a thousandth of a millimeter.
    pub fn key(&self) -> Option<Key<'a>> {
        let place = |v: f64| (v * 1e3).round() as i64;
        Some((
            self.owner?,
            self.number.unwrap_or_default(),
            place(self.at.x),
            place(self.at.y),
        ))
    }
}

pub(super) type Key<'a> = (&'a str, &'a str, i64, i64);

/// The pads of the board's parts in the board's order. For a pad that the reader gives layer by
/// layer this has the one on the part's face, else one that is on all layers, else the first.
/// Layers of different nets stay apart, so that the disagreement shows.
pub(super) fn of_parts<'a>(board: &'a Board, format: &str) -> Vec<&'a CopperItem> {
    let pads = board.copper.iter().filter_map(|item| {
        Pad::of(item)
            .filter(|pad| pad.owner.is_some())
            .zip(Some(item))
    });
    if formats::is_first(format) {
        return pads.map(|(_, item)| item).collect();
    }
    let mut sides: BTreeMap<&str, Side> = BTreeMap::new();
    for part in &board.components {
        sides.entry(part.designator.as_str()).or_insert(part.side);
    }
    let rank = |pad: &Pad<'_>| {
        let own = pad.owner.and_then(|owner| sides.get(owner));
        match board.layers.get(pad.layer).and_then(|layer| layer.side) {
            Some(side) if own == Some(&side) => 2,
            None => 1,
            Some(_) => 0,
        }
    };
    let mut kept: Vec<(Pad<'a>, &'a CopperItem)> = Vec::new();
    let mut at: BTreeMap<Key<'a>, usize> = BTreeMap::new();
    for (pad, item) in pads {
        let Some(key) = pad.key() else { continue };
        if let Some(known) = at.get(&key).and_then(|i| kept.get_mut(*i)) {
            let better = rank(&pad) > rank(&known.0);
            let (best, other) = if better {
                (pad, known.0)
            } else {
                (known.0, pad)
            };
            let same_net = other.net.is_none() || other.net == best.net;
            if known.0.layer != pad.layer && same_net {
                if better {
                    *known = (pad, item);
                }
                continue;
            }
        }
        at.insert(key, kept.len());
        kept.push((pad, item));
    }
    kept.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use board_model::{Hole, Layer, LayerKind, PadShape, Placement};

    fn layer(name: &str, side: Option<Side>) -> Layer {
        Layer {
            name: name.into(),
            kind: LayerKind::Copper,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        }
    }

    fn pad(layer: usize, net: Option<&str>, x: f64) -> CopperItem {
        CopperItem::Pad {
            number: Some("1".into()),
            net: net.map(str::to_string),
            inner: Vec::new(),
            layer,
            at: Point { x, y: 0.0 },
            shape: PadShape::Round,
            size_x: 1.0 + layer as f64,
            size_y: 1.0,
            bottom: None,
            rotation_deg: 0.0,
            hole: Some(Hole::Round { diameter: 0.5 }),
            plated: true,
            owner: Some("TP1".into()),
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    fn board(side: Side, copper: Vec<CopperItem>) -> Board {
        Board {
            layers: vec![
                layer("top", Some(Side::Top)),
                layer("inner", None),
                layer("bottom", Some(Side::Bottom)),
            ],
            components: vec![Placement {
                designator: "TP1".into(),
                footprint: "TestPoint".into(),
                at: Point::default(),
                rotation_deg: 0.0,
                side,
                models: Vec::new(),
                models_hidden: false,
                footprint_library: None,
                hidden_models: Vec::new(),
                source_kind: String::new(),
                comment: String::new(),
                fitted: true,
                height: None,
                properties: Default::default(),
            }],
            copper,
            ..Board::default()
        }
    }

    fn layers(board: &Board, format: &str) -> Vec<usize> {
        let pads = of_parts(board, format);
        pads.iter().map(|p| Pad::of(p).unwrap().layer).collect()
    }

    #[test]
    fn a_pad_given_layer_by_layer_is_the_one_on_its_parts_face() {
        let all = || (0..3).map(|i| pad(i, Some("A"), 1.0)).collect();
        let (top, bottom) = (board(Side::Top, all()), board(Side::Bottom, all()));
        assert_eq!(layers(&top, "ipc2581"), [0]);
        assert_eq!(layers(&bottom, "ipc2581"), [2]);
        // The first two formats keep every item.
        assert_eq!(layers(&bottom, "kicad_pcb"), [0, 1, 2]);
    }

    #[test]
    fn other_places_and_other_nets_stay_apart() {
        let two = board(
            Side::Top,
            vec![pad(0, Some("A"), 1.0), pad(2, Some("A"), 2.0)],
        );
        assert_eq!(layers(&two, "odbpp"), [0, 2]);
        let differ = board(
            Side::Top,
            vec![pad(0, Some("A"), 1.0), pad(2, Some("B"), 1.0)],
        );
        assert_eq!(layers(&differ, "odbpp"), [0, 2]);
        // A layer without a net takes nothing away, but a net on another layer is no proof.
        let bare = board(Side::Top, vec![pad(2, None, 1.0), pad(0, Some("A"), 1.0)]);
        assert_eq!(layers(&bare, "odbpp"), [0]);
        let elsewhere = board(Side::Top, vec![pad(0, None, 1.0), pad(2, Some("A"), 1.0)]);
        assert_eq!(layers(&elsewhere, "odbpp"), [0, 2]);
    }
}
