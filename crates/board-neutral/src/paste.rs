//! Solder paste of pads, in the form the solder mask has: a margin on the paste layer of a side,
//! which says when it comes from the board's rule. A pad without a hole has paste on the side of
//! its copper; a pad with a hole may have it on either side or both.
use crate::mask;
use board_model as b;
use dutchman_board_core::{Note, Refusal, Stage};
use dutchman_board_model as n;

const SIDES: [b::Side; 2] = [b::Side::Top, b::Side::Bottom];

/// The paste layers of the board, and how many pads took the board's expansion.
pub(crate) struct Pastes<'a> {
    board: &'a b::Board,
    /// Layer IDs, top and bottom.
    layers: [Option<String>; 2],
    rule: Option<f64>,
    /// The ratio of the board's rule, when it has one.
    rule_ratio: Option<f64>,
    pads: usize,
    /// Pads with paste that has no face to go on.
    faceless: usize,
}

/// The face a pad has its copper on.
fn face(board: &b::Board, pad: usize) -> Option<b::Side> {
    let (b::CopperItem::Pad { layer, .. } | b::CopperItem::PolygonPad { layer, .. }) =
        board.copper.get(pad)?
    else {
        return None;
    };
    board.layers.get(*layer)?.side
}

impl<'a> Pastes<'a> {
    /// Finds the paste layer of each side. A board that lists none gets those that a pad needs.
    /// A part on the bottom is described as if it were on top, so a board with paste gets both.
    pub(crate) fn new(board: &'a b::Board, out: &mut n::Board) -> Result<Pastes<'a>, Refusal> {
        let mut layers = [None, None];
        if !board.pad_paste.is_empty() || !board.hole_paste.is_empty() {
            for (id, side) in layers.iter_mut().zip(SIDES) {
                *id = Some(mask::face_layer(board, b::LayerKind::Paste, side, out)?);
            }
        }
        Ok(Pastes {
            board,
            layers,
            rule: None,
            rule_ratio: None,
            pads: 0,
            faceless: 0,
        })
    }

    /// Writes the paste of one pad. `flip` is true for a footprint on the bottom, whose layers
    /// are described as if it were placed on the top.
    pub(crate) fn pad(&mut self, pad: usize, flip: bool, stack: &mut n::Padstack) {
        let mut ruled = false;
        let footprint = self.board.footprint_paste.contains(&pad);
        if let Some(paste) = self.board.pad_paste.get(&pad) {
            if let Some(side) = face(self.board, pad) {
                ruled |= self.on_side(*paste, side, (flip, footprint), stack);
            } else if *paste != b::PadPaste::Off {
                self.faceless += 1;
            }
        }
        if let Some(faces) = self.board.hole_paste.get(&pad) {
            for (paste, side) in faces.iter().zip(SIDES) {
                if let Some(paste) = paste {
                    ruled |= self.on_side(*paste, side, (flip, footprint), stack);
                }
            }
        }
        if ruled {
            self.pads += 1;
        }
    }

    /// Writes what one side of the board says about the paste of a pad. True when it follows the
    /// board's rule.
    fn on_side(
        &mut self,
        paste: b::PadPaste,
        side: b::Side,
        (flip, footprint): (bool, bool),
        stack: &mut n::Padstack,
    ) -> bool {
        let [top, bottom] = &self.layers;
        let layer = if (side == b::Side::Top) != flip {
            top
        } else {
            bottom
        };
        let Some(layer) = layer else {
            return false;
        };
        let (expansion, ratio, inherited_from) = match paste {
            b::PadPaste::Off => {
                stack.layers.insert(layer.clone(), n::LayerShape::NoCopper);
                return false;
            }
            b::PadPaste::Own(expansion) => (
                expansion,
                None,
                footprint.then_some(n::Inheritance::Footprint),
            ),
            // A footprint that sets a ratio of zero still has the board's expansion.
            b::PadPaste::Rule(expansion) if footprint => {
                (expansion, None, Some(n::Inheritance::Footprint))
            }
            b::PadPaste::Rule(expansion) => {
                self.rule = Some(expansion);
                (expansion, None, Some(n::Inheritance::BoardRule))
            }
            b::PadPaste::Scaled {
                expansion,
                ratio,
                ruled,
            } => {
                if ruled {
                    self.rule = Some(expansion);
                    self.rule_ratio = Some(ratio);
                }
                let from = if ruled {
                    Some(n::Inheritance::BoardRule)
                } else {
                    footprint.then_some(n::Inheritance::Footprint)
                };
                (expansion, Some(ratio), from)
            }
        };
        stack.margins.insert(
            layer.clone(),
            n::Margin {
                absolute: Some(expansion),
                ratio,
                order: None,
                inherited_from,
            },
        );
        inherited_from == Some(n::Inheritance::BoardRule)
    }

    /// Says what became of the board's expansion, which the document has no field for.
    pub(crate) fn finish(&self, doc: &mut n::Document) {
        if self.faceless > 0 {
            let message = format!(
                "The solder paste of {} pad(s) is missing from the new file, because the pads are \
                 not on the top or bottom copper alone, so nothing says which side it is on.",
                self.faceless
            );
            crate::dropped(doc, "/pad_paste", message);
        }
        let Some(expansion) = self.rule else {
            return;
        };
        let ratio = self.rule_ratio.map_or_else(String::new, |ratio| {
            format!(" and its ratio of {ratio} of the pad's size")
        });
        doc.notes.push(
            Note::new(
                "target.intent_flattened",
                Stage::Encode,
                format!(
                    "The board's solder paste expansion of {expansion:.4} mm{ratio} was applied to \
                     {} pad(s) without a value of their own.",
                    self.pads
                ),
            )
            .with_path("/pad_paste"),
        );
    }
}
