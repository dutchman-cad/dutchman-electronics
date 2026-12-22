//! The document envelope and the board.

use std::collections::{BTreeMap, BTreeSet};

use dutchman_board_core::Note;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::annotations::{Barcode, Dimension, Frame, Graphic, Table, Text};
use crate::common::Transform3;
use crate::common::{Id, ObjectRef};
use crate::design::{Body, Component, Footprint, Group, Net, NetClass, Resource, Rule, Variant};
use crate::geometry::{Point, Region};
use crate::layers::{Appearance, Layer, Stackup};
use crate::pads::{Drill, Via};
use crate::routing::{CopperRegion, Keepout, Route, Zone};
use crate::schematic::Schematic;

/// The format name every document carries.
pub const FORMAT: &str = "name.pcb";
/// The format version this crate reads and writes.
pub const FORMAT_VERSION: &str = "1.0";
/// The stable identifier of the generated schema for this version.
pub const SCHEMA_ID: &str = "https://schemas.dutchman.invalid/name.pcb/1.0/schema.json";
/// The largest absolute coordinate, millimeters.
pub const COORDINATE_LIMIT: f64 = 100_000.0;

/// The units. Only millimeters and degrees exist in version 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Units {
    /// Always `millimeter`.
    pub length: String,
    /// Always `degree`.
    pub angle: String,
}

impl Default for Units {
    fn default() -> Self {
        Units {
            length: "millimeter".into(),
            angle: "degree".into(),
        }
    }
}

/// Comparison tolerances. They compare derived geometry and never snap authored coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tolerances {
    /// Millimeters, default 0.000001.
    pub linear: f64,
    /// Degrees, default 0.000000001.
    pub angular: f64,
}

impl Default for Tolerances {
    fn default() -> Self {
        Tolerances {
            linear: 0.000_001,
            angular: 0.000_000_001,
        }
    }
}

/// The project.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
}

/// The board's frame: its origin and the transform from the source frame.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardFrame {
    /// Board origin in the source frame, millimeters. We never recenter by bounds.
    #[serde(default)]
    pub origin: Point,
    /// The source-to-board transform, when the source frame differs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_transform: Option<Transform3>,
}

/// One board. Every collection is an ID-keyed map.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Board {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub frame: BoardFrame,
    /// The board boundary: material regions with cutouts, independent of outline artwork.
    #[serde(default)]
    pub boundary: Vec<Region>,
    #[serde(default)]
    pub layers: BTreeMap<Id, Layer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stackup: Option<Stackup>,
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub nets: BTreeMap<Id, Net>,
    #[serde(default)]
    pub netclasses: BTreeMap<Id, NetClass>,
    #[serde(default)]
    pub rules: BTreeMap<Id, Rule>,
    #[serde(default)]
    pub footprints: BTreeMap<Id, Footprint>,
    #[serde(default)]
    pub components: BTreeMap<Id, Component>,
    #[serde(default)]
    pub variants: BTreeMap<Id, Variant>,
    #[serde(default)]
    pub groups: BTreeMap<Id, Group>,
    #[serde(default)]
    pub routes: BTreeMap<Id, Route>,
    #[serde(default)]
    pub vias: BTreeMap<Id, Via>,
    #[serde(default)]
    pub zones: BTreeMap<Id, Zone>,
    #[serde(default)]
    pub copper_regions: BTreeMap<Id, CopperRegion>,
    #[serde(default)]
    pub keepouts: BTreeMap<Id, Keepout>,
    /// Stand-alone drill operations (not owned by a pad or via). A stand-alone drill's `offset`
    /// is its position in the board frame, millimeters.
    #[serde(default)]
    pub drills: Vec<Drill>,
    #[serde(default)]
    pub texts: BTreeMap<Id, Text>,
    #[serde(default)]
    pub graphics: BTreeMap<Id, Graphic>,
    #[serde(default)]
    pub frames: BTreeMap<Id, Frame>,
    #[serde(default)]
    pub tables: BTreeMap<Id, Table>,
    #[serde(default)]
    pub barcodes: BTreeMap<Id, Barcode>,
    #[serde(default)]
    pub dimensions: BTreeMap<Id, Dimension>,
    /// Free 3D bodies in the board frame.
    #[serde(default)]
    pub bodies: BTreeMap<Id, Body>,
}

/// Whether retained native data stays valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EditValidity {
    /// Valid only while the linked objects are unchanged.
    ValidWhileUnchanged,
    /// Never safe to write back into a changed file.
    NotReusable,
    Unknown,
}

/// Retained source bytes: bounded location, optional bytes with a digest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RetainedBytes {
    /// RFC 4648 base64 with padding.
    pub base64: String,
    /// SHA-256 of the raw bytes, lowercase hexadecimal.
    pub sha256: String,
}

/// A link from a source record to a neutral object of a board.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceLink {
    pub board: Id,
    pub object: ObjectRef,
}

/// A source-fidelity record. Retention is separate from neutral objects and from claims about
/// meaning: an arbitrary blob is not an editable feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceFidelity {
    pub id: Id,
    pub source_format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_release: Option<String>,
    /// SHA-256 of the whole source input, lowercase hexadecimal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_digest: Option<String>,
    /// Offset of the retained record in the source, bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    /// Length of the retained record in the source, bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained: Option<RetainedBytes>,
    /// Neutral objects this record relates to, a sorted unique set.
    #[serde(default)]
    pub links: BTreeSet<SourceLink>,
    pub edit_validity: EditValidity,
}

/// A namespaced extension. It must not override core semantics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    pub version: String,
    /// Whether the document cannot be interpreted without understanding it.
    pub required: bool,
    pub value: serde_json::Value,
}

/// The document: a project, boards, optional schematics, shared resources, and notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Always `name.pcb`.
    pub format: String,
    /// Always `1.0` for this schema.
    pub format_version: String,
    #[serde(default)]
    pub units: Units,
    #[serde(default)]
    pub tolerances: Tolerances,
    pub project: Project,
    #[serde(default)]
    pub boards: BTreeMap<Id, Board>,
    /// Schematics. Left out when there are none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schematics: BTreeMap<Id, Schematic>,
    #[serde(default)]
    pub resources: BTreeMap<Id, Resource>,
    #[serde(default)]
    pub source_fidelity: Vec<SourceFidelity>,
    /// Extensions by namespaced key (`namespace.name`).
    #[serde(default)]
    pub extensions: BTreeMap<String, Extension>,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Document {
    /// An empty document of the supported version.
    pub fn new(project_id: &str) -> Document {
        Document {
            format: FORMAT.to_string(),
            format_version: FORMAT_VERSION.to_string(),
            units: Units::default(),
            tolerances: Tolerances::default(),
            project: Project {
                id: project_id.to_string(),
                name: None,
                attributes: BTreeMap::new(),
            },
            boards: BTreeMap::new(),
            schematics: BTreeMap::new(),
            resources: BTreeMap::new(),
            source_fidelity: Vec::new(),
            extensions: BTreeMap::new(),
            notes: Vec::new(),
        }
    }
}
