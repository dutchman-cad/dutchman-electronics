//! Schematics: sheets, symbols with pins, wires, junctions, labels, and electrical nets, with
//! links to the board. Sheet lengths are millimeters, Y up; angles are degrees, counterclockwise.
//!
//! A net's pin list states the electrical connection. Wires, junctions, and labels are the
//! drawing of it; a connection is never inferred from lines that touch or labels that match.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{object, Id};
use crate::geometry::Point;

object! {
    /// A pin of a symbol definition. Its `name` is the pin name.
    pub struct SymbolPin {
        /// The pin number; absent when the source does not supply it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub number: Option<String>,
        /// Where a wire attaches, in the symbol's local frame, millimeters.
        pub position: Point,
    }
}

object! {
    /// A symbol definition. All geometry is local: origin at (0, 0), +X reference direction.
    pub struct Symbol {
        pub pins: BTreeMap<Id, SymbolPin>,
    }
}

/// How a symbol sits on its sheet. For a local point `(x, y)`: `mirror` applies `(-x, y)`, then
/// `rotation` applies, then `position` translates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SymbolPlacement {
    /// Sheet position of the local origin, millimeters.
    pub position: Point,
    /// Degrees, counterclockwise.
    #[serde(default)]
    pub rotation: f64,
    /// Local mirror (`x -> -x`). Absent means unknown, which is drawn as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<bool>,
}

impl SymbolPlacement {
    /// Maps a symbol-local point to the sheet.
    pub fn apply_point(&self, local: Point) -> Point {
        let (s, c) = self.rotation.to_radians().sin_cos();
        let x = if self.mirror == Some(true) {
            -local.x
        } else {
            local.x
        };
        Point::new(
            c * x - s * local.y + self.position.x,
            s * x + c * local.y + self.position.y,
        )
    }
}

object! {
    /// A symbol placed on a sheet: one part of the schematic.
    pub struct SymbolOccurrence {
        /// Symbol definition ID.
        pub symbol: Id,
        /// The reference designator: a human label, never identity.
        pub reference: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub value: Option<String>,
        pub placement: SymbolPlacement,
        /// The component of the linked board this symbol stands for. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub component: Option<Id>,
        /// The component's footprint pads behind each pin, by symbol pin ID. A missing pin is
        /// unknown.
        #[serde(default)]
        pub pads: BTreeMap<Id, BTreeSet<Id>>,
    }
}

object! {
    /// A drawn wire: straight segments through its points, in order.
    pub struct Wire {
        /// At least two sheet points, millimeters.
        pub points: Vec<Point>,
        /// Schematic net ID. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub net: Option<Id>,
    }
}

object! {
    /// A drawn dot where wires join.
    pub struct Junction {
        /// Sheet position, millimeters.
        pub position: Point,
        /// Schematic net ID. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub net: Option<Id>,
    }
}

object! {
    /// A net label drawn on a sheet.
    pub struct Label {
        /// The literal text as authored. It may differ from the net's name.
        pub text: String,
        /// Sheet position of the attachment point, millimeters.
        pub position: Point,
        /// Degrees, counterclockwise.
        #[serde(default)]
        pub rotation: f64,
        /// Schematic net ID. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub net: Option<Id>,
    }
}

object! {
    /// One sheet. Each kind of object has IDs that are unique across all sheets of the schematic.
    pub struct Sheet {
        /// Unique within the schematic.
        pub id: Id,
        #[serde(default)]
        pub occurrences: BTreeMap<Id, SymbolOccurrence>,
        #[serde(default)]
        pub wires: BTreeMap<Id, Wire>,
        #[serde(default)]
        pub junctions: BTreeMap<Id, Junction>,
        #[serde(default)]
        pub labels: BTreeMap<Id, Label>,
    }
}

/// A pin of a placed symbol, named by occurrence and symbol pin ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SymbolPinRef {
    pub occurrence: Id,
    pub pin: Id,
}

object! {
    /// An electrical net of the schematic. It spans all sheets.
    pub struct SchematicNet {
        /// The net's name; names may change and are not identity.
        pub net_name: String,
        /// The connected pins, a sorted unique set. A pin is on at most one net.
        #[serde(default)]
        pub pins: BTreeSet<SymbolPinRef>,
        /// The net of the linked board that realizes this net. Absent means unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub board_net: Option<Id>,
    }
}

object! {
    /// A schematic.
    pub struct Schematic {
        /// The board this schematic describes. Links to components, pads, and nets need it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub board: Option<Id>,
        /// Symbol definitions.
        #[serde(default)]
        pub symbols: BTreeMap<Id, Symbol>,
        /// The sheets, in reading order.
        #[serde(default)]
        pub sheets: Vec<Sheet>,
        #[serde(default)]
        pub nets: BTreeMap<Id, SchematicNet>,
    }
}
