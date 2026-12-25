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

/// Fields of an object that say nothing of where it has copper or ink. A note about one of these
/// does not excuse that the object is gone.
const NOT_THE_SHAPE: &[&str] = &[
    "attributes",
    "clearance",
    "locked",
    "margins",
    "min_width",
    "name",
    "net",
    "number",
    "owner",
    "priority",
    "size_meaning",
    "source_ref",
    "style",
    "thermal",
    "tie",
];

/// The objects of the source that notes name, by their places there.
#[derive(Debug, Default)]
pub struct Named {
    /// The copper that may be gone, or have another shape.
    pub copper: BTreeSet<usize>,
    /// The copper that may be on no net.
    pub netless: BTreeSet<usize>,
    pub graphics: BTreeSet<usize>,
    pub texts: BTreeSet<usize>,
    /// The parts that may be gone, or have another designator.
    pub parts: BTreeSet<usize>,
    /// The parts among them that a note names whole. What belongs to them goes with them.
    pub whole_parts: BTreeSet<usize>,
    /// The layers that are left out with all that is on them.
    pub layers: BTreeSet<usize>,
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
        if let [list, place, fields @ ..] = parts {
            if let Ok(place) = place.parse::<usize>() {
                self.in_source(list, place, fields);
                return;
            }
        }
        for (i, part) in parts.iter().enumerate() {
            let fields = parts.get(i + 1..).unwrap_or_default();
            // The name of a net may look like the ID of another object.
            if part.starts_with("net-") {
                return;
            }
            let Some((kind, place)) = part.rsplit_once('-') else {
                continue;
            };
            let Ok(place) = place.parse::<usize>() else {
                continue;
            };
            let shape = !fields
                .iter()
                .any(|field| NOT_THE_SHAPE.contains(&field.as_str()));
            match kind {
                "copper" | "pad" if fields.last().is_some_and(|field| field == "net") => {
                    self.netless.insert(place);
                }
                "copper" | "pad" if shape => {
                    self.copper.insert(place);
                }
                // The part or the footprint that is added for a pad, whole.
                "loose-component" | "loose-footprint" if fields.is_empty() => {
                    self.copper.insert(place);
                }
                "graphic" if shape => {
                    self.graphics.insert(place);
                }
                "text" | "copper-text" if shape => {
                    self.texts.insert(place);
                }
                "component" if fields.is_empty() => {
                    self.parts.insert(place);
                    self.whole_parts.insert(place);
                }
                "component" if fields.iter().any(|field| field == "designator") => {
                    self.parts.insert(place);
                }
                "layer" if fields.is_empty() => {
                    self.layers.insert(place);
                }
                "pour" if shape => self.pour(place, board),
                _ => {}
            }
        }
    }

    /// A path that starts at the source: `/copper/3`, with the fields that follow.
    fn in_source(&mut self, list: &str, place: usize, fields: &[String]) {
        let whole = fields.is_empty();
        let field = fields.first().map(String::as_str);
        match list {
            // The other fields that notes name, such as the owner, the number, the protection, and
            // the layers of a via whose kind is unknown, leave the copper as it is.
            "copper" if whole || matches!(field, Some("inner" | "size")) => {
                self.copper.insert(place);
            }
            "graphics" if whole => {
                self.graphics.insert(place);
            }
            "texts" if whole => {
                self.texts.insert(place);
            }
            "components" if whole => {
                self.parts.insert(place);
                self.whole_parts.insert(place);
            }
            "components" if field == Some("designator") => {
                self.parts.insert(place);
            }
            // A note about a layer of the source is about its purpose or its place in the stack,
            // and one about a pour is about its settings. The copper on both stays.
            _ => {}
        }
    }

    fn pour(&mut self, pour: usize, board: &Board) {
        let copper = board.pours.get(pour).map(|pour| &pour.copper);
        self.copper.extend(copper.into_iter().flatten());
    }

    /// Whoever names a layer names what is on it, and whoever names a part names its pads and its
    /// texts. A note about a net does not: it says that the net loses copper, and not which.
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
            if of_part || layer.is_some_and(|layer| self.layers.contains(layer)) {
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
