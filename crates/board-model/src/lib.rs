//! The neutral board model and the input-format trait.
//!
//! One input format (Altium `.PcbDoc` first) is one type, in its own crate, that implements
//! [`InputFormat`]. It reads a file's bytes into the neutral [`Board`] below. This crate knows
//! nothing about any one format, and nothing about SolidCraft or Dutchman: Dutchman turns a
//! [`Board`] into a SolidCraft design.
//!
//! ```text
//! board file --InputFormat::read--> Board (this crate) --Dutchman's writer--> .sc
//! ```
//!
//! All lengths are millimeters, all angles degrees, counter-clockwise, Y up.

pub mod circuit;
pub mod connectivity;
pub mod crossings;

mod board_mapping;
mod english_list;
pub mod kept;
pub use board_mapping::{
    apply_roles, map_board, move_layers, settle_layers, unsay_drawn_over, MappedBoard, RoleRules,
};
mod design_mapping;
pub use design_mapping::{map_design, DesignMapping};
pub use english_list::{english_list, Conjunction};

mod courtyard_mapping;
mod item_places;
mod layer_list;
mod layer_mapping;
mod marks;
mod mask_opening;
mod pad_mapping;
mod part_fields;
pub mod source_shorts;
pub use kept::Kept;
pub use layer_list::{copper_number, copper_stack, DrawnAs, LayerCounts, LayerListing};
pub use layer_mapping::{purpose_source_of, LayerMap};
pub use marks::{ItemGroup, MarkedItem, Marks, PartMarks};
pub use mask_opening::{mask_reaches, unsay_tenting, MaskReach, MAX_MASK_REACH_TESTS};
pub use pad_mapping::{
    map_pad_roles, map_pad_roles_tracked, map_pad_roles_tracked_with_unplaced,
    map_pad_roles_with_unplaced, outline as pad_outline, MappedItems,
};
pub use part_fields::{
    PartFields, MAX_PART_FIELDS, MAX_PART_FIELD_NAME_BYTES, MAX_PART_FIELD_VALUE_BYTES,
};

/// Resource checks for untrusted serialized input.
pub mod input_limits;

/// The largest board file this module will open, in bytes. Anything bigger is refused up front.
pub const MAX_INPUT_BYTES: usize = 256 << 20;

// ---------------------------------------------------------------------------------------------
// The neutral board model
// ---------------------------------------------------------------------------------------------

/// A point on the board, in millimeters.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Which face of the board something is on.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
}

/// What a layer is for.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Copper,
    /// An internal plane: an inner copper layer that is copper wherever nothing is drawn (often
    /// a ground or supply). Its copper comes as [`CopperItem::Region`]s, with holes where it is
    /// cut away around vias and through-hole pads; vias and pads have no pad of their own on it.
    Plane,
    Silkscreen,
    SolderMask,
    Paste,
    Outline,
    Other,
}

/// What a layer that is not drawn is meant for, as the file says (an Altium mechanical layer's
/// type) or as its name says (KiCad's `F.CrtYd`). It does not change what is drawn: that is
/// [`LayerKind`]'s job, and a layer mapping's.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerPurpose {
    /// Outlines of the parts' 3D bodies.
    Body3D,
    Courtyard,
    /// Assembly (fabrication) drawings: outlines and texts for the assembly house.
    Assembly,
    ComponentOutline,
    Designator,
    Value,
    ComponentCenter,
    Coating,
    Dimensions,
    GluePoints,
    GoldPlating,
    /// Any other purpose, in the file's words in small letters ("die", "wire bonding",
    /// "comments").
    Other(String),
}

impl LayerPurpose {
    /// Every purpose but [`LayerPurpose::Other`].
    const NAMED: [Self; 11] = [
        Self::Body3D,
        Self::Courtyard,
        Self::Assembly,
        Self::ComponentOutline,
        Self::Designator,
        Self::Value,
        Self::ComponentCenter,
        Self::Coating,
        Self::Dimensions,
        Self::GluePoints,
        Self::GoldPlating,
    ];

    /// The purpose in words, in small letters but for "3D": "3D body", "courtyard",
    /// "component outline", or a [`LayerPurpose::Other`]'s own words.
    pub fn words(&self) -> &str {
        match self {
            Self::Body3D => "3D body",
            Self::Courtyard => "courtyard",
            Self::Assembly => "assembly",
            Self::ComponentOutline => "component outline",
            Self::Designator => "designator",
            Self::Value => "value",
            Self::ComponentCenter => "component center",
            Self::Coating => "coating",
            Self::Dimensions => "dimensions",
            Self::GluePoints => "glue points",
            Self::GoldPlating => "gold plating",
            Self::Other(words) => words,
        }
    }

    /// The purpose's name in a `purpose:` layer mapping and in the `layers` listing, as the
    /// variant is spelled ("Body3D", "ComponentOutline"); `None` for [`LayerPurpose::Other`],
    /// which a mapping cannot name.
    pub fn key(&self) -> Option<&'static str> {
        Some(match self {
            Self::Body3D => "Body3D",
            Self::Courtyard => "Courtyard",
            Self::Assembly => "Assembly",
            Self::ComponentOutline => "ComponentOutline",
            Self::Designator => "Designator",
            Self::Value => "Value",
            Self::ComponentCenter => "ComponentCenter",
            Self::Coating => "Coating",
            Self::Dimensions => "Dimensions",
            Self::GluePoints => "GluePoints",
            Self::GoldPlating => "GoldPlating",
            Self::Other(_) => return None,
        })
    }

    /// The named purpose a [`Self::key`] spells, in any case.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::NAMED
            .into_iter()
            .find(|p| p.key().is_some_and(|k| k.eq_ignore_ascii_case(key)))
    }

    /// Every key a `purpose:` mapping accepts, in order, for error messages.
    pub fn keys() -> impl Iterator<Item = &'static str> {
        Self::NAMED.into_iter().filter_map(|p| p.key())
    }

    /// The purpose these words name ([`Self::words`] read back, in any case); any other words
    /// are [`LayerPurpose::Other`].
    pub fn from_words(words: &str) -> Self {
        Self::NAMED
            .into_iter()
            .find(|p| p.words().eq_ignore_ascii_case(words))
            .unwrap_or_else(|| Self::Other(words.to_string()))
    }
}

/// One layer the source file defines, as the file names it: the copper stack and the drawn
/// layers and, from readers that list every layer (Altium, KiCad), every other layer too, with
/// [`LayerKind::Other`], its [`purpose`](Self::purpose) and its object [`counts`](Self::counts).
/// What lies on a layer of kind `Other` is not in the board (a note says so) unless a layer
/// mapping gives the layer a drawn kind. A reader adds such layers after all the others, so every
/// index that board items use stays what it was when those layers were left out.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The name the source file uses, e.g. "Top Layer" or "Top Overlay".
    pub name: String,
    pub kind: LayerKind,
    /// `None` for inner copper layers and layers that belong to neither face.
    pub side: Option<Side>,
    /// Where a copper layer of the stack lies in the board, when the reader knows: from the
    /// file's stack-up, or spread evenly through the thickness when the file has none (a note
    /// then says so). `None` for other layers, and for a layer that stands for all copper at once
    /// (Altium's Multi-Layer, KiCad's `*.Cu`).
    pub position: Option<StackPosition>,
    /// What the layer is meant for, when the file says (Altium's mechanical layer types) or its
    /// standard name does (KiCad's `F.CrtYd`); `None` for copper, silkscreen, mask, paste and
    /// outline layers, and for layers of no stated purpose.
    pub purpose: Option<LayerPurpose>,
    /// The index in [`Board::layers`] of the other layer of its pair, whose objects a part
    /// flipped to the other side moves to (Altium's mechanical layer pairs; KiCad's `F.` and
    /// `B.` courtyard, fabrication and adhesive layers).
    pub pair: Option<usize>,
    /// How many objects lie on the layer in the file, counted as the `layers` command counts
    /// them, whether or not they are in the board. `None` when the reader does not count (Gerber
    /// sets, tscircuit) or the layer is not one the file defines (KiCad's `*.Cu`).
    pub counts: Option<LayerCounts>,
}

/// Where a copper layer lies in the board's stack.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackPosition {
    /// How far the layer's upper face lies below the top of the stack (the board's top face,
    /// z = [`Stack::body_top`] when present, otherwise [`Board::thickness`]), in mm.
    /// Negative depths allow outer copper to sit above the body.
    pub depth: f64,
    /// The copper's thickness, in mm.
    pub thickness: f64,
}

/// One piece of a contour.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Line {
        from: Point,
        to: Point,
    },
    /// A circular arc from `start_deg` to `end_deg`: counter-clockwise, or clockwise when
    /// `clockwise` is set (a concave rounded corner on a contour that runs counter-clockwise).
    /// Equal angles make a whole circle. [`Segment::sweep_deg`] gives the signed sweep.
    Arc {
        center: Point,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
        clockwise: bool,
    },
}

impl Segment {
    /// The angle an arc sweeps from `start_deg` to `end_deg`, in degrees: in (0, 360] when it
    /// runs counter-clockwise, in [-360, 0) when clockwise. Equal angles are a whole circle.
    /// `None` for a line.
    pub fn sweep_deg(&self) -> Option<f64> {
        let Segment::Arc {
            start_deg,
            end_deg,
            clockwise,
            ..
        } = *self
        else {
            return None;
        };
        let raw = if clockwise {
            start_deg - end_deg
        } else {
            end_deg - start_deg
        };
        let s = raw.rem_euclid(360.0);
        let s = if s < 1e-9 { 360.0 } else { s };
        Some(if clockwise { -s } else { s })
    }
}

/// A chain of segments. Closed when the last ends where the first starts.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contour {
    pub segments: Vec<Segment>,
}

/// The board shape: one outer contour, plus holes and cutouts inside it.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub outer: Contour,
    pub cutouts: Vec<Contour>,
}

/// A color as a board file records it: 8-bit sRGB, and how opaque it is (1 = solid, 0 = clear).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// `None` uses the drawing default: mask 0.75, bodies 1.0.
    /// Silkscreen opacity is read but unused; package silkscreen is always opaque.
    pub opacity: Option<f64>,
}

/// The color words of the solder mask and silkscreen, exactly as the file writes them.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColorWords {
    pub top_solder_mask: Option<String>,
    pub bottom_solder_mask: Option<String>,
    pub top_silkscreen: Option<String>,
    pub bottom_silkscreen: Option<String>,
    /// For the words above, in their order: true when the file gives the word no color, so the
    /// color beside it is only the reader's own picture of it.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub names_only: [bool; 4],
}

impl ColorWords {
    /// Whether the file names no color at all.
    pub fn is_empty(&self) -> bool {
        *self == ColorWords::default()
    }
}

/// Keeps the finish names out of the JSON of a board whose file names none.
#[cfg(feature = "serde")]
fn no_finish_names(names: &[Option<String>; 2]) -> bool {
    names.iter().all(Option::is_none)
}

/// How the board's faces look, as the file records it. `None` where the file says nothing.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    /// The words behind the colors below, for a file that names them. A color without a word
    /// here may be the reader's own default.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ColorWords::is_empty")
    )]
    pub color_words: ColorWords,
    pub top_solder_mask: Option<Color>,
    pub bottom_solder_mask: Option<Color>,
    pub top_silkscreen: Option<Color>,
    pub bottom_silkscreen: Option<Color>,
    /// The finish plated on the outer copper where the mask leaves it bare.
    pub top_finish: Option<SurfaceFinish>,
    pub bottom_finish: Option<SurfaceFinish>,
    /// The name the file gives the top and the bottom finish; `None` where it names none and
    /// the finish above is only the reader's own picture.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "no_finish_names")
    )]
    pub finish_names: [Option<String>; 2],
    /// The solder mask's color where it lies over copper, when the file's own view draws it
    /// apart from the rest of the mask (tscircuit draws masked traces a lighter green).
    /// `None`: the mask's own color.
    pub top_mask_over_copper: Option<Color>,
    pub bottom_mask_over_copper: Option<Color>,
    /// The solder mask's color over a copper pour, when the file's own view draws it apart
    /// from the mask over other copper (tscircuit lets a pour show through a little).
    /// `None`: the mask over copper.
    pub top_mask_over_pour: Option<Color>,
    pub bottom_mask_over_pour: Option<Color>,
    /// The board's edge (its substrate seen from the side), when the file's own view gives it.
    /// `None`: the module's default for the format.
    pub board_edge: Option<Color>,
    /// The line patterns of the drawings that are not drawn solid, by index into
    /// [`Board::graphics`]. A filled area has none: its border is drawn by items of their own.
    /// Only a read that keeps a design gives them. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub line_styles: std::collections::BTreeMap<usize, LineStyle>,
    /// True when each solder mask and silkscreen color without a word in `color_words` is the
    /// reader's own default and not in the file. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub default_colors: bool,
    /// True when the solder mask and silkscreen colors are settings of the design program's 3D
    /// view, so nothing in the file says that a board is ordered in them. It is not written to
    /// JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub view_colors: bool,
    /// True when the solder mask is matte. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub matte_mask: bool,
}

/// A line pattern that is not solid. The lengths of its dashes and gaps are the drawing
/// program's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    Dashed,
    Dotted,
    DashDot,
    DashDotDot,
}

/// A surface finish on the outer copper, as the file names it.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceFinish {
    /// The process, such as `ENIG` or `HASL`.
    pub process: String,
    /// The material, such as `Nickel, Gold` or `PbSn`.
    pub material: String,
    pub color: Option<Color>,
    /// Millimeters.
    pub thickness: Option<f64>,
}

/// A pad's shape.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadShape {
    Round,
    Rectangle,
    Oval,
    /// A rectangle with all four corners rounded to a radius of `radius_ratio` times the
    /// shorter side (0 to 0.5: 0.5 on a square is a circle). The pad's size is the whole
    /// rectangle.
    RoundedRectangle {
        radius_ratio: f64,
    },
}

/// A pad's hole through the board, centered on the pad's `at` (a reader whose file moves a pad's
/// copper off its hole draws the copper there and keeps the hole on `at`). Vias are always round.
///
/// `rotation_deg` turns the hole counter-clockwise in the pad's own frame: on a
/// [`CopperItem::Pad`] it is added to the pad's `rotation_deg`, on a [`CopperItem::PolygonPad`]
/// (which has no turn of its own) it is the turn on the board. A reader mirrors it for a pad on a
/// bottom-side part the way it mirrors the pad's own turn.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hole {
    /// A round hole: what a drill makes.
    Round { diameter: f64 },
    /// A square hole with sharp corners, `side` across.
    Square { side: f64, rotation_deg: f64 },
    /// A slot: two half circles of diameter `width` joined by straight sides, `length` end to
    /// end along the hole's own x axis (before `rotation_deg`). `length` is greater than
    /// `width`; [`Hole::slot`] keeps it so. One built with a `length` below its `width` has no
    /// straight sides: it is a round hole of its `width`.
    Slot {
        width: f64,
        length: f64,
        rotation_deg: f64,
    },
}

/// A slot whose length and width are this close (mm) is a round hole: its straight sides would
/// be shorter than the 1e-6 mm below which board-step drops a line as no line at all, which would
/// leave its two half circles with gaps between them.
pub const SLOT_ROUND_WITHIN: f64 = 1e-6;

impl Hole {
    /// A slot `width` across and `length` end to end along x, turned `rotation_deg`. A slot whose
    /// `length` is less than its `width` is the same slot turned a quarter: the two are swapped
    /// and 90 degrees added, and the `bool` is true so the reader can say so in a note. Sizes
    /// within [`SLOT_ROUND_WITHIN`] of each other make a round hole.
    pub fn slot(width: f64, length: f64, rotation_deg: f64) -> (Hole, bool) {
        if (length - width).abs() <= SLOT_ROUND_WITHIN {
            return (Hole::Round { diameter: width }, false);
        }
        if length < width {
            let slot = Hole::Slot {
                width: length,
                length: width,
                rotation_deg: (rotation_deg + 90.0).rem_euclid(360.0),
            };
            return (slot, true);
        }
        let slot = Hole::Slot {
            width,
            length,
            rotation_deg,
        };
        (slot, false)
    }

    /// Whether the hole is round.
    pub fn is_round(&self) -> bool {
        matches!(self, Hole::Round { .. })
    }

    /// The diameter of the smallest circle about the hole's center that holds it: the diameter,
    /// a square's diagonal, a slot's length.
    pub fn bounding_diameter(&self) -> f64 {
        match *self {
            Hole::Round { diameter } => diameter,
            Hole::Square { side, .. } => side * std::f64::consts::SQRT_2,
            Hole::Slot { width, length, .. } => width.max(length),
        }
    }

    /// A round hole's diameter; `None` for a square or a slot.
    pub fn round_diameter(&self) -> Option<f64> {
        match *self {
            Hole::Round { diameter } => Some(diameter),
            _ => None,
        }
    }

    /// The narrowest size across the hole: the diameter, a square's side, a slot's width.
    pub fn width(&self) -> f64 {
        match *self {
            Hole::Round { diameter } => diameter,
            Hole::Square { side, .. } => side,
            Hole::Slot { width, .. } => width,
        }
    }

    /// The same hole turned a further `by_deg` counter-clockwise (a round hole stays as it is):
    /// for a [`CopperItem::PolygonPad`], whose hole turn is the one on the board, a reader passes
    /// the pad's own turn here.
    pub fn turned(self, by_deg: f64) -> Hole {
        match self {
            Hole::Round { .. } => self,
            Hole::Square { side, rotation_deg } => Hole::Square {
                side,
                rotation_deg: rotation_deg + by_deg,
            },
            Hole::Slot {
                width,
                length,
                rotation_deg,
            } => Hole::Slot {
                width,
                length,
                rotation_deg: rotation_deg + by_deg,
            },
        }
    }

    /// The hole's own turn, 0 for a round hole.
    pub fn rotation_deg(&self) -> f64 {
        match *self {
            Hole::Round { .. } => 0.0,
            Hole::Square { rotation_deg, .. } | Hole::Slot { rotation_deg, .. } => rotation_deg,
        }
    }

    /// The same outline moved inwards by `by` on every side (a plated hole's bore, `by` the
    /// plating), or `None` when nothing is left.
    pub fn inset(&self, by: f64) -> Option<Hole> {
        let hole = match *self {
            Hole::Round { diameter } => Hole::Round {
                diameter: diameter - 2.0 * by,
            },
            Hole::Square { side, rotation_deg } => Hole::Square {
                side: side - 2.0 * by,
                rotation_deg,
            },
            Hole::Slot {
                width,
                length,
                rotation_deg,
            } => Hole::Slot {
                width: width - 2.0 * by,
                length: length - 2.0 * by,
                rotation_deg,
            },
        };
        (hole.width() > 0.0).then_some(hole)
    }

    /// The hole's outline in board coordinates, counter-clockwise, for a hole centered on `at` of
    /// a pad turned `pad_rotation_deg` (0 for a polygon pad): a round hole as two half-circle
    /// arcs, a square as four lines, a slot as a line, a half circle, a line and a half circle.
    pub fn outline(&self, at: Point, pad_rotation_deg: f64) -> Contour {
        let turn = pad_rotation_deg + self.rotation_deg();
        let (s, c) = turn.to_radians().sin_cos();
        let place = |x: f64, y: f64| Point {
            x: at.x + x * c - y * s,
            y: at.y + x * s + y * c,
        };
        let half = |center: Point, radius: f64, start_deg: f64| Segment::Arc {
            center,
            radius,
            start_deg: start_deg.rem_euclid(360.0),
            end_deg: (start_deg + 180.0).rem_euclid(360.0),
            clockwise: false,
        };
        let line = |from: Point, to: Point| Segment::Line { from, to };
        let segments = match *self {
            Hole::Round { diameter } => {
                vec![
                    half(at, diameter / 2.0, 0.0),
                    half(at, diameter / 2.0, 180.0),
                ]
            }
            Hole::Square { side, .. } => {
                let h = side / 2.0;
                let [a, b, c, d] = [place(-h, -h), place(h, -h), place(h, h), place(-h, h)];
                vec![line(a, b), line(b, c), line(c, d), line(d, a)]
            }
            Hole::Slot { width, length, .. } => {
                // A slot shorter than it is wide has no straight run: a round hole of its width.
                let (r, d) = (width / 2.0, ((length - width) / 2.0).max(0.0));
                vec![
                    line(place(-d, -r), place(d, -r)),
                    half(place(d, 0.0), r, turn - 90.0),
                    line(place(d, r), place(-d, r)),
                    half(place(-d, 0.0), r, turn + 90.0),
                ]
            }
        };
        Contour { segments }
    }
}

/// Manufacturing protection of a via, independently of its solder mask tenting.
/// `None` means the file does not state the property. Side arrays use top, then bottom.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViaProtection {
    /// Whether material fills the barrel over its entire span.
    pub filled: Option<bool>,
    /// Whether metal caps close the barrel ends.
    pub capped: Option<bool>,
    /// Whether plugs close the top and bottom ends.
    pub plugged: [Option<bool>; 2],
    /// Whether a protective covering covers the top and bottom ends.
    pub covered: [Option<bool>; 2],
}

impl ViaProtection {
    /// Whether every property is unknown.
    pub fn is_unknown(&self) -> bool {
        *self == Self::default()
    }
}

/// A piece of copper. `layer` is an index into [`Board::layers`].
/// Every item keeps its net name when the file says. `None` means the file does not say, or, when
/// [`Board::nets_stated`] is true, that the copper is on no net.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub enum CopperItem {
    Track {
        layer: usize,
        from: Point,
        to: Point,
        width: f64,
        net: Option<String>,
    },
    TrackArc {
        layer: usize,
        center: Point,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
        width: f64,
        net: Option<String>,
    },
    /// A via: a plated hole joining copper layers, with a ring of `diameter` around it.
    Via {
        /// Protection stated for this via; unknown properties remain `None`.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "ViaProtection::is_unknown")
        )]
        protection: ViaProtection,
        net: Option<String>,
        at: Point,
        diameter: f64,
        drill: f64,
        /// Whether the solder mask covers (tents) the via: index 0 is the top side, 1 the
        /// bottom. `Some(true)` is covered, `Some(false)` is open, `None` means the file
        /// does not say.
        tented: [Option<bool>; 2],
        /// How far the mask opening extends beyond the via's ring, in mm, per side (index 0
        /// top, 1 bottom), when the file gives a value for that via. Negative shrinks the
        /// opening. `None` means the file does not say: the board's rule applies.
        mask_expansion: [Option<f64>; 2],
        /// The copper layers the via joins, as `(first, last)` indexes into [`Board::layers`].
        /// `None` means it runs through the whole board; a span that stops short of either
        /// outer layer is a blind or buried via.
        layers: Option<(usize, usize)>,
    },
    Pad {
        /// The pad's number or pin name (`1`, `A7`), as the file writes it. Several pads of one
        /// component may share it. An empty string means the file states that the pad has no
        /// number. `None` means the number is unknown: the file does not say, or the reader
        /// could not read it.
        #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
        number: Option<String>,
        net: Option<String>,
        /// Inner copper geometry by layer index, in board coordinates.
        /// An absent layer uses the front shape; drills remain attached to this pad.
        inner: Vec<(usize, Vec<Contour>)>,

        layer: usize,
        at: Point,
        shape: PadShape,
        size_x: f64,
        size_y: f64,
        /// Bottom shape and dimensions; `None` reuses the top. Same center and rotation.
        /// Used only for pads on both copper faces; ignored with an Info note for
        /// single-face pads, whose existing shape applies on their own face.
        bottom: Option<(PadShape, f64, f64)>,
        rotation_deg: f64,
        /// A through-hole pad's hole, centered on `at`; its own turn is added to
        /// `rotation_deg` (see [`Hole`]).
        hole: Option<Hole>,
        /// The hole is plated (lined with copper). Always false for a pad without a hole.
        plated: bool,
        /// The designator of the component this pad belongs to, if any.
        owner: Option<String>,
        /// Whether the solder mask covers (tents) the pad's copper: index 0 is the top side,
        /// 1 the bottom. `Some(true)` is covered (no opening, no finish), `Some(false)` is
        /// open, `None` means the file does not say: the pad is open.
        tented: [Option<bool>; 2],
        /// How far the mask opening extends beyond the pad's edge, in mm, per side (index 0
        /// top, 1 bottom). Negative shrinks the opening. `None` means the file does not say:
        /// the board's rule applies.
        mask_expansion: [Option<f64>; 2],
    },
    /// A pad whose shape is not a plain [`PadShape`]: a trapezoid, a rectangle with chamfered
    /// corners, or a custom shape. The copper is the union of `shapes`, closed contours in board
    /// coordinates that may overlap (an anchor plus drawn pieces). `at` is the pad's center: the
    /// hole, when there is one, is drilled there.
    PolygonPad {
        /// The pad's number or pin name (`1`, `A7`), as the file writes it. Several pads of one
        /// component may share it. An empty string means the file states that the pad has no
        /// number. `None` means the number is unknown: the file does not say, or the reader
        /// could not read it.
        #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
        number: Option<String>,
        net: Option<String>,
        /// Inner copper geometry by layer index, in board coordinates.
        /// An absent layer uses the front shape; drills remain attached to this pad.
        inner: Vec<(usize, Vec<Contour>)>,

        layer: usize,
        at: Point,
        shapes: Vec<Contour>,
        /// Bottom copper contours in board coordinates; `None` reuses `shapes`.
        /// Used only for pads on both copper faces; ignored with an Info note for
        /// single-face pads, whose `shapes` apply on their own face.
        bottom: Option<Vec<Contour>>,
        /// A through-hole pad's hole, centered on `at`. The pad has no turn of its own, so the
        /// hole's turn is in board coordinates (see [`Hole`]).
        hole: Option<Hole>,
        /// The hole is plated. Always false for a pad without a hole.
        plated: bool,
        /// The designator of the component this pad belongs to, if any.
        owner: Option<String>,
        /// Whether the solder mask covers (tents) the pad's copper: index 0 is the top side,
        /// 1 the bottom. `Some(true)` is covered (no opening, no finish), `Some(false)` is
        /// open, `None` means the file does not say: the pad is open.
        tented: [Option<bool>; 2],
        /// How far the mask opening extends beyond the pad's edge, in mm, per side (index 0
        /// top, 1 bottom). Negative shrinks the opening. `None` means the file does not say:
        /// the board's rule applies.
        mask_expansion: [Option<f64>; 2],
    },
    /// A filled copper area (a pour or polygon). Each hole is a closed contour inside `contour`,
    /// in any winding (clearances around other copper, thermal-relief gaps); the copper is the
    /// outline minus the holes. `net` is the name of the net the copper belongs to, when the file
    /// says; `None` means what it means for every [`CopperItem`].
    Region {
        layer: usize,
        contour: Contour,
        holes: Vec<Contour>,
        net: Option<String>,
    },
}

impl CopperItem {
    /// The net named by the source file, when supplied.
    pub fn net(&self) -> Option<&str> {
        match self {
            Self::Track { net, .. }
            | Self::TrackArc { net, .. }
            | Self::Via { net, .. }
            | Self::Pad { net, .. }
            | Self::PolygonPad { net, .. }
            | Self::Region { net, .. } => net.as_deref(),
        }
    }

    /// A pad's number or pin name, when the source file gives one. `None` for other copper.
    pub fn pad_number(&self) -> Option<&str> {
        match self {
            Self::Pad { number, .. } | Self::PolygonPad { number, .. } => number.as_deref(),
            Self::Track { .. } | Self::TrackArc { .. } | Self::Via { .. } | Self::Region { .. } => {
                None
            }
        }
    }
}

/// A line, arc or filled area drawn on a layer (copper or silkscreen), in board
/// coordinates like pads and texts. `layer` is an index into [`Board::layers`], whose `kind` and
/// `side` say which layer it is. `owner` is the designator of the component it belongs to, if any.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub enum Graphic {
    /// One open stroked path. Keep its pieces together through outline preparation.
    Path {
        layer: usize,
        contour: Contour,
        width: f64,
        owner: Option<String>,
    },
    /// A filled area minus its holes, in board coordinates, with either winding.
    Area {
        layer: usize,
        contour: Contour,
        holes: Vec<Contour>,
        owner: Option<String>,
    },
    Line {
        layer: usize,
        from: Point,
        to: Point,
        width: f64,
        owner: Option<String>,
    },
    /// A circular arc from `start_deg` to `end_deg`, counter-clockwise, like [`Segment::Arc`] and
    /// [`CopperItem::TrackArc`].
    Arc {
        layer: usize,
        center: Point,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
        width: f64,
        owner: Option<String>,
    },
}

/// A filled backing shared by text and other ink.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct TextKnockout {
    pub bounds: Contour,
    pub holes: Vec<Contour>,
    pub margin: f64,
}

/// Text on a layer (silkscreen labels, copper text).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Draw the glyphs as openings in a filled text box (inverted silkscreen).
    pub knockout: bool,
    /// How far a knockout text's box reaches past its letters' ink on each side, in mm, when
    /// the file says (Altium's inverted text margin); `None` takes
    /// `knockout_shape`'s margin, else KiCad's own.
    pub knockout_margin: Option<f64>,
    /// Additional ink cut out with the glyphs, its minimum backing bounds, and
    /// the backing margin in millimeters. All contours use board coordinates.
    pub knockout_shape: Option<TextKnockout>,
    /// Explicit background in board coordinates for inverted text. None fits the glyph bounds.
    pub knockout_frame: Option<Contour>,
    pub layer: usize,
    pub at: Point,
    pub content: String,
    pub height: f64,
    /// The width of the letters' cell, in mm, when the file states one apart from the height, as
    /// KiCad does; `None` draws the letters in their font's own proportion. The letters are
    /// stretched along the line by [`Text::stretch`]; the pen is not.
    pub width: Option<f64>,
    pub rotation_deg: f64,
    /// Reads mirrored (text on the bottom side).
    pub mirrored: bool,
    /// Which point of the text `at` names. The default is the left end of the first line's
    /// baseline, as Altium anchors a text.
    pub anchor: TextAnchor,
    /// The distance from one line's baseline to the next, as a multiple of `height`; `None` is
    /// the font's own pitch (for a stroke font, the stroke font's own line step; a TrueType text
    /// always uses its font's line height and ignores this). KiCad texts set it
    /// ([`KICAD_LINE_PITCH`]).
    pub line_pitch: Option<f64>,
    /// Available line width of a text frame or text box, in mm, after frame margins.
    /// Wrapping uses the selected font after text variables have been expanded.
    /// Words wider than this overflow intact; `None` keeps only explicit line breaks.
    pub wrap_width: Option<f64>,
    /// Where its letter shapes come from.
    pub font: TextFont,
    /// The component it belongs to, as an index into [`Board::components`], for a text that is
    /// part of a component (such as one drawn in its footprint); `None` for a free text.
    pub component: Option<usize>,
}

impl Text {
    /// [`Text::width`], or the height when the text states no usable width.
    pub fn cell_width(&self) -> f64 {
        self.width
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(self.height)
    }

    /// How far the letters are stretched along the line: the width over the height, and 1 when
    /// either is not usable.
    pub fn stretch(&self) -> f64 {
        let stretch = self.cell_width() / self.height;
        if stretch.is_finite() && stretch > 0.0 {
            stretch
        } else {
            1.0
        }
    }
}

/// Which point of a [`Text`] its position names: a horizontal part (resolved per line, from the
/// advance width of the line as drawn) and a vertical part (resolved from the text box).
///
/// The text box follows KiCad's placement of stroke texts, but its constants are not KiCad's
/// own numbers: they were fitted to KiCad's Gerber export of the test boards
/// (`crates/kicad-pcb/tests/gerber/text-justify-*`) against the letter shapes we draw (Roman
/// Simplex), so they also absorb the differences between those shapes and KiCad's. The fit used
/// "HIH", whose outer edges are the Hs'; other letters are only as close as their widths are
/// (see the `text-strings` board and the overlay's test of it for how far that is).
///
/// A line's box is [`TEXT_BOX_HEIGHT`] heights tall, a capital's top lies [`TEXT_CAP_GAP`]
/// heights below the box top and the baseline [`TEXT_BASELINE_GAP`] heights above its bottom
/// (the room for descenders), and the box of a text of several lines is the first line's box
/// plus one line pitch for every further line. The default anchor (left, baseline) has no box
/// around it: the point is the first glyph's origin, as Altium places a text. Everything is in
/// the text's own frame, before it is mirrored and turned about `at`, so a mirrored text's
/// `Left` is the end its letters start from, on whichever side that falls.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextAnchor {
    pub horizontal: HorizontalAnchor,
    pub vertical: VerticalAnchor,
}

/// The horizontal part of a [`TextAnchor`]: the left end, the middle or the right end of each
/// line's box, which is the sum of its letters' advances (not the ink) and the side gap
/// ([`TEXT_SIDE_GAP_PER_HEIGHT`], [`TEXT_SIDE_GAP_PER_PEN`]) on each side.
///
/// A TrueType text is placed differently, because KiCad's placement of those was not measured:
/// with `Left`, the ink's left edge is the anchor; with `Center` or `Right`, the advance widths
/// alone are used (no side gap, which is a pen-dependent allowance fitted to stroke texts).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HorizontalAnchor {
    #[default]
    Left,
    Center,
    Right,
}

/// The vertical part of a [`TextAnchor`].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAnchor {
    /// The first line's baseline. Only the default anchor (Altium's placement) uses it; KiCad
    /// has no such justification.
    #[default]
    Baseline,
    /// The top of the text box.
    Top,
    /// The middle of the text box.
    Center,
    /// The bottom of the text box.
    Bottom,
}

/// How far a line's text box reaches past its advance width on each side, as the sum of
/// [`TEXT_SIDE_GAP_PER_HEIGHT`] times the text height and [`TEXT_SIDE_GAP_PER_PEN`] times the
/// pen width, so a text anchored by its left or right end starts this far in from the anchor.
/// Fitted, with the other box constants, as [`TextAnchor`] says.
pub const TEXT_SIDE_GAP_PER_HEIGHT: f64 = 0.048;
/// See [`TEXT_SIDE_GAP_PER_HEIGHT`].
pub const TEXT_SIDE_GAP_PER_PEN: f64 = 0.656;
/// The height of one line's text box, in text heights (the height of a capital).
pub const TEXT_BOX_HEIGHT: f64 = 1.17;
/// From the top of the box to the top of a capital, in text heights.
pub const TEXT_CAP_GAP: f64 = 0.04;
/// From the baseline to the bottom of the box, in text heights.
pub const TEXT_BASELINE_GAP: f64 = 0.13;
/// KiCad's distance between the baselines of two lines, in text heights.
pub const KICAD_LINE_PITCH: f64 = 1.61;

/// The letter shapes of a [`Text`].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub enum TextFont {
    /// The CAD program's own single-line font, drawn with a pen `width` mm wide. `font` names
    /// which of its stroke fonts the text uses.
    /// A zero width requests the font default pen, with zero thickness for layout.
    Stroke { width: f64, font: StrokeFont },
    /// A TrueType font, by family name and style; its outlines come from the font file, which
    /// [`ReadOutcome::font`] finds when the board embeds it.
    TrueType {
        name: String,
        bold: bool,
        italic: bool,
    },
}

/// Which of a CAD program's single-line fonts a stroke [`Text`] uses. Altium has the first three;
/// a reader for a program with one stroke font uses [`StrokeFont::Default`], or its own variant
/// where the font's spacing is known (KiCad).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StrokeFont {
    /// The program's default stroke font.
    #[default]
    Default,
    /// Its sans serif stroke font.
    SansSerif,
    /// Its serif stroke font.
    Serif,
    /// KiCad's stroke font (its default "KiCad Font"), drawn at the glyphs' own advances.
    KiCad,
    /// KiCad bold stroke glyphs (an explicit pen width is retained).
    KiCadBold,
    /// KiCad stroke glyphs with an italic shear.
    KiCadItalic,
    /// KiCad stroke glyphs with a heavier pen and italic shear.
    KiCadBoldItalic,
}

/// Where a 3D model for a component comes from.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub enum ModelSource {
    /// Stored inside the board file itself: the `id` of one of [`ReadOutcome::models`], which
    /// holds the unpacked file. Parts that use the same model share one id.
    Embedded { id: String },
    /// A model file the board links to but does not hold; the user's library may or may not have
    /// it. `file` is the bare file name: Altium keeps no folder for a linked model.
    External {
        file: String,
        /// The board's checksum of the file it was linked to, when it gives one. It tells the
        /// right file from another of the same name; [`InputFormat::model_checksum`] computes it
        /// for a file.
        checksum: Option<u32>,
    },
    /// No file: a prism made by extruding a flat outline, in component coordinates (mm, the
    /// component's origin at (0, 0), not rotated), from `standoff` above the board face the
    /// component sits on up to `height`. Altium calls this an extruded 3D body.
    Extruded {
        outline: Contour,
        standoff: f64,
        height: f64,
    },
    /// No file: an exact ball. `center` is its center's X and Y and `z` the height of the
    /// center above the part's seating plane (the same frame as an [`ModelSource::Extruded`]
    /// body, whose `standoff` and `height` are measured from that plane), all in the part's
    /// frame in mm; `radius` is in mm. The [`ModelRef`] offset and rotation apply to the center
    /// just as they do to an extruded outline: the center turns about the part origin, then
    /// moves by the offset. A radius that is not positive and finite is not a ball.
    Sphere { center: Point, z: f64, radius: f64 },
}

/// A reference to a component's 3D model, with the model's own placement on the component.
///
/// `offset`, `rotation_deg` and an [`ModelSource::Extruded`] outline are in the component's own
/// frame (see [`Placement`]). The model is turned about its own X, then Y, then Z axis, and then
/// moved by `offset`.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct ModelRef {
    /// Model file scale; defaults to one on each axis. Placements remain rigid.
    pub scale: [f64; 3],
    pub name: String,
    pub source: ModelSource,
    /// Model offset from the component origin, millimeters.
    pub offset: [f64; 3],
    /// Model rotation about X, Y, Z in degrees.
    pub rotation_deg: [f64; 3],
    /// What an [`ModelSource::Extruded`] body is drawn in, when the file says. `None` for a model
    /// file, which brings its own colors.
    pub color: Option<Color>,
    /// Body opacity in 0..=1, independent of its colors; `None` leaves it unspecified.
    pub opacity: Option<f64>,
}

/// A component placed on the board.
///
/// The component's own frame: its origin at `at` on the model plane supplied by [`Board::stack`]
/// (otherwise the face of the board it sits on), +Z out of
/// that face. A top-side part's frame is the board's, turned by `rotation_deg` about Z, at the
/// top face. A bottom-side part's frame is also turned by `rotation_deg` about Z, at the bottom
/// face, and then flipped over by half a turn about its own X axis, so its +Z points down and its
/// +Y is the board's -Y (before the turn). So a point (x, y) in the board seen from the top, turned
/// back into a bottom-side part's frame, has its y negated, and a turn about Z in that frame is a
/// turn the other way seen from the top. (Test boards confirm this for bottom-side parts at 180 and
/// 90 degrees, with models turned on their part.)
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// "R1", "U3".
    pub designator: String,
    /// The footprint name, e.g. "0603".
    pub footprint: String,
    /// The library the source names in front of the footprint's name (KiCad's
    /// `library:name`), apart from [`footprint`](Self::footprint): a writer that can name it
    /// joins the two again. `None` when the source names none; it may be empty.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub footprint_library: Option<String>,
    pub at: Point,
    pub rotation_deg: f64,
    pub side: Side,
    /// Every 3D body of the part, in the part's frame: the first is the part's main body, the
    /// rest are further bodies of the same part (each with its own color). Empty when the file
    /// gives none.
    pub models: Vec<ModelRef>,
    /// All model references were explicitly hidden. When the model list is empty, leave the
    /// part out without a substitute body or a missing-model warning.
    pub models_hidden: bool,
    /// Links to model files that the source hides, as it has them: they show nothing, and only a
    /// target that keeps links writes them, hidden.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub hidden_models: Vec<ModelRef>,
    /// The kind of component the source file names (tscircuit's `simple_led`, `simple_diode`,
    /// `simple_resistor`, ...); empty when the format has no such field.
    pub source_kind: String,
    /// The component's comment, often its value ("10k"); empty when the file gives none.
    pub comment: String,
    /// Whether the board file itself says the part is fitted: `false` for a part marked not to
    /// be placed (KiCad's DNP flag). `true` when the file has no such flag (an Altium board file
    /// has none; its assembly variants are in [`Board::variants`]).
    pub fitted: bool,
    /// How high the part stands above the board face it sits on, in mm, when the file says (a
    /// Gerber X3 component layer's `.CHgt`); `None` when it does not. A standard body takes it
    /// as its height.
    pub height: Option<f64>,
    /// The part's further data fields, by name, as the source writes them (Eagle's part
    /// attributes, such as a manufacturer's part number). The name and the value of the part are
    /// not among them. A field may be empty. Names differ, though perhaps only in case.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub properties: std::collections::BTreeMap<String, String>,
}

/// An assembly variant of the board's project: which parts it leaves out, fits and changes the
/// value of, against the base design. Designators are as the file writes them, matched exactly.
///
/// A part is left out of the variant when
/// `(!placement.fitted || not_fitted contains it) && !fitted contains it`. A reader never puts
/// one designator in both `not_fitted` and `fitted`; if a board model has it in both anyway,
/// `not_fitted` wins.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variant {
    /// The variant's name ("Lite").
    pub name: String,
    /// The designators of the parts this variant does not fit.
    pub not_fitted: Vec<String>,
    /// The designators of the parts this variant fits although the board marks them not fitted
    /// ([`Placement::fitted`] `false`, KiCad's DNP).
    pub fitted: Vec<String>,
    /// The parts whose comment (value) this variant changes.
    pub values: Vec<VariantValue>,
}

/// A part's comment (value) in one variant.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VariantValue {
    /// The part's designator ("R1").
    pub designator: String,
    /// Its comment in the variant ("22k").
    pub comment: String,
}

/// A hand-drawn mask opening, independent of pads, in board coordinates.
/// The opening is `contour` minus `holes`, in either winding.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct MaskOpening {
    pub side: Side,
    pub contour: Contour,
    pub holes: Vec<Contour>,
}

/// Explicit physical planes, in millimeters with the body bottom at zero.
/// Readers without explicit planes retain the legacy face placement.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub body_top: f64,
    /// Outer copper thickness, top then bottom.
    pub copper: [f64; 2],
    /// Mask coat thickness, top then bottom.
    pub mask: [f64; 2],
    /// Component model planes, top then bottom, including the measured assembly gap.
    pub part_plane: [f64; 2],
    /// True when the file states no stack and these planes and the copper positions are the
    /// reader's defaults. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub assumed: bool,
}

/// What a [`Stratum`] is made of, as far as the board needs to know.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StratumKind {
    Copper,
    /// A core, a prepreg, or any other insulating sheet.
    Dielectric,
    SolderMask,
}

/// One material sheet of the board, as the file states it.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct Stratum {
    pub kind: StratumKind,
    /// The name the source file uses, e.g. "Dielectric 1".
    pub name: String,
    /// In mm, always more than zero.
    pub thickness: f64,
    /// The index in [`Board::layers`] of the copper layer that this sheet is. `None` for every
    /// other kind.
    pub layer: Option<usize>,
    /// The material's name, when the file gives one.
    pub material: Option<String>,
    /// Whether a dielectric is a core or a prepreg, in the file's own word.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub dielectric_type: Option<String>,
    /// The relative permittivity (Dk), a number without a unit, when the file gives one.
    pub dielectric_constant: Option<f64>,
    /// The loss tangent (Df), a number without a unit, when the file gives one.
    pub loss_tangent: Option<f64>,
    /// The finish on this copper sheet, in the file's own words, when the file gives one.
    pub finish: Option<String>,
    /// The color of a dielectric sheet, in the file's own word, when the file gives one. The
    /// colors of the solder mask and silkscreen are in [`Appearance`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub color: Option<String>,
    /// Whether the file locks this sheet's thickness against changes.
    #[cfg_attr(feature = "serde", serde(default))]
    pub locked: bool,
}

/// What the file asks of the board maker beyond shapes and sheets. `false` and `None` where the
/// file does not ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fabrication {
    /// The finished dielectrics must meet the stated values (controlled impedance).
    pub impedance_controlled: bool,
    /// The board has a connector made of its edge.
    pub edge_connector: bool,
    /// That edge connector is beveled.
    pub bevelled_edge_connector: bool,
    /// The board edge has castellated pads.
    pub castellated_pads: bool,
    /// The board edge is plated.
    pub edge_plating: bool,
    /// The material of the silkscreen, top then bottom.
    pub silkscreen_material: [Option<String>; 2],
}

/// What a design rule asks for, in the kinds readers understand. Lengths are millimeters.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RuleConstraint {
    /// The least distance between copper of different nets on one layer.
    Clearance { min: f64 },
    /// The least distance from copper to the edge of the board.
    EdgeClearance { min: f64 },
    /// The widths a track may have, on every copper layer the board has. `None` for a value the
    /// file does not state for all of them.
    TrackWidth {
        min: Option<f64>,
        preferred: Option<f64>,
        max: Option<f64>,
    },
    /// The size a hole may have: the diameter of a round one, or the width of a slot.
    HoleSize { min: f64, max: f64 },
    /// The least distance between the edges of two holes.
    HoleToHole { min: f64 },
    /// The narrowest copper ring around a plated hole, from the hole's edge to the copper's edge.
    AnnularRing { min: f64 },
}

/// What a clearance rule asks of every pair of different nets that it takes, also when
/// exceptions keep the reader from handing over its [`RuleConstraint`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LeastClearance {
    /// The general clearance the rule states, in millimeters, above zero.
    Stated(f64),
    /// The rule leaves some pairs unchecked, or its number cannot be read.
    Unknown,
}

/// What a rule between one net or net class and every other object is for, by its exact name.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleTarget {
    Net(String),
    /// A class of [`Board::net_classes`], which may lack it.
    NetClass(String),
}

/// The [`DesignRule::kind`] of a rule that states only the width that new tracks should have, for
/// the whole board, and nothing else of the source.
pub const PREFERRED_WIDTH_RULE: &str = "PreferredTrackWidth";

/// A design rule as the file states it. Storing a rule does not check the board against it.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignRule {
    pub name: String,
    /// The source's own name for the kind of rule.
    pub kind: String,
    /// What the rule applies to, as the source writes it. A rule between two objects has two.
    pub scopes: Vec<String>,
    /// Whether the reader understands `scopes` as every object. `false` also covers a scope it
    /// does not understand, so such a rule must not be applied to the whole board.
    pub board_wide: bool,
    /// The one net or net class the rule is for, when the reader understands `scopes` as that and
    /// every other object. `None` for any other scope, a wider or a narrower one included.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub target: Option<RuleTarget>,
    /// Whether the source says that the rule is switched on.
    pub enabled: bool,
    /// The rank among the rules of one kind: the higher one wins. `None` when not known.
    pub priority: Option<i32>,
    /// The values, when the reader understands all of them.
    pub constraint: Option<RuleConstraint>,
    /// For a clearance rule between different nets; `None` for every other rule. It is read
    /// from `fields`, so it is not serialized.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub least_clearance: Option<LeastClearance>,
    /// Every field of the source's record, by its own name.
    pub fields: std::collections::BTreeMap<String, String>,
}

/// Nets that the designer grouped under one name. The class itself has no width or clearance here:
/// a reader that knows of a rule for it hands that over as a [`DesignRule`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetClass {
    pub name: String,
    /// The names of its nets, also of those without copper.
    pub nets: std::collections::BTreeSet<String>,
}

/// Two nets that the designer said carry one differential signal, by their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DifferentialPair {
    pub name: String,
    pub positive: String,
    pub negative: String,
}

/// Parts that the designer grouped under one name (a component class). The class itself has no
/// settings here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartClass {
    pub name: String,
    /// Its parts, as indexes into [`Board::components`].
    pub parts: std::collections::BTreeSet<usize>,
}

/// A designed copper pour: the boundary the designer drew, and the copper saved for it.
///
/// The copper stays in [`Board::copper`], so everything that draws or checks copper sees the same
/// items with or without a pour. The pour only points at them.
#[derive(Clone, Debug, PartialEq)]
pub struct Pour {
    /// The boundary as designed, not the edge of the saved copper.
    pub outline: Contour,
    /// The copper layers of the pour, as indexes into [`Board::layers`].
    pub layers: std::collections::BTreeSet<usize>,
    /// `None` as for copper: see [`Board::nets_stated`].
    pub net: Option<String>,
    pub fill: PourFill,
    /// The saved fill, as indexes into [`Board::copper`]. Each is a [`CopperItem::Region`].
    /// Empty for a pour of [`ZoneSettings`] that was saved without one.
    pub copper: Vec<usize>,
    /// The distance a rule of the board keeps between this pour and other nets, in mm; `None`
    /// when the reader cannot tell which rule holds for the pour. A rule of
    /// [`Board::design_rules`] for one net or net class that ranks higher keeps its own distance.
    pub clearance: Option<f64>,
    /// How a rule of the board joins pads of the pour's net; `None` as for `clearance`.
    pub thermal: Option<PourThermal>,
    /// The narrowest copper the fill keeps, in mm; `None` when the reader does not know it.
    pub min_width: Option<f64>,
    /// What filling does with copper that reaches nothing of the pour's net; `None` when the
    /// reader does not know it.
    pub islands: Option<PourIslands>,
    /// Which of two overlapping pours is filled first: the higher number. `None` when the reader
    /// does not know it; a conversion may then work it out from the saved copper.
    pub priority: Option<i32>,
}

/// The zone settings a source states beyond what [`Pour`] holds. A pour listed here came with
/// all the settings a refill follows, so a writer may write it as a zone to fill again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneSettings {
    /// By index into [`Board::pours`].
    pub pours: std::collections::BTreeMap<usize, PourSettings>,
    /// Pads with zone settings of their own, by index into [`Board::copper`].
    pub pads: std::collections::BTreeMap<usize, PadZone>,
    /// The messages of the read's notes about zones without copper that hold only for an output
    /// that keeps no zones. See [`ReadOutcome::keep_zone_notes`].
    pub unfilled_read_notes: std::collections::BTreeSet<String>,
    /// The messages of the [`Board::pour_notes`] about zones without copper, which hold only for
    /// an output that keeps zones.
    pub unfilled_kept_notes: std::collections::BTreeSet<String>,
    /// Nets with a zone whose fill is not in the file, so that the copper that joins their parts
    /// is missing here. A zone that was filled and stayed empty does not count.
    pub unfilled_nets: std::collections::BTreeSet<String>,
    /// What the reader says about one pour, by index into [`Board::pours`]. As for
    /// [`Board::pour_notes`], only a conversion that keeps the pour as a zone reports these.
    pub notes: std::collections::BTreeMap<usize, Vec<Note>>,
}

/// More of one pour's settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PourSettings {
    pub name: Option<String>,
    pub locked: bool,
    /// The holes of the designed outline.
    pub holes: Vec<Contour>,
    /// The gap and spoke width of thermal reliefs, also of a pour that does not relieve pads
    /// itself: a pad may ask for a relief.
    pub thermal_gap: Option<f64>,
    pub spoke_width: Option<f64>,
    /// The grid of a hatched pour: line width, open gap, and angle in degrees. `None` is solid.
    pub hatch: Option<[f64; 3]>,
    /// Settings that only the source's own program knows, by its name for each.
    pub own: std::collections::BTreeMap<String, String>,
}

/// What a pad says about the pours around it. `None` leaves it to the pour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadZone {
    pub clearance: Option<f64>,
    pub connection: Option<PadConnection>,
    pub thermal_gap: Option<f64>,
    pub spoke_width: Option<f64>,
    /// Degrees.
    pub spoke_angle: Option<f64>,
}

/// How a pad asks a pour to join it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadConnection {
    Isolated,
    Relief,
    Solid,
    /// A relief on a pad with a plated hole, and solid on another pad.
    ReliefThroughHoles,
}

/// What filling a pour does with a piece of copper that reaches nothing of the pour's net.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PourIslands {
    /// Every such piece stays.
    Keep,
    /// Every such piece is removed.
    Remove,
    /// Such a piece is removed when its area is under this, in square millimeters.
    RemoveSmaller(f64),
}

/// How the inside of a pour is filled. A reader lists only solid pours so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PourFill {
    Solid,
}

/// How a pour joins the pads of its own net.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PourThermal {
    /// Spokes of `spoke_width` mm across an air gap of `gap` mm.
    Relief {
        gap: f64,
        spoke_width: f64,
        spoke_count: u32,
        /// Degrees: 90 is along X and Y, 45 is diagonal, and `None` is unknown.
        spoke_angle: Option<f64>,
    },
    /// Spokes across a gap, where the source states no number of spokes.
    Spokes { gap: f64, spoke_width: f64 },
    /// The pour runs into the pad.
    Solid,
    /// The pour does not join the pad.
    Isolated,
}

/// The solder paste on a pad, by how far its opening extends beyond the pad's edge, in mm.
/// Negative shrinks the opening; one that shrinks to nothing is no paste.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadPaste {
    /// The pad follows the board's rule, which gives this expansion.
    Rule(f64),
    /// The pad has an expansion of its own.
    Own(f64),
    /// The opening extends by `expansion` plus `ratio` of the pad's size along each of its axes,
    /// as KiCad's paste margin ratio does. `ruled` when both come from the board's rule.
    Scaled {
        expansion: f64,
        ratio: f64,
        ruled: bool,
    },
    /// The pad gets no paste.
    Off,
}

/// An area where the designer keeps things out. It holds no copper, and nothing is made there.
///
/// Each of the five settings says whether that kind of thing is kept out: `Some(true)` kept out,
/// `Some(false)` allowed, and `None` when the file does not say or the reader does not know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keepout {
    /// The closed outline of the area.
    pub contour: Contour,
    /// Closed contours inside `contour` that are not part of the area.
    pub holes: Vec<Contour>,
    /// The layers the area is on, as indexes into [`Board::layers`]. Empty when the file does not
    /// say which; it does not mean every layer.
    pub layers: Vec<usize>,
    pub tracks: Option<bool>,
    pub vias: Option<bool>,
    pub pads: Option<bool>,
    /// Copper poured by a zone or a polygon pour.
    pub pours: Option<bool>,
    /// Components.
    pub parts: Option<bool>,
    /// The designator of the component whose footprint the area is part of, if any.
    pub owner: Option<String>,
    /// The name or description that the file gives it. `None` when it gives none.
    pub name: Option<String>,
}

impl Board {
    /// Whether the layer at this index stands for all copper at once (Altium's Multi-Layer,
    /// KiCad's `*.Cu`): it has no side and no position, and the reader does not name it as a
    /// layer it could not place.
    pub fn is_all_copper(&self, layer: usize) -> bool {
        all_copper(&self.layers, &self.unplaced_copper, layer)
    }
}

/// [`Board::is_all_copper`] for code that has the board's layers but not the board.
pub(crate) fn all_copper(layers: &[Layer], unplaced: &[usize], layer: usize) -> bool {
    layers
        .get(layer)
        .is_some_and(|l| l.side.is_none() && l.position.is_none())
        && !unplaced.contains(&layer)
}

/// What a [`Dimension`] measures, and so how it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DimensionKind {
    /// The distance between two points, along the line through them.
    #[default]
    Aligned,
    /// The horizontal or the vertical distance between two points.
    Orthogonal,
    /// A note with a line that points at something.
    Leader,
    /// A cross that marks a center.
    Center,
    /// The radius of a circle.
    Radial,
}

/// How a dimension words what it measures. The numbers are the source's own codes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DimensionFormat {
    pub prefix: String,
    pub suffix: String,
    pub units: u8,
    pub units_format: u8,
    pub precision: u8,
    pub suppress_zeroes: bool,
    pub override_value: Option<String>,
}

/// A dimension that the source computes again when its points move. Its lines and its text are
/// also in [`Board::graphics`] and [`Board::texts`], so a target without dimensions loses only
/// that link. Lengths are in mm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dimension {
    pub kind: DimensionKind,
    pub layer: usize,
    /// The measured points; of a center mark, the center and the end of one arm; of a radius,
    /// the center and the point on the circle.
    pub from: Point,
    pub to: Point,
    /// How far the dimension line is from the points: for an aligned dimension to the right of
    /// the direction from `from` to `to`, and for an orthogonal one below (horizontal) or to
    /// the right (vertical) of `from`.
    pub height: f64,
    /// Whether an orthogonal dimension measures the vertical distance.
    pub vertical: bool,
    /// How far a radius dimension's line runs on past the circle.
    pub leader_length: f64,
    pub line_width: f64,
    pub arrow_length: f64,
    pub arrows_inward: bool,
    pub extension_offset: f64,
    pub extension_height: f64,
    pub keep_text_aligned: bool,
    /// The source's codes for where the text goes and what frames a leader's text.
    pub text_position_mode: u8,
    pub text_frame: u8,
    pub format: Option<DimensionFormat>,
    /// The lines that draw it, by index into [`Board::graphics`].
    pub graphics: Vec<usize>,
    /// Its text, by index into [`Board::texts`].
    pub text: Option<usize>,
}

/// A whole board, read from a file.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub name: String,
    /// Board thickness reported by the file. With an explicit stack, its body plane
    /// determines the substrate thickness instead.
    pub thickness: Option<f64>,
    /// Physical stack planes, when the reader supplies them.
    pub stack: Option<Stack>,
    pub layers: Vec<Layer>,
    pub outline: Outline,
    /// The outlines of the further boards that the file holds beside the main one, each with its
    /// own cutouts, largest first. Their boxes neither touch each other nor the main outline's.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub more_outlines: Vec<Outline>,
    pub copper: Vec<CopperItem>,
    /// Additional openings cut from this side's mask and silkscreen.
    pub mask_openings: Vec<MaskOpening>,
    /// Lines, arcs and filled areas on drawn layers.
    pub graphics: Vec<Graphic>,
    pub texts: Vec<Text>,
    pub components: Vec<Placement>,
    /// The keepout areas. Only a read that keeps a design (not a package or a picture) gives
    /// them. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub keepouts: Vec<Keepout>,
    /// The copper layers whose place in the stack the reader could not tell, as indexes into
    /// `layers`. Such a layer has no side and no position, like the layer that stands for all
    /// copper, but its copper is on that layer only. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub unplaced_copper: Vec<usize>,
    /// The assembly variants of the board's project, in the project's order; empty when the
    /// board was read without its project or the project has none.
    pub variants: Vec<Variant>,
    /// 3D bodies that belong to no part, in board coordinates: X and Y as on the board seen
    /// from the top, Z from the top face of the board (up is positive; a body below the board
    /// has a negative Z). A [`ModelRef`]'s `offset`, `rotation_deg` and shape are in that frame.
    pub free_models: Vec<ModelRef>,
    /// Solder mask and silkscreen colors.
    pub appearance: Appearance,
    /// How far the solder mask opens past the edge of each bare pad, in mm, when the file says.
    /// `None` means the file does not say; readers of the board then use
    /// [`DEFAULT_SOLDER_MASK_EXPANSION`]. Per-pad overrides take precedence.
    pub solder_mask_expansion: Option<f64>,
    /// The design rules the file states, in its order; empty when the reader reads none.
    pub design_rules: Vec<DesignRule>,
    /// The designer's net classes, in the file's order; empty when the reader reads none. A class
    /// the source program makes itself, such as one of all nets, is not among them. It is not
    /// written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub net_classes: Vec<NetClass>,
    /// The differential pairs the file states, in its order; empty when the reader reads none.
    /// Pairs are never worked out from net names. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub differential_pairs: Vec<DifferentialPair>,
    /// The designer's component classes; empty when the reader reads none. A part may be in more
    /// than one. A class the source program makes itself, such as one of all parts, is not among
    /// them. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub part_classes: Vec<PartClass>,
    /// True when the file says of every piece of copper which net it is on, so that a net of
    /// `None` means no net. False (the default) when the net of at least one piece is not known;
    /// `None` then means only that the file does not say. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub nets_stated: bool,
    /// Every sheet the board is made of, from the top face down, with nothing left out between
    /// two of them. Empty (the default) when the reader does not know all of them; a list with a
    /// gap is never given. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub strata: Vec<Stratum>,
    /// What the file asks of the board maker beyond the sheets. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub fabrication: Fabrication,
    /// The solder paste on pads without a hole and with copper on one face, by index into
    /// `copper`. The paste is on that face. A pad that is not in it gets paste or not: the file
    /// does not say, or the reader does not know. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub pad_paste: std::collections::BTreeMap<usize, PadPaste>,
    /// The solder paste on pads with a hole (pin in paste), by index into `copper`: what the file
    /// says of the top, then of the bottom. The opening is that face's copper with the expansion.
    /// A face that is `None`, or a pad that is not in it, gets paste or not: the file does not
    /// say, or the reader does not know. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub hole_paste: std::collections::BTreeMap<usize, [Option<PadPaste>; 2]>,
    /// The pads, by index into `copper`, whose [`CopperItem::Pad`] `mask_expansion` is a setting
    /// of their footprint, not one of their own. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub footprint_mask: std::collections::BTreeSet<usize>,
    /// The pads, by index into `copper`, whose paste in [`Self::pad_paste`] or
    /// [`Self::hole_paste`] is a setting of their footprint. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub footprint_paste: std::collections::BTreeSet<usize>,
    /// The pads, by index into `copper`, that are one more layer of a pad of the file whose first
    /// layer an item before them holds. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub further_layers: std::collections::BTreeSet<usize>,
    /// The pads, by index into `copper`, whose file names the two outer copper layers and no
    /// other one. Of a pad that is one item for each layer, this has the first. The copper of
    /// each item is in `copper`. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub outer_pads: std::collections::BTreeSet<usize>,
    /// The designed pours whose saved copper is all in `copper`. A reader that does not know a
    /// pour whole leaves it out, so this may hold some pours of a board and not others. It is not
    /// written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub pours: Vec<Pour>,
    /// What the reader left out about pours. Only a conversion that keeps designed pours reports
    /// these, so they are not among the notes of the read. They are not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub pour_notes: Vec<Note>,
    /// Zone settings beyond `pours`, of pours and of pads. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub zone_settings: ZoneSettings,
    /// The names the source shows for layers, by the layer's own name, when they differ: KiCad's
    /// user names of copper layers. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub shown_names: std::collections::BTreeMap<String, String>,
    /// The width of the line the source draws the outline with, in mm, when the reader knows it.
    /// It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub outline_width: Option<f64>,
    /// The line width of each outline segment, in mm, when the source draws them with more than
    /// one: the outer contour's in the order of its segments, then each cutout's. Empty otherwise.
    /// It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub outline_segment_widths: Vec<Vec<f64>>,
    /// True when the file states no thickness and `thickness` is the reader's default. The KiCad
    /// and Eagle readers say so in their [`circuit::CircuitFacts`] instead. It is not written to
    /// JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub thickness_assumed: bool,
    /// The dimensions among `graphics` and `texts`. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub dimensions: Vec<Dimension>,
    /// Assembly marks, net ties, locks, and groups. It is not written to JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub marks: Marks,
    /// The title block, more of the variants, pictures, tables, and barcodes. It is not written to
    /// JSON.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub kept: Kept,
    /// The vias whose ring is not of the via's own size on every copper layer, by index into
    /// `copper`: each such layer (an index into `layers`) with its ring's diameter. A diameter no
    /// larger than the drill means the via has no ring on that layer.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub via_rings: std::collections::BTreeMap<usize, Vec<(usize, f64)>>,
}

impl Board {
    /// The main outline, then those of the further boards in the file.
    pub fn outlines(&self) -> impl Iterator<Item = &Outline> {
        std::iter::once(&self.outline).chain(&self.more_outlines)
    }
}

/// The mask expansion used when a board file does not give one: 0.1 mm, a common value on real
/// boards.
pub const DEFAULT_SOLDER_MASK_EXPANSION: f64 = 0.1;

// ---------------------------------------------------------------------------------------------
// The input-format trait
// ---------------------------------------------------------------------------------------------

/// How sure a format is that a file is its kind.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detection {
    /// Not this format.
    No,
    /// The file name fits but the contents were not checked.
    MaybeByName,
    /// The contents are this format.
    Yes,
}

/// How serious a [`Note`] is.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Something was left out of the result.
    Dropped,
    /// Something was read but may be wrong.
    Warning,
    /// Just good to know.
    Info,
}

/// One line of the read report. Nothing is dropped silently: a dropped item gets a note.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub severity: Severity,
    pub message: String,
}

/// A 3D model file stored inside the board file, unpacked, for [`ModelSource::Embedded`].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmbeddedModel {
    /// What [`ModelSource::Embedded`] points to.
    pub id: String,
    /// The model's file name as the board gives it, e.g. "box-1608.step".
    pub name: String,
    /// The unpacked file bytes (usually STEP; the package writer negotiates other formats).
    /// The historical field name is retained for compatibility.
    pub step: Vec<u8>,
}

/// A TrueType font file stored inside the board file, unpacked, for [`TextFont::TrueType`].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmbeddedFont {
    /// The family, as [`TextFont::TrueType`] names it, e.g. "DejaVu Sans Mono".
    pub family: String,
    /// The face's full name, e.g. "DejaVu Sans Mono Bold".
    pub full_name: String,
    /// The style's name, e.g. "Book", "Bold" or "Oblique".
    pub style: String,
    pub bold: bool,
    pub italic: bool,
    /// The TrueType file itself. It keeps its own license, which the file names. The reader
    /// hands it over as the board stores it, without checking that it is a TrueType file, so
    /// a program that draws with it has to treat it as untrusted input.
    pub data: Vec<u8>,
}

impl EmbeddedFont {
    /// True when this is the file for `font`: the same family (in any case) and style.
    pub fn serves(&self, font: &TextFont) -> bool {
        match font {
            TextFont::TrueType { name, bold, italic } => {
                self.family.eq_ignore_ascii_case(name)
                    && self.bold == *bold
                    && self.italic == *italic
            }
            TextFont::Stroke { .. } => false,
        }
    }
}

/// What [`InputFormat::read`] returns.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadOutcome {
    pub board: Board,
    pub notes: Vec<Note>,
    /// The embedded 3D models the board's components use, each once.
    pub models: Vec<EmbeddedModel>,
    /// The embedded font files the board's texts use, each once.
    pub fonts: Vec<EmbeddedFont>,
}

impl ReadOutcome {
    /// Leaves one note about each zone without copper: for an output that keeps zones
    /// (`kept`), the one that says to fill it; for any other, the one that says its copper is
    /// left out.
    pub fn keep_zone_notes(&mut self, kept: bool) {
        let zones = &self.board.zone_settings;
        if kept {
            self.notes
                .retain(|n| !zones.unfilled_read_notes.contains(&n.message));
        } else {
            self.board
                .pour_notes
                .retain(|n| !zones.unfilled_kept_notes.contains(&n.message));
        }
    }

    /// The embedded font file for a text's font, if the board has it.
    pub fn font(&self, font: &TextFont) -> Option<&EmbeddedFont> {
        self.fonts.iter().find(|f| f.serves(font))
    }
}

/// Why a file could not be read.
#[derive(Debug)]
pub enum ReadError {
    /// The file is bigger than [`MAX_INPUT_BYTES`].
    TooLarge { bytes: usize },
    /// The file is not this format, or is damaged.
    Invalid(String),
    /// A valid file, but it uses something this version cannot read yet.
    NotYet(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { bytes } => write!(f, "the file is too large ({bytes} bytes)"),
            Self::Invalid(why) => write!(f, "not a readable board file: {why}"),
            Self::NotYet(what) => write!(f, "not supported yet: {what}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// One board file format. Add a format by implementing this; nothing else in Dutchman changes.
///
/// Rules every implementation follows: input is hostile, so it returns an error and never
/// panics; it never opens other files itself (the bytes are handed to it); it records every
/// loss as a [`Note`].
pub trait InputFormat {
    /// A stable id for reports: "altium_pcbdoc".
    fn id(&self) -> &'static str;
    /// A name for people: "Altium PCB document (.PcbDoc)".
    fn name(&self) -> &'static str;
    /// File extensions, lower case, no dot.
    fn extensions(&self) -> &'static [&'static str];
    /// Looks at the first bytes of a file (at least 512 are given when the file has them) and
    /// its extension, and says whether it is this format. Cheap; no full parse.
    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection;
    /// Reads the whole file into the neutral model.
    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError>;
    /// Reads with explicit layer roles. Readers that cannot retain the requested layers refuse them.
    fn read_mapped(&self, bytes: &[u8], mapping: &LayerMap) -> Result<ReadOutcome, ReadError> {
        if !mapping.0.is_empty() {
            return Err(ReadError::NotYet("layer mapping for this format".into()));
        }
        self.read(bytes)
    }
    /// Whether [`Self::layers`] lists this format's layers.
    fn lists_layers(&self) -> bool {
        false
    }
    /// Lists every layer the file defines, with its name as [`LayerMap`] takes it, what
    /// [`Self::read`] draws it as, and how many objects lie on it, without reading their geometry.
    fn layers(&self, _bytes: &[u8]) -> Result<Vec<LayerListing>, ReadError> {
        Err(ReadError::NotYet(format!(
            "listing the layers of {}: read takes no --layer for this format",
            self.name()
        )))
    }
    /// This format's checksum of a model file, to compare with a linked model's
    /// [`ModelSource::External`] `checksum`. `None` for a format that keeps none.
    fn model_checksum(&self, _file: &[u8]) -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purposes_read_back_from_their_words() {
        for purpose in LayerPurpose::NAMED {
            assert_eq!(LayerPurpose::from_words(purpose.words()), purpose);
        }
        assert_eq!(LayerPurpose::from_words("3D body"), LayerPurpose::Body3D);
        assert_eq!(
            LayerPurpose::from_words("Gold Plating"),
            LayerPurpose::GoldPlating
        );
        let other = LayerPurpose::from_words("wire bonding");
        assert_eq!(other, LayerPurpose::Other("wire bonding".into()));
        assert_eq!(other.words(), "wire bonding");
    }

    #[test]
    fn display_of_errors_is_plain_english() {
        let e = ReadError::NotYet("copper".into());
        assert_eq!(e.to_string(), "not supported yet: copper");
    }

    #[test]
    fn a_text_finds_its_font_by_family_and_style() {
        let face = |bold: bool, italic: bool| EmbeddedFont {
            family: "DejaVu Sans Mono".into(),
            bold,
            italic,
            ..EmbeddedFont::default()
        };
        let out = ReadOutcome {
            fonts: vec![face(false, false), face(true, false)],
            ..ReadOutcome::default()
        };
        let wants = |name: &str, bold: bool, italic: bool| TextFont::TrueType {
            name: name.into(),
            bold,
            italic,
        };
        let found = |font: TextFont| out.font(&font).map(|f| (f.bold, f.italic));
        assert_eq!(
            found(wants("DejaVu Sans Mono", false, false)),
            Some((false, false))
        );
        assert_eq!(
            found(wants("dejavu sans mono", true, false)),
            Some((true, false))
        );
        assert_eq!(found(wants("DejaVu Sans Mono", false, true)), None);
        assert_eq!(found(wants("Arial", false, false)), None);
        let stroke = TextFont::Stroke {
            width: 0.2,
            font: StrokeFont::Default,
        };
        assert_eq!(found(stroke), None);
    }
}

#[cfg(test)]
mod sweep_tests {
    use super::*;

    fn arc(start_deg: f64, end_deg: f64, clockwise: bool) -> Segment {
        Segment::Arc {
            center: Point { x: 0.0, y: 0.0 },
            radius: 1.0,
            start_deg,
            end_deg,
            clockwise,
        }
    }

    #[test]
    fn an_arc_sweeps_in_its_own_direction() {
        assert_eq!(arc(0.0, 90.0, false).sweep_deg(), Some(90.0));
        assert_eq!(arc(90.0, 0.0, true).sweep_deg(), Some(-90.0));
        assert_eq!(arc(0.0, 90.0, true).sweep_deg(), Some(-270.0));
        assert_eq!(arc(350.0, 10.0, false).sweep_deg(), Some(20.0));
        assert_eq!(arc(30.0, 30.0, false).sweep_deg(), Some(360.0));
        assert_eq!(arc(30.0, 390.0, true).sweep_deg(), Some(-360.0));
        assert_eq!(arc(-90.0, 90.0, false).sweep_deg(), Some(180.0));
        assert_eq!(arc(720.0, 10.0, false).sweep_deg(), Some(10.0));
        assert_eq!(arc(720.0, 10.0, true).sweep_deg(), Some(-350.0));
        // Ends a hair apart are a whole circle, not a sliver, in either direction.
        assert_eq!(arc(30.0, 30.0 + 1e-12, false).sweep_deg(), Some(360.0));
        assert_eq!(arc(30.0, 30.0 - 1e-12, true).sweep_deg(), Some(-360.0));
        let line = Segment::Line {
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 1.0, y: 0.0 },
        };
        assert_eq!(line.sweep_deg(), None);
    }
}

#[cfg(test)]
mod hole_tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn close(p: Point, x: f64, y: f64) -> bool {
        near(p.x, x) && near(p.y, y)
    }

    #[test]
    fn a_short_slot_is_swapped_and_turned_and_an_even_one_is_round() {
        assert_eq!(
            Hole::slot(0.8, 2.2, 10.0),
            (
                Hole::Slot {
                    width: 0.8,
                    length: 2.2,
                    rotation_deg: 10.0
                },
                false
            )
        );
        assert_eq!(
            Hole::slot(2.2, 0.8, 10.0),
            (
                Hole::Slot {
                    width: 0.8,
                    length: 2.2,
                    rotation_deg: 100.0
                },
                true
            )
        );
        assert_eq!(
            Hole::slot(1.0, 1.0, 45.0),
            (Hole::Round { diameter: 1.0 }, false)
        );
    }

    #[test]
    fn a_slot_within_a_nanometer_of_round_is_round() {
        // 0.5 nm longer than wide (a size KiCad's 1e-6 mm can come near): round.
        assert_eq!(
            Hole::slot(0.8, 0.800_000_5, 0.0),
            (Hole::Round { diameter: 0.8 }, false)
        );
        assert_eq!(
            Hole::slot(0.800_000_5, 0.8, 0.0),
            (
                Hole::Round {
                    diameter: 0.800_000_5
                },
                false
            )
        );
        // 2 nm longer: a slot, whose straight sides board-step keeps.
        assert!(matches!(
            Hole::slot(0.8, 0.800_002, 0.0),
            (Hole::Slot { .. }, false)
        ));
    }

    #[test]
    fn sizes_of_each_hole() {
        let slot = Hole::Slot {
            width: 0.8,
            length: 2.2,
            rotation_deg: 0.0,
        };
        let square = Hole::Square {
            side: 1.0,
            rotation_deg: 0.0,
        };
        let round = Hole::Round { diameter: 1.0 };
        assert!(round.is_round() && !slot.is_round() && !square.is_round());
        assert!(near(slot.bounding_diameter(), 2.2) && near(slot.width(), 0.8));
        assert!(near(square.bounding_diameter(), std::f64::consts::SQRT_2));
        assert_eq!(round.round_diameter(), Some(1.0));
        assert_eq!(slot.round_diameter(), None);
        let Some(Hole::Slot {
            width,
            length,
            rotation_deg,
        }) = slot.inset(0.025)
        else {
            panic!("{:?}", slot.inset(0.025));
        };
        assert!(near(width, 0.75) && near(length, 2.15) && rotation_deg == 0.0);
        assert_eq!(round.inset(0.5), None);
    }

    #[test]
    fn a_slot_outline_turns_with_its_pad_and_its_own_turn() {
        // A 0.8 x 2.2 slot turned 30 on a pad turned 60: its long axis along y.
        let slot = Hole::Slot {
            width: 0.8,
            length: 2.2,
            rotation_deg: 30.0,
        };
        let at = Point { x: 10.0, y: 5.0 };
        let o = slot.outline(at, 60.0);
        let [Segment::Line { from: a, to: b }, Segment::Arc {
            center: c1,
            radius: r1,
            start_deg: s1,
            end_deg: e1,
            clockwise: false,
        }, Segment::Line { from: c, to: d }, Segment::Arc {
            center: c2,
            radius: r2,
            start_deg: s2,
            end_deg: e2,
            clockwise: false,
        }] = o.segments.as_slice()
        else {
            panic!("{o:?}");
        };
        // The straight sides 1.4 long at x 10.4 (going up) and x 9.6 (going down).
        assert!(close(*a, 10.4, 4.3) && close(*b, 10.4, 5.7), "{o:?}");
        assert!(close(*c, 9.6, 5.7) && close(*d, 9.6, 4.3), "{o:?}");
        // The half circles about the ends of the axis, (10, 5.7) from 0 to 180 and (10, 4.3)
        // from 180 to 360 (0).
        assert!(close(*c1, 10.0, 5.7) && near(*r1, 0.4) && near(*s1, 0.0) && near(*e1, 180.0));
        assert!(close(*c2, 10.0, 4.3) && near(*r2, 0.4) && near(*s2, 180.0) && near(*e2, 0.0));
    }

    #[test]
    fn a_slot_built_shorter_than_wide_is_a_round_hole_of_its_width() {
        let short = Hole::Slot {
            width: 2.0,
            length: 1.0,
            rotation_deg: 30.0,
        };
        assert!(near(short.bounding_diameter(), 2.0));
        let o = short.outline(Point { x: 5.0, y: 5.0 }, 0.0);
        // No straight run: both lines have no length, and both half circles share the center.
        for s in &o.segments {
            match *s {
                Segment::Line { from, to } => assert!(close(from, to.x, to.y), "{o:?}"),
                Segment::Arc { center, radius, .. } => {
                    assert!(close(center, 5.0, 5.0) && near(radius, 1.0), "{o:?}");
                }
            }
        }
    }

    #[test]
    fn a_square_and_a_round_outline() {
        let square = Hole::Square {
            side: 1.0,
            rotation_deg: 45.0,
        };
        let o = square.outline(Point { x: 0.0, y: 0.0 }, 0.0);
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let corners: Vec<Point> = o
            .segments
            .iter()
            .filter_map(|s| match *s {
                Segment::Line { from, .. } => Some(from),
                Segment::Arc { .. } => None,
            })
            .collect();
        assert_eq!(corners.len(), 4);
        assert!(close(corners[0], 0.0, -h) && close(corners[1], h, 0.0));
        assert!(close(corners[2], 0.0, h) && close(corners[3], -h, 0.0));
        let round = Hole::Round { diameter: 2.0 }.outline(Point { x: 1.0, y: 1.0 }, 30.0);
        assert_eq!(round.segments.len(), 2);
        assert!(round
            .segments
            .iter()
            .all(|s| matches!(*s, Segment::Arc { center, radius, .. }
                if close(center, 1.0, 1.0) && near(radius, 1.0))));
    }
}

#[cfg(test)]
mod stack_tests {
    #[test]
    fn unspecified_stack_keeps_legacy_placement() {
        assert!(super::Board::default().stack.is_none());
    }

    /// A via whose protection is unknown leaves the field out of its JSON; reading it back must
    /// put the unknown protection back, and a float must keep every bit.
    #[cfg(feature = "serde")]
    #[test]
    fn via_without_protection_survives_json() -> Result<(), serde_json::Error> {
        use super::{CopperItem, Point, ViaProtection};
        let via = CopperItem::Via {
            protection: ViaProtection::default(),
            net: None,
            at: Point {
                x: 0.1 + 0.2,
                y: -1.0e-300,
            },
            diameter: 0.6,
            drill: 0.3,
            tented: [Some(true), None],
            mask_expansion: [None, Some(-0.05)],
            layers: Some((0, 3)),
        };
        let json = serde_json::to_string(&via)?;
        assert!(!json.contains("protection"));
        let back: CopperItem = serde_json::from_str(&json)?;
        assert_eq!(back, via);
        let CopperItem::Via { at, .. } = back else {
            return Ok(());
        };
        assert_eq!(at.x.to_bits(), (0.1f64 + 0.2).to_bits());
        Ok(())
    }
}
