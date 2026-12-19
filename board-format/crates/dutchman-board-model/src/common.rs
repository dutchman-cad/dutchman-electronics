//! Shared small types: identity, references, placement, transforms, colors.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::geometry::Point;

/// An opaque, nonempty UTF-8 identifier. Unique within its entity collection; references name
/// the collection, never an array position, a net name, or a reference designator.
pub type Id = String;

/// Declares a design-object struct that carries the common object fields: optional name,
/// attributes, source reference, and lock flag. An absent lock flag means unknown, not unlocked.
macro_rules! object {
    ($(#[$m:meta])* pub struct $name:ident { $($(#[$fm:meta])* pub $f:ident : $t:ty,)* }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, ::serde::Serialize, ::serde::Deserialize, ::schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            /// Optional display name. A name is never an identity.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub name: Option<String>,
            /// Free-form string attributes, ordered by key.
            #[serde(default)]
            pub attributes: ::std::collections::BTreeMap<String, String>,
            /// Where the object came from in its source, such as a source ID or record location.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub source_ref: Option<String>,
            /// Whether the object is locked. Absent means unknown, not unlocked.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub locked: Option<bool>,
            $( $(#[$fm])* pub $f: $t, )*
        }
    };
}
pub(crate) use object;

/// The kind of object an [`ObjectRef`] names.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    Component,
    Footprint,
    Route,
    Via,
    Zone,
    CopperRegion,
    Keepout,
    Text,
    Graphic,
    Frame,
    Table,
    Barcode,
    Dimension,
    Net,
    Group,
    Drill,
    Body,
}

/// A reference to a board object by kind and ID, within the same board.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ObjectRef {
    pub kind: ObjectKind,
    pub id: Id,
}

/// The side of the board an object is on.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Top,
    Bottom,
    Internal,
    None,
}

/// Where a pad, via, or track connects. Unconnected and unknown are distinct, and a connection
/// is never inferred from touching copper.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum NetRef {
    /// Connected to the net with this ID.
    Net { id: Id },
    /// Deliberately connected to no net.
    Unconnected,
    /// The source does not say.
    #[default]
    Unknown,
}

/// A 3x4 affine transform, row-major: `[r00 r01 r02 tx, r10 r11 r12 ty, r20 r21 r22 tz]`.
/// A local point `p` maps to `R p + t`, in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transform3 {
    pub matrix: [f64; 12],
}

impl Transform3 {
    pub const IDENTITY: Transform3 = Transform3 {
        matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
    };

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let m = &self.matrix;
        let g = |i: usize| m.get(i).copied().unwrap_or(0.0);
        [
            g(0) * p[0] + g(1) * p[1] + g(2) * p[2] + g(3),
            g(4) * p[0] + g(5) * p[1] + g(6) * p[2] + g(7),
            g(8) * p[0] + g(9) * p[1] + g(10) * p[2] + g(11),
        ]
    }

    /// The determinant of the linear part.
    pub fn determinant(&self) -> f64 {
        let m = &self.matrix;
        let g = |i: usize| m.get(i).copied().unwrap_or(0.0);
        g(0) * (g(5) * g(10) - g(6) * g(9)) - g(1) * (g(4) * g(10) - g(6) * g(8))
            + g(2) * (g(4) * g(9) - g(5) * g(8))
    }
}

/// How a footprint-local or component-local object sits on the board.
///
/// For a local point `(x, y)`: an explicit `mirror` applies `(-x, y)`, then bottom-side
/// placement applies `(x, -y)`, then `rotation` (degrees, counterclockwise) applies, then
/// `position` translates. Side and explicit mirror are separate fields; apply neither twice.
/// In 3D the bottom side flips local Y and Z (a proper 180-degree rotation about X).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// Board position of the local origin, millimeters.
    pub position: Point,
    /// Signed Z of the seating plane, millimeters; 0 is the top laminate datum.
    #[serde(default)]
    pub z: f64,
    /// Rotation in degrees, counterclockwise viewed from above.
    #[serde(default)]
    pub rotation: f64,
    pub side: Side,
    /// Explicit local mirror (`x -> -x`). Absent means unknown, which validation treats as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<bool>,
    /// The resulting local-to-board affine transform. When present it must agree with the
    /// decomposed fields above within the document tolerance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform3>,
}

impl Placement {
    /// The transform the decomposed fields imply.
    pub fn derived_transform(&self) -> Transform3 {
        let (s, c) = self.rotation.to_radians().sin_cos();
        let mx = if self.mirror == Some(true) { -1.0 } else { 1.0 };
        let (by, bz) = if self.side == Side::Bottom {
            (-1.0, -1.0)
        } else {
            (1.0, 1.0)
        };
        // R = Rz(rotation) * diag(1, by, bz) * diag(mx, 1, 1)
        Transform3 {
            matrix: [
                c * mx,
                -s * by,
                0.0,
                self.position.x,
                s * mx,
                c * by,
                0.0,
                self.position.y,
                0.0,
                0.0,
                bz,
                self.z,
            ],
        }
    }

    /// Maps a local 2D point to the board.
    pub fn apply_point(&self, local: Point) -> Point {
        let p = self.derived_transform().apply([local.x, local.y, 0.0]);
        Point::new(p[0], p[1])
    }
}

/// A color as the source states it and as RGBA. Each part is absent when the source does not say.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Color {
    /// The source's own description, such as a named color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Resolved red, green, blue, alpha, each in `[0, 1]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rgba: Option<[f64; 4]>,
}
