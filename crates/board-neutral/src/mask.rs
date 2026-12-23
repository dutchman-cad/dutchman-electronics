//! Solder mask settings of pads and vias: tenting and margins for each side.
//!
//! The readers put these settings on the pad or via, and most of them list no solder mask layer.
//! The neutral padstack keeps them by mask layer, so a side with a setting and without such a
//! layer gets one. A value of the pad or via itself wins over the board's expansion, whose copy
//! says that it comes from a board rule.
use crate::{dropped, invalid};
use board_model as b;
use dutchman_board_core::{Note, Refusal, Stage};
use dutchman_board_model as n;
use serde_json::json;

const SIDES: [b::Side; 2] = [b::Side::Top, b::Side::Bottom];

/// What one item states for the top and the bottom of the board.
type Settings = ([Option<bool>; 2], [Option<f64>; 2]);

fn settings(item: &b::CopperItem) -> Option<Settings> {
    match item {
        b::CopperItem::Pad {
            tented,
            mask_expansion,
            ..
        }
        | b::CopperItem::PolygonPad {
            tented,
            mask_expansion,
            ..
        }
        | b::CopperItem::Via {
            tented,
            mask_expansion,
            ..
        } => Some((*tented, *mask_expansion)),
        _ => None,
    }
}

/// The first layer of this kind that the board lists on this side.
fn listed(board: &b::Board, kind: b::LayerKind, side: b::Side) -> Option<usize> {
    let on_side = |l: &b::Layer| l.kind == kind && l.side == Some(side);
    board.layers.iter().position(on_side)
}

/// The ID of the solder mask layer on this side. A board that lists none gets one, the same that
/// a drawn mask opening on this side gets.
pub(crate) fn layer(
    board: &b::Board,
    side: b::Side,
    out: &mut n::Board,
) -> Result<String, Refusal> {
    face_layer(board, b::LayerKind::SolderMask, side, out)
}

/// [`layer`] for the solder mask or, with [`b::LayerKind::Paste`], for the solder paste.
pub(crate) fn face_layer(
    board: &b::Board,
    kind: b::LayerKind,
    side: b::Side,
    out: &mut n::Board,
) -> Result<String, Refusal> {
    if let Some(j) = listed(board, kind, side) {
        return Ok(format!("layer-{j}"));
    }
    let (prefix, name) = if kind == b::LayerKind::Paste {
        ("paste", "paste")
    } else {
        ("mask", "solder_mask")
    };
    let id = format!("{prefix}-{side:?}");
    let layer = json!({
        "attributes": {},
        "kind": name,
        "side": if side == b::Side::Top { "top" } else { "bottom" },
    });
    let layer = serde_json::from_value(layer).map_err(invalid)?;
    out.layers.insert(id.clone(), layer);
    Ok(id)
}

/// The mask layers of the board, and how many items took the board's expansion.
pub(crate) struct Masks {
    /// Layer IDs, top and bottom.
    layers: [Option<String>; 2],
    expansion: Option<f64>,
    pads: usize,
    vias: usize,
}

impl Masks {
    /// Finds the mask layer of each side, and adds the missing ones that a setting needs.
    pub(crate) fn new(board: &b::Board, out: &mut n::Board) -> Result<Masks, Refusal> {
        let mut masks = Masks {
            layers: [None, None],
            expansion: board.solder_mask_expansion,
            pads: 0,
            vias: 0,
        };
        for (i, (side, id)) in SIDES.into_iter().zip(&mut masks.layers).enumerate() {
            let listed = listed(board, b::LayerKind::SolderMask, side).is_some();
            let needed = board.copper.iter().filter_map(settings).any(|(tent, own)| {
                board.solder_mask_expansion.is_some()
                    || tent.get(i).is_some_and(Option::is_some)
                    || own.get(i).is_some_and(Option::is_some)
            });
            if listed || needed {
                *id = Some(layer(board, side, out)?);
            }
        }
        Ok(masks)
    }

    /// Writes a pad's settings. `flip` is true for a footprint on the bottom, whose layers are
    /// described as if it were placed on the top.
    /// `footprint` says that the item's own expansion is a setting of its footprint.
    pub(crate) fn pad(
        &mut self,
        item: &b::CopperItem,
        (flip, footprint): (bool, bool),
        stack: &mut n::Padstack,
    ) {
        self.pads += usize::from(self.apply(item, (flip, footprint), [true, true], stack));
    }

    /// Writes a via's settings. The board's expansion goes only to the sides its ring reaches.
    pub(crate) fn via(
        &mut self,
        item: &b::CopperItem,
        reaches: [bool; 2],
        stack: &mut n::Padstack,
    ) {
        self.vias += usize::from(self.apply(item, (false, false), reaches, stack));
    }

    /// Whether the item took the board's expansion on any side.
    fn apply(
        &self,
        item: &b::CopperItem,
        (flip, footprint): (bool, bool),
        reaches: [bool; 2],
        stack: &mut n::Padstack,
    ) -> bool {
        let Some((mut tented, mut own)) = settings(item) else {
            return false;
        };
        if flip {
            tented.reverse();
            own.reverse();
        }
        let mut taken = false;
        let sides = self.layers.iter().zip(tented).zip(own).zip(reaches);
        for (((layer, tented), own), reached) in sides {
            let Some(layer) = layer else {
                continue;
            };
            if let Some(tented) = tented {
                stack.tenting.insert(layer.clone(), tented);
            }
            // A tented side has no opening for the board's expansion to widen.
            let board = self
                .expansion
                .filter(|_| own.is_none() && reached && tented != Some(true));
            if own.or(board).is_some() {
                stack.margins.insert(
                    layer.clone(),
                    n::Margin {
                        absolute: own.or(board),
                        ratio: None,
                        order: None,
                        inherited_from: match board {
                            Some(_) => Some(n::Inheritance::BoardRule),
                            None => footprint.then_some(n::Inheritance::Footprint),
                        },
                    },
                );
            }
            taken |= board.is_some();
        }
        taken
    }

    /// Says what became of the board's expansion, which the document has no field for.
    pub(crate) fn finish(&self, doc: &mut n::Document) {
        const FIELD: &str = "/solder_mask_expansion";
        let Some(expansion) = self.expansion else {
            return;
        };
        if self.pads == 0 && self.vias == 0 {
            dropped(
                doc,
                FIELD,
                format!(
                    "No pad or via takes the board's solder mask expansion of {expansion:.4} mm, \
                     so it is not kept."
                ),
            );
            return;
        }
        doc.notes.push(
            Note::new(
                "target.intent_flattened",
                Stage::Encode,
                format!(
                    "The board's solder mask expansion of {expansion:.4} mm was applied to {} \
                     pad(s) and {} via(s) without a value of their own.",
                    self.pads, self.vias
                ),
            )
            .with_path(FIELD),
        );
    }
}

/// Names what a via states besides its mask: its protection, and a span that may be a microvia.
pub(crate) fn via_losses(doc: &mut n::Document, i: usize, item: &b::CopperItem, through: bool) {
    let b::CopperItem::Via { protection, .. } = item else {
        return;
    };
    if !protection.is_unknown() {
        dropped(
            doc,
            &format!("/copper/{i}/protection"),
            "The new file does not say whether this via is filled, capped, plugged, or covered. \
             Tell the board maker if it matters.",
        );
    }
    if !through {
        dropped(
            doc,
            &format!("/copper/{i}/layers"),
            "The original board does not say whether this via is a microvia. The new file joins \
             the same layers. Check its kind there.",
        );
    }
}
