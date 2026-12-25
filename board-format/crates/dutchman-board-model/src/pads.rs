//! Padstacks, pads, drill operations, and vias.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{object, Id, NetRef, Side};
use crate::geometry::{Point, Region};

/// How one shape of a padstack is combined in a custom pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShapeOp {
    Union,
    Difference,
}

/// A corner of a rectangle, viewed from above in the pad's local frame.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

/// A pad shape in its local frame, millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    Circle {
        diameter: f64,
    },
    /// Obround: a rectangle with fully rounded short ends.
    Oval {
        width: f64,
        height: f64,
    },
    Rectangle {
        width: f64,
        height: f64,
    },
    /// `corner_radius` is in millimeters; `corner_radius_ratio` is a fraction of the shorter side.
    /// Give the one the source states.
    RoundedRectangle {
        width: f64,
        height: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corner_radius: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corner_radius_ratio: Option<f64>,
        /// Which corners are rounded; absent means all four.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corners: Option<BTreeSet<Corner>>,
    },
    ChamferedRectangle {
        width: f64,
        height: f64,
        /// Chamfer size in millimeters.
        chamfer: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corners: Option<BTreeSet<Corner>>,
    },
    /// An isosceles trapezoid: `width` along the bottom edge, `top_width` along the top edge.
    Trapezoid {
        width: f64,
        top_width: f64,
        height: f64,
    },
    /// A polygon of straight edges, counterclockwise, closed implicitly.
    Polygon {
        points: Vec<Point>,
    },
    /// Ordered unions and differences of exact regions, which may carry holes.
    Custom {
        operations: Vec<CustomOperation>,
    },
}

/// One step of a custom shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomOperation {
    pub op: ShapeOp,
    pub region: Region,
}

/// A shape on one layer of a padstack, with its local offset and rotation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayerShape {
    /// Copper (or mask or paste opening) of this shape.
    Shape {
        shape: Shape,
        /// Offset of the shape from the pad center, millimeters.
        #[serde(default)]
        offset: Point,
        /// Degrees, counterclockwise.
        #[serde(default)]
        rotation: f64,
    },
    /// The padstack deliberately has nothing on this layer.
    NoCopper,
}

/// How a pad connects to a pour on one layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThermalMode {
    Inherit,
    Solid,
    Relief,
    None,
}

/// Thermal connection on one layer. Absent fields are unknown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Thermal {
    pub mode: ThermalMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoke_count: Option<u32>,
    /// Degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoke_angle: Option<f64>,
    /// Millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoke_width: Option<f64>,
    /// Millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
}

/// Where an inherited value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Inheritance {
    Instance,
    Footprint,
    BoardRule,
}

/// The order in which absolute and ratio paste margins apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarginOrder {
    AbsoluteThenRatio,
    RatioThenAbsolute,
    /// The source does not define the order.
    Unresolved,
}

/// A mask or paste margin on one layer. A missing margin is unknown, not zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Margin {
    /// Absolute margin in millimeters (positive grows the opening).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absolute: Option<f64>,
    /// Ratio margin as a fraction of the pad size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<MarginOrder>,
    /// Where the value is inherited from, when it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_from: Option<Inheritance>,
}

/// A per-layer description of a pad or via. A layer missing from `layers` is unknown, not
/// automatically the top shape. Paste-only and mask-only pads are legal.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Padstack {
    /// Shape or no-copper state by layer ID.
    #[serde(default)]
    pub layers: BTreeMap<Id, LayerShape>,
    /// Thermal connection by copper layer ID.
    #[serde(default)]
    pub thermal: BTreeMap<Id, Thermal>,
    /// Clearance override in millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// Mask and paste margins by mask or paste layer ID.
    #[serde(default)]
    pub margins: BTreeMap<Id, Margin>,
    /// Whether the mask covers the pad, by mask layer ID. A drawn opening in `layers` is
    /// distinct from a computed expansion.
    #[serde(default)]
    pub tenting: BTreeMap<Id, bool>,
}

/// Whether a hole is plated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Plating {
    Plated,
    Unplated,
    #[default]
    Unknown,
}

/// Whether a diameter is the finished hole or the drill tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SizeMeaning {
    Finished,
    Tool,
}

/// The cross-section of a drill operation, millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DrillProfile {
    Round {
        diameter: f64,
    },
    /// A slot with `width` across and `length` overall, rotated by `rotation` degrees.
    Slot {
        width: f64,
        length: f64,
        #[serde(default)]
        rotation: f64,
    },
    Square {
        size: f64,
        #[serde(default)]
        rotation: f64,
    },
    /// An exact custom profile.
    Custom {
        region: Region,
    },
}

/// The span of a drill, by explicit layer references. A partial span of unknown extent stays
/// `unknown`; it is never turned into a through hole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DrillSpan {
    Through,
    /// From `start` layer to `end` layer: blind or buried.
    Layers {
        start: Id,
        end: Id,
    },
    /// A physical depth in millimeters from the `start` layer.
    Depth {
        start: Id,
        depth: f64,
    },
    Unknown,
}

/// What a back-drill stops at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BackdrillStop {
    Layer { layer: Id },
    Depth { depth: f64 },
}

/// A back-drill of an original bore.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Backdrill {
    /// The drill ID of the original bore.
    pub bore: Id,
    pub entry_side: Side,
    /// Tool diameter, millimeters.
    pub tool_diameter: f64,
    pub stop: BackdrillStop,
    /// The remaining stub the design allows, millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stub: Option<f64>,
}

/// A drill operation: a pad's or via's hole, or a stand-alone hole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Drill {
    /// Unique among all drill operations of the board.
    pub id: Id,
    pub profile: DrillProfile,
    /// Offset from the pad or via center, millimeters.
    #[serde(default)]
    pub offset: Point,
    #[serde(default)]
    pub plating: Plating,
    /// Plating thickness, millimeters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plating_thickness: Option<f64>,
    /// Whether the diameter is the finished hole or the tool, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_meaning: Option<SizeMeaning>,
    pub span: DrillSpan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrill: Option<Backdrill>,
}

object! {
    /// A pad of a footprint, in the footprint's local frame. Its net belongs to the component
    /// that places the footprint.
    pub struct Pad {
        /// The pad number or pin name. An empty string states that the pad has no number;
        /// absent means unknown, because the source does not supply it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub number: Option<String>,
        /// Pin function, when the source states it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub function: Option<String>,
        /// Local position, millimeters, and rotation in degrees.
        pub position: Point,
        #[serde(default)]
        pub rotation: f64,
        pub padstack: Padstack,
        #[serde(default)]
        pub drills: Vec<Drill>,
    }
}

/// The type of a via.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViaType {
    Through,
    Blind,
    Buried,
    Micro,
    #[default]
    Unknown,
}

/// How a via is filled, in one word. [`ViaProtection`] says it property by property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViaFill {
    Plugged,
    Filled,
    Capped,
}

/// One property of a via for each side of the board. Absent means unknown, not no.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViaSides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<bool>,
}

impl ViaSides {
    /// Whether neither side says anything.
    pub fn is_unknown(&self) -> bool {
        *self == Self::default()
    }

    /// Whether both sides say this.
    pub fn both(&self, value: bool) -> bool {
        self.top == Some(value) && self.bottom == Some(value)
    }
}

/// How a via is protected: each property is yes, no, or unknown, on its own. None of them follows
/// from another, from the padstack's tenting, or from a setting of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViaProtection {
    /// Whether material fills the barrel over the whole span of the via.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filled: Option<bool>,
    /// Whether metal caps close the ends of the barrel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capped: Option<bool>,
    /// Whether a plug closes the barrel from this side.
    #[serde(default, skip_serializing_if = "ViaSides::is_unknown")]
    pub plugged: ViaSides,
    /// Whether a protective cover lies over the via on this side. Tenting with solder mask is a
    /// setting of the padstack.
    #[serde(default, skip_serializing_if = "ViaSides::is_unknown")]
    pub covered: ViaSides,
}

impl ViaProtection {
    /// Whether every property is unknown.
    pub fn is_unknown(&self) -> bool {
        *self == Self::default()
    }
}

/// A connected span between two layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerSpan {
    pub start: Id,
    pub end: Id,
}

object! {
    /// A via.
    pub struct Via {
        #[serde(default)]
        pub net: NetRef,
        pub position: Point,
        pub via_type: ViaType,
        pub padstack: Padstack,
        #[serde(default)]
        pub drills: Vec<Drill>,
        /// The layers the via connects. Absent means unknown, not through.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub span: Option<LayerSpan>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fill: Option<ViaFill>,
        /// Whether the via is filled, capped, plugged, and covered. Absent means unknown.
        #[serde(default, skip_serializing_if = "ViaProtection::is_unknown")]
        pub protection: ViaProtection,
        /// Via IDs of an explicit stack of microvias, bottom to top, when this via is one.
        #[serde(default)]
        pub stack: Vec<Id>,
    }
}
