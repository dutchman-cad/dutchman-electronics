//! A Gerber layer file (Layer Format sections 3 and 4) read into graphical objects, each with
//! its polarity and its areas, in mm.
//!
//! Every object keeps the shape it covers as exact contours ([`Area`]); a draw also keeps the
//! line or arc its aperture was dragged along, and a region its contours, so that the profile
//! can be read as the outline it draws ([`Path`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use board_model::crossings::CrossingBudget;
use board_model::{Contour, Point, Segment};

use crate::aperture::{self, Aperture, Macro, MacroWork};
use crate::shape::{self, pt, Area, Transform};

/// The most objects one file may make, step-and-repeat and blocks counted out.
pub(crate) const MAX_OBJECTS: usize = 2_000_000;
/// The most contour segments one file's objects may hold together.
pub(crate) const MAX_SEGMENTS: usize = 8_000_000;
/// The most objects, and contour segments, the used files of one set may make together. A board of
/// 100,000 copper objects is far below both; the limits per file alone let a few short files with
/// step and repeat fill the memory.
const MAX_SET_OBJECTS: usize = 4_000_000;
const MAX_SET_SEGMENTS: usize = 16_000_000;
/// The most points that the arcs and lines of all layer files of a set make: 20 files at
/// [`MAX_FLATTENED_POINTS`]. A full circle of a few bytes makes up to 4,096.
const MAX_SET_POINTS: usize = 160_000_000;
/// Most stored geometry units across all aperture definitions, including redefinitions.
const MAX_APERTURE_SEGMENTS: usize = 1_000_000;
/// Most sampled points all objects of a layer may require, before any point cache is built.
const MAX_FLATTENED_POINTS: usize = 8_000_000;
/// The longest extended command (between two `%`), in bytes.
const MAX_EXTENDED: usize = 4 << 20;
/// The deepest nesting of step-and-repeat and block statements.
const MAX_NESTING: usize = 16;
/// The most digits a coordinate may have.
const MAX_DIGITS: usize = 15;
/// The most apertures one file may define.
const MAX_APERTURES: usize = 100_000;
/// The most aperture or object attributes the attribute dictionary (5.1) holds at once, each.
const MAX_ATTRIBUTES: usize = 64;
/// The longest attribute name read, in bytes.
const MAX_ATTRIBUTE_NAME: usize = 128;
/// The longest value an attribute command (TA, TO) may give, its fields together, in bytes.
pub(crate) const MAX_ATTRIBUTE_VALUE: usize = 1024;
/// The most fields an attribute command's value may have.
pub(crate) const MAX_ATTRIBUTE_FIELDS: usize = 64;
/// The most distinct unused attribute names one file's information note lists.
const MAX_UNUSED_NAMES: usize = 32;
/// The most regions left out for their crossings that get a note of their own; more are counted.
const MAX_NAMED_REGIONS: usize = 20;
/// The most characters of a net's name in such a note.
const MAX_NAMED_NET: usize = 200;
/// Object attributes the reader takes (5.6): net, pin, and component. Those of the component
/// family (`.C…`) are counted by the component notes.
const READ_OBJECT: [&str; 3] = [".N", ".P", ".C"];
/// File attributes that are bookkeeping only: never noted (docs/reader-loss-audit.md).
const FILE_BOOKKEEPING: [&str; 5] = [
    ".MD5",
    ".CreationDate",
    ".SameCoordinates",
    ".Part",
    ".GenerationSoftware",
];
/// Aperture functions (5.3) the reader uses: pads that become board pads, and the placement anchor.
const READ_FUNCTIONS: [&str; 3] = ["SMDPad", "BGAPad", "ComponentMain"];
/// The most `ComponentMain` flashes one file may give.
pub(crate) const MAX_COMPONENTS: usize = 10_000;

/// What a draw or a region traced, kept for the profile.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Path {
    /// The line or arc a draw's aperture was dragged along.
    Stroke(Segment),
    /// A region. Its contour as the file has it is kept only for a profile: the areas of the
    /// object hold the same points, so for any other layer it would be a second copy of them.
    Region(Option<Contour>),
}

/// One graphical object (2.3).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Object {
    pub dark: bool,
    pub areas: Vec<Area>,
    pub path: Option<Path>,
    /// The one net an object's `.N` (5.6.13) names; `None` for an object
    /// whose `.N` is missing, empty, `N/C` or lists several names.
    pub net: Option<Arc<str>>,
    /// The width of the round pen that drew it, in mm: the diameter of a draw's circle aperture.
    /// `None` for a flash, a region, and a draw with another aperture.
    pub pen: Option<f64>,
    /// The part its `.C` (5.6.15) names, when it names one.
    pub part: Option<Arc<str>>,
}

impl Object {
    fn segments(&self) -> usize {
        self.areas
            .iter()
            .map(|a| {
                a.outer.segments.len() + a.holes.iter().map(|h| h.segments.len()).sum::<usize>()
            })
            .sum::<usize>()
            .max(1)
    }

    fn transformed(&self, t: &Transform, toggle: bool) -> Object {
        Object {
            dark: self.dark != toggle,
            areas: self.areas.iter().map(|a| a.transformed(t)).collect(),
            path: self.path.as_ref().map(|p| match p {
                Path::Stroke(s) => Path::Stroke(t.segment(s)),
                Path::Region(c) => Path::Region(c.as_ref().map(|c| t.contour(c))),
            }),
            net: self.net.clone(),
            pen: self.pen.map(|width| width * t.scale),
            part: self.part.clone(),
        }
    }
}

/// A layer file, read.
#[derive(Clone, Debug, Default)]
pub(crate) struct LayerFile {
    /// The `.FileFunction` attribute's fields, when the file has one.
    pub function: Option<Vec<String>>,
    pub altium: bool,
    pub physical_order: Option<u32>,
    /// The `.FilePolarity` attribute's value.
    pub polarity: Option<String>,
    /// The `.ProjectId` attribute's value, whole.
    pub project: Option<String>,
    pub objects: Vec<Object>,
    /// A region contour crosses itself. Its areas keep every lobe, but the contour is as drawn.
    pub crossed: bool,
    /// Drawing operations in the file, regardless of polarity; region edges are not draws.
    pub drawing_counts: board_model::LayerCounts,
    /// The flashes of rectangle apertures without a hole, outside blocks and step and repeat:
    /// how an X2 drill file draws a square hole.
    pub rectangles: Vec<RectangleFlash>,
    /// The step between coordinates the file can give, in mm (from FS and MO).
    pub resolution: Option<f64>,
    /// The flashes of apertures whose `.AperFunction` is `ComponentMain` (5.6.10), outside
    /// blocks and step and repeat: one per part of a component layer (6.9).
    pub components: Vec<ComponentFlash>,
    /// The draws of apertures whose `.AperFunction` is `ComponentOutline` (5.6.10), drawn dark
    /// outside blocks and step and repeat, in the file's order.
    pub outlines: Vec<OutlineDraw>,
    /// The flashes carrying a `.P` object attribute (5.6.14), drawn dark outside blocks and step
    /// and repeat: a component's pads on a copper layer.
    pub pads: Vec<PadFlash>,
    /// The components a `.P` names on objects that are not a [`PadFlash`]: regions, draws,
    /// flashes of block apertures, clear flashes and flashes inside a block or step and repeat.
    /// A name is listed again only after another one.
    pub other_pads: Vec<Arc<str>>,
    /// The net names the file's objects carry in `.N` (5.6.13), `N/C` and empty names left out:
    /// connectivity the board model has no place for yet. At most [`MAX_NETS`] are kept.
    pub nets: std::collections::BTreeSet<String>,
    /// The file states `.N` on some object, a net name or not: without one anywhere, nets come
    /// from the copper that touches.
    pub net_attributes: bool,
    /// The flashes without a `.P` attribute, drawn dark outside blocks and step and repeat: each
    /// may be a pad of no part, where the solder mask opens over it.
    pub flashes: Vec<BareFlash>,
    /// What was skipped or may be wrong, for the read report.
    pub warnings: Vec<String>,
    /// What the file said that the board model has no place for (not a fault of the file).
    pub infos: Vec<String>,
}

/// An attribute's value: its fields, unescaped (3.4.3, 3.4.4).
pub(crate) type Fields = Arc<Vec<String>>;

/// A `ComponentMain` flash: where it is (the part's reference point), the object attributes it
/// carries (5.4) by name, and the file's unit (mm per unit, for `.CHgt`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ComponentFlash {
    pub at: Point,
    pub attributes: Vec<(Arc<str>, Fields)>,
    pub unit: f64,
}

/// A `ComponentOutline` draw: its line or arc, how wide it is (mm), the fields of its aperture's
/// `.AperFunction` (the second is the outline's type), and the `.C` in force (5.6.15).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutlineDraw {
    pub segment: Segment,
    pub width: f64,
    pub function: Fields,
    pub part: Option<Fields>,
}

/// A flash with a `.P` object attribute: the object it made (an index into
/// [`LayerFile::objects`]), the component it belongs to (`.P`'s first field) and its aperture's
/// `.AperFunction`, when it has one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PadFlash {
    pub object: usize,
    pub at: Point,
    pub refdes: Arc<str>,
    /// All fields of the `.P` in force: the component, the pad number, and perhaps a function.
    pub pin: Option<Fields>,
    pub function: Option<Fields>,
}

/// A flash without a `.P`: the object it made (an index into [`LayerFile::objects`]), where it
/// is, and what its aperture says it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BareFlash {
    pub object: usize,
    pub at: Point,
    pub kind: FlashKind,
}

/// What a flash's aperture function (`.AperFunction`, 5.6.10) says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlashKind {
    /// The aperture states no function, as in a plain set.
    Plain,
    /// `ViaPad`.
    Via,
    /// `SMDPad` or `BGAPad`.
    Smd,
    /// Any other function.
    Other,
}

impl FlashKind {
    pub(crate) fn of(function: Option<&Fields>) -> FlashKind {
        match function.and_then(|f| f.first()).map(String::as_str) {
            None => FlashKind::Plain,
            Some("ViaPad") => FlashKind::Via,
            Some("SMDPad" | "BGAPad") => FlashKind::Smd,
            Some(_) => FlashKind::Other,
        }
    }
}

/// A flash of a rectangle aperture: its center, its sides along its own x and y (mm), and how
/// far it is turned (degrees counterclockwise, mirroring included).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RectangleFlash {
    pub at: Point,
    pub x: f64,
    pub y: f64,
    pub rotation_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Plot {
    Linear,
    Clockwise,
    CounterClockwise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Quadrant {
    Unset,
    Single,
    Multi,
}

#[derive(Clone, Copy, Debug)]
struct Format {
    integers: usize,
    decimals: usize,
    /// Trailing zeros are left out instead of leading ones (deprecated, 8.2.1).
    trailing: bool,
    /// Coordinates are relative to the current point (deprecated, 8.2.1).
    incremental: bool,
}

enum Frame {
    StepRepeat {
        x: u32,
        y: u32,
        i: f64,
        j: f64,
        objects: Vec<Object>,
    },
    Block {
        number: u32,
        objects: Vec<Object>,
    },
}

/// How far, in mm, an arc's end may lie off the circle through its start (both measured from
/// the center) before the arc is treated as having no defined shape. Exporters write arcs whose
/// two radii agree to their coordinate resolution, well inside this.
const MAX_ARC_RADIUS_GAP: f64 = 0.01;

/// The most distinct net names of one layer file the reader remembers, to count them.
const MAX_NETS: usize = 100_000;

/// Where a region contour crosses itself.
struct CrossingPlace {
    at: Point,
    /// It lies in a block aperture (4.11), so `at` is relative to the block's origin.
    in_block: bool,
}

#[derive(Default)]
struct Counts {
    undefined: usize,
    odd_draws: usize,
    open_contours: usize,
    unset_quadrant: bool,
    /// Arcs whose end lies off the circle through their start by more than
    /// [`MAX_ARC_RADIUS_GAP`]; drawn as straight lines.
    uneven_arcs: usize,
    /// Attribute commands past the dictionary's limits, or with a name or value too long.
    attributes_over: usize,
    /// Fields whose escapes (3.4.3) are not valid, read as written.
    bad_escapes: usize,
    /// `ComponentMain` flashes past [`MAX_COMPONENTS`], or inside a block or step and repeat.
    components_left_out: usize,
    /// `ComponentOutline` draws that are clear, inside a block or step and repeat, or not drawn
    /// with a circle.
    outlines_left_out: usize,
    /// `ComponentPin` flashes without a `.P`, clear, or inside a block or step and repeat.
    pins_left_out: usize,
    /// Region contours that cross themselves too often, so that they were left out.
    crossed_regions: usize,
    /// Region contours that cross themselves and keep every lobe, and where the first one does.
    self_crossing: usize,
    self_crossing_at: Option<CrossingPlace>,
    /// Outline primitives that cross themselves, with the first aperture that has one.
    crossed_outlines: usize,
    crossed_outline_in: Option<u32>,
    /// Attribute commands (and aperture functions) read into no part of the board, by what they
    /// are called, for one information note; at most [`MAX_UNUSED_NAMES`] names, the rest in
    /// `unused_more`.
    unused: BTreeMap<String, usize>,
    unused_more: usize,
}

impl Counts {
    fn unused(&mut self, what: String) {
        if let Some(n) = self.unused.get_mut(&what) {
            *n = n.saturating_add(1);
        } else if self.unused.len() < MAX_UNUSED_NAMES {
            self.unused.insert(what, 1);
        } else {
            self.unused_more = self.unused_more.saturating_add(1);
        }
    }
}

/// The attribute dictionary (5.1): the aperture and the object attributes in force, by name.
#[derive(Default)]
struct Dictionary {
    aperture: BTreeMap<Arc<str>, Fields>,
    object: BTreeMap<Arc<str>, Fields>,
}

struct Reader {
    format: Option<Format>,
    /// mm per file unit; `None` until MO (or a deprecated G70/G71) sets it.
    unit: Option<f64>,
    point: Point,
    aperture: Option<u32>,
    plot: Plot,
    quadrant: Quadrant,
    dark: bool,
    mirror_x: bool,
    mirror_y: bool,
    rotation: f64,
    scale: f64,
    /// The deprecated modal operation code (8.3.2): only D01 is modal.
    modal_plot: bool,
    region: Option<Vec<Contour>>,
    contour: Vec<Segment>,
    contour_start: Point,
    macros: HashMap<String, Macro>,
    apertures: HashMap<u32, Aperture>,
    /// The `.AperFunction` each aperture got when it was made (5.3).
    functions: HashMap<u32, Fields>,
    attributes: Dictionary,
    /// The `.P` value last read into a pad's component name, and that name, shared by every
    /// object the same value marks.
    pad_name: Option<(Fields, Arc<str>)>,
    /// The same for the `.C` value last read into a part's name.
    part_name: Option<(Fields, Arc<str>)>,
    /// The `.N` value last read into a net name, and that name, shared in the same way.
    net_name: Option<(Fields, Option<Arc<str>>)>,
    blocks: Vec<Vec<Object>>,
    frames: Vec<Frame>,
    objects: Vec<Object>,
    total_objects: usize,
    total_segments: usize,
    total_points: usize,
    set: SetBudget,
    /// Read the attributes and count the operations only: no aperture, object, or copy is made.
    attributes_only: bool,
    /// Keep the contour of each region (see [`Path::Region`]).
    keep_contours: bool,
    aperture_budget: usize,
    flattened_budget: usize,
    out: LayerFile,
    counts: Counts,
    ended: bool,
}

/// The objects and contour segments the files of a set may still make, and the work their macros
/// may still take.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SetBudget {
    objects: usize,
    segments: usize,
    points: usize,
    macros: MacroWork,
    /// The crossings that the regions of all files may have.
    crossings: CrossingBudget,
}

impl Default for SetBudget {
    fn default() -> Self {
        SetBudget {
            objects: MAX_SET_OBJECTS,
            segments: MAX_SET_SEGMENTS,
            points: MAX_SET_POINTS,
            macros: MacroWork::default(),
            crossings: CrossingBudget::default(),
        }
    }
}

/// Reads a Gerber layer file. An error says why the file as a whole cannot be read.
#[cfg(test)]
pub(crate) fn read(bytes: &[u8]) -> Result<LayerFile, String> {
    read_profile_in_set(bytes, &mut SetBudget::default())
}

/// Reads a layer file of a set, and takes what it makes from the set's budget.
pub(crate) fn read_in_set(bytes: &[u8], set: &mut SetBudget) -> Result<LayerFile, String> {
    read_within(
        bytes,
        MAX_APERTURE_SEGMENTS,
        MAX_FLATTENED_POINTS,
        set,
        Want::Objects,
    )
}

/// Reads the profile of a set: like [`read_in_set`], and each region keeps its contour.
pub(crate) fn read_profile_in_set(bytes: &[u8], set: &mut SetBudget) -> Result<LayerFile, String> {
    read_within(
        bytes,
        MAX_APERTURE_SEGMENTS,
        MAX_FLATTENED_POINTS,
        set,
        Want::Contours,
    )
}

/// What a read of a layer file makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// Its attributes only.
    Attributes,
    /// Its objects too.
    Objects,
    /// Its objects, and the contour of each region as the file has it.
    Contours,
}

/// What a layer file says of itself (its attributes, and how many operations it has), with no
/// objects. A step and repeat is not expanded, so this costs no more than the file is long.
pub(crate) fn attributes(bytes: &[u8]) -> Result<LayerFile, String> {
    read_within(
        bytes,
        MAX_APERTURE_SEGMENTS,
        MAX_FLATTENED_POINTS,
        &mut SetBudget::default(),
        Want::Attributes,
    )
}

fn read_within(
    bytes: &[u8],
    aperture_budget: usize,
    flattened_budget: usize,
    set: &mut SetBudget,
    want: Want,
) -> Result<LayerFile, String> {
    let mut r = Reader {
        format: None,
        unit: None,
        point: Point::default(),
        aperture: None,
        plot: Plot::Linear,
        quadrant: Quadrant::Unset,
        dark: true,
        mirror_x: false,
        mirror_y: false,
        rotation: 0.0,
        scale: 1.0,
        modal_plot: false,
        region: None,
        contour: Vec::new(),
        contour_start: Point::default(),
        macros: HashMap::new(),
        apertures: HashMap::new(),
        functions: HashMap::new(),
        attributes: Dictionary::default(),
        pad_name: None,
        part_name: None,
        net_name: None,
        blocks: Vec::new(),
        frames: Vec::new(),
        objects: Vec::new(),
        total_objects: 0,
        total_segments: 0,
        total_points: 0,
        set: *set,
        attributes_only: want == Want::Attributes,
        keep_contours: want == Want::Contours,
        aperture_budget,
        flattened_budget,
        out: LayerFile::default(),
        counts: Counts::default(),
        ended: false,
    };
    let result = r.commands(bytes).and_then(|()| r.finish());
    set.objects = set.objects.saturating_sub(r.total_objects);
    set.segments = set.segments.saturating_sub(r.total_segments);
    set.points = set.points.saturating_sub(r.total_points);
    set.macros = r.set.macros;
    set.crossings = r.set.crossings;
    result
}

fn digits_value(text: &str, format: Format) -> Result<f64, String> {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, text.get(1..).unwrap_or("")),
        Some(b'+') => (false, text.get(1..).unwrap_or("")),
        _ => (false, text),
    };
    if digits.is_empty() || digits.len() > MAX_DIGITS || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(format!("{text} is not a coordinate"));
    }
    let mut n: i64 = digits
        .parse()
        .map_err(|_| format!("{text} is not a coordinate"))?;
    if format.trailing {
        let width = format.integers + format.decimals;
        let missing = width.saturating_sub(digits.len());
        for _ in 0..missing {
            n = n.checked_mul(10).ok_or("a coordinate is too large")?;
        }
    }
    // `n` has at most 15 digits, so it is exact as an f64.
    let v = n as f64 / 10f64.powi(format.decimals as i32);
    Ok(if negative { -v } else { v })
}

fn parse_decimal(text: &str) -> Result<f64, String> {
    let ok = !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b'-' || b == b'+');
    text.parse::<f64>()
        .ok()
        .filter(|v| ok && v.is_finite())
        .ok_or_else(|| format!("{text} is not a decimal"))
}

/// A string or field with its escapes (3.4.3) replaced: `\u` and 4 hex digits, `\U` and 8.
/// `None` when an escape is not one of those, or names no character.
fn unescape(text: &str) -> Option<String> {
    if !text.contains('\\') {
        return Some(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let digits = match chars.next()? {
            'u' => 4,
            'U' => 8,
            _ => return None,
        };
        let hex: String = chars.by_ref().take(digits).collect();
        if hex.len() != digits || !hex.chars().all(|h| h.is_ascii_hexdigit()) {
            return None;
        }
        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
    }
    Some(out)
}

/// The letter-number pairs of a word (`G01X100Y-20D01`).
fn pairs(word: &str) -> Result<Vec<(char, &str)>, String> {
    let mut out = Vec::new();
    let mut rest = word;
    while let Some(letter) = rest.chars().next() {
        if !letter.is_ascii_uppercase() {
            return Err(format!("{word} is not a command"));
        }
        let after = rest.get(1..).unwrap_or("");
        let end = after
            .char_indices()
            .find(|(i, c)| c.is_ascii_uppercase() || (*i > 0 && (*c == '-' || *c == '+')))
            .map_or(after.len(), |(i, _)| i);
        out.push((letter, after.get(..end).unwrap_or("")));
        rest = after.get(end..).unwrap_or("");
    }
    Ok(out)
}

impl Reader {
    /// Runs the file's commands, up to its end.
    fn commands(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut i = 0usize;
        let mut word = Vec::new();
        while i < bytes.len() && !self.ended {
            let Some(&c) = bytes.get(i) else { break };
            if c == b'%' {
                let rest = bytes.get(i + 1..).unwrap_or(&[]);
                let len = rest
                    .iter()
                    .position(|&b| b == b'%')
                    .ok_or("an extended command is not closed with %")?;
                if len > MAX_EXTENDED {
                    return Err(format!(
                        "an extended command is longer than {MAX_EXTENDED} bytes"
                    ));
                }
                let body = rest.get(..len).unwrap_or(&[]);
                let text: String = String::from_utf8_lossy(body)
                    .chars()
                    .filter(|c| *c != '\r' && *c != '\n')
                    .collect();
                self.extended(&text)?;
                i += len + 2;
            } else if c == b'*' {
                let text = String::from_utf8_lossy(&word).into_owned();
                word.clear();
                self.word(text.trim())?;
                i += 1;
            } else {
                if c != b'\r' && c != b'\n' {
                    if word.len() > MAX_EXTENDED {
                        return Err("a command is too long".into());
                    }
                    word.push(c);
                }
                i += 1;
            }
        }
        Ok(())
    }

    fn note(&mut self, message: String) {
        if self.out.warnings.len() < 100 && !self.out.warnings.contains(&message) {
            self.out.warnings.push(message);
        }
    }

    fn unit(&self) -> Result<f64, String> {
        self.unit
            .ok_or_else(|| "the file sets no unit (MO) before using one".into())
    }

    fn coordinate(&self, text: &str) -> Result<f64, String> {
        let format = self
            .format
            .ok_or("the file has no format specification (FS) before its first coordinate")?;
        Ok(digits_value(text, format)? * self.unit()?)
    }

    fn push(&mut self, object: Object) -> Result<(), String> {
        let points = object.areas.iter().fold(0usize, |n, area| {
            std::iter::once(&area.outer)
                .chain(&area.holes)
                .fold(n, |n, c| {
                    n.saturating_add(shape::flattened_points(c).saturating_add(1))
                })
        });
        self.flattened_budget = self
            .flattened_budget
            .checked_sub(points)
            .ok_or("layer tessellation resource limit exceeded")?;
        self.total_points = self.total_points.saturating_add(points);
        if self.total_points > self.set.points {
            return Err(format!(
                "the arcs and lines of the files of the set together make more than \
                 {MAX_SET_POINTS} points"
            ));
        }
        self.total_objects += 1;
        self.total_segments += object.segments();
        if self.total_objects > MAX_OBJECTS {
            return Err(format!("the file makes more than {MAX_OBJECTS} objects"));
        }
        if self.total_segments > MAX_SEGMENTS {
            return Err(format!(
                "the file's objects have more than {MAX_SEGMENTS} contour segments"
            ));
        }
        if self.total_objects > self.set.objects || self.total_segments > self.set.segments {
            return Err(format!(
                "the files of the set together make more than {MAX_SET_OBJECTS} objects or \
                 {MAX_SET_SEGMENTS} contour segments"
            ));
        }
        if object.areas.iter().any(|a| !a.is_finite()) {
            return Err("an object lies at a coordinate that is not a number".into());
        }
        match self.frames.last_mut() {
            Some(Frame::StepRepeat { objects, .. } | Frame::Block { objects, .. }) => {
                objects.push(object);
            }
            None => self.objects.push(object),
        }
        Ok(())
    }

    fn transform(&self, at: Point) -> Transform {
        Transform {
            mirror_x: self.mirror_x,
            mirror_y: self.mirror_y,
            rotation_deg: self.rotation,
            scale: self.scale,
            offset: at,
        }
    }

    // -----------------------------------------------------------------------------------------
    // Extended commands
    // -----------------------------------------------------------------------------------------

    fn extended(&mut self, text: &str) -> Result<(), String> {
        let words: Vec<&str> = text.split('*').collect();
        let first = words.first().copied().unwrap_or("").trim_start();
        let code = first.get(..2).unwrap_or("");
        let rest = first.get(2..).unwrap_or("");
        match code {
            "FS" => self.fs(rest)?,
            "MO" => {
                self.unit = Some(match rest {
                    "MM" => 1.0,
                    "IN" => 25.4,
                    _ => return Err(format!("unit {rest} is not MM or IN")),
                });
            }
            "AD" => self.ad(rest)?,
            "AM" => {
                let name = rest.to_string();
                if self.attributes_only {
                    return Ok(());
                }
                let body = words.get(1..).unwrap_or(&[]);
                let m = aperture::parse_macro(body).map_err(|e| format!("macro {name}: {e}"))?;
                self.macros.insert(name, m);
            }
            "AB" => self.ab(rest)?,
            "SR" => self.sr(rest)?,
            "LP" => match rest {
                "D" => self.dark = true,
                "C" => self.dark = false,
                _ => return Err(format!("polarity {rest} is not D or C")),
            },
            "LM" => {
                (self.mirror_x, self.mirror_y) = match rest {
                    "N" => (false, false),
                    "X" => (true, false),
                    "Y" => (false, true),
                    "XY" => (true, true),
                    _ => return Err(format!("mirroring {rest} is not N, X, Y, or XY")),
                };
            }
            "LR" => self.rotation = parse_decimal(rest)?,
            "LS" => {
                let s = parse_decimal(rest)?;
                if s <= 0.0 {
                    return Err("a scale factor (LS) must be positive".into());
                }
                self.scale = s;
            }
            "TF" => self.tf(rest),
            "TA" | "TO" => self.attribute(code == "TA", rest),
            "TD" => self.delete_attribute(rest),
            // Deprecated commands (8.1): read when they leave the image as it is.
            "IP" => {
                if rest != "POS" {
                    return Err(
                        "a negative image polarity (IPNEG) is omitted (not supported yet)".into(),
                    );
                }
            }
            "IN" | "LN" => {}
            "AS" => {
                if rest != "AXBY" {
                    return Err(format!(
                        "axis select AS{rest} is omitted (not supported yet)"
                    ));
                }
            }
            "IR" => {
                if parse_decimal(rest).ok() != Some(0.0) {
                    return Err(format!(
                        "image rotation IR{rest} is omitted (not supported yet)"
                    ));
                }
            }
            "MI" | "OF" | "SF" => {
                let identity = if code == "SF" { 1.0 } else { 0.0 };
                let parts = pairs(rest)?;
                let plain = parts.iter().all(|(letter, value)| {
                    matches!(letter, 'A' | 'B') && parse_decimal(value).ok() == Some(identity)
                });
                if !plain {
                    return Err(format!("{code}{rest} is omitted (not supported yet)"));
                }
            }
            _ => self.counts.undefined += 1,
        }
        // A one-word command may still carry further words of its own: only AM does.
        if code != "AM" {
            for w in words.iter().skip(1) {
                if !w.trim().is_empty() {
                    self.counts.undefined += 1;
                }
            }
        }
        Ok(())
    }

    fn fs(&mut self, rest: &str) -> Result<(), String> {
        let b = rest.as_bytes();
        let trailing = match b.first() {
            Some(b'L') => false,
            Some(b'T') => true,
            _ => return Err(format!("format FS{rest} is not understood")),
        };
        let incremental = match b.get(1) {
            Some(b'A') => false,
            Some(b'I') => true,
            _ => return Err(format!("format FS{rest} is not understood")),
        };
        let (x, y) = rest
            .get(2..)
            .and_then(|r| r.strip_prefix('X'))
            .and_then(|r| r.split_once('Y'))
            .ok_or_else(|| format!("format FS{rest} is not understood"))?;
        let digits = |s: &str| -> Option<(usize, usize)> {
            let s = s.as_bytes();
            let (i, d) = (s.first()?, s.get(1)?);
            if s.len() != 2 || !i.is_ascii_digit() || !d.is_ascii_digit() {
                return None;
            }
            let (i, d) = (usize::from(i - b'0'), usize::from(d - b'0'));
            ((1..=7).contains(&i) && (1..=7).contains(&d)).then_some((i, d))
        };
        let (Some(fx), Some(fy)) = (digits(x), digits(y)) else {
            return Err(format!("format FS{rest} is not understood"));
        };
        if fx != fy {
            return Err("the format gives X and Y different digits".into());
        }
        self.format = Some(Format {
            integers: fx.0,
            decimals: fx.1,
            trailing,
            incremental,
        });
        Ok(())
    }

    fn ad(&mut self, rest: &str) -> Result<(), String> {
        let rest = rest
            .strip_prefix('D')
            .ok_or_else(|| format!("AD{rest} names no aperture"))?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let number: u32 = rest
            .get(..digits)
            .and_then(|d| d.parse().ok())
            .filter(|n| *n >= 10)
            .ok_or_else(|| format!("AD D{rest}: aperture numbers start at 10"))?;
        if self.attributes_only {
            let any = Aperture::Circle {
                diameter: 0.0,
                hole: None,
            };
            self.apertures.insert(number, any);
            return Ok(());
        }
        let call = rest.get(digits..).unwrap_or("");
        let (name, params) = call.split_once(',').unwrap_or((call, ""));
        let values = if params.is_empty() {
            Vec::new()
        } else {
            params
                .split('X')
                .map(parse_decimal)
                .collect::<Result<Vec<_>, _>>()?
        };
        let unit = self.unit()?;
        let ap = if let Some(m) = self.macros.get(name) {
            let before = self.set.macros.crossed();
            let areas = m
                .instantiate(&values, &mut self.set.macros)
                .map_err(|e| format!("aperture D{number} ({name}): {e}"))?;
            let crossed = self.set.macros.crossed().saturating_sub(before);
            if crossed > 0 {
                let counts = &mut self.counts;
                counts.crossed_outlines = counts.crossed_outlines.saturating_add(crossed);
                counts.crossed_outline_in.get_or_insert(number);
            }
            let scale = Transform {
                scale: unit,
                ..Transform::default()
            };
            Aperture::Macro(areas.iter().map(|a| a.transformed(&scale)).collect())
        } else {
            // Sizes are in the file unit; a polygon's vertex count and turn are not lengths.
            let scaled: Vec<f64> = values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    if name == "P" && (i == 1 || i == 2) {
                        *v
                    } else {
                        v * unit
                    }
                })
                .collect();
            aperture::standard(name, &scaled).map_err(|e| format!("D{number}: {e}"))?
        };
        if self.apertures.len() >= MAX_APERTURES {
            return Err(format!(
                "the file defines more than {MAX_APERTURES} apertures"
            ));
        }
        let geometry = |areas: &[Area]| {
            areas.iter().fold(0usize, |n, area| {
                std::iter::once(&area.outer)
                    .chain(&area.holes)
                    .fold(n, |n, c| {
                        n.saturating_add(c.segments.len().saturating_add(1))
                    })
            })
        };
        let cost = match &ap {
            Aperture::Macro(areas) => geometry(areas),
            Aperture::Block(_) => 0,
            _ => geometry(&ap.areas().unwrap_or_default()),
        };
        self.aperture_budget = self
            .aperture_budget
            .checked_sub(cost)
            .ok_or("aperture geometry resource limit exceeded")?;
        self.apertures.insert(number, ap);
        self.attach_function(number);
        Ok(())
    }

    /// Gives a new aperture the `.AperFunction` in the dictionary (5.3), or none.
    fn attach_function(&mut self, number: u32) {
        match self.attributes.aperture.get(".AperFunction") {
            Some(f) => {
                self.functions.insert(number, f.clone());
            }
            None => {
                self.functions.remove(&number);
            }
        }
    }

    /// TA or TO (5.3, 5.4): adds an attribute to the dictionary or changes its value.
    /// A value too long or of too many fields is skipped, and the attribute is deleted, so that
    /// no older value stays in force in its place.
    fn attribute(&mut self, aperture: bool, rest: &str) {
        let (name, value) = match rest.split_once(',') {
            Some((name, value)) => (name.trim(), Some(value)),
            None => (rest.trim(), None),
        };
        if name.is_empty() || name.len() > MAX_ATTRIBUTE_NAME {
            self.counts.attributes_over += 1;
            return;
        }
        let fields = value.map_or(0, |v| v.split(',').take(MAX_ATTRIBUTE_FIELDS + 1).count());
        if value.is_some_and(|v| v.len() > MAX_ATTRIBUTE_VALUE) || fields > MAX_ATTRIBUTE_FIELDS {
            self.counts.attributes_over += 1;
            if aperture {
                self.attributes.aperture.remove(name);
            } else {
                self.attributes.object.remove(name);
            }
            return;
        }
        let mut values = Vec::new();
        for field in value.into_iter().flat_map(|v| v.split(',')) {
            match unescape(field) {
                Some(v) => values.push(v),
                None => {
                    self.counts.bad_escapes += 1;
                    values.push(field.to_string());
                }
            }
        }
        if !aperture && name == ".N" {
            self.out.net_attributes = true;
            for net in &values {
                if !net.is_empty() && net != "N/C" && self.out.nets.len() < MAX_NETS {
                    self.out.nets.insert(net.clone());
                }
            }
        }
        if aperture && name == ".AperFunction" {
            // Counted per TA command: a function may apply to apertures or to regions (G36).
            // Outlines and pins of a component layer are noted by the component notes.
            let first = values.first().map_or("", String::as_str);
            if !READ_FUNCTIONS.contains(&first)
                && first != "ComponentOutline"
                && first != "ComponentPin"
            {
                self.counts.unused(format!("TA.AperFunction,{first}"));
            }
        } else if aperture {
            self.counts.unused(format!("TA{name}"));
        } else if !aperture && !READ_OBJECT.contains(&name) && !name.starts_with(".C") {
            self.counts.unused(format!("TO{name}"));
        }
        let dictionary = if aperture {
            &mut self.attributes.aperture
        } else {
            &mut self.attributes.object
        };
        if !dictionary.contains_key(name) && dictionary.len() >= MAX_ATTRIBUTES {
            self.counts.attributes_over += 1;
            return;
        }
        dictionary.insert(Arc::from(name), Arc::new(values));
    }

    /// TD (5.5): deletes one aperture or object attribute from the dictionary, or all of them.
    fn delete_attribute(&mut self, rest: &str) {
        let name = rest.trim();
        if name.is_empty() {
            self.attributes.aperture.clear();
            self.attributes.object.clear();
        } else {
            self.attributes.aperture.remove(name);
            self.attributes.object.remove(name);
        }
    }

    fn ab(&mut self, rest: &str) -> Result<(), String> {
        if rest.is_empty() {
            return match self.frames.pop() {
                Some(Frame::Block { number, objects }) => {
                    self.blocks.push(objects);
                    self.apertures
                        .insert(number, Aperture::Block(self.blocks.len() - 1));
                    Ok(())
                }
                _ => Err("a block (AB) is closed that was not opened".into()),
            };
        }
        let number: u32 = rest
            .strip_prefix('D')
            .and_then(|d| d.parse().ok())
            .filter(|n| *n >= 10)
            .ok_or_else(|| format!("AB{rest} names no aperture"))?;
        if self.frames.len() >= MAX_NESTING {
            return Err(format!("blocks nest deeper than {MAX_NESTING}"));
        }
        self.attach_function(number);
        self.frames.push(Frame::Block {
            number,
            objects: Vec::new(),
        });
        Ok(())
    }

    fn sr(&mut self, rest: &str) -> Result<(), String> {
        // A new SR closes an open one (the deprecated use, 8.3.4).
        if matches!(self.frames.last(), Some(Frame::StepRepeat { .. })) {
            self.close_sr()?;
        }
        if rest.is_empty() {
            return Ok(());
        }
        let parts = pairs(rest)?;
        let get = |l: char| parts.iter().find(|(c, _)| *c == l).map(|(_, v)| *v);
        let whole = |l: char| -> Result<u32, String> {
            get(l)
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|n| *n >= 1)
                .ok_or_else(|| format!("SR{rest}: {l} must be a whole number of 1 or more"))
        };
        let (x, y) = (whole('X')?, whole('Y')?);
        let unit = self.unit()?;
        let i = get('I').map(parse_decimal).transpose()?.unwrap_or(0.0) * unit;
        let j = get('J').map(parse_decimal).transpose()?.unwrap_or(0.0) * unit;
        if u64::from(x) * u64::from(y) > MAX_OBJECTS as u64 {
            return Err(format!("SR{rest} repeats more than {MAX_OBJECTS} times"));
        }
        if self.frames.len() >= MAX_NESTING {
            return Err(format!("statements nest deeper than {MAX_NESTING}"));
        }
        self.frames.push(Frame::StepRepeat {
            x,
            y,
            i,
            j,
            objects: Vec::new(),
        });
        Ok(())
    }

    fn close_sr(&mut self) -> Result<(), String> {
        let Some(Frame::StepRepeat {
            x,
            y,
            i,
            j,
            objects,
        }) = self.frames.pop()
        else {
            return Ok(());
        };
        // Nothing to repeat: a file of a few kilobytes could step billions of times over nothing.
        if self.attributes_only || objects.is_empty() {
            return Ok(());
        }
        // The objects are already counted once; count the copies.
        for ix in 0..x {
            for iy in 0..y {
                let t = Transform::moved(pt(f64::from(ix) * i, f64::from(iy) * j));
                for o in &objects {
                    let copy = o.transformed(&t, false);
                    if ix == 0 && iy == 0 {
                        self.place(copy);
                    } else {
                        self.push(copy)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Puts an object already counted into the current frame.
    fn place(&mut self, object: Object) {
        match self.frames.last_mut() {
            Some(Frame::StepRepeat { objects, .. } | Frame::Block { objects, .. }) => {
                objects.push(object);
            }
            None => self.objects.push(object),
        }
    }

    fn tf(&mut self, rest: &str) {
        let mut fields = rest.split(',');
        let name = fields.next().unwrap_or("");
        let values: Vec<String> = fields.map(str::to_string).collect();
        match name {
            ".FileFunction" => self.out.function = Some(values),
            ".GenerationSoftware" => {
                self.out.altium = values.first().is_some_and(|v| v == "Altium Limited");
            }
            ".FilePolarity" => self.out.polarity = values.first().cloned(),
            ".ProjectId" => self.out.project = Some(values.join(",")),
            // File bookkeeping (creation date, checksum, and the like) carries no design data
            // and gets no note (docs/reader-loss-audit.md); other file attributes are counted.
            _ if FILE_BOOKKEEPING.contains(&name) => {}
            _ => self.counts.unused(format!("TF{name}")),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Word commands and operations
    // -----------------------------------------------------------------------------------------

    fn word(&mut self, word: &str) -> Result<(), String> {
        if let Some(comment) = word.strip_prefix("G04 ") {
            if let Some(n) = comment.strip_prefix("Layer_Physical_Order=") {
                self.out.physical_order = n.parse::<u32>().ok().filter(|n| *n > 0);
            }
            if let Some(attribute) = comment.strip_prefix("#@! TF") {
                // Only the metadata observed in our Altium plane export.
                if attribute.starts_with(".GenerationSoftware,")
                    || attribute.starts_with(".FilePolarity,")
                {
                    self.tf(attribute);
                }
            }
        }
        if word.is_empty() || word.starts_with("G04") || word == "G4" || word.starts_with("G4 ") {
            return Ok(());
        }
        let Ok(parts) = pairs(word) else {
            self.counts.undefined += 1;
            return Ok(());
        };
        let mut coords: HashMap<char, &str> = HashMap::new();
        let mut operation = None;
        for (letter, value) in parts {
            match letter {
                'G' => match value.parse::<u32>().ok() {
                    Some(1) => self.plot = Plot::Linear,
                    Some(2) => self.plot = Plot::Clockwise,
                    Some(3) => self.plot = Plot::CounterClockwise,
                    Some(36) => self.start_region()?,
                    Some(37) => self.end_region()?,
                    Some(74) => self.quadrant = Quadrant::Single,
                    Some(75) => self.quadrant = Quadrant::Multi,
                    // Deprecated: select aperture (with the D after it), prepare flash.
                    Some(54 | 55) => {}
                    Some(70) => self.unit = self.unit.or(Some(25.4)),
                    Some(71) => self.unit = self.unit.or(Some(1.0)),
                    Some(90) => self.set_incremental(false),
                    Some(91) => self.set_incremental(true),
                    _ => self.counts.undefined += 1,
                },
                'D' => match value.parse::<u32>().ok() {
                    Some(n @ 1..=3) => operation = Some(n),
                    Some(n) if n >= 10 => {
                        if !self.apertures.contains_key(&n) {
                            return Err(format!("aperture D{n} is used but not defined"));
                        }
                        self.aperture = Some(n);
                        self.modal_plot = false;
                    }
                    _ => self.counts.undefined += 1,
                },
                'M' => match value.parse::<u32>().ok() {
                    Some(0 | 2) => self.ended = true,
                    Some(1) => {}
                    _ => self.counts.undefined += 1,
                },
                'X' | 'Y' | 'I' | 'J' => {
                    coords.insert(letter, value);
                }
                _ => self.counts.undefined += 1,
            }
        }
        if operation.is_none() && !coords.is_empty() {
            if self.modal_plot {
                operation = Some(1);
            } else {
                return Err(format!(
                    "{word}: coordinates without an operation code after no D01"
                ));
            }
        }
        if let Some(op) = operation {
            self.operation(op, &coords)?;
        }
        Ok(())
    }

    fn set_incremental(&mut self, incremental: bool) {
        if let Some(f) = &mut self.format {
            f.incremental = incremental;
        }
    }

    fn operation(&mut self, op: u32, coords: &HashMap<char, &str>) -> Result<(), String> {
        let incremental = self.format.is_some_and(|f| f.incremental);
        let axis = |r: &Self, l: char, current: f64| -> Result<f64, String> {
            match coords.get(&l) {
                Some(v) => {
                    let v = r.coordinate(v)?;
                    Ok(if incremental { current + v } else { v })
                }
                None => Ok(current),
            }
        };
        let to = pt(
            axis(self, 'X', self.point.x)?,
            axis(self, 'Y', self.point.y)?,
        );
        let offset = |r: &Self, l: char| -> Result<f64, String> {
            coords.get(&l).map_or(Ok(0.0), |v| r.coordinate(v))
        };
        let (i, j) = (offset(self, 'I')?, offset(self, 'J')?);
        let from = self.point;
        self.point = to;
        self.modal_plot = op == 1;
        match op {
            1 => {
                if self.region.is_none() {
                    let count = match self.plot {
                        Plot::Linear => &mut self.out.drawing_counts.lines,
                        Plot::Clockwise | Plot::CounterClockwise => {
                            &mut self.out.drawing_counts.arcs
                        }
                    };
                    *count = count.saturating_add(1);
                }
                if self.attributes_only {
                    return Ok(());
                }
                let segment = self.segment(from, to, i, j)?;
                if self.region.is_some() {
                    if self.contour.is_empty() {
                        self.contour_start = from;
                    }
                    if let Some(s) = segment {
                        self.contour.push(s);
                    }
                    if self.contour.len() > MAX_SEGMENTS {
                        return Err("a region has too many segments".into());
                    }
                } else {
                    self.draw(from, to, segment)?;
                }
            }
            2 => {
                if self.region.is_some() {
                    self.close_contour();
                }
            }
            _ => {
                if self.region.is_some() {
                    return Err("a flash (D03) inside a region".into());
                }
                self.out.drawing_counts.pads = self.out.drawing_counts.pads.saturating_add(1);
                if !self.attributes_only {
                    self.flash(to)?;
                }
            }
        }
        Ok(())
    }

    /// The line or arc from `from` to `to` in the current plot mode; `None` for a zero-length
    /// line or arc.
    fn segment(
        &mut self,
        from: Point,
        to: Point,
        i: f64,
        j: f64,
    ) -> Result<Option<Segment>, String> {
        let clockwise = match self.plot {
            Plot::Linear => {
                return Ok(
                    (shape::dist(from, to) > shape::SAME).then_some(Segment::Line { from, to })
                );
            }
            Plot::Clockwise => true,
            Plot::CounterClockwise => false,
        };
        let same = shape::dist(from, to) <= shape::SAME;
        let center = match self.quadrant {
            Quadrant::Single => {
                if same {
                    return Ok(None);
                }
                // The offsets are distances; the center is the one of the four that makes an arc
                // of at most a quarter turn in the plot direction (8.1.10).
                let mut best: Option<(f64, Point)> = None;
                for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                    let c = pt(from.x + sx * i.abs(), from.y + sy * j.abs());
                    let (a, b) = (shape::angle_deg(c, from), shape::angle_deg(c, to));
                    let sweep = if clockwise { a - b } else { b - a }.rem_euclid(360.0);
                    if sweep > 90.0 + 1e-6 {
                        continue;
                    }
                    let miss = (shape::dist(c, from) - shape::dist(c, to)).abs();
                    if best.is_none_or(|(m, _)| miss < m) {
                        best = Some((miss, c));
                    }
                }
                match best {
                    Some((_, c)) => c,
                    None => return Err("a single-quadrant arc (G74) has no valid center".into()),
                }
            }
            Quadrant::Multi | Quadrant::Unset => {
                if self.quadrant == Quadrant::Unset && !self.counts.unset_quadrant {
                    self.counts.unset_quadrant = true;
                    self.note(
                        "arcs come before any G75; they were read as multi-quadrant arcs".into(),
                    );
                }
                pt(from.x + i, from.y + j)
            }
        };
        let (start_radius, end_radius) = (shape::dist(center, from), shape::dist(center, to));
        // Start and end must lie on one circle about the center. An arc that misses by more
        // has no defined shape: it is drawn as a straight line and counted in a note.
        if !same && (start_radius - end_radius).abs() > MAX_ARC_RADIUS_GAP {
            self.counts.uneven_arcs = self.counts.uneven_arcs.saturating_add(1);
            return Ok(Some(Segment::Line { from, to }));
        }
        let radius = (start_radius + end_radius) / 2.0;
        if radius <= shape::SAME {
            return Ok((!same).then_some(Segment::Line { from, to }));
        }
        let start_deg = shape::angle_deg(center, from).rem_euclid(360.0);
        let end_deg = if same {
            start_deg
        } else {
            shape::angle_deg(center, to).rem_euclid(360.0)
        };
        Ok(Some(Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        }))
    }

    fn current(&self) -> Result<&Aperture, String> {
        let n = self
            .aperture
            .ok_or("an operation comes before any aperture is selected")?;
        self.apertures
            .get(&n)
            .ok_or_else(|| format!("aperture D{n} is not defined"))
    }

    fn draw(&mut self, from: Point, to: Point, segment: Option<Segment>) -> Result<(), String> {
        let ap = self.current()?.clone();
        let function = self.aperture.and_then(|n| self.functions.get(&n)).cloned();
        if let (Some(function), Some(segment)) = (function, &segment) {
            if function.first().is_some_and(|f| f == "ComponentOutline") {
                match ap {
                    Aperture::Circle { diameter, .. } if self.dark && self.frames.is_empty() => {
                        self.out.outlines.push(OutlineDraw {
                            segment: segment.clone(),
                            width: diameter * self.scale,
                            function,
                            part: self.attributes.object.get(".C").cloned(),
                        });
                    }
                    _ => {
                        self.counts.outlines_left_out =
                            self.counts.outlines_left_out.saturating_add(1);
                    }
                }
            }
        }
        let path = Some(Path::Stroke(
            segment.clone().unwrap_or(Segment::Line { from, to }),
        ));
        let pen = match ap {
            Aperture::Circle { diameter, .. } => Some(diameter * self.scale),
            _ => None,
        };
        let areas = match ap {
            Aperture::Circle { diameter, .. } => {
                let r = diameter * self.scale / 2.0;
                if r <= 0.0 {
                    Vec::new()
                } else {
                    match &segment {
                        None | Some(Segment::Line { .. }) => {
                            vec![Area::solid(shape::stadium(from, to, r))]
                        }
                        Some(
                            s @ Segment::Arc {
                                center,
                                radius,
                                start_deg,
                                ..
                            },
                        ) => {
                            let sweep = s.sweep_deg().unwrap_or(0.0);
                            match shape::arc_stroke(*center, *radius, *start_deg, sweep, r) {
                                Some(a) => vec![a],
                                None => wide_arc(*center, *radius, *start_deg, sweep, r)?,
                            }
                        }
                    }
                }
            }
            Aperture::Rectangle { .. } if !matches!(segment, Some(Segment::Arc { .. })) => {
                // A rectangle dragged straight (deprecated, 8.2.3): the hull of its two ends.
                let t = self.transform(Point::default());
                let corners: Vec<Point> = ap
                    .areas()
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|a| shape::flatten(&t.contour(&a.outer)))
                    .collect();
                let mut points: Vec<Point> = corners
                    .iter()
                    .flat_map(|c| [pt(c.x + from.x, c.y + from.y), pt(c.x + to.x, c.y + to.y)])
                    .collect();
                vec![Area::solid(shape::polygon(&hull(&mut points)))]
            }
            _ => {
                self.counts.odd_draws += 1;
                return Ok(());
            }
        };
        if let Some(owner) = self.pad_owner() {
            self.other_pad(owner);
        }
        let part = self.part();
        let net = self.region_net();
        self.push(Object {
            dark: self.dark,
            areas,
            path,
            net,
            pen,
            part,
        })
    }

    fn flash(&mut self, at: Point) -> Result<(), String> {
        let t = self.transform(at);
        let ap = self.current()?.clone();
        let function = self.aperture.and_then(|n| self.functions.get(&n)).cloned();
        let main = function
            .as_ref()
            .and_then(|f| f.first())
            .is_some_and(|f| f == "ComponentMain");
        if main {
            if self.frames.is_empty() && self.out.components.len() < MAX_COMPONENTS {
                let unit = self.unit()?;
                self.out.components.push(ComponentFlash {
                    at,
                    attributes: self
                        .attributes
                        .object
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    unit,
                });
            } else {
                self.counts.components_left_out += 1;
            }
        }
        let owner = self.pad_owner();
        let pin = function
            .as_ref()
            .and_then(|f| f.first())
            .is_some_and(|f| f == "ComponentPin");
        let whole = self.dark && self.frames.is_empty() && !matches!(ap, Aperture::Block(_));
        if pin && (owner.is_none() || !whole) {
            self.counts.pins_left_out = self.counts.pins_left_out.saturating_add(1);
        }
        if let Aperture::Block(index) = ap {
            if let Some(owner) = owner {
                self.other_pad(owner);
            }
            let block = self.blocks.get(index).cloned().unwrap_or_default();
            // The block belongs to the part its flash names, but for the objects in it that name
            // a part themselves.
            let part = self.part();
            for o in &block {
                let mut copy = o.transformed(&t, !self.dark);
                copy.part = copy.part.or_else(|| part.clone());
                self.push(copy)?;
            }
            return Ok(());
        }
        let bare = (owner.is_none() && self.dark && self.frames.is_empty()).then(|| BareFlash {
            object: self.objects.len(),
            at,
            kind: FlashKind::of(function.as_ref()),
        });
        let pad = match owner {
            Some(refdes) if self.dark && self.frames.is_empty() => Some(PadFlash {
                object: self.objects.len(),
                at,
                refdes,
                pin: self.attributes.object.get(".P").cloned(),
                function,
            }),
            Some(other) => {
                self.other_pad(other);
                None
            }
            None => None,
        };
        let areas = ap
            .areas()
            .unwrap_or_default()
            .iter()
            .map(|a| a.transformed(&t))
            .collect();
        let part = self.part();
        let net = self.region_net();
        self.push(Object {
            dark: self.dark,
            areas,
            path: None,
            net,
            pen: None,
            part,
        })?;
        if let Some(pad) = pad {
            self.out.pads.push(pad);
        }
        if let Some(bare) = bare {
            self.out.flashes.push(bare);
        }
        if let Aperture::Rectangle { x, y, hole: None } = ap {
            if self.dark && self.frames.is_empty() {
                let turn = if self.mirror_x == self.mirror_y {
                    self.rotation
                } else {
                    -self.rotation
                };
                self.out.rectangles.push(RectangleFlash {
                    at,
                    x: x * self.scale,
                    y: y * self.scale,
                    rotation_deg: turn,
                });
            }
        }
        Ok(())
    }

    /// The component the `.P` in force names (its first field), shared with the objects before
    /// it that the same value marks; `None` without a `.P` or with an empty name.
    fn pad_owner(&mut self) -> Option<Arc<str>> {
        let fields = self.attributes.object.get(".P")?;
        if let Some((last, name)) = &self.pad_name {
            if Arc::ptr_eq(last, fields) {
                return Some(name.clone());
            }
        }
        let name: Arc<str> = Arc::from(fields.first().filter(|n| !n.is_empty())?.as_str());
        self.pad_name = Some((fields.clone(), name.clone()));
        Some(name)
    }

    /// The part the `.C` in force names (its first field), shared with the objects before it that
    /// the same value marks; `None` without a `.C` or with an empty name.
    fn part(&mut self) -> Option<Arc<str>> {
        let fields = self.attributes.object.get(".C")?;
        if let Some((last, name)) = &self.part_name {
            if Arc::ptr_eq(last, fields) {
                return Some(name.clone());
            }
        }
        let name: Arc<str> = Arc::from(fields.first().filter(|n| !n.is_empty())?.as_str());
        self.part_name = Some((fields.clone(), name.clone()));
        Some(name)
    }

    /// The net the `.N` in force names, when it names exactly one real net. The name is shared
    /// with the objects before it that the same value marks: a file gives it once for all.
    fn region_net(&mut self) -> Option<Arc<str>> {
        let fields = self.attributes.object.get(".N")?;
        if let Some((last, name)) = &self.net_name {
            if Arc::ptr_eq(last, fields) {
                return name.clone();
            }
        }
        let name: Option<Arc<str>> = match fields.as_slice() {
            [net] if !net.is_empty() && net != "N/C" => Some(Arc::from(net.as_str())),
            _ => None,
        };
        self.net_name = Some((fields.clone(), name.clone()));
        name
    }

    /// Lists `owner` in [`LayerFile::other_pads`], unless it was the last one listed.
    fn other_pad(&mut self, owner: Arc<str>) {
        let pads = &mut self.out.other_pads;
        if !pads.last().is_some_and(|last| Arc::ptr_eq(last, &owner)) {
            pads.push(owner);
        }
    }

    fn start_region(&mut self) -> Result<(), String> {
        if self.region.is_some() {
            return Err("a region (G36) starts inside another".into());
        }
        self.region = Some(Vec::new());
        self.contour.clear();
        Ok(())
    }

    fn close_contour(&mut self) {
        if self.contour.is_empty() {
            return;
        }
        let mut segments = std::mem::take(&mut self.contour);
        let end = segments
            .last()
            .map(|s| shape::ends(s).1)
            .unwrap_or(self.contour_start);
        if shape::dist(end, self.contour_start) > 1e-6 {
            self.counts.open_contours += 1;
            segments.push(Segment::Line {
                from: end,
                to: self.contour_start,
            });
        }
        if let Some(region) = &mut self.region {
            region.push(Contour { segments });
        }
    }

    fn end_region(&mut self) -> Result<(), String> {
        self.close_contour();
        let Some(contours) = self.region.take() else {
            return Err("a region ends (G37) that did not start".into());
        };
        self.out.drawing_counts.areas = self.out.drawing_counts.areas.saturating_add(1);
        for c in contours {
            // A contour without area (a line there and back, or a point) makes nothing. One whose
            // lobes run both ways adds up to nothing, too, but its lobes are there.
            let flat = shape::contour_area(&c).abs() <= 1e-12;
            let net = self.region_net();
            let found = match shape::resolve_region(&c, &mut self.set.crossings) {
                Ok(found) => found,
                Err(shape::Unresolved::Crossings) => {
                    self.leave_out_region(&c, net.as_deref());
                    continue;
                }
                Err(shape::Unresolved::Failed) if flat => continue,
                Err(shape::Unresolved::Failed) => {
                    return Err("a region could not be resolved into filled areas".into());
                }
            };
            let filled = |a: &Area| shape::contour_area(&a.outer).abs() > 1e-12;
            if flat && !found.areas.iter().any(filled) {
                continue;
            }
            if let Some(at) = found.crossed {
                let in_block = self.frames.iter().any(|f| matches!(f, Frame::Block { .. }));
                self.counts.self_crossing = self.counts.self_crossing.saturating_add(1);
                (self.counts.self_crossing_at).get_or_insert(CrossingPlace { at, in_block });
                self.out.crossed = true;
            }
            let part = self.part();
            self.push(Object {
                dark: self.dark,
                areas: found.areas,
                path: Some(Path::Region(self.keep_contours.then_some(c))),
                net,
                pen: None,
                part,
            })?;
            if let Some(owner) = self.pad_owner() {
                self.other_pad(owner);
            }
        }
        Ok(())
    }

    /// Says which contours are not what the Layer Format allows, and what was made of them. These
    /// notes tell of copper that may be too much, so no limit on notes holds them back.
    fn note_crossings(&mut self) {
        let c = &self.counts;
        let mut notes = Vec::new();
        if let Some(p) = &c.self_crossing_at {
            let from = if p.in_block {
                " from the origin of its block aperture"
            } else {
                ""
            };
            notes.push(format!(
                "{} region contour(s) cross themselves, the first at ({:.3}, {:.3}) mm{from}, \
                 which the Layer Format does not allow (4.10.3); every area they go around was \
                 taken as inside",
                c.self_crossing, p.at.x, p.at.y
            ));
        }
        if let Some(number) = c.crossed_outline_in {
            notes.push(format!(
                "{} outline(s) of macro apertures (primitive 4) cross themselves, the first in \
                 aperture D{number}, which the Layer Format does not allow (4.5.1.6); every area \
                 they go around was taken as inside",
                c.crossed_outlines
            ));
        }
        self.out.warnings.append(&mut notes);
    }

    /// Names a region contour that crosses itself too often to be filled, by its place and net.
    fn leave_out_region(&mut self, contour: &Contour, net: Option<&str>) {
        self.counts.crossed_regions = self.counts.crossed_regions.saturating_add(1);
        if self.counts.crossed_regions > MAX_NAMED_REGIONS {
            return;
        }
        let what = if self.dark {
            "region"
        } else {
            "clearing region"
        };
        let of = match net {
            Some(net) => {
                let shown: String = net.chars().take(MAX_NAMED_NET).collect();
                format!(" of net {shown}")
            }
            None => String::new(),
        };
        let at = shape::contour_bounds(contour).map_or(self.contour_start, |b| {
            pt((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0)
        });
        self.note(format!(
            "a {what}{of} around ({:.3}, {:.3}) mm with {} edges was omitted: its outline crosses \
             itself too many times, or has too many edges in one place",
            at.x,
            at.y,
            contour.segments.len()
        ));
    }

    fn finish(&mut self) -> Result<LayerFile, String> {
        if self.region.is_some() {
            self.note("the file ends inside a region; the region was read as it was".into());
            self.end_region()?;
        }
        while let Some(frame) = self.frames.last() {
            match frame {
                Frame::StepRepeat { .. } => {
                    self.note("the file ends inside a step and repeat; it was closed".into());
                    self.close_sr()?;
                }
                Frame::Block { .. } => {
                    return Err("the file ends inside a block aperture (AB)".into());
                }
            }
        }
        if !self.ended {
            self.note("the file has no end (M02); it was read up to where it stops".into());
        }
        if self.counts.undefined > 0 {
            let n = self.counts.undefined;
            self.note(format!(
                "{n} command(s) the Layer Format does not define were omitted"
            ));
        }
        if self.counts.odd_draws > 0 {
            let n = self.counts.odd_draws;
            self.note(format!(
                "{n} draw(s) or arc(s) with an aperture that cannot draw them were omitted"
            ));
        }
        if self.counts.crossed_regions > MAX_NAMED_REGIONS {
            let n = self.counts.crossed_regions - MAX_NAMED_REGIONS;
            self.note(format!(
                "{n} more region(s) whose outline crosses itself too many times were omitted"
            ));
        }
        self.note_crossings();
        if self.counts.uneven_arcs > 0 {
            let n = self.counts.uneven_arcs;
            self.note(format!(
                "{n} arc(s) end more than {MAX_ARC_RADIUS_GAP} mm off the circle through their \
                 start, so they have no defined shape; they were drawn as straight lines"
            ));
        }
        if self.counts.open_contours > 0 {
            let n = self.counts.open_contours;
            self.note(format!(
                "{n} region contour(s) did not end where they started; they were closed with a straight line"
            ));
        }
        if self.counts.attributes_over > 0 {
            let n = self.counts.attributes_over;
            self.note(format!(
                "{n} attribute command(s) were omitted: a name empty or longer than \
                 {MAX_ATTRIBUTE_NAME} bytes, a value longer than {MAX_ATTRIBUTE_VALUE} bytes or \
                 of more than {MAX_ATTRIBUTE_FIELDS} fields (the attribute no longer applies), \
                 or more than {MAX_ATTRIBUTES} attributes at once"
            ));
        }
        if self.counts.bad_escapes > 0 {
            let n = self.counts.bad_escapes;
            self.note(format!(
                "{n} attribute field(s) have an escape that is not \\u with 4 or \\U with 8 hex \
                 digits of a character; they were read as written"
            ));
        }
        if self.counts.components_left_out > 0 {
            let n = self.counts.components_left_out;
            self.note(format!(
                "{n} ComponentMain flash(es) were omitted: inside a block or step and repeat, \
                 or past the {MAX_COMPONENTS} a file may give"
            ));
        }
        if self.counts.outlines_left_out > 0 {
            let n = self.counts.outlines_left_out;
            self.note(format!(
                "{n} ComponentOutline draw(s) were omitted: clear, inside a block or step and \
                 repeat, or not drawn with a circle"
            ));
        }
        if self.counts.pins_left_out > 0 {
            let n = self.counts.pins_left_out;
            self.note(format!(
                "{n} ComponentPin flash(es) were omitted: without a .P, clear, or inside a block \
                 or step and repeat"
            ));
        }
        if !self.counts.unused.is_empty() {
            let mut list: Vec<String> = self
                .counts
                .unused
                .iter()
                .map(|(name, n)| format!("{name} ({n})"))
                .collect();
            if self.counts.unused_more > 0 {
                list.push(format!("{} more", self.counts.unused_more));
            }
            self.out.infos.push(format!(
                "attributes with no place in the board model were not used: {}",
                list.join(", ")
            ));
        }
        self.out.objects = std::mem::take(&mut self.objects);
        // The list grew one by one, which leaves room for up to as many objects again.
        self.out.objects.shrink_to_fit();
        if let (Some(f), Some(unit)) = (self.format, self.unit) {
            self.out.resolution = Some(10f64.powi(-(f.decimals as i32)) * unit);
        }
        Ok(std::mem::take(&mut self.out))
    }
}

/// The area a circle of radius `r` sweeps along an arc of `radius` about `center` when the
/// stroke is at least as wide as the arc's radius (the arc reaches its own center). A point within
/// the sweep's angles is within `r` of the arc when it lies within `radius + r` of the center, and
/// any other point is nearest to one of the arc's ends: so the area is the sector of radius
/// `radius + r` united with the two end circles. Exact, and three shapes however wide the stroke.
fn wide_arc(
    center: Point,
    radius: f64,
    start_deg: f64,
    sweep: f64,
    r: f64,
) -> Result<Vec<Area>, String> {
    let reach = radius + r;
    if sweep.abs() >= 360.0 - 1e-9 {
        return Ok(vec![Area::solid(shape::circle(center, reach))]);
    }
    // Run the sector counter-clockwise from `s` to `e`.
    let (s, e) = if sweep >= 0.0 {
        (start_deg, start_deg + sweep)
    } else {
        (start_deg + sweep, start_deg)
    };
    let (outer_s, outer_e) = (
        shape::on_circle(center, reach, s),
        shape::on_circle(center, reach, e),
    );
    let sector = Area::solid(Contour {
        segments: vec![
            Segment::Line {
                from: center,
                to: outer_s,
            },
            shape::arc(center, reach, s, e, false),
            Segment::Line {
                from: outer_e,
                to: center,
            },
        ],
    });
    let ends = [
        Area::solid(shape::circle(shape::on_circle(center, radius, s), r)),
        Area::solid(shape::circle(shape::on_circle(center, radius, e), r)),
    ];
    let objects: Vec<(bool, &Area)> = std::iter::once(&sector)
        .chain(ends.iter())
        .map(|a| (true, a))
        .collect();
    shape::render(&objects).map_err(|_| "a wide arc could not be worked out".into())
}

/// The convex hull of `points`, counter-clockwise (monotone chain).
fn hull(points: &mut [Point]) -> Vec<Point> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let cross =
        |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut lower: Vec<Point> = Vec::new();
    for &p in points.iter() {
        while let [.., a, b] = lower.as_slice() {
            if cross(*a, *b, p) <= 0.0 {
                lower.pop();
            } else {
                break;
            }
        }
        lower.push(p);
    }
    let mut upper: Vec<Point> = Vec::new();
    for &p in points.iter().rev() {
        while let [.., a, b] = upper.as_slice() {
            if cross(*a, *b, p) <= 0.0 {
                upper.pop();
            } else {
                break;
            }
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_text(text: &str) -> LayerFile {
        match read(text.as_bytes()) {
            Ok(f) => f,
            Err(e) => panic!("{e}"),
        }
    }

    const HEAD: &str = "%FSLAX46Y46*%\n%MOMM*%\n";

    fn read_full(bytes: &[u8], apertures: usize, points: usize) -> Result<LayerFile, String> {
        read_within(
            bytes,
            apertures,
            points,
            &mut SetBudget::default(),
            Want::Objects,
        )
    }

    // Original hand-written CC0 text: 2 by 2 copies of one flash.
    #[test]
    fn the_files_of_a_set_share_one_object_budget() {
        let text = format!(
            "{HEAD}%TF.FileFunction,Drawing*%\n%ADD10R,1X1*%\n%SRX2Y2I2J2*%\nD10*\nX0Y0D03*\n\
             %SR*%\nM02*\n"
        );
        let mut set = SetBudget {
            objects: 7,
            segments: 100,
            points: 1_000,
            macros: MacroWork::default(),
            crossings: CrossingBudget::default(),
        };
        let first = read_in_set(text.as_bytes(), &mut set).expect("fits");
        assert_eq!(first.objects.len(), 4);
        assert_eq!((set.objects, set.segments), (3, 84));
        assert!(read_in_set(text.as_bytes(), &mut set)
            .unwrap_err()
            .contains("the files of the set together make more than"));
        assert_eq!(set.objects, 0);
        // The attributes alone cost nothing of it.
        let own = attributes(text.as_bytes()).expect("reads");
        assert!(own.objects.is_empty());
        assert_eq!(own.function, first.function);
        assert_eq!(own.drawing_counts, first.drawing_counts);
    }

    // Original hand-written CC0 text: a figure eight, which crosses itself once.
    #[test]
    fn the_files_of_a_set_share_one_budget_of_crossings() {
        let text = format!(
            "{HEAD}G36*X0Y0D02*X4000000Y4000000D01*X4000000Y0D01*X0Y5000000D01*X0Y0D01*G37*M02*"
        );
        let mut set = SetBudget {
            crossings: CrossingBudget::of(1),
            ..SetBudget::default()
        };
        let first = read_in_set(text.as_bytes(), &mut set).expect("fits");
        assert_eq!(first.objects.len(), 1);
        // Its lines from (0, 0) to (4, 4) and from (4, 0) to (0, 5) meet at x = y = 20/9.
        assert_eq!(
            first.warnings,
            [
                "1 region contour(s) cross themselves, the first at (2.222, 2.222) mm, which the \
                 Layer Format does not allow (4.10.3); every area they go around was taken as \
                 inside"
            ]
        );
        assert_eq!(set.crossings.crossings(), 0);
        let second = read_in_set(text.as_bytes(), &mut set).expect("the region is left out");
        assert!(second.objects.is_empty());
        assert_eq!(
            second.warnings,
            [
                "a region around (2.000, 2.500) mm with 4 edges was omitted: its outline crosses \
                 itself too many times, or has too many edges in one place"
            ]
        );
    }

    // Original hand-written CC0 text: one square, whose 4 lines count as 5 points.
    #[test]
    fn the_files_of_a_set_share_one_point_budget() {
        let text = format!("{HEAD}%ADD10R,2X2*%D10*X0Y0D03*M02*");
        let mut set = SetBudget {
            points: 8,
            ..SetBudget::default()
        };
        assert!(read_in_set(text.as_bytes(), &mut set).is_ok());
        assert_eq!(set.points, 3);
        assert!(read_in_set(text.as_bytes(), &mut set)
            .unwrap_err()
            .contains("the files of the set together make more than"));
    }

    #[test]
    fn objects_of_one_net_share_its_name() {
        let f = read_text(&format!(
            "{HEAD}%ADD10R,2X2*%%TO.N,GND*%D10*X0Y0D03*X1Y0D03*%TO.N,VCC*%X2Y0D03*%TD*%X3Y0D03*M02*"
        ));
        let nets: Vec<_> = f.objects.iter().map(|o| o.net.as_ref()).collect();
        let [Some(a), Some(b), Some(c), None] = nets.as_slice() else {
            panic!("{nets:?}");
        };
        assert!(Arc::ptr_eq(a, b));
        assert_eq!((&***a, &***c), ("GND", "VCC"));
    }

    #[test]
    fn aperture_calls_and_object_tessellation_share_layer_budgets() {
        let macros = format!("{HEAD}%AMm*1,1,2,0,0*%%ADD10m*%%ADD11m*%M02*");
        assert!(read_full(macros.as_bytes(), 6, 100).is_ok());
        assert!(read_full(macros.as_bytes(), 5, 100)
            .unwrap_err()
            .contains("aperture geometry resource limit"));
        let flash = format!("{HEAD}%ADD10R,2X2*%D10*X0Y0D03*M02*");
        assert!(read_full(flash.as_bytes(), 100, 5).is_ok());
        assert!(read_full(flash.as_bytes(), 100, 4)
            .unwrap_err()
            .contains("tessellation resource limit"));
    }

    #[test]
    fn an_arc_ending_off_its_circle_is_a_counted_straight_line() {
        // I and J are zero, so the center is the start point and the end lies 1 mm off the
        // (zero) circle through the start. A wide stroke made such arcs costly to draw.
        let f = read_text(&format!(
            "{HEAD}%ADD10C,1.0*%\nD10*\nG75*\nG02*\nX0Y0D02*\nX1000000Y0D01*\nX2000000Y0I0J0D01*\nM02*\n"
        ));
        assert_eq!(f.objects.len(), 2);
        for o in &f.objects {
            assert!(matches!(o.path, Some(Path::Stroke(Segment::Line { .. }))));
        }
        assert!(f
            .warnings
            .iter()
            .any(|w| w.starts_with("2 arc(s) end more than 0.01 mm off the circle")));
        // A true half circle, center (1,0): still an arc, no note.
        let f = read_text(&format!(
            "{HEAD}%ADD10C,1.0*%\nD10*\nG75*\nG02*\nX0Y0D02*\nX2000000Y0I1000000J0D01*\nM02*\n"
        ));
        assert!(matches!(
            f.objects[0].path,
            Some(Path::Stroke(Segment::Arc { .. }))
        ));
        assert!(!f.warnings.iter().any(|w| w.contains("off the circle")));
    }

    #[test]
    fn a_stroke_wider_than_its_arc_is_the_area_within_reach_of_the_arc() {
        // Quarter and three-quarter arcs of radius 1 about (0,0), strokes of radius 1.5 and 4.
        for (sweep, r) in [(90.0, 1.5), (-270.0, 1.5), (90.0, 4.0)] {
            let areas = wide_arc(pt(0.0, 0.0), 1.0, 30.0, sweep, r).expect("wide arc");
            let got: f64 = areas
                .iter()
                .map(|a| {
                    shape::contour_area(&a.outer).abs()
                        - a.holes
                            .iter()
                            .map(|h| shape::contour_area(h).abs())
                            .sum::<f64>()
                })
                .sum();
            // Count grid cells whose center is within `r` of the arc.
            let (lo, hi, step) = (-(1.0 + r), 1.0 + r, 0.005);
            let n = ((hi - lo) / step) as usize;
            let (a0, a1) = if sweep >= 0.0 {
                (30.0, 30.0 + sweep)
            } else {
                (30.0 + sweep, 30.0)
            };
            let mut inside = 0usize;
            for ix in 0..n {
                for iy in 0..n {
                    let p = pt(lo + (ix as f64 + 0.5) * step, lo + (iy as f64 + 0.5) * step);
                    let ang = shape::angle_deg(pt(0.0, 0.0), p);
                    let within = (ang - a0).rem_euclid(360.0) <= (a1 - a0);
                    let d = if within {
                        (shape::dist(pt(0.0, 0.0), p) - 1.0).abs()
                    } else {
                        shape::dist(p, shape::on_circle(pt(0.0, 0.0), 1.0, a0))
                            .min(shape::dist(p, shape::on_circle(pt(0.0, 0.0), 1.0, a1)))
                    };
                    if d <= r {
                        inside += 1;
                    }
                }
            }
            let expected = inside as f64 * step * step;
            assert!(
                (got - expected).abs() < 0.01 * expected,
                "sweep {sweep}, r {r}: {got} vs {expected}"
            );
        }
    }

    #[test]
    fn attributes_and_a_flash() {
        let f = read_text(&format!(
            "%TF.FileFunction,Copper,L1,Top*%\n%TF.FilePolarity,Positive*%\n{HEAD}\
             %ADD10C,1.0*%\nD10*\nX1000000Y2000000D03*\nM02*\n"
        ));
        assert_eq!(
            f.function,
            Some(vec!["Copper".to_string(), "L1".into(), "Top".into()])
        );
        assert_eq!(f.polarity.as_deref(), Some("Positive"));
        assert_eq!(f.objects.len(), 1);
        let b = f.objects[0].areas[0].bounds().expect("bounds");
        assert!((b.min.x - 0.5).abs() < 1e-9 && (b.max.y - 2.5).abs() < 1e-9);
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    #[test]
    fn attributes_without_a_place_in_the_model_are_counted() {
        let f = read_text(&format!(
            "%TF.FileFunction,Copper,L1,Top*%\n%TF.MD5,abc*%\n%TF.Part,Single*%\n{HEAD}\
             %TA.AperFunction,Conductor*%\n%ADD10C,1.0*%\n%TA.AperFunction,SMDPad,CuDef*%\n\
             %ADD11C,1.0*%\n%TA.Custom,1*%\n%TO.N,A*%\n%TO.Odd,1*%\nD10*\n\
             X1000000Y2000000D03*\nM02*\n"
        ));
        assert_eq!(
            f.infos,
            vec![
                "attributes with no place in the board model were not used: \
                 TA.AperFunction,Conductor (1), TA.Custom (1), TO.Odd (1)"
                    .to_string()
            ]
        );
    }

    #[test]
    fn coordinates_in_both_zero_omissions() {
        let lead = Format {
            integers: 2,
            decimals: 4,
            trailing: false,
            incremental: false,
        };
        assert_eq!(digits_value("15", lead), Ok(0.0015));
        assert_eq!(digits_value("-123456", lead), Ok(-12.3456));
        let trail = Format {
            trailing: true,
            ..lead
        };
        assert_eq!(digits_value("15", trail), Ok(15.0));
        assert!(digits_value("1.5", lead).is_err());
        assert!(digits_value("1234567890123456", lead).is_err());
    }

    #[test]
    fn a_region_with_an_arc_and_a_clear_object() {
        let f = read_text(&format!(
            "{HEAD}%ADD10C,0.5*%\nG36*\nX0Y0D02*\nG01*\nX4000000Y0D01*\nG75*\nG03*\n\
             X0Y0I-2000000J0D01*\nG37*\n%LPC*%\nD10*\nX2000000Y1000000D03*\nM02*\n"
        ));
        assert_eq!(f.objects.len(), 2);
        assert!(f.objects[0].dark && !f.objects[1].dark);
        assert_eq!(
            f.drawing_counts,
            board_model::LayerCounts {
                areas: 1,
                pads: 1,
                ..Default::default()
            }
        );
        let Some(Path::Region(Some(c))) = &f.objects[0].path else {
            panic!("{:?}", f.objects[0].path);
        };
        // A half disc of radius 2 above the x axis.
        let a = shape::contour_area(c);
        assert!((a - std::f64::consts::PI * 2.0).abs() < 1e-2, "{a}");
    }

    #[test]
    fn only_a_profile_keeps_the_contours_of_its_regions() {
        let text = format!(
            "{HEAD}G36*\nX0Y0D02*\nG01*\nX4000000Y0D01*\nX4000000Y3000000D01*\nX0Y0D01*\n\
             G37*\nM02*\n"
        );
        let mut set = SetBudget::default();
        let plain = read_in_set(text.as_bytes(), &mut set).expect("reads");
        assert_eq!(plain.objects[0].path, Some(Path::Region(None)));
        let profile = read_profile_in_set(text.as_bytes(), &mut set).expect("reads");
        let Some(Path::Region(Some(c))) = &profile.objects[0].path else {
            panic!("{:?}", profile.objects[0].path);
        };
        assert_eq!(c.segments.len(), 3);
        // What is drawn is the same.
        assert_eq!(plain.objects[0].areas, profile.objects[0].areas);
        assert_eq!(plain.objects.capacity(), plain.objects.len());
    }

    #[test]
    fn step_and_repeat_and_a_block_flashed_clear() {
        let f = read_text(&format!(
            "{HEAD}%ADD10C,1*%\n%SRX2Y3I5.0J4.0*%\nD10*\nX0Y0D03*\n%SR*%\n\
             %ABD20*%\nD10*\nX0Y0D03*\n%LPC*%\nX1000000Y0D03*\n%AB*%\n%LPC*%\nD20*\n\
             X100000000Y0D03*\nM02*\n"
        ));
        // Six copies, then the block's two objects with their polarity toggled.
        assert_eq!(f.objects.len(), 8);
        let last = &f.objects[7];
        let b = last.areas[0].bounds().expect("bounds");
        assert!((b.min.x - 100.5).abs() < 1e-9, "{b:?}");
        assert!(!f.objects[6].dark && last.dark);
        let b = f.objects[5].areas[0].bounds().expect("bounds");
        assert!(
            (b.min.x - 4.5).abs() < 1e-9 && (b.min.y - 7.5).abs() < 1e-9,
            "{b:?}"
        );
    }

    #[test]
    fn hostile_input_is_an_error_not_a_panic() {
        assert!(read(b"%FSLAX46Y46*%%MOMM*%%ADD10C,1*%D10*X0Y0D03").is_ok());
        assert!(read(b"%FSLAX99Y99*%").is_err());
        assert!(read(b"%FSLAX46Y46*%%MOMM*%D10*").is_err());
        assert!(read(b"%FSLAX46Y46*%%MOMM*%%SRX100000Y100000I1J1*%").is_err());
        let deep = "%ABD10*%".repeat(40);
        assert!(read(format!("%FSLAX46Y46*%%MOMM*%{deep}").as_bytes()).is_err());
        assert!(read(b"%IPNEG*%").is_err());
        assert!(read(b"%FSLAX46Y46*%%MOMM*%%ADD10C,1*%D10*X1Y1*").is_err());
    }

    #[test]
    fn the_attribute_dictionary_follows_ta_to_and_td() {
        let f = read_text(&format!(
            "%TF.FileFunction,Component,L1,Top*%\n{HEAD}\
             %TA.AperFunction,ComponentMain*%\n%ADD10C,0.3*%\n%TD*%\n\
             %TA.AperFunction,SMDPad,CuDef*%\n%ADD11C,1*%\n%TD*%\n\
             D10*\n%TO.C,R\\u00B5*%\n%TO.CRot,-90*%\nX1000000Y2000000D03*\n%TD.CRot*%\n\
             %TO.C,R2*%\nX3000000Y0D03*\n%TD*%\n\
             D11*\n%TO.P,R2,1*%\nX0Y0D03*\n%TD*%\nX5000000Y0D03*\nM02*\n"
        ));
        assert_eq!(f.components.len(), 2);
        let names = |i: usize| -> Vec<(String, Vec<String>)> {
            f.components[i]
                .attributes
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_vec()))
                .collect()
        };
        assert_eq!(
            names(0),
            [
                (".C".to_string(), vec!["R\u{b5}".to_string()]),
                (".CRot".into(), vec!["-90".into()])
            ]
        );
        assert_eq!(names(1), [(".C".to_string(), vec!["R2".to_string()])]);
        assert_eq!(f.components[0].at, pt(1.0, 2.0));
        // Only the flash with a .P is a pad, with its aperture's function.
        assert_eq!(f.pads.len(), 1);
        assert_eq!((&*f.pads[0].refdes, f.pads[0].object), ("R2", 2));
        assert_eq!(
            f.pads[0].function.as_deref().map(Vec::as_slice),
            Some(["SMDPad".to_string(), "CuDef".to_string()].as_slice())
        );
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }

    // Hostile attribute values (review of #323): each is bounded where it is read.
    #[test]
    fn a_long_or_many_field_attribute_value_is_skipped_and_no_longer_applies() {
        let long = "x".repeat(MAX_ATTRIBUTE_VALUE + 1);
        let many = ",a".repeat(MAX_ATTRIBUTE_FIELDS + 1);
        let f = read_text(&format!(
            "%TF.FileFunction,Copper,L1,Top*%\n{HEAD}%ADD10C,1*%\nD10*\n\
             %TO.P,R1,1*%\nX0Y0D03*\n%TO.P,{long}*%\nX1000000Y0D03*\n\
             %TO.P,R1,2*%\nX2000000Y0D03*\n%TO.P{many}*%\nX3000000Y0D03*\nM02*\n"
        ));
        // Only the flashes under a short .P are pads; the skipped values left none in force.
        let pads: Vec<(&str, usize)> = f.pads.iter().map(|p| (&*p.refdes, p.object)).collect();
        assert_eq!(pads, [("R1", 0), ("R1", 2)]);
        assert!(
            f.warnings
                .iter()
                .any(|w| w.starts_with("2 attribute command(s) were omitted")),
            "{:?}",
            f.warnings
        );
        // Exactly at the limits is read.
        let at = "y".repeat(MAX_ATTRIBUTE_VALUE);
        let f = read_text(&format!(
            "{HEAD}%ADD10C,1*%\nD10*\n%TO.P,{at}*%\nX0Y0D03*\nM02*\n"
        ));
        assert_eq!(f.pads.len(), 1);
    }

    #[test]
    fn a_pad_name_is_shared_by_its_flashes() {
        let name = "N".repeat(MAX_ATTRIBUTE_VALUE - 2);
        let flashes = "X0Y0D03*\n".repeat(1000);
        let f = read_text(&format!(
            "{HEAD}%ADD10C,1*%\nD10*\n%TO.P,{name},1*%\n{flashes}%TO.P,{name},2*%\nX0Y0D03*\nM02*\n"
        ));
        assert_eq!(f.pads.len(), 1001);
        let first = &f.pads[0].refdes;
        assert!(f.pads[..1000]
            .iter()
            .all(|p| std::sync::Arc::ptr_eq(&p.refdes, first)));
        // A new value is a new name, equal to the old one.
        assert_eq!(f.pads[1000].refdes, *first);
    }

    #[test]
    fn pads_that_are_not_flashes_are_listed_by_their_component() {
        let f = read_text(&format!(
            "{HEAD}%ADD10C,1*%\nD10*\n%TO.P,U1,1*%\nX0Y0D03*\n\
             %TO.P,U1,2*%\nG36*\nX0Y0D02*\nX1000000Y0D01*\nX1000000Y1000000D01*\nX0Y0D01*\nG37*\n\
             X0Y0D02*\nX2000000Y0D01*\n%TO.P,U2,1*%\n%LPC*%\nX5000000Y0D03*\n%LPD*%\n\
             %SRX2Y1I1J1*%\n%TO.P,U3,1*%\nX0Y0D03*\n%SR*%\n%TD*%\nX9000000Y0D03*\nM02*\n"
        ));
        assert_eq!(f.pads.len(), 1);
        let other: Vec<&str> = f.other_pads.iter().map(|n| &**n).collect();
        // U1's region and draw once (the same name in a row), U2's clear flash, U3's in a
        // step and repeat.
        assert_eq!(other, ["U1", "U2", "U3"]);
    }

    #[test]
    fn component_flashes_stop_at_the_limit() {
        let flashes = "X0Y0D03*\n".repeat(MAX_COMPONENTS + 3);
        let f = read_text(&format!(
            "%TF.FileFunction,Component,L1,Top*%\n{HEAD}%TA.AperFunction,ComponentMain*%\n\
             %ADD10C,0.3*%\n%TD*%\nD10*\n%TO.C,R1*%\n{flashes}M02*\n"
        ));
        assert_eq!(f.components.len(), MAX_COMPONENTS);
        assert!(
            f.warnings
                .iter()
                .any(|w| w.starts_with("3 ComponentMain flash(es) were omitted")
                    && w.contains(&format!("past the {MAX_COMPONENTS}"))),
            "{:?}",
            f.warnings
        );
    }

    #[test]
    fn escapes() {
        assert_eq!(unescape("a\\u002Cb").as_deref(), Some("a,b"));
        assert_eq!(unescape("\\U0001F600").as_deref(), Some("\u{1F600}"));
        assert_eq!(unescape("\\u12"), None);
        assert_eq!(unescape("\\x0041"), None);
        assert_eq!(unescape("\\uD800"), None);
        assert_eq!(unescape("plain").as_deref(), Some("plain"));
    }

    #[test]
    fn a_deprecated_modal_plot_and_a_rectangle_draw() {
        let f = read_text(&format!(
            "{HEAD}%ADD10R,1X1*%\nD10*\nX0Y0D02*\nX2000000Y0D01*\nX2000000Y2000000*\nM02*\n"
        ));
        assert_eq!(f.objects.len(), 2);
        // A 1 x 1 square dragged 2 along x covers 3 x 1.
        let a = shape::contour_area(&f.objects[0].areas[0].outer);
        assert!((a - 3.0).abs() < 1e-9, "{a}");
    }

    #[test]
    fn draws_and_flashes_keep_only_one_real_net_name() {
        for (attribute, expected) in [
            ("GND", Some("GND")),
            ("SIG", Some("SIG")),
            ("N/C", None),
            ("", None),
            ("GND,SIG", None),
        ] {
            let f = read_text(&format!(
                "{HEAD}%ADD10C,0.5*%\nD10*\n%TO.N,{attribute}*%\n\
                 X0Y0D02*\nX2000000Y0D01*\nX4000000Y0D03*\nM02*\n"
            ));
            assert_eq!(f.objects.len(), 2);
            assert!(f.objects.iter().all(|o| o.net.as_deref() == expected));
        }
    }
}

#[cfg(test)]
#[path = "pen_tests.rs"]
mod pen_tests;

#[cfg(test)]
#[path = "net_tests.rs"]
mod net_tests;
