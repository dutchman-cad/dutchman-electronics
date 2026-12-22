//! Solder paste of pads without a hole, in the form the solder mask has: a margin on the paste
//! layer of the pad's side, which says when it comes from the board's rule.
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
    pads: usize,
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
        if !board.pad_paste.is_empty() {
            for (id, side) in layers.iter_mut().zip(SIDES) {
                *id = Some(mask::face_layer(board, b::LayerKind::Paste, side, out)?);
            }
        }
        Ok(Pastes {
            board,
            layers,
            rule: None,
            pads: 0,
        })
    }

    /// Writes the paste of one pad. `flip` is true for a footprint on the bottom, whose layers
    /// are described as if it were placed on the top.
    pub(crate) fn pad(&mut self, pad: usize, flip: bool, stack: &mut n::Padstack) {
        let Some(paste) = self.board.pad_paste.get(&pad) else {
            return;
        };
        let Some(side) = face(self.board, pad) else {
            return;
        };
        let [top, bottom] = &self.layers;
        let layer = if (side == b::Side::Top) != flip {
            top
        } else {
            bottom
        };
        let Some(layer) = layer else {
            return;
        };
        let (expansion, inherited_from) = match *paste {
            b::PadPaste::Off => {
                stack.layers.insert(layer.clone(), n::LayerShape::NoCopper);
                return;
            }
            b::PadPaste::Own(expansion) => (expansion, None),
            b::PadPaste::Rule(expansion) => {
                self.rule = Some(expansion);
                self.pads += 1;
                (expansion, Some(n::Inheritance::BoardRule))
            }
        };
        stack.margins.insert(
            layer.clone(),
            n::Margin {
                absolute: Some(expansion),
                ratio: None,
                order: None,
                inherited_from,
            },
        );
    }

    /// Says what became of the board's expansion, which the document has no field for.
    pub(crate) fn finish(&self, doc: &mut n::Document) {
        let Some(expansion) = self.rule else {
            return;
        };
        doc.notes.push(
            Note::new(
                "target.intent_flattened",
                Stage::Encode,
                format!(
                    "The board's solder paste expansion of {expansion:.4} mm was applied to {} \
                     pad(s) without a value of their own.",
                    self.pads
                ),
            )
            .with_path("/pad_paste"),
        );
    }
}
