//! The design rules that shape mask, paste, and vias. Proof: `docs/librepcb/plan.md`, "Rules".

use crate::{bad, notes::Tally, sexpr::Node, Version};
use board_model::ReadError;

/// A share of a size, kept between two lengths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ratio {
    ratio: f64,
    min: f64,
    max: f64,
}

impl Ratio {
    fn new(ratio: f64, min: f64, max: f64) -> Result<Self, ReadError> {
        if ratio < 0.0 || min < 0.0 || max < min {
            return Err(bad("a design rule has a minimum above its maximum"));
        }
        Ok(Self { ratio, min, max })
    }

    pub fn of(&self, size: f64) -> f64 {
        (size * self.ratio).max(self.min).min(self.max)
    }

    /// The one value it gives for every size, if it does.
    pub fn fixed(&self) -> Option<f64> {
        if self.ratio == 0.0 || self.min == self.max {
            Some(self.min)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub mask: Ratio,
    pub paste: Ratio,
    pub via_ring: Ratio,
    /// The largest via drill that the mask covers.
    pub tented_drill: f64,
    /// The drill of a via with `drill auto` on a net class that inherits it.
    pub via_drill: Option<f64>,
    /// Pads have another shape on inner layers, which we do not know.
    pub inner_auto: bool,
}

pub fn read(root: &Node, version: Version, tally: &mut Tally) -> Result<Rules, ReadError> {
    let rules = root
        .child("design_rules")
        .ok_or_else(|| bad("the board has no design rules"))?;
    if version == Version::V0_1 {
        tally.others(
            rules,
            &[
                "name",
                "description",
                "stopmask_clearance_ratio",
                "stopmask_clearance_min",
                "stopmask_clearance_max",
                "stopmask_max_via_drill_diameter",
                "creammask_clearance_ratio",
                "creammask_clearance_min",
                "creammask_clearance_max",
                "restring_pad_ratio",
                "restring_pad_min",
                "restring_pad_max",
                "restring_via_ratio",
                "restring_via_min",
                "restring_via_max",
            ],
        );
    } else {
        tally.others(
            rules,
            &[
                "default_trace_width",
                "default_via_drill_diameter",
                "stopmask_max_via_drill_diameter",
                "stopmask_clearance",
                "solderpaste_clearance",
                "pad_annular_ring",
                "via_annular_ring",
            ],
        );
    }
    let ring = |place: &str| rules.child("pad_annular_ring").and_then(|r| r.get(place));
    // Every published board says `full`: a pad has its own shape on the outer layers.
    if !matches!(ring("outer"), None | Some("full")) {
        tally.assumed(
            1,
            "rule(s) for pads on outer layers that no file explains: each pad keeps its own shape",
        );
    }
    let ratio = |new: &str, old: &str| {
        if version == Version::V0_1 {
            Ratio::new(
                rules.number(&format!("{old}_ratio"))?,
                rules.number(&format!("{old}_min"))?,
                rules.number(&format!("{old}_max"))?,
            )
        } else {
            let rule = rules
                .child(new)
                .ok_or_else(|| bad(format!("the design rules have no {new}")))?;
            Ratio::new(
                rule.number("ratio")?,
                rule.number("min")?,
                rule.number("max")?,
            )
        }
    };
    Ok(Rules {
        mask: ratio("stopmask_clearance", "stopmask_clearance")?,
        paste: ratio("solderpaste_clearance", "creammask_clearance")?,
        via_ring: ratio("via_annular_ring", "restring_via")?,
        tented_drill: rules.length("stopmask_max_via_drill_diameter")?,
        via_drill: match rules.child("default_via_drill_diameter") {
            Some(_) => Some(rules.positive("default_via_drill_diameter")?),
            None => None,
        },
        inner_auto: ring("inner") != Some("full"),
    })
}
