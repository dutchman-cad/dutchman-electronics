//! A board's own layers as the `layers` command lists them: each layer's name as a layer
//! mapping takes it, what the reader draws it as without a mapping, and how many objects lie on
//! it. Listing reads no geometry into the board model. `read` gives each of these layers the
//! same [`LayerCounts`] in [`crate::Layer::counts`].

use crate::{Layer, LayerKind, LayerPurpose, Side};

/// What the reader draws a layer as when no layer mapping is given.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawnAs {
    /// Copper (or an internal plane) of the stack, numbered from 1 at the top as `copper-N` in a
    /// mapping counts them; `None` when the stack gives the layer no place.
    Copper(Option<usize>),
    /// A layer that stands for every copper layer at once (Altium's Multi-Layer).
    AllCopper,
    /// Silkscreen of a side; `None` for one that names no side.
    Silkscreen(Option<Side>),
    /// Solder mask openings on a side.
    Mask(Side),
    /// Solder paste openings on a side, which only a layer mapping asks for.
    Paste(Side),
    /// The board outline.
    Outline,
    /// Plated drill holes.
    PlatedHoles,
    /// Unplated drill holes.
    UnplatedHoles,
    /// Not drawn: what lies on it is left out (with a note when `read` meets it).
    LeftOut,
}

impl DrawnAs {
    /// The word `layers` prints, in the roles' own words where there is one: `copper-1`,
    /// `copper`, `copper-all`, `silkscreen-top`, `silkscreen`, `mask-bottom`, `paste-top`,
    /// `outline` or `left-out`.
    pub fn name(&self) -> String {
        let side = |s: &Side| match s {
            Side::Top => "top",
            Side::Bottom => "bottom",
        };
        match self {
            Self::Copper(Some(n)) => format!("copper-{n}"),
            Self::Copper(None) => "copper".into(),
            Self::AllCopper => "copper-all".into(),
            Self::Silkscreen(Some(s)) => format!("silkscreen-{}", side(s)),
            Self::Silkscreen(None) => "silkscreen".into(),
            Self::Mask(s) => format!("mask-{}", side(s)),
            Self::Paste(s) => format!("paste-{}", side(s)),
            Self::Outline => "outline".into(),
            Self::PlatedHoles => "plated-holes".into(),
            Self::UnplatedHoles => "unplated-holes".into(),
            Self::LeftOut => "left-out".into(),
        }
    }
}

/// How many objects lie on a layer, counted without reading their geometry.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerCounts {
    /// Straight lines and tracks (and outlines drawn as lines).
    pub lines: usize,
    /// Arcs, circles and track arcs.
    pub arcs: usize,
    /// Filled areas: fills, regions, pours, zones, filled shapes.
    pub areas: usize,
    /// Texts and text boxes that are shown.
    pub texts: usize,
    /// Pads (a pad on several layers counts on each).
    pub pads: usize,
    /// 3D body records stored on this layer.
    pub bodies: usize,
    /// Vias, counted on every copper layer of their span.
    pub vias: usize,
}

impl LayerCounts {
    /// The sum of all counts.
    pub fn total(&self) -> usize {
        self.lines
            .saturating_add(self.arcs)
            .saturating_add(self.areas)
            .saturating_add(self.texts)
            .saturating_add(self.pads)
            .saturating_add(self.bodies)
            .saturating_add(self.vias)
    }
}

/// One layer the file defines.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerListing {
    /// The name exactly as `--layer NAME=ROLE` takes it.
    pub name: String,
    /// What `read` draws it as without a mapping.
    pub drawn_as: DrawnAs,
    /// The side the file gives it, if any.
    pub side: Option<Side>,
    /// The file's own type for it, in words, when the file gives one: an Altium mechanical
    /// layer's kind ("courtyard", "3D body") or "plane" for an internal plane; a KiCad layer's
    /// type ("signal", "user").
    pub kind: Option<String>,
    /// The name of the other layer of its pair (Altium's mechanical layer pairs).
    pub pair: Option<String>,
    /// The name the user gave it, when the file keeps one apart from `name` (KiCad).
    pub user_name: Option<String>,
    /// What the layer is meant for, as [`crate::Layer::purpose`] gives it in `read`; a
    /// `purpose:` layer mapping names it with [`LayerPurpose::key`] and the side.
    pub purpose: Option<LayerPurpose>,
    /// Where its role came from, for a file that gives no layer type of its own: a Gerber set's
    /// artwork file says `attribute`, `job file`, `layer comment` or `file name`; a drill file of
    /// unknown plating says `file name` (KiCad's `-PTH` / `-NPTH`) or `default` (read as
    /// unplated).
    pub role_source: Option<String>,
    pub counts: LayerCounts,
}

/// The copper layers a `copper-N` mapping counts, top first: copper and plane layers with a
/// place in the stack, by depth.
pub fn copper_stack(layers: &[Layer]) -> Vec<&Layer> {
    let mut candidates: Vec<&Layer> = layers
        .iter()
        .filter(|l| matches!(l.kind, LayerKind::Copper | LayerKind::Plane) && l.position.is_some())
        .collect();
    candidates.sort_by(|a, b| {
        a.position
            .map_or(0.0, |p| p.depth)
            .total_cmp(&b.position.map_or(0.0, |p| p.depth))
    });
    candidates
}

/// The `copper-N` number (from 1) of the copper layer at `index` in `layers`, if it has one. Two
/// layers may have one name, so a name does not tell which layer is meant.
pub fn copper_number(layers: &[Layer], index: usize) -> Option<usize> {
    let layer = layers.get(index)?;
    copper_stack(layers)
        .iter()
        .position(|l| std::ptr::eq(*l, layer))
        .map(|i| i.saturating_add(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StackPosition;

    #[test]
    fn names_follow_the_roles_and_copper_counts_by_depth() {
        let layer = |name: &str, depth: Option<f64>| Layer {
            name: name.into(),
            kind: LayerKind::Copper,
            side: None,
            position: depth.map(|depth| StackPosition {
                depth,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        };
        let layers = [
            layer("Bottom", Some(1.5)),
            layer("Top", Some(0.0)),
            layer("All", None),
        ];
        assert_eq!(copper_number(&layers, 0), Some(2));
        assert_eq!(copper_number(&layers, 1), Some(1));
        assert_eq!(copper_number(&layers, 2), None);
        assert_eq!(copper_number(&layers, 3), None);
        // Two layers with one name keep a number each.
        let twins = [layer("Copper", Some(1.5)), layer("Copper", Some(0.0))];
        assert_eq!(copper_number(&twins, 0), Some(2));
        assert_eq!(copper_number(&twins, 1), Some(1));
        assert_eq!(DrawnAs::Copper(Some(2)).name(), "copper-2");
        assert_eq!(DrawnAs::Mask(Side::Bottom).name(), "mask-bottom");
        assert_eq!(
            DrawnAs::Silkscreen(Some(Side::Top)).name(),
            "silkscreen-top"
        );
        assert_eq!(DrawnAs::PlatedHoles.name(), "plated-holes");
        assert_eq!(DrawnAs::UnplatedHoles.name(), "unplated-holes");
        assert_eq!(DrawnAs::LeftOut.name(), "left-out");
        let counts = LayerCounts {
            lines: 1,
            pads: 2,
            bodies: 4,
            vias: 4,
            ..LayerCounts::default()
        };
        assert_eq!(counts.total(), 11);
    }
}
