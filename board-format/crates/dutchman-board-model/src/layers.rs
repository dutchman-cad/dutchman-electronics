//! Layers, stackup, and board appearance.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{object, Color, Id, Side};

/// The physical or documentary kind of a layer.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    Copper,
    Dielectric,
    SolderMask,
    Paste,
    Silkscreen,
    Fabrication,
    Courtyard,
    Outline,
    Mechanical,
    /// The role is unresolved; the source identity and geometry are kept (note `layer.unmapped`).
    Unclassified,
}

/// A purpose of a layer, independent of its display name.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LayerRole {
    Assembly,
    Dimensions,
    Adhesive,
    Stiffener,
    Bend,
    Route,
    /// A user-defined purpose.
    User(String),
}

/// What a copper layer carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CopperType {
    Signal,
    Plane,
    Mixed,
}

/// The drawing polarity of a plane layer. Negative polarity is not a different material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Polarity {
    Positive,
    Negative,
}

/// Where a layer's kind and role came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "origin", rename_all = "snake_case", deny_unknown_fields)]
pub enum MappingOrigin {
    /// The source states the semantics itself.
    Source,
    /// An explicit user mapping.
    User,
    /// No mapping; the layer is unclassified.
    Unmapped,
}

object! {
    /// A layer. Logical order is distinct from physical stack order.
    pub struct Layer {
        /// The layer's name or numeric identity in its source.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub source_id: Option<String>,
        pub kind: LayerKind,
        pub side: Side,
        /// Purpose roles, a sorted unique set.
        #[serde(default)]
        pub roles: BTreeSet<LayerRole>,
        /// The layer this one is paired with (a through-via partner, a mask for a copper layer).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub paired_layer: Option<Id>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub copper_type: Option<CopperType>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub polarity: Option<Polarity>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub mapping_origin: Option<MappingOrigin>,
    }
}

object! {
    /// One physical stratum of the stack. Strata are listed top to bottom. Unknown fields stay
    /// absent; nothing is invented.
    pub struct Stratum {
        /// Unique within the stackup.
        pub id: Id,
        /// The layer this stratum realizes, when it has one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub layer: Option<Id>,
        /// Signed Z of its upper face, millimeters; 0 is the top laminate datum.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub z_top: Option<f64>,
        /// Signed Z of its lower face, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub z_bottom: Option<f64>,
        /// Thickness in millimeters; positive.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub thickness: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub material: Option<String>,
        /// Whether a dielectric sheet is a core or a prepreg, in the source's own word.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub dielectric_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub dielectric_constant: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub loss_tangent: Option<f64>,
        /// Copper weight in ounces per square foot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub copper_weight_oz: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub finish: Option<String>,
    }
}

/// The physical stack, top to bottom.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stackup {
    /// The nominal board thickness the source declares, millimeters. Kept apart from the sum of
    /// the strata; disagreement is a finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal_thickness: Option<f64>,
    #[serde(default)]
    pub strata: Vec<Stratum>,
    /// Whether the board maker must hold the dielectrics to the stated values. Absent means the
    /// source does not ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_controlled: Option<bool>,
    /// Whether the board has a connector made of its edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_connector: Option<bool>,
    /// Whether that edge connector is beveled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bevelled_edge_connector: Option<bool>,
    /// Whether the board edge has castellated pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub castellated_pads: Option<bool>,
    /// Whether the board edge is plated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_plating: Option<bool>,
}

/// Appearance of the board, separate from stack materials. Each part is absent when the source
/// does not say.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    /// Solder mask color by side (`top`, `bottom`).
    #[serde(default)]
    pub solder_mask: BTreeMap<Side, Color>,
    /// Silkscreen color by side.
    #[serde(default)]
    pub silkscreen: BTreeMap<Side, Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_finish: Option<Color>,
    /// The color of the board edge (the substrate).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board_edge: Option<Color>,
}
