//! Routes, zones, copper regions, and keepouts.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{object, Id, NetRef, ObjectRef};
use crate::geometry::{Path, Region};
use crate::pads::Thermal;

/// The width of a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Width {
    /// One width in millimeters.
    Fixed { width: f64 },
    /// Widths at normalized positions `[0, 1]` along the path, in order.
    Profile { stations: Vec<WidthStation> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WidthStation {
    pub position: f64,
    pub width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    Round,
    Flat,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Join {
    Round,
    Miter,
    Bevel,
}

object! {
    /// A track: an ordered path with a net, a layer, and a width. True lines, arcs, and Béziers
    /// stay exact.
    pub struct Route {
        #[serde(default)]
        pub net: NetRef,
        pub layer: Id,
        pub path: Path,
        pub width: Width,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub cap: Option<Cap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub join: Option<Join>,
        /// The component whose footprint the line or arc is part of, when it is one. It is then
        /// a drawn copper shape of that footprint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub owner: Option<ObjectRef>,
    }
}

/// How equal-priority zones resolve. Preserved from the source; never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TieBehavior {
    /// The source says the order of equal priorities is its file order.
    SourceOrder,
    /// The source says an equal priority has no defined winner.
    Undefined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FillStyle {
    Solid,
    Hatched,
    Outline,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hatch {
    /// Pitch, millimeters.
    pub pitch: f64,
    /// Degrees.
    pub angle: f64,
    /// Line width, millimeters.
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IslandRemoval {
    pub enabled: bool,
    /// Smallest island area kept, square millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_area: Option<f64>,
}

/// Whether a saved fill matches the zone intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FillValidity {
    Current,
    Stale,
    Unknown,
}

/// A saved fill result. It never replaces the zone intent; refilling changes it and is reported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilledResult {
    pub validity: FillValidity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_version: Option<String>,
    /// SHA-256 of the fill input, lowercase hexadecimal, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_digest: Option<String>,
    /// Exact filled regions by layer ID.
    #[serde(default)]
    pub regions: BTreeMap<Id, Vec<Region>>,
}

object! {
    /// A copper pour: the as-designed boundary and rules, plus an optional saved fill.
    pub struct Zone {
        #[serde(default)]
        pub net: NetRef,
        /// Layers the pour is on, a sorted unique set.
        pub layers: BTreeSet<Id>,
        /// The as-designed outer boundary and holes, local to the board.
        pub boundary: Vec<Region>,
        /// Explicit precedence. Absent means unknown; equal values use `tie`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub priority: Option<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub tie: Option<TieBehavior>,
        /// Clearance, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub clearance: Option<f64>,
        /// Minimum feature width, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub min_width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub thermal: Option<Thermal>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub island_removal: Option<IslandRemoval>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub hatch: Option<Hatch>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fill_style: Option<FillStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fill: Option<FilledResult>,
    }
}

object! {
    /// A plain copper shape (a solid fill or polygon on a copper layer). It is not a pour: it
    /// has no fill rules, engine, or validity, and must not be turned into one.
    pub struct CopperRegion {
        #[serde(default)]
        pub net: NetRef,
        pub layer: Id,
        pub regions: Vec<Region>,
        /// The component whose footprint the shape is part of, when it is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub owner: Option<ObjectRef>,
    }
}

/// A class of object a keepout or rule can affect.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ObjectClass {
    Track,
    Via,
    Pad,
    Pour,
    Component,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Restriction {
    Prohibit,
    Allow,
}

object! {
    /// A spatial rule area. It holds no copper.
    pub struct Keepout {
        /// Layer scope, a sorted unique set. Empty means every layer.
        #[serde(default)]
        pub layers: BTreeSet<Id>,
        pub regions: Vec<Region>,
        /// Affected object classes, a sorted unique set.
        pub affects: BTreeSet<ObjectClass>,
        pub restriction: Restriction,
        /// Rules (by ID) that apply inside the area in place of the board rules.
        #[serde(default)]
        pub rule_overrides: BTreeSet<Id>,
        /// The component whose footprint the area is part of, when it is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub owner: Option<ObjectRef>,
    }
}
