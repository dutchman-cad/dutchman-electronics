//! Nets, rules, footprints, components, variants, groups, bodies, and resources.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::annotations::{Graphic, Text};
use crate::common::Color;
use crate::common::{object, Id, ObjectKind, ObjectRef, Placement, Transform3};
use crate::geometry::{Point, Region};
use crate::pads::Pad;
use crate::routing::Keepout;

/// A pad of a component, named by component and pad ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PinRef {
    pub component: Id,
    pub pad: Id,
}

object! {
    /// A net. Pad and via nets are first-class; they are not inferred from touching copper.
    pub struct Net {
        /// The net's name; names may change and are not identity.
        pub net_name: String,
        #[serde(default)]
        pub aliases: BTreeSet<String>,
        /// Pin membership, a sorted unique set.
        #[serde(default)]
        pub pins: BTreeSet<PinRef>,
        /// Nets this net is tied to (net ties), a sorted unique set of net IDs.
        #[serde(default)]
        pub ties: BTreeSet<Id>,
        /// Netclass IDs, a sorted unique set.
        #[serde(default)]
        pub classes: BTreeSet<Id>,
    }
}

object! {
    /// A netclass: defaults for its member nets. Millimeters.
    pub struct NetClass {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub clearance: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub track_width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub via_diameter: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub via_drill: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub diff_pair_gap: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub diff_pair_width: Option<f64>,
    }
}

object! {
    /// Two nets that form a differential pair. Pairs are stated, never inferred from net names.
    pub struct DifferentialPair {
        /// Net ID of the positive side.
        pub positive: Id,
        /// Net ID of the negative side.
        pub negative: Id,
    }
}

/// What a rule applies to. An empty selector list is invalid.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Selector {
    All,
    Net { id: Id },
    NetClass { id: Id },
    Layer { id: Id },
    Component { id: Id },
}

/// A typed constraint. Lengths are millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Constraint {
    Clearance {
        min: f64,
    },
    /// The least distance from copper to the edge of the board.
    EdgeClearance {
        min: f64,
    },
    TrackWidth {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preferred: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    /// The size a hole may have: the diameter of a round one, or the width of a slot.
    HoleSize {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    Via {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        drill: Option<f64>,
    },
    DifferentialPair {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_skew: Option<f64>,
    },
    Length {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    /// A rule expression retained as named source data without executable neutral semantics.
    Opaque {
        language: String,
        expression: String,
    },
}

/// The `language` of a [`Constraint::Opaque`] rule that states a smallest size for which the
/// model has no constraint of its own. Its `expression` is the name of the size, a space, and the
/// millimeters, as in `hole_to_hole 0.254` or `annular_ring 0.15`.
pub const BOARD_MINIMUM_LANGUAGE: &str = "board-minimum";

/// What a rule in [`BOARD_MINIMUM_LANGUAGE`] bounds from below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardMinimum {
    /// The distance between the edges of two holes.
    HoleToHole,
    /// The copper ring around a plated hole, from the hole's edge to the copper's edge.
    AnnularRing,
}

impl BoardMinimum {
    fn word(self) -> &'static str {
        match self {
            Self::HoleToHole => "hole_to_hole",
            Self::AnnularRing => "annular_ring",
        }
    }
}

impl Constraint {
    /// A smallest size, in millimeters.
    pub fn board_minimum(minimum: BoardMinimum, min: f64) -> Self {
        Self::Opaque {
            language: BOARD_MINIMUM_LANGUAGE.into(),
            expression: format!("{} {min}", minimum.word()),
        }
    }

    /// What a rule in [`BOARD_MINIMUM_LANGUAGE`] states, when its size is a finite number of
    /// zero or more.
    pub fn as_board_minimum(&self) -> Option<(BoardMinimum, f64)> {
        let Self::Opaque {
            language,
            expression,
        } = self
        else {
            return None;
        };
        if language != BOARD_MINIMUM_LANGUAGE {
            return None;
        }
        let (word, min) = expression.split_once(' ')?;
        let minimum = [BoardMinimum::HoleToHole, BoardMinimum::AnnularRing]
            .into_iter()
            .find(|m| m.word() == word)?;
        let min = min.parse::<f64>().ok()?;
        (min.is_finite() && min >= 0.0).then_some((minimum, min))
    }
}

object! {
    /// A design rule. Storing a rule does not run a design-rule checker.
    pub struct Rule {
        pub scope: Vec<Selector>,
        /// Higher wins; absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub priority: Option<i32>,
        pub constraint: Constraint,
    }
}

/// An anchor point of a footprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FootprintAnchor {
    pub name: String,
    pub position: Point,
}

object! {
    /// A footprint definition. All geometry is local: origin at (0, 0), +X reference direction.
    /// Its layers are described as if its component were on the top. For a component on the bottom
    /// each layer it names changes places with its mirror image in the stack: top with bottom, and
    /// the first inner copper layer with the last, and so on.
    pub struct Footprint {
        pub pads: BTreeMap<Id, Pad>,
        #[serde(default)]
        pub graphics: BTreeMap<Id, Graphic>,
        #[serde(default)]
        pub texts: BTreeMap<Id, Text>,
        #[serde(default)]
        pub rule_areas: BTreeMap<Id, Keepout>,
        #[serde(default)]
        pub anchors: Vec<FootprintAnchor>,
        /// Net ties: each entry is the numbers of pads that the footprint joins on purpose,
        /// although their nets differ.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub net_tie_pad_groups: Vec<Vec<String>>,
    }
}

/// Whether a component's 3D body is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BodyMode {
    /// The instances are listed.
    Shown,
    /// The source deliberately shows no body; a writer must not substitute one.
    Hidden,
    /// No model is known. An empty instance list alone does not say which.
    #[default]
    Unknown,
}

/// A 3D model placed on a component or the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelInstance {
    /// Resource ID of the model file. A STEP file is a resource, not the electrical design.
    pub resource: Id,
    /// Model-local to parent transform, applied first.
    pub transform: Transform3,
    /// Unit of the model file's lengths in millimeters per unit (for example 25.4 for inches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Color>,
}

/// A link to the schematic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SchematicIdentity {
    /// The stable symbol identity in the schematic; reference designators are only labels.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
}

object! {
    /// A component occurrence.
    pub struct Component {
        /// Footprint definition ID.
        pub footprint: Id,
        /// The reference designator: a human label, never identity.
        pub designator: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub value: Option<String>,
        #[serde(default)]
        pub properties: BTreeMap<String, String>,
        pub placement: Placement,
        /// Whether the part is fitted. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fitted: Option<bool>,
        /// Whether the part is left out of the bill of materials. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub exclude_from_bom: Option<bool>,
        /// Whether the part is left out of the position (pick-and-place) files. Absent means
        /// unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub exclude_from_position_files: Option<bool>,
        /// Whether the part is on the board only, with no schematic symbol. Absent means
        /// unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub board_only: Option<bool>,
        /// Whether a design check accepts that the part has no courtyard. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub allow_missing_courtyard: Option<bool>,
        /// Whether a design check accepts mask openings of this part that bridge two nets.
        /// Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub allow_solder_mask_bridges: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub schematic: Option<SchematicIdentity>,
        /// Net of each pad, by footprint pad ID. A missing pad is unknown.
        #[serde(default)]
        pub pad_nets: BTreeMap<Id, crate::common::NetRef>,
        pub body_mode: BodyMode,
        #[serde(default)]
        pub models: Vec<ModelInstance>,
    }
}

/// The attribute of a footprint that names the library it comes from, such as a KiCad library
/// nickname. The footprint's name does not include it; the value may be empty.
pub const LIBRARY_ATTRIBUTE: &str = "library";

/// The attribute that says what a component holds, when it is not a part of the design.
pub const HOLDS_ATTRIBUTE: &str = "holds";
/// The value of [`HOLDS_ATTRIBUTE`] on a component that is there only to hold pads of no part.
pub const PADS_OF_NO_PART: &str = "pads_of_no_part";
/// The value of [`HOLDS_ATTRIBUTE`] on a component that is there only to hold 3D models that
/// belong to no part, such as an enclosure.
pub const BODIES_OF_NO_PART: &str = "bodies_of_no_part";

impl Component {
    /// Whether an assembly or check mark is stated.
    fn is_marked(&self) -> bool {
        [
            self.exclude_from_bom,
            self.exclude_from_position_files,
            self.board_only,
            self.allow_missing_courtyard,
            self.allow_solder_mask_bridges,
        ]
        .iter()
        .any(Option::is_some)
    }

    /// Whether this is no part of the design and only holds 3D models that belong to none: it
    /// says so, and neither it nor its footprint states anything else about a part.
    pub fn holds_only_bodies_of_no_part(&self, footprint: Option<&Footprint>) -> bool {
        self.attributes.len() == 1
            && self
                .attributes
                .get(HOLDS_ATTRIBUTE)
                .is_some_and(|holds| holds == BODIES_OF_NO_PART)
            && self.value.is_none()
            && self.properties.is_empty()
            && self.fitted.is_none()
            && !self.is_marked()
            && self.schematic.is_none()
            && self.pad_nets.is_empty()
            && footprint.is_some_and(|f| {
                f.pads.is_empty()
                    && f.graphics.is_empty()
                    && f.texts.is_empty()
                    && f.rule_areas.is_empty()
                    && f.anchors.is_empty()
            })
    }

    /// Whether this is no part of the design and only holds pads that belong to none: it says so,
    /// and neither it nor its footprint states anything else about a part. A component that says
    /// so and states more is read as a part, so that nothing of it is lost.
    pub fn holds_only_pads_of_no_part(&self, footprint: Option<&Footprint>) -> bool {
        self.attributes.len() == 1
            && self
                .attributes
                .get(HOLDS_ATTRIBUTE)
                .is_some_and(|holds| holds == PADS_OF_NO_PART)
            && self.value.is_none()
            && self.properties.is_empty()
            && self.fitted.is_none()
            && !self.is_marked()
            && self.schematic.is_none()
            && self.models.is_empty()
            && footprint.is_some_and(|f| {
                f.graphics.is_empty()
                    && f.texts.is_empty()
                    && f.rule_areas.is_empty()
                    && f.anchors.is_empty()
            })
    }
}

/// What a variant changes about one component.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariantOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// A replacement footprint ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footprint: Option<Id>,
    /// A replacement model assignment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<ModelInstance>>,
}

object! {
    /// An assembly variant. It overrides components without deleting the base design.
    pub struct Variant {
        /// Overrides by component ID.
        pub overrides: BTreeMap<Id, VariantOverride>,
    }
}

object! {
    /// A group of objects. Groups nest without cycles and keep their own name and lock.
    pub struct Group {
        /// Members, a sorted unique set.
        pub members: BTreeSet<ObjectRef>,
    }
}

/// The attribute that says what kind of group this is, when it is more than a plain group.
pub const GROUP_KIND_ATTRIBUTE: &str = "kind";
/// The value of [`GROUP_KIND_ATTRIBUTE`] on a group that is a component class: parts that the
/// designer grouped under the group's name, which design rules may pick them by.
pub const COMPONENT_CLASS: &str = "component_class";

impl Group {
    /// The name of the component class this group is. `None` when it says anything else than
    /// that: it has no name, another attribute, a lock, no member, or one that is no component. Such
    /// a group is an ordinary one, so that a writer of classes drops nothing of it silently.
    pub fn component_class(&self) -> Option<&str> {
        let name = self.name.as_deref().filter(|name| !name.is_empty())?;
        let marked = self.attributes.len() == 1
            && (self.attributes.get(GROUP_KIND_ATTRIBUTE))
                .is_some_and(|kind| kind == COMPONENT_CLASS);
        let parts = (self.members.iter()).all(|member| member.kind == ObjectKind::Component);
        (marked && parts && !self.members.is_empty() && self.locked.is_none()).then_some(name)
    }
}

/// A free-standing 3D body in the board frame, with no invented component owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BodyShape {
    /// A model file placed in the board frame.
    Model(ModelInstance),
    /// An analytic sphere.
    Sphere { center: [f64; 3], radius: f64 },
    /// An analytic extrusion of an exact profile along +Z from `z`.
    Extrusion {
        profile: Region,
        z: f64,
        height: f64,
    },
    /// A mesh resource; it keeps its mesh character.
    Mesh { resource: Id },
}

object! {
    pub struct Body {
        pub shape: BodyShape,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub visible: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub appearance: Option<Color>,
    }
}

/// Where a resource's bytes are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "storage", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResourceData {
    /// RFC 4648 base64 with padding and no line breaks.
    Embedded { base64: String },
    /// An unresolved link; nothing is fetched.
    Linked { uri: String },
}

/// A checksum in the source's own algorithm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NativeChecksum {
    pub algorithm: String,
    pub value: String,
}

/// A resource: a model, font, or image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub media_type: String,
    /// Length of the raw bytes.
    pub byte_length: u64,
    /// SHA-256 of the raw bytes (not of the base64), lowercase hexadecimal.
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_name: Option<String>,
    pub data: ResourceData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_checksum: Option<NativeChecksum>,
    /// License notice for embedded fonts and models, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}
