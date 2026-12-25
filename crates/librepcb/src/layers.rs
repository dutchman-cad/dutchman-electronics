//! The layers of the board. The proof is in `docs/librepcb/plan.md`, "Layers".

use crate::{bad, sexpr::Node, Version};
use board_model::{Layer, LayerKind, LayerPurpose, ReadError, Side, StackPosition};
use std::collections::BTreeMap;

/// The most inner copper layers we accept.
const MAX_INNER: usize = 62;
/// The most layers one board may name.
const MAX_LAYERS: usize = 256;
/// The thickness of a copper layer, which no file gives.
const COPPER: f64 = 0.035;
/// The board's thickness when the file gives none (version 0.1).
pub const THICKNESS: f64 = 1.6;

/// What lies on a layer of this name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    /// Copper, as an index into the board's layers.
    Copper(usize),
    /// Silkscreen or paste, which is made as it is drawn.
    Made(usize),
    /// A layer that only documents.
    Drawn(usize),
    Mask(Side),
    Edge,
    Cutout,
    PlatedCutout,
    /// Hidden grab areas, which only the editor uses.
    Hidden,
    Unknown,
}

#[derive(Debug)]
pub struct Layers {
    pub list: Vec<Layer>,
    /// The number of copper layers, which are the first of `list`.
    pub copper: usize,
    version: Version,
    by_name: BTreeMap<String, usize>,
    /// The layers that the board prints on its top and on its bottom.
    printed: [Vec<String>; 2],
    all_copper: Option<usize>,
}

impl Layers {
    pub fn new(root: &Node, version: Version, thickness: f64) -> Result<Self, ReadError> {
        let inner = root
            .child("layers")
            .ok_or_else(|| bad("the board has no layers"))?
            .need("inner")?
            .parse::<usize>()
            .ok()
            .filter(|n| *n <= MAX_INNER)
            .ok_or_else(|| bad("the board has an unusable number of inner layers"))?;
        let copper = inner.saturating_add(2);
        // No file gives the depth of a copper layer, so they are evenly spaced.
        let step = (thickness - COPPER) / (inner.saturating_add(1) as f64);
        let list = (0..copper)
            .map(|i| Layer {
                name: match i {
                    0 => "top_cu".to_string(),
                    i if i > inner => "bot_cu".to_string(),
                    i => format!("in{i}_cu"),
                },
                kind: LayerKind::Copper,
                side: match i {
                    0 => Some(Side::Top),
                    i if i > inner => Some(Side::Bottom),
                    _ => None,
                },
                position: Some(StackPosition {
                    depth: step * i as f64,
                    thickness: COPPER,
                }),
                purpose: None,
                pair: None,
                counts: None,
            })
            .collect();
        let printed = |name: &str, side: &str| match root.child(name) {
            Some(list) => list.words.iter().map(|w| w.to_string()).collect(),
            // Version 0.1 has no such list. Its boards print the same two.
            None => vec![format!("{side}_legend"), format!("{side}_names")],
        };
        Ok(Self {
            list,
            copper,
            version,
            by_name: BTreeMap::new(),
            printed: [
                printed("silkscreen_layers_top", "top"),
                printed("silkscreen_layers_bot", "bot"),
            ],
            all_copper: None,
        })
    }

    /// The copper layer of this name.
    pub fn copper(&self, name: &str) -> Option<usize> {
        self.list
            .iter()
            .take(self.copper)
            .position(|l| l.name == name)
    }

    /// The layer that stands for all copper, for holes and pads that go through the board.
    pub fn all_copper(&mut self) -> usize {
        if let Some(layer) = self.all_copper {
            return layer;
        }
        let layer = self.push("all copper layers".into(), LayerKind::Copper, None, None);
        self.all_copper = Some(layer);
        layer
    }

    fn push(
        &mut self,
        name: String,
        kind: LayerKind,
        side: Option<Side>,
        purpose: Option<LayerPurpose>,
    ) -> usize {
        self.list.push(Layer {
            name,
            kind,
            side,
            position: None,
            purpose,
            pair: None,
            counts: None,
        });
        self.list.len().saturating_sub(1)
    }

    /// The layer of this name, made when it is the first use.
    fn named(
        &mut self,
        name: &str,
        kind: LayerKind,
        side: Option<Side>,
        purpose: Option<LayerPurpose>,
    ) -> Result<usize, ReadError> {
        if let Some(layer) = self.by_name.get(name) {
            return Ok(*layer);
        }
        if self.list.len() >= MAX_LAYERS {
            return Err(bad("the board uses too many layers"));
        }
        let layer = self.push(name.to_string(), kind, side, purpose);
        self.by_name.insert(name.to_string(), layer);
        Ok(layer)
    }

    pub fn role(&mut self, name: &str) -> Result<Role, ReadError> {
        if let Some(layer) = self.copper(name) {
            return Ok(Role::Copper(layer));
        }
        // An inner layer that the board does not have.
        if name.ends_with("_cu") {
            return Ok(Role::Unknown);
        }
        let (side, rest) = match name.split_once('_') {
            Some(("top", rest)) => (Some(Side::Top), rest),
            Some(("bot", rest)) => (Some(Side::Bottom), rest),
            Some(("brd", rest)) => (None, rest),
            _ => return Ok(Role::Unknown),
        };
        let Some(side) = side else {
            return Ok(match rest {
                "outlines" => Role::Edge,
                "cutouts" => Role::Cutout,
                "plated_cutouts" => Role::PlatedCutout,
                _ => {
                    let purpose = LayerPurpose::Other(words(rest));
                    Role::Drawn(self.named(name, LayerKind::Other, None, Some(purpose))?)
                }
            });
        };
        let (top, printed) = match side {
            Side::Top => ("top", self.printed.first()),
            Side::Bottom => ("bot", self.printed.last()),
        };
        // Version 0.1 calls the legend `placement`.
        let old = self.version == Version::V0_1;
        let modern = match rest {
            "placement" if old => "legend",
            rest => rest,
        };
        if printed.is_some_and(|p| p.contains(&format!("{top}_{modern}"))) {
            // One silkscreen for each side, whatever the board prints on it.
            let legend = if old { "placement" } else { "legend" };
            let legend = format!("{top}_{legend}");
            return Ok(Role::Made(self.named(
                &legend,
                LayerKind::Silkscreen,
                Some(side),
                None,
            )?));
        }
        let purpose = match modern {
            "stop_mask" => return Ok(Role::Mask(side)),
            "hidden_grab_areas" => return Ok(Role::Hidden),
            "solder_paste" => {
                return Ok(Role::Made(self.named(
                    name,
                    LayerKind::Paste,
                    Some(side),
                    None,
                )?))
            }
            "courtyard" => LayerPurpose::Courtyard,
            "names" => LayerPurpose::Designator,
            "values" => LayerPurpose::Value,
            "package_outlines" => LayerPurpose::ComponentOutline,
            "glue" => LayerPurpose::GluePoints,
            other => LayerPurpose::Other(words(other)),
        };
        // A legend that the board does not print must not share the layer of what it does print.
        let own = if modern == "legend" {
            format!("{name} (not printed)")
        } else {
            name.to_string()
        };
        Ok(Role::Drawn(self.named(
            &own,
            LayerKind::Other,
            Some(side),
            Some(purpose),
        )?))
    }
}

fn words(name: &str) -> String {
    board_model::source_shorts::printable(name).replace('_', " ")
}

/// The layer that a flipped part puts this layer of its footprint on. `None` for inner copper,
/// for which no file shows the answer.
pub fn flipped(name: &str) -> Option<String> {
    if let Some(rest) = name.strip_prefix("top_") {
        Some(format!("bot_{rest}"))
    } else if let Some(rest) = name.strip_prefix("bot_") {
        Some(format!("top_{rest}"))
    } else if name.starts_with("brd_") {
        Some(name.to_string())
    } else {
        None
    }
}
