//! Text, graphics, frames, tables, barcodes, and dimensions.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{object, Id, ObjectRef};
use crate::geometry::{Path, Point, Region};

/// A named stroke font or an embedded TrueType resource.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FontRef {
    Stroke {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    /// A TrueType font by name, with its file in `resources` when the document has it. A missing
    /// font stays unresolved; it is never replaced by a similar-looking one in the document.
    TrueType {
        /// Resource ID; absent when the document does not have the font's file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resource: Option<Id>,
        name: String,
    },
}

/// The em of the font in multiples of the size KiCad gives a TrueType text. The document keeps the
/// em, so a writer for KiCad divides by this.
pub const KICAD_EM_PER_SIZE: f64 = 1.4 * 358.0 / 358.25;

/// How far above the bottom anchor of a TrueType text its baseline lies, in the sizes KiCad gives
/// it: the baseline of a one-line text is this much above [`Text::position`] when the anchor is at
/// the bottom.
pub const KICAD_BASELINE_ABOVE_BOTTOM: f64 = 0.17;

impl Text {
    /// The size KiCad gives this text: the size itself, but for a TrueType font, whose size in the
    /// document is its em. It is rounded to the nanometer, so a KiCad board gets its own numbers.
    pub fn kicad_size(&self) -> f64 {
        self.in_kicad_measure(self.size)
    }

    /// The width KiCad gives this text: [`Text::width`] in the measure of [`Text::kicad_size`],
    /// and that size when the text states no width.
    pub fn kicad_width(&self) -> f64 {
        self.in_kicad_measure(self.width.unwrap_or(self.size))
    }

    fn in_kicad_measure(&self, length: f64) -> f64 {
        match self.font {
            Some(FontRef::TrueType { .. }) => (length / KICAD_EM_PER_SIZE * 1e6).round() / 1e6,
            _ => length,
        }
    }
}

/// A variable expression in text, with its scope and an optional resolved snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextExpression {
    pub expression: String,
    /// The scope that gives the expression meaning, such as `component` or `project`.
    pub scope: String,
    /// The value when the source resolved it. Absent means unresolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<String>,
}

/// The anchor of text within its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

object! {
    /// Editable text. Flattening it to artwork is a named degradation.
    pub struct Text {
        /// The literal text as authored.
        pub text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub expression: Option<TextExpression>,
        pub layer: Id,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub owner: Option<ObjectRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub visible: Option<bool>,
        /// Local mirror of the text itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub mirror: Option<bool>,
        pub anchor: Anchor,
        pub position: Point,
        /// Millimeters; positive. The character height, but for a TrueType font the em size of
        /// the font, which does not depend on how a program measures a text's height.
        pub size: f64,
        /// Millimeters; positive. The width of the letters in the measure of `size`, when the source
        /// states one apart from it: the letters are stretched along the line by `width` over
        /// `size`. Absent, they have their font's own proportion.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub width: Option<f64>,
        /// Pen width, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub pen_width: Option<f64>,
        /// Degrees, counterclockwise.
        #[serde(default)]
        pub rotation: f64,
        /// Line spacing as a multiple of the size.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub line_spacing: Option<f64>,
        /// Wrap width, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub wrap_width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub bold: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub italic: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub knockout: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub font: Option<FontRef>,
    }
}

/// How a line is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    /// Width, millimeters; positive.
    pub width: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<StrokeStyle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrokeStyle {
    Solid,
    Dashed,
    Dotted,
    DashDot,
    DashDotDot,
}

/// The geometry of a graphic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum GraphicGeometry {
    /// An open or closed line or curve.
    Path { path: Path },
    /// An area.
    Area { region: Region },
}

object! {
    /// A line, curve, or area on a documentation or artwork layer.
    pub struct Graphic {
        pub layer: Id,
        pub geometry: GraphicGeometry,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub stroke: Option<Stroke>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub filled: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub owner: Option<ObjectRef>,
    }
}

object! {
    /// A rectangular frame or box.
    pub struct Frame {
        pub layer: Id,
        pub min: Point,
        pub max: Point,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub border: Option<Stroke>,
        /// Inner padding, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub padding: Option<f64>,
    }
}

/// One cell of a table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub text: String,
    /// Rows this cell spans; at least 1.
    #[serde(default = "one")]
    pub row_span: u32,
    /// Columns this cell spans; at least 1.
    #[serde(default = "one")]
    pub col_span: u32,
}

fn one() -> u32 {
    1
}

object! {
    /// A table. Rows keep their order; cell merges are explicit spans.
    pub struct Table {
        pub layer: Id,
        pub position: Point,
        /// Column widths, millimeters.
        pub column_widths: Vec<f64>,
        /// Row heights, millimeters.
        pub row_heights: Vec<f64>,
        pub rows: Vec<Vec<Cell>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub border: Option<Stroke>,
    }
}

object! {
    /// A barcode: symbology and content, with optional rendered geometry.
    pub struct Barcode {
        pub layer: Id,
        pub symbology: String,
        pub content: String,
        #[serde(default)]
        pub options: BTreeMap<String, String>,
        pub position: Point,
        /// Degrees.
        #[serde(default)]
        pub rotation: f64,
        /// Overall width and height, millimeters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub size: Option<Point>,
        #[serde(default)]
        pub rendered: Vec<Region>,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DimensionType {
    Linear,
    Aligned,
    Radial,
    Diameter,
    Angular,
    Leader,
}

/// What a dimension measures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DimensionTarget {
    Point { point: Point },
    Object { object: ObjectRef },
}

object! {
    /// A dimension with its measured references and display.
    pub struct Dimension {
        pub layer: Id,
        pub dimension_type: DimensionType,
        pub references: Vec<DimensionTarget>,
        /// Display unit, such as `mm`, `mil`, or `deg`.
        pub units: String,
        /// Digits after the decimal point.
        pub precision: u32,
        /// Tolerance in the display unit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub tolerance: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub arrow_style: Option<String>,
        /// A displayed text that replaces the measured value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub text_override: Option<String>,
    }
}
