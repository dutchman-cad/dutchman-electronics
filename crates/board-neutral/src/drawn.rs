//! Drilled pads that a format draws once on each copper layer, as ODB++ and IPC-2581 do.
//!
//! Each drawing repeats the hole. The document has one pad with one drill, and that pad has the
//! shape that each layer draws.
use board_model as b;
use std::collections::{btree_map::Entry, BTreeMap};

/// The drawings that belong together, by their index in [`b::Board::copper`].
pub(crate) struct Drawings<'a> {
    /// The copper that the first drawing of each pad has on each layer, its own included.
    pub(crate) first: BTreeMap<usize, BTreeMap<usize, &'a b::CopperItem>>,
    /// The first drawing of the pad that each later one repeats.
    pub(crate) later: BTreeMap<usize, usize>,
}

impl<'a> Drawings<'a> {
    /// `places` has every copper layer of the stack; a pad on all copper at once is drawn once.
    pub(crate) fn new(board: &'a b::Board, places: &BTreeMap<usize, usize>) -> Drawings<'a> {
        let (mut first, mut later) = (BTreeMap::new(), BTreeMap::new());
        let mut pads = BTreeMap::new();
        for (i, item) in board.copper.iter().enumerate() {
            let Some((layer, key)) = drilled(item).filter(|(l, _)| places.contains_key(l)) else {
                continue;
            };
            let at = *pads.entry(key).or_insert(i);
            let on_layers: &mut BTreeMap<_, _> = first.entry(at).or_default();
            // A second drawing on one layer is a pad of its own.
            if let Entry::Vacant(place) = on_layers.entry(layer) {
                place.insert(item);
                if at != i {
                    later.insert(i, at);
                }
            }
        }
        Drawings { first, later }
    }

    /// Whether every drawing of this pad lies inside its own unplated hole, so that no copper is
    /// left on any layer.
    pub(crate) fn only_a_hole(&self, i: usize) -> bool {
        let inside = |item: &&b::CopperItem| {
            matches!(item, b::CopperItem::Pad {
                shape: b::PadShape::Round,
                size_x,
                size_y,
                hole: Some(b::Hole::Round { diameter }),
                plated: false,
                ..
            } if size_x.max(*size_y) <= *diameter)
        };
        self.first
            .get(&i)
            .is_some_and(|on_layers| on_layers.values().all(inside))
    }
}

/// The layer of a drilled pad, and all that its drawings have in common.
fn drilled(item: &b::CopperItem) -> Option<(usize, String)> {
    match item {
        b::CopperItem::Pad {
            number,
            net,
            inner,
            layer,
            at,
            bottom: None,
            rotation_deg,
            hole: Some(hole),
            plated,
            owner,
            tented,
            mask_expansion,
            ..
        } => {
            let settings = (tented, mask_expansion);
            let key = (at, rotation_deg, hole, plated, owner, number, net, settings);
            inner.is_empty().then(|| (*layer, format!("{key:?}")))
        }
        // Drawn in board coordinates, so it has no turn; the word keeps it apart from a plain pad.
        b::CopperItem::PolygonPad {
            number,
            net,
            inner,
            layer,
            at,
            bottom: None,
            hole: Some(hole),
            plated,
            owner,
            tented,
            mask_expansion,
            ..
        } => {
            let settings = (tented, mask_expansion);
            let key = (at, "drawn", hole, plated, owner, number, net, settings);
            inner.is_empty().then(|| (*layer, format!("{key:?}")))
        }
        _ => None,
    }
}
