//! The paths of notes, taken apart.
//!
//! A path starts at the source board, such as `/copper/3/owner`, or at the neutral document,
//! such as `/boards/board/routes/copper-3`. In the document, an ID holds the place that the
//! object has in the source.
#![allow(dead_code)]

use board_model::{Board, CopperItem, Graphic};
use dutchman_board_core::{Note, Severity};
use std::collections::BTreeSet;

/// The parts of a JSON pointer (RFC 6901), with `~1` and `~0` as `/` and `~` again.
pub fn parts(path: &str) -> Vec<String> {
    let mut parts = path.split('/').map(|part| {
        // In this order, so that `~01` becomes `~1`.
        part.replace("~1", "/").replace("~0", "~")
    });
    // What stands before the first `/` is not a part.
    parts.next();
    parts.collect()
}

/// The objects of the source that notes name, by their places there.
#[derive(Debug, Default)]
pub struct Named {
    pub copper: BTreeSet<usize>,
    pub graphics: BTreeSet<usize>,
    pub texts: BTreeSet<usize>,
    pub parts: BTreeSet<usize>,
    /// The parts among them that a note names whole. What belongs to them goes with them.
    pub whole_parts: BTreeSet<usize>,
    pub layers: BTreeSet<usize>,
    /// By the names in the source.
    pub nets: BTreeSet<String>,
}

impl Named {
    /// What the notes about a loss name. A note about nothing lost excuses nothing, and neither
    /// does a short that the source has itself: the command reports those as `legacy.unclassified`.
    pub fn by(notes: &[Note], board: &Board) -> Named {
        let mut named = Named::default();
        for note in notes {
            if note.severity == Severity::Info || note.code == "legacy.unclassified" {
                continue;
            }
            for path in &note.field_paths {
                named.add(&parts(path), board);
            }
        }
        named.follow(board);
        named
    }

    fn add(&mut self, parts: &[String], board: &Board) {
        if let [list, place, ..] = parts {
            if let Ok(place) = place.parse::<usize>() {
                let whole = parts.len() == 2;
                match list.as_str() {
                    "copper" => self.copper.extend([place]),
                    "graphics" => self.graphics.extend([place]),
                    "texts" => self.texts.extend([place]),
                    "components" => {
                        self.parts.extend([place]);
                        self.whole_parts.extend(whole.then_some(place));
                    }
                    "layers" if whole => self.layers.extend([place]),
                    "pours" if whole => self.pour(place, board),
                    _ => {}
                }
                return;
            }
        }
        for (i, part) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            if let Some(net) = part.strip_prefix("net-").filter(|_| last) {
                self.nets.insert(net.to_string());
            }
            let Some((kind, place)) = part.rsplit_once('-') else {
                continue;
            };
            let Ok(place) = place.parse::<usize>() else {
                continue;
            };
            match kind {
                "copper" | "pad" | "loose-component" | "loose-footprint" => {
                    self.copper.insert(place);
                }
                "graphic" => self.graphics.extend([place]),
                "text" | "copper-text" => self.texts.extend([place]),
                "component" if last => {
                    self.parts.extend([place]);
                    self.whole_parts.extend([place]);
                }
                "component" if parts[i + 1] == "designator" => self.parts.extend([place]),
                "layer" if last => self.layers.extend([place]),
                "pour" => self.pour(place, board),
                _ => {}
            }
        }
    }

    fn pour(&mut self, pour: usize, board: &Board) {
        let copper = board.pours.get(pour).map(|pour| &pour.copper);
        self.copper.extend(copper.into_iter().flatten());
    }

    /// Whoever names a layer or a net names what is on it, and whoever names a part names its
    /// pads and its texts.
    fn follow(&mut self, board: &Board) {
        let gone: BTreeSet<&str> = self
            .whole_parts
            .iter()
            .filter_map(|&part| board.components.get(part))
            .map(|part| part.designator.as_str())
            .collect();
        for (i, item) in board.copper.iter().enumerate() {
            let layer = match item {
                CopperItem::Track { layer, .. }
                | CopperItem::TrackArc { layer, .. }
                | CopperItem::Pad { layer, .. }
                | CopperItem::PolygonPad { layer, .. }
                | CopperItem::Region { layer, .. } => Some(layer),
                CopperItem::Via { .. } => None,
            };
            let of_part = match item {
                CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                    owner.as_deref().is_some_and(|owner| gone.contains(owner))
                }
                _ => false,
            };
            let on_net = item.net().is_some_and(|net| self.nets.contains(net));
            if of_part || on_net || layer.is_some_and(|layer| self.layers.contains(layer)) {
                self.copper.insert(i);
            }
        }
        for (i, item) in board.graphics.iter().enumerate() {
            let (Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. }) = item;
            if self.layers.contains(layer) {
                self.graphics.insert(i);
            }
        }
        for (i, text) in board.texts.iter().enumerate() {
            let of_part = text
                .component
                .is_some_and(|part| self.whole_parts.contains(&part));
            if of_part || self.layers.contains(&text.layer) {
                self.texts.insert(i);
            }
        }
    }
}
