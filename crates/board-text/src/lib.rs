//! The letter outlines of a TrueType [`Text`], as filled areas on the board.
//!
//! Two parts of this repository draw text in the font a board embeds: the overlays of the parts
//! package, and the neutral document, where text on copper is copper. Both take it from here. The
//! font file is untrusted input: sizes, points, contours, and composite glyphs are bounded, and
//! nothing here panics.
//!
//! Rules measured on our own test boards are named where they are used.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

use board_model::{EmbeddedFont, HorizontalAnchor, Text, TextFont, VerticalAnchor};
use geo::algorithm::bool_ops::FillRule;
use geo::orient::{Direction, Orient};
use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

mod quadratic;

/// The most a drawn curve strays from the true one, in mm, unless the caller asks for less.
pub const CHORD: f64 = 0.02;
/// The same for KiCad, whose layers we compare more closely.
pub const KICAD_CHORD: f64 = 0.0005;
/// The farthest from the board origin, in mm, a drawn point may be (25 m, the reader's limit).
pub const MAX_COORDINATE: f64 = 25_000.0;
/// The tallest text drawn, in mm; a taller one is unusable.
pub const MAX_HEIGHT: f64 = 1_000.0;
/// The most characters drawn of one text; the rest are counted as left out.
pub const MAX_CHARS: usize = 1_000;

/// Fixed nominal rendering measured from our CC0 font sweep, not the requested size.
/// See docs/kicad-embedded-font-probes.md for the coordinate derivation.
const KICAD_FONT_PPEM: f64 = 358.0;
const KICAD_FONT_PIXEL: f64 = 1.4 / 358.25;

/// Whether a size is finite and more than zero.
pub fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// True when the text's height (not zero, not over [`MAX_HEIGHT`]), position (within the
/// overlay limit) and rotation can be drawn. Written so that NaN fails too.
pub fn usable(text: &Text) -> bool {
    let in_range = |v: f64| v.abs() <= MAX_COORDINATE;
    positive(text.height)
        && text.height <= MAX_HEIGHT
        && text.cell_width() <= MAX_HEIGHT
        && in_range(text.at.x)
        && in_range(text.at.y)
        && text.rotation_deg.is_finite()
}

/// Greedy breaks measured with the drawing path's advances, in mm. Preserve explicit breaks
/// and whitespace unless the whitespace becomes a wrap boundary. A word is never split.
/// Limit the input before inserting breaks so layout and dropped-character counts agree.
pub fn wrapped_chars(
    text: &Text,
    inner_width: Option<f64>,
    advance: impl Fn(char) -> f64,
) -> Vec<char> {
    let input: String = text.content.chars().take(MAX_CHARS).collect();
    let Some(limit) = inner_width.filter(|w| positive(*w)) else {
        return input.chars().collect();
    };
    let mut output = String::new();
    for (row, paragraph) in input.split('\n').enumerate() {
        if row > 0 {
            output.push('\n');
        }
        let mut chars = paragraph.chars().filter(|&c| c != '\r').peekable();
        let (mut width, mut has_word) = (0.0, false);
        let mut spaces = String::new();
        while let Some(c) = chars.next() {
            if c.is_whitespace() {
                spaces.push(c);
                continue;
            }
            let mut word = String::from(c);
            while chars.peek().is_some_and(|c| !c.is_whitespace()) {
                if let Some(c) = chars.next() {
                    word.push(c);
                }
            }
            let space_width: f64 = spaces.chars().map(&advance).sum();
            let word_width: f64 = word.chars().map(&advance).sum();
            if has_word && width + space_width + word_width > limit {
                output.push('\n');
                width = 0.0;
            } else {
                output.push_str(&spaces);
                width += space_width;
            }
            spaces.clear();
            output.push_str(&word);
            width += word_width;
            has_word = true;
        }
        output.push_str(&spaces);
    }
    output.chars().collect()
}

/// How much of a line's advance width the anchor puts to its left.
pub fn horizontal_share(h: HorizontalAnchor) -> f64 {
    match h {
        HorizontalAnchor::Left => 0.0,
        HorizontalAnchor::Center => 0.5,
        HorizontalAnchor::Right => 1.0,
    }
}

/// One line of a text frame: its characters, and where its ink lies from the pen origin of
/// the line on its baseline, in mm (y up).
#[derive(Debug, Default)]
pub struct FrameLine {
    pub text: String,
    /// From the pen origin to the ink's left edge.
    pub left: f64,
    /// From the ink's right edge to the end of the line's advance width.
    pub right: f64,
    /// How much of `right` is the advance of the spaces that end the line.
    pub trailing: f64,
    pub low: f64,
    pub high: f64,
    /// The lowest and highest points of the line as KiCad draws it, from the baseline, in
    /// 358ths of the em: KiCad hints the letters at that size, which moves points to other
    /// heights than the font states. `None` when the font cannot be hinted or has no ink.
    pub drawn: Option<(f64, f64)>,
}

/// The lines of a text frame and the distance between their ink bottoms, in mm.
pub type FrameLayout = (Vec<FrameLine>, f64);

/// The lines of a framed TrueType text, broken as [`outline_within`] breaks them, and the
/// distance between their ink bottoms in a frame, in mm. `None` when the text cannot be drawn
/// or is longer than [`MAX_CHARS`], so that no caller shortens it.
pub fn frame_lines(text: &Text, font: &[u8]) -> Result<Option<FrameLayout>, FontError> {
    frame_lines_face(text, font, 0)
}

/// [`frame_lines`] with the face at `index` of a font collection.
pub fn frame_lines_face(
    text: &Text,
    font: &[u8],
    index: u32,
) -> Result<Option<FrameLayout>, FontError> {
    let face = Face::parse(font, index).map_err(|_| FontError)?;
    let span = f64::from(face.ascender()) - f64::from(face.descender());
    let units = f64::from(face.units_per_em());
    if !positive(span) || !positive(units) {
        return Err(FontError);
    }
    if !usable(text) || text.content.chars().count() > MAX_CHARS {
        return Ok(None);
    }
    // The same scales and advances as [`outline_within`].
    let kicad = text.line_pitch.is_some();
    let scale = if kicad {
        KICAD_FONT_PIXEL * KICAD_FONT_PPEM * text.height / units
    } else {
        text.height / windows_cell(&face).unwrap_or(span)
    };
    let glyph = |c: char| face.glyph_index(c).unwrap_or(GlyphId(0));
    let advance = |gid| {
        let advance = face.glyph_hor_advance(gid).map_or(0.0, f64::from);
        if kicad {
            let pixels = advance * KICAD_FONT_PPEM / units;
            (pixels * 2.0).round() / 2.0 * units / KICAD_FONT_PPEM
        } else {
            advance
        }
    };
    let stretch = text.stretch();
    let across = scale * stretch;
    let rows: String = wrapped_chars(text, text.wrap_width, |c| advance(glyph(c)) * across)
        .into_iter()
        .filter(|&c| c != '\r')
        .collect();
    let needed: Vec<GlyphId> = rows.chars().map(glyph).collect();
    let refused = refused_composites(&face, &needed)?;
    let mut boxes: HashMap<u16, Option<ttf_parser::Rect>> = HashMap::new();
    let hint_font = skrifa::FontRef::from_index(font, index).ok();
    let outlines = hint_font.as_ref().map(|f| {
        use skrifa::MetadataProvider;
        f.outline_glyphs()
    });
    let hinter = outlines.as_ref().and_then(|o| kicad_hinting(o).ok());
    let mut heights: HashMap<u16, Option<(f64, f64)>> = HashMap::new();
    let mut lines = Vec::new();
    for row in rows.split('\n') {
        let mut pen = 0.0;
        let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut letters_end = 0.0;
        let mut drawn: Option<(f64, f64)> = None;
        for c in row.chars() {
            let gid = glyph(c);
            let ink = if refused.contains(&gid.0) {
                None
            } else {
                *boxes
                    .entry(gid.0)
                    .or_insert_with(|| face.glyph_bounding_box(gid))
            };
            if let Some(b) = ink {
                left = left.min(pen + f64::from(b.x_min));
                right = right.max(pen + f64::from(b.x_max));
                low = low.min(f64::from(b.y_min));
                high = high.max(f64::from(b.y_max));
                let height = *heights
                    .entry(gid.0)
                    .or_insert_with(|| drawn_height(outlines.as_ref()?, hinter.as_ref()?, gid));
                if let Some((bottom, top)) = height {
                    let (a, b) = drawn.unwrap_or((bottom, top));
                    drawn = Some((a.min(bottom), b.max(top)));
                }
            }
            pen += advance(gid);
            if !c.is_whitespace() {
                letters_end = pen;
            }
        }
        let ink = left.is_finite() && right.is_finite() && low.is_finite() && high.is_finite();
        lines.push(FrameLine {
            text: row.to_string(),
            left: if ink { left * across } else { 0.0 },
            right: if ink { (pen - right) * across } else { 0.0 },
            trailing: (pen - letters_end) * across,
            low: if ink { low * scale } else { 0.0 },
            high: if ink { high * scale } else { 0.0 },
            drawn,
        });
    }
    let pitch = face
        .capital_height()
        .map_or(span * 1493.0 / 2384.0, f64::from)
        * scale
        * 1.2;
    Ok(Some((lines, pitch)))
}

/// The hinting of a font as KiCad draws it.
fn kicad_hinting(
    outlines: &skrifa::outline::OutlineGlyphCollection,
) -> Result<skrifa::outline::HintingInstance, FontError> {
    skrifa::outline::HintingInstance::new(
        outlines,
        skrifa::instance::Size::new(KICAD_FONT_PPEM as f32),
        skrifa::instance::LocationRef::default(),
        skrifa::outline::HintingOptions {
            engine: skrifa::outline::Engine::Interpreter,
            target: skrifa::outline::Target::default(),
        },
    )
    .map_err(|_| FontError)
}

/// The lowest and highest points of a glyph as KiCad draws it, in hinted pixels of the em.
fn drawn_height(
    outlines: &skrifa::outline::OutlineGlyphCollection,
    hinter: &skrifa::outline::HintingInstance,
    gid: GlyphId,
) -> Option<(f64, f64)> {
    let mut flat = Flatten {
        adaptive: true,
        tolerance: 0.25,
        scale: 1.0,
        shift_x: 0.0,
        shift_y: 0.0,
        rings: Vec::new(),
        ring: Vec::new(),
        last: Coord { x: 0.0, y: 0.0 },
        points: 0,
        over: false,
    };
    let glyph = outlines.get(skrifa::GlyphId::new(u32::from(gid.0)))?;
    glyph.draw(hinter, &mut HintedPen(&mut flat, false)).ok()?;
    flat.finish();
    let (bottom, top) = flat
        .rings
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| {
            (a.min(c.y), b.max(c.y))
        });
    (!flat.over && bottom <= top).then_some((bottom, top))
}

/// The most points one glyph may flatten to; a glyph with more is not drawn.
const MAX_GLYPH_POINTS: usize = 20_000;
/// The most contours one glyph may have; a glyph with more is not drawn.
const MAX_GLYPH_CONTOURS: usize = 64;
/// The most points a glyph may have to be united: past it the glyph is not drawn, so a hostile
/// glyph cannot make the union slow.
const MAX_UNION_POINTS: usize = 5_000;
/// The most crossings of a glyph's edges to be united. A letter drawn from overlapping parts has a
/// few dozen; a hostile outline of 5,000 points can have millions, and the union takes minutes.
const MAX_UNION_CROSSINGS: usize = 5_000;
/// The most levels of composite glyphs inside composite glyphs a glyph may have. The font
/// library follows these without a limit on how many components each level has, so the
/// structure is checked before any glyph is outlined. This is harfbuzz/ttf-parser#220
/// (composites sharing a subtree cost branching^depth outline calls), fixed upstream but in no
/// release yet: drop this check, and [`MAX_COMPOSITE_PARTS`], once we use a ttf-parser release
/// that carries the fix.
const MAX_COMPOSITE_DEPTH: u32 = 8;
/// The most simple glyphs a glyph may expand to once all its composite parts are followed.
const MAX_COMPOSITE_PARTS: u64 = 64;
/// A text's curves are followed to this fraction of its height, so letters stay smooth at any
/// size (1.2 mm letters within 0.003 mm), but never more coarsely than [`CHORD`].
const CURVE_FRACTION: f64 = 400.0;
/// The most straight pieces one curve is cut into (DejaVu's curves need a handful).
const MAX_CURVE_STEPS: usize = 256;

/// The font file cannot be used: it does not parse, or its heights are not a usable size.
#[derive(Debug)]
pub struct FontError;

/// A TrueType text drawn with its glyph outlines.
#[derive(Default)]
pub struct Outlined {
    /// The filled areas in board coordinates: outer rings counter-clockwise, holes clockwise.
    pub areas: Vec<Polygon>,
    /// The flattened points all glyphs together used, to be counted against the board's budget.
    pub points: usize,
    /// Characters the font has no glyph for: drawn as its `.notdef` glyph if it has an outline
    /// for it, else as nothing.
    pub missing: usize,
    /// Characters past [`MAX_CHARS`], left out.
    pub cut: usize,
    /// Glyphs left out because the budget was used up.
    pub over_budget: usize,
    /// Glyphs left out because they are too complex (past [`MAX_GLYPH_POINTS`],
    /// [`MAX_GLYPH_CONTOURS`], or [`MAX_UNION_CROSSINGS`]), reach beyond the overlay limit, or could
    /// not be built.
    pub failed: usize,
}

/// How far a flattened curve of a text `height` mm high may lie from the true one.
fn curve_tolerance(height: f64) -> f64 {
    (height / CURVE_FRACTION).min(CHORD)
}

/// Flattens a glyph outline into rings of points (in mm, y up), within `tolerance`.
struct Flatten {
    adaptive: bool,
    /// The most a flattened curve may stray from the true one, in mm.
    tolerance: f64,
    /// Font units to mm.
    scale: f64,
    /// Shift of the glyph in font units, and of its line in mm.
    shift_x: f64,
    shift_y: f64,
    rings: Vec<Vec<Coord>>,
    ring: Vec<Coord>,
    last: Coord,
    points: usize,
    /// Set when a limit was hit; the rest of the outline is ignored.
    over: bool,
}

impl Flatten {
    fn at(&self, x: f32, y: f32) -> Coord {
        Coord {
            x: (f64::from(x) + self.shift_x) * self.scale,
            y: f64::from(y) * self.scale + self.shift_y,
        }
    }

    fn push(&mut self, c: Coord) {
        if self.points >= MAX_GLYPH_POINTS {
            self.over = true;
            return;
        }
        self.points = self.points.saturating_add(1);
        self.ring.push(c);
        self.last = c;
    }

    fn finish(&mut self) {
        let ring = std::mem::take(&mut self.ring);
        if ring.len() >= 3 {
            if self.rings.len() >= MAX_GLYPH_CONTOURS {
                self.over = true;
            } else {
                self.rings.push(ring);
            }
        }
    }

    /// The number of pieces a curve whose second difference is `d` mm long needs to stay
    /// within the tolerance: the error of `n` equal pieces is `factor * d / n^2`.
    fn steps(&self, d: f64, factor: f64) -> usize {
        let n = (factor * d / self.tolerance).sqrt().ceil();
        if n.is_finite() {
            (n.max(1.0) as usize).min(MAX_CURVE_STEPS)
        } else {
            MAX_CURVE_STEPS
        }
    }
}

impl OutlineBuilder for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        let c = self.at(x, y);
        if !self.over {
            self.push(c);
        }
    }

    fn line_to(&mut self, x: f32, y: f32) {
        if !self.over {
            let c = self.at(x, y);
            self.push(c);
        }
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.last, self.at(x1, y1), self.at(x, y));
        let d = (p0.x - 2.0 * p1.x + p2.x).hypot(p0.y - 2.0 * p1.y + p2.y);
        let n = self.steps(d, 0.25);
        let samples = if self.adaptive {
            quadratic::samples(p0, p1, p2, self.scale * 0.5)
        } else {
            None
        };
        let samples = samples.unwrap_or_else(|| (1..=n).map(|i| i as f64 / n as f64).collect());
        for t in samples {
            if self.over {
                return;
            }
            let u = 1.0 - t;
            self.push(Coord {
                x: u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
                y: u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
            });
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, p1, p2, p3) = (self.last, self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        let a = (p0.x - 2.0 * p1.x + p2.x).hypot(p0.y - 2.0 * p1.y + p2.y);
        let b = (p1.x - 2.0 * p2.x + p3.x).hypot(p1.y - 2.0 * p2.y + p3.y);
        let n = self.steps(a.max(b), 0.75);
        for i in 1..=n {
            if self.over {
                return;
            }
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push(Coord {
                x: w0 * p0.x + w1 * p1.x + w2 * p2.x + w3 * p3.x,
                y: w0 * p0.y + w1 * p1.y + w2 * p2.y + w3 * p3.y,
            });
        }
    }

    fn close(&mut self) {
        self.finish();
    }
}

/// Bridges the hinted pixel outline into the same bounded curve flattener.
struct HintedPen<'a>(&'a mut Flatten, bool);

impl HintedPen<'_> {
    fn x(&self, x: f32, y: f32) -> f32 {
        if !self.1 {
            return x;
        }
        // The two 16.16 transform products round separately to 26.6 pixels.
        // cos(12 degrees) and sin(12 degrees), measured on our CC0 italic sweep.
        let product =
            |v: f32, coefficient: f64| (f64::from(v) * 64.0 * coefficient / 65536.0).round() / 64.0;
        (product(x, 64103.0) + product(y, 13626.0)) as f32
    }
}

impl skrifa::outline::OutlinePen for HintedPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(self.x(x, y), y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(self.x(x, y), y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(self.x(cx, cy), cy, self.x(x, y), y);
    }
    fn curve_to(&mut self, cx: f32, cy: f32, dx: f32, dy: f32, x: f32, y: f32) {
        self.0
            .curve_to(self.x(cx, cy), cy, self.x(dx, dy), dy, self.x(x, y), y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// Twice the signed area of a ring: positive when counter-clockwise.
fn twice_area(ring: &[Coord]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum()
}

/// Whether the edges of these rings cross each other more than `most` times. Looks at each pair of
/// edges once at most, so [`MAX_UNION_POINTS`] bounds the work.
fn crosses_more_than(rings: &[Vec<Coord>], most: usize) -> bool {
    let mut edges: Vec<(Coord, Coord)> = rings
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .map(|(&a, &b)| if a.x <= b.x { (a, b) } else { (b, a) })
        .collect();
    edges.sort_by(|p, q| p.0.x.total_cmp(&q.0.x));
    let side = |p: Coord, q: Coord, r: Coord| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let mut found = 0usize;
    for (i, &(a, b)) in edges.iter().enumerate() {
        for &(c, d) in edges.iter().skip(i.saturating_add(1)) {
            if c.x > b.x {
                break;
            }
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                found = found.saturating_add(1);
                if found > most {
                    return true;
                }
            }
        }
    }
    false
}

/// One glyph's rings as filled areas, by the non-zero winding rule the font format uses: a point
/// is inside when the rings wind round it a net number of times other than zero, so a ring of
/// the opposite winding inside another is a hole, and two separate rings of opposite winding are
/// both filled. The rings keep their own winding (geo's polygon type is not reoriented before
/// the fill rule reads it). `place` maps a ring point from the text's own frame to the board.
/// `None` when a point lands past the overlay limit, the glyph is too complex to unite, or the
/// union fails.
fn glyph_areas(rings: &[Vec<Coord>], place: &dyn Fn(Coord) -> Coord) -> Option<Vec<Polygon>> {
    let points = rings.iter().fold(0usize, |n, r| n.saturating_add(r.len()));
    if rings.len() > MAX_GLYPH_CONTOURS
        || points > MAX_UNION_POINTS
        || crosses_more_than(rings, MAX_UNION_CROSSINGS)
    {
        return None;
    }
    let mut polygons = Vec::new();
    for ring in rings.iter().filter(|r| twice_area(r).abs() > 1e-12) {
        let ring: Vec<Coord> = ring.iter().map(|&c| place(c)).collect();
        let in_range = |c: &Coord| c.x.abs() <= MAX_COORDINATE && c.y.abs() <= MAX_COORDINATE;
        if !ring.iter().all(in_range) {
            return None;
        }
        polygons.push(Polygon::new(LineString::from(ring), Vec::new()));
    }
    let shape = catch_unwind(AssertUnwindSafe(|| {
        MultiPolygon::new(polygons)
            .union_with_fill_rule(&MultiPolygon::new(Vec::new()), FillRule::NonZero)
            .orient(Direction::Default)
    }))
    .ok()?;
    Some(shape.0)
}

/// The glyph table's composite glyphs, measured before anything is outlined: the font library
/// follows a composite glyph's parts to a depth of 32 but with no limit on their number, so a
/// chain of composites that each use the next one twice would take 2^31 steps. The layout is
/// the public OpenType `glyf` and `loca` tables.
struct Composites<'a> {
    glyf: &'a [u8],
    loca: &'a [u8],
    long_loca: bool,
    /// Per glyph: its height in composite levels and its number of simple parts, or `None` when
    /// it is refused.
    done: HashMap<u16, Option<(u32, u64)>>,
    /// Glyphs being measured: meeting one again is a cycle.
    active: HashSet<u16>,
}

/// Why a glyph cannot be measured.
enum Unfit {
    /// It is too deep or wide, loops, or its data is damaged.
    Refused,
    /// A measurement went deeper than [`MAX_COMPOSITE_DEPTH`]; the glyph it started from is
    /// refused, but the glyphs in between may be fine from elsewhere.
    TooDeep,
}

fn be16(data: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_be_bytes(data.get(at..end)?.try_into().ok()?))
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_be_bytes(data.get(at..end)?.try_into().ok()?))
}

impl<'a> Composites<'a> {
    /// `Ok(None)` for a font without a `glyf` table (outlines of another kind, which the
    /// library does not follow this way); `Err` when it has one but no usable `loca`.
    fn new(face: &Face<'a>) -> Result<Option<Self>, FontError> {
        let raw = face.raw_face();
        let Some(glyf) = raw.table(ttf_parser::Tag::from_bytes(b"glyf")) else {
            return Ok(None);
        };
        let loca = raw
            .table(ttf_parser::Tag::from_bytes(b"loca"))
            .ok_or(FontError)?;
        let long_loca = face.tables().head.index_to_location_format
            == ttf_parser::head::IndexToLocationFormat::Long;
        Ok(Some(Self {
            glyf,
            loca,
            long_loca,
            done: HashMap::new(),
            active: HashSet::new(),
        }))
    }

    /// The bytes of a glyph (empty for a glyph without outline), or `None` if damaged.
    fn data(&self, gid: u16) -> Option<&'a [u8]> {
        let i = usize::from(gid);
        let at = |n: usize| -> Option<usize> {
            if self.long_loca {
                usize::try_from(be32(self.loca, n.checked_mul(4)?)?).ok()
            } else {
                Some(usize::from(be16(self.loca, n.checked_mul(2)?)?).checked_mul(2)?)
            }
        };
        let (start, end) = (at(i)?, at(i.checked_add(1)?)?);
        self.glyf.get(start..end)
    }

    fn visit(&mut self, gid: u16, level: u32) -> Result<(u32, u64), Unfit> {
        if let Some(known) = self.done.get(&gid) {
            return known.ok_or(Unfit::Refused);
        }
        if level > MAX_COMPOSITE_DEPTH {
            return Err(Unfit::TooDeep);
        }
        if !self.active.insert(gid) {
            return Err(Unfit::Refused);
        }
        let measured = self.measure(gid, level);
        self.active.remove(&gid);
        match &measured {
            Ok(m) => {
                self.done.insert(gid, Some(*m));
            }
            Err(Unfit::Refused) => {
                self.done.insert(gid, None);
            }
            Err(Unfit::TooDeep) => {}
        }
        measured
    }

    fn measure(&mut self, gid: u16, level: u32) -> Result<(u32, u64), Unfit> {
        let data = self.data(gid).ok_or(Unfit::Refused)?;
        // A simple glyph, or none: one part. A composite has a negative contour count.
        if data.len() < 10 || be16(data, 0).is_none_or(|n| n < 0x8000) {
            return Ok((0, 1));
        }
        const ARGS_ARE_WORDS: u16 = 0x0001;
        const MORE_COMPONENTS: u16 = 0x0020;
        const HAVE_SCALE: u16 = 0x0008;
        const HAVE_XY_SCALE: u16 = 0x0040;
        const HAVE_2X2: u16 = 0x0080;
        let (mut at, mut height, mut parts) = (10usize, 0u32, 0u64);
        loop {
            let flags = be16(data, at).ok_or(Unfit::Refused)?;
            let part = be16(data, at.saturating_add(2)).ok_or(Unfit::Refused)?;
            let (child_height, child_parts) = self.visit(part, level.saturating_add(1))?;
            height = height.max(child_height.saturating_add(1));
            parts = parts.saturating_add(child_parts);
            if height > MAX_COMPOSITE_DEPTH || parts > MAX_COMPOSITE_PARTS {
                return Err(Unfit::Refused);
            }
            let args = if flags & ARGS_ARE_WORDS != 0 { 4 } else { 2 };
            let transform = if flags & HAVE_SCALE != 0 {
                2
            } else if flags & HAVE_XY_SCALE != 0 {
                4
            } else if flags & HAVE_2X2 != 0 {
                8
            } else {
                0
            };
            at = at
                .saturating_add(4)
                .saturating_add(args)
                .saturating_add(transform);
            if flags & MORE_COMPONENTS == 0 {
                return Ok((height, parts));
            }
        }
    }
}

/// The glyphs among `needed` that are too deep or wide to outline safely.
fn refused_composites(face: &Face, needed: &[GlyphId]) -> Result<HashSet<u16>, FontError> {
    let mut refused = HashSet::new();
    let Some(mut table) = Composites::new(face)? else {
        return Ok(refused);
    };
    for gid in needed {
        if table.visit(gid.0, 0).is_err() {
            refused.insert(gid.0);
        }
    }
    Ok(refused)
}

/// `text` drawn with the glyph outlines of the TrueType file `font`, using at most `budget`
/// flattened points. `Err` when the file cannot be used (the text is then drawn as strokes),
/// `Ok(None)` when the text's size, position or rotation is not usable.
///
/// The layout: the font's Windows cell (`usWinAscent` plus `usWinDescent`; without an `OS/2`
/// table, the `hhea` ascender less the descender) is the text's height; glyphs sit
/// side by side on their `hmtx` advances (no kerning: the monospaced fonts boards embed have
/// none); the left edge of the ink, the union of the placed glyphs' bounding boxes, is at the
/// text's x and the baseline at its y. A new line starts one `hhea` line (height plus line gap)
/// lower. Then the text is mirrored and turned about its position as a stroke text is.
/// The ink box comes from the glyphs' bounding boxes, not from their flattened points, which lie
/// inside it by at most one chord.
pub fn outline(text: &Text, font: &[u8], budget: usize) -> Result<Option<Outlined>, FontError> {
    outline_face(text, font, 0, budget)
}

/// [`outline`] with the face at `index` of a font collection.
pub fn outline_face(
    text: &Text,
    font: &[u8],
    index: u32,
    budget: usize,
) -> Result<Option<Outlined>, FontError> {
    outline_within(text, font, index, budget, curve_tolerance(text.height))
}

/// [`outline_face`] with curves drawn within `tolerance` mm. A text of a KiCad board keeps the
/// points KiCad itself draws, whatever the tolerance.
pub fn outline_within(
    text: &Text,
    font: &[u8],
    index: u32,
    budget: usize,
    tolerance: f64,
) -> Result<Option<Outlined>, FontError> {
    let face = Face::parse(font, index).map_err(|_| FontError)?;
    let span = f64::from(face.ascender()) - f64::from(face.descender());
    if !positive(span) {
        return Err(FontError);
    }
    if !usable(text) {
        return Ok(None);
    }
    // Altium's height is the font's Windows cell; a file without one has only the `hhea` span.
    let cell = windows_cell(&face).unwrap_or(span);
    // KiCad scales a fixed hinted outline to the requested text height.
    // Keep the font's bearing: its left anchor is the pen origin, not the ink edge.
    let kicad = text.line_pitch.is_some();
    let scale = if kicad {
        KICAD_FONT_PIXEL * KICAD_FONT_PPEM * text.height / f64::from(face.units_per_em())
    } else {
        text.height / cell
    };
    // Our text-frames export puts consecutive lines' ink bottoms 1.2 cap heights apart.
    let frame = text.wrap_width.is_some() && !kicad;
    let line_step = if frame {
        // DejaVu Sans Mono omits sCapHeight: its T is 1493 units high in
        // a 2384-unit hhea span. Use the measured ratio without outlining
        // an extra, potentially hostile composite glyph outside the budget.
        face.capital_height()
            .map_or(span * 1493.0 / 2384.0, f64::from)
            * scale
            * 1.2
    } else if text.wrap_width.is_some() && kicad {
        text.line_pitch.unwrap_or(board_model::KICAD_LINE_PITCH) * text.height
    } else {
        (span + f64::from(face.line_gap().max(0))) * scale
    };
    let glyph_advance = |gid| {
        let advance = face.glyph_hor_advance(gid).map_or(0.0, f64::from);
        if kicad {
            let pixels = advance * KICAD_FONT_PPEM / f64::from(face.units_per_em());
            (pixels * 2.0).round() / 2.0 * f64::from(face.units_per_em()) / KICAD_FONT_PPEM
        } else {
            advance
        }
    };
    // A width apart from the height stretches the letters along the line, about the anchor.
    let stretch = text.stretch();
    let chars = wrapped_chars(text, text.wrap_width, |c| {
        glyph_advance(face.glyph_index(c).unwrap_or(GlyphId(0))) * scale * stretch
    });
    let mut out = Outlined {
        cut: text.content.chars().count().saturating_sub(MAX_CHARS),
        ..Outlined::default()
    };
    // Where each glyph goes: its pen position in font units and its line.
    let mut placed: Vec<(GlyphId, f64, f64)> = Vec::new();
    let mut widths: Vec<f64> = Vec::new();
    let (mut pen_x, mut line) = (0.0f64, 0.0f64);
    for c in chars {
        match c {
            '\n' => {
                widths.push(pen_x);
                pen_x = 0.0;
                line += 1.0;
                continue;
            }
            '\r' => continue,
            _ => {}
        }
        let gid = face.glyph_index(c).unwrap_or_else(|| {
            out.missing = out.missing.saturating_add(1);
            GlyphId(0)
        });
        placed.push((gid, pen_x, line));
        pen_x += glyph_advance(gid);
    }
    widths.push(pen_x);
    // A text anchored by its left end keeps the ink's left edge at x (above); one anchored by its
    // middle or right end is placed by the advance width of each line, from the first glyph's
    // pen position. The vertical anchors use the font's own box: the ascender line is its top and
    // the descender line its bottom. KiCad's centered baseline uses the separate
    // measurement below; see docs/kicad-layer-comparison.md.
    let ascent = f64::from(face.ascender()) * scale;
    let descent = f64::from(face.descender()) * scale;
    let below_first = widths.len().saturating_sub(1) as f64 * line_step;
    let mut rise = match text.anchor.vertical {
        VerticalAnchor::Center if kicad => -0.415 * text.height + below_first / 2.0,
        VerticalAnchor::Baseline => 0.0,
        VerticalAnchor::Top => -ascent,
        VerticalAnchor::Center => (text.height + below_first) / 2.0 - ascent,
        VerticalAnchor::Bottom => -descent + below_first,
    };
    // The composites are measured before the library outlines anything: its bounding box of a
    // glyph is made by outlining it.
    let needed: Vec<GlyphId> = placed.iter().map(|p| p.0).collect();
    let refused = refused_composites(&face, &needed)?;
    let mut boxes: HashMap<u16, Option<ttf_parser::Rect>> = HashMap::new();
    let mut ink = |gid: GlyphId| {
        if refused.contains(&gid.0) {
            return None;
        }
        *boxes
            .entry(gid.0)
            .or_insert_with(|| face.glyph_bounding_box(gid))
    };
    let ink_left = placed
        .iter()
        .filter_map(|&(gid, x, _)| ink(gid).map(|b| x + f64::from(b.x_min)))
        .fold(f64::INFINITY, f64::min);
    let ink_left = if ink_left.is_finite() { ink_left } else { 0.0 };
    // Frame justification follows each line's ink, including its bearing, rather
    // than its advance cell. Bottom placement uses the last line's actual ink.
    let mut line_ink = vec![(f64::INFINITY, f64::NEG_INFINITY); widths.len()];
    let mut line_top = vec![f64::NEG_INFINITY; widths.len()];
    let mut line_bottom = vec![f64::INFINITY; widths.len()];
    for &(gid, x, row) in &placed {
        if let Some(b) = ink(gid) {
            if let Some(edges) = line_ink.get_mut(row as usize) {
                edges.0 = edges.0.min(x + f64::from(b.x_min));
                edges.1 = edges.1.max(x + f64::from(b.x_max));
            }
            if let Some(y) = line_top.get_mut(row as usize) {
                *y = y.max(f64::from(b.y_max));
            }
            if let Some(y) = line_bottom.get_mut(row as usize) {
                *y = y.min(f64::from(b.y_min));
            }
        }
    }
    if frame {
        // Normalize each line to its ink bottom, then anchor the complete ink box.
        // The second CC0 frame board measures both center and top placement.
        let mut bottom = f64::INFINITY;
        let mut top = f64::NEG_INFINITY;
        for (row, (&lo, &hi)) in line_bottom.iter().zip(&line_top).enumerate() {
            if lo.is_finite() && hi.is_finite() {
                let y = -(row as f64) * line_step;
                bottom = bottom.min(y);
                top = top.max(y + (hi - lo) * scale);
            }
        }
        if bottom.is_finite() && top.is_finite() {
            rise = match text.anchor.vertical {
                VerticalAnchor::Baseline => 0.0,
                VerticalAnchor::Bottom => -bottom,
                VerticalAnchor::Center => -(bottom + top) / 2.0,
                VerticalAnchor::Top => -top,
            };
        }
    }
    let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
    let mirror = if text.mirrored { -1.0 } else { 1.0 };
    let place = |c: Coord| {
        let x = c.x * stretch * mirror;
        Coord {
            x: text.at.x + x * cos - c.y * sin,
            y: text.at.y + x * sin + c.y * cos,
        }
    };
    use skrifa::MetadataProvider;
    let hint_font = if kicad {
        Some(skrifa::FontRef::from_index(font, index).map_err(|_| FontError)?)
    } else {
        None
    };
    let hint_outlines = hint_font.as_ref().map(|f| f.outline_glyphs());
    let hinter = hint_outlines.as_ref().map(kicad_hinting).transpose()?;
    let mut left = budget;
    let mut exhausted = false;
    for (gid, x, line) in placed {
        if exhausted {
            if refused.contains(&gid.0) || ink(gid).is_some() {
                out.over_budget = out.over_budget.saturating_add(1);
            }
            continue;
        }
        // Every glyph with ink costs at least one point, whether it is drawn or not.
        if refused.contains(&gid.0) {
            out.failed = out.failed.saturating_add(1);
            out.points = out.points.saturating_add(1);
            left = left.saturating_sub(1);
            continue;
        }
        let mut flat = Flatten {
            adaptive: kicad,
            // Stretched letters stray as far as they are stretched.
            tolerance: if kicad { KICAD_CHORD } else { tolerance } / stretch.max(1.0),
            scale,
            shift_x: if frame {
                let (left, right) = line_ink
                    .get(line as usize)
                    .copied()
                    .filter(|(l, r)| l.is_finite() && r.is_finite())
                    .unwrap_or((0.0, 0.0));
                x - left - (right - left) * horizontal_share(text.anchor.horizontal)
            } else {
                match text.anchor.horizontal {
                    HorizontalAnchor::Left if kicad => x,
                    HorizontalAnchor::Left => x - ink_left,
                    h => {
                        x - widths.get(line as usize).copied().unwrap_or(0.0) * horizontal_share(h)
                    }
                }
            },
            shift_y: rise
                - line * line_step
                - if frame {
                    line_bottom
                        .get(line as usize)
                        .copied()
                        .filter(|y| y.is_finite())
                        .unwrap_or(0.0)
                        * scale
                } else {
                    0.0
                },
            rings: Vec::new(),
            ring: Vec::new(),
            last: Coord { x: 0.0, y: 0.0 },
            points: 0,
            over: false,
        };
        let drawn = if let (Some(outlines), Some(hinter)) = (&hint_outlines, &hinter) {
            // The outline coordinates now arrive in nominal pixels. Keep layout
            // advances in the same frame before the final board-unit scaling.
            flat.scale = text.height * KICAD_FONT_PIXEL;
            flat.shift_x *= KICAD_FONT_PPEM / f64::from(face.units_per_em());
            outlines
                .get(skrifa::GlyphId::new(u32::from(gid.0)))
                .is_some_and(|glyph| {
                    glyph
                        .draw(
                            hinter,
                            &mut HintedPen(
                                &mut flat,
                                matches!(text.font, TextFont::TrueType { italic: true, .. })
                                    && !face.is_italic(),
                            ),
                        )
                        .is_ok()
                })
        } else {
            face.outline_glyph(gid, &mut flat).is_some()
        };
        if !drawn {
            if ink(gid).is_some() {
                out.failed = out.failed.saturating_add(1);
                out.points = out.points.saturating_add(1);
                left = left.saturating_sub(1);
            }
            continue;
        }
        flat.finish();
        let cost = flat.points.max(1);
        out.points = out.points.saturating_add(cost);
        if flat.over {
            // Past its own cap: stop the text, a glyph like it costs too much to look for more.
            out.failed = out.failed.saturating_add(1);
            exhausted = true;
            continue;
        }
        if cost > left {
            exhausted = true;
            left = 0;
            out.over_budget = out.over_budget.saturating_add(1);
            continue;
        }
        left = left.saturating_sub(cost);
        match glyph_areas(&flat.rings, &place) {
            Some(areas) => out.areas.extend(areas),
            None => out.failed = out.failed.saturating_add(1),
        }
    }
    Ok(Some(out))
}

/// How large the ink of a text is, in mm: see [`ink_measures`].
#[derive(Clone, Copy, Debug)]
pub struct InkMeasures {
    /// How far a flat capital (`H`) reaches above its baseline.
    pub capital: f64,
    /// The length of the ink of the longest line.
    pub length: f64,
    /// The distance between baselines, as [`outline_within`] draws a text that is not KiCad's.
    pub pitch: f64,
}

/// The height of the capitals and the length of the longest line of `text` in this font, with the
/// scales and advances of [`outline_within`]. Lines are those of the content: nothing is wrapped.
/// `None` when the text cannot be drawn, is longer than [`MAX_CHARS`], has a character the font
/// lacks or a glyph we do not measure, or has no ink.
pub fn ink_measures(text: &Text, font: &[u8]) -> Result<Option<InkMeasures>, FontError> {
    let face = Face::parse(font, 0).map_err(|_| FontError)?;
    let span = f64::from(face.ascender()) - f64::from(face.descender());
    let units = f64::from(face.units_per_em());
    if !positive(span) || !positive(units) {
        return Err(FontError);
    }
    if !usable(text) || text.content.chars().count() > MAX_CHARS {
        return Ok(None);
    }
    let kicad = text.line_pitch.is_some();
    let scale = if kicad {
        KICAD_FONT_PIXEL * KICAD_FONT_PPEM * text.height / units
    } else {
        text.height / windows_cell(&face).unwrap_or(span)
    };
    let Some(capital) = face.glyph_index('H') else {
        return Ok(None);
    };
    let mut needed = vec![capital];
    for c in text.content.chars().filter(|&c| c != '\n' && c != '\r') {
        let Some(gid) = face.glyph_index(c) else {
            return Ok(None);
        };
        needed.push(gid);
    }
    let refused = refused_composites(&face, &needed)?;
    if needed.iter().any(|gid| refused.contains(&gid.0)) {
        return Ok(None);
    }
    let mut boxes: HashMap<u16, Option<ttf_parser::Rect>> = HashMap::new();
    let mut ink = |gid: GlyphId| {
        *boxes
            .entry(gid.0)
            .or_insert_with(|| face.glyph_bounding_box(gid))
    };
    let Some(capital) = ink(capital).map(|b| f64::from(b.y_max) * scale) else {
        return Ok(None);
    };
    let mut length = 0.0f64;
    for row in text.content.split('\n') {
        let mut pen = 0.0;
        let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
        for gid in row
            .chars()
            .filter(|&c| c != '\r')
            .filter_map(|c| face.glyph_index(c))
        {
            if let Some(b) = ink(gid) {
                left = left.min(pen + f64::from(b.x_min));
                right = right.max(pen + f64::from(b.x_max));
            }
            let advance = face.glyph_hor_advance(gid).map_or(0.0, f64::from);
            pen += if kicad {
                (advance * KICAD_FONT_PPEM / units * 2.0).round() / 2.0 * units / KICAD_FONT_PPEM
            } else {
                advance
            };
        }
        length = length.max((right - left) * scale * text.stretch());
    }
    let pitch = if text.wrap_width.is_some() && !kicad {
        face.capital_height()
            .map_or(span * 1493.0 / 2384.0, f64::from)
            * scale
            * 1.2
    } else {
        (span + f64::from(face.line_gap().max(0))) * scale
    };
    Ok(
        (positive(capital) && positive(length)).then_some(InkMeasures {
            capital,
            length,
            pitch,
        }),
    )
}

/// The font's Windows cell, `usWinAscent` plus `usWinDescent` in its `OS/2` table, in font units.
/// `None` when the file states no usable cell.
fn windows_cell(face: &Face) -> Option<f64> {
    let os2 = face.tables().os2?;
    // The descender comes negated.
    let cell = f64::from(os2.windows_ascender()) - f64::from(os2.windows_descender());
    positive(cell).then_some(cell)
}

/// The em of the font in multiples of the height Altium gives a text in it. Altium's height is the
/// font's Windows cell, `usWinAscent` plus `usWinDescent` in its `OS/2` table. `None` when the file
/// cannot be read or states no usable cell.
pub fn altium_em_per_height(font: &[u8]) -> Option<f64> {
    let face = Face::parse(font, 0).ok()?;
    let ratio = f64::from(face.units_per_em()) / windows_cell(&face)?;
    (0.25..=4.0).contains(&ratio).then_some(ratio)
}

/// Exact embedded style, or KiCad's synthetic oblique of the matching upright face.
pub fn embedded_face<'a>(fonts: &'a [EmbeddedFont], text: &Text) -> Option<&'a EmbeddedFont> {
    fonts.iter().find(|f| f.serves(&text.font)).or_else(|| {
        let TextFont::TrueType {
            name,
            bold,
            italic: true,
        } = &text.font
        else {
            return None;
        };
        text.line_pitch?;
        fonts
            .iter()
            .find(|f| f.family.eq_ignore_ascii_case(name) && f.bold == *bold && !f.italic)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::Point;

    fn text(content: &str, rotation_deg: f64, mirrored: bool) -> Text {
        Text {
            layer: 0,
            at: Point { x: 10.0, y: 10.0 },
            content: content.into(),
            height: 2.1,
            width: None,
            rotation_deg,
            mirrored,
            anchor: board_model::TextAnchor::default(),
            line_pitch: None,
            wrap_width: None,
            font: TextFont::Stroke {
                width: 0.2,
                font: board_model::StrokeFont::Default,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() < by
    }

    #[test]
    fn the_height_of_an_altium_text_is_the_fonts_windows_cell() {
        // 1000 units per em, `hhea` 800 and -200, and a cell of 900 and 350: a square of 100
        // units in a text 2.1 mm high is 100 x 2.1 / 1250 = 0.168 mm wide, and 0.21 mm without
        // an `OS/2` table.
        let width = |font: &[u8]| {
            let drawn = outline(&text_in_font(), font, 10_000)
                .ok()
                .unwrap()
                .unwrap();
            let xs = drawn
                .areas
                .iter()
                .flat_map(|a| a.exterior().coords().map(|c| c.x));
            let (low, high) = xs.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
            high - low
        };
        let with = font_tables(&[square_glyph()], false, Some((900, 350)));
        assert!(near(width(&with), 0.168, 1e-9));
        assert!(near(width(&font_of(&[square_glyph()])), 0.21, 1e-9));
        assert_eq!(altium_em_per_height(&with), Some(0.8));
        assert_eq!(altium_em_per_height(&font_of(&[square_glyph()])), None);
    }

    #[test]
    fn a_file_without_a_windows_cell_gives_no_ratio() {
        assert_eq!(altium_em_per_height(&[]), None);
        assert_eq!(altium_em_per_height(b"not a font"), None);
    }

    #[test]
    fn curves_follow_a_four_hundredth_of_the_height_but_never_stray_past_the_chord() {
        assert!(near(curve_tolerance(1.2), 0.003, 1e-12));
        assert!(near(curve_tolerance(2.0), 0.005, 1e-12));
        // From 8 mm up the share is past the 0.02 mm chord, which stays the limit.
        assert!(near(curve_tolerance(8.0), CHORD, 1e-12));
        assert!(near(curve_tolerance(500.0), CHORD, 1e-12));
    }

    #[test]
    fn a_quarter_circle_is_flattened_within_the_tolerance() {
        // A quadratic through (1,0), (1,1), (0,1) stands for a quarter of a curve: its midpoint
        // (0.75, 0.75) is the farthest from the chord; the flattened points must all lie within
        // the tolerance of the curve, whose points are ((1-t)^2 + 2(1-t)t, 2(1-t)t + t^2).
        let tolerance = 0.003;
        let mut f = Flatten {
            adaptive: false,
            tolerance,
            scale: 1.0,
            shift_x: 0.0,
            shift_y: 0.0,
            rings: Vec::new(),
            ring: Vec::new(),
            last: Coord { x: 1.0, y: 0.0 },
            points: 0,
            over: false,
        };
        f.quad_to(1.0, 1.0, 0.0, 1.0);
        // Each flattened segment's midpoint lies within the tolerance of the true curve.
        let curve = |t: f64| {
            let u = 1.0 - t;
            Coord {
                x: u * u + 2.0 * u * t,
                y: 2.0 * u * t + t * t,
            }
        };
        let dense: Vec<Coord> = (0..=20_000)
            .map(|i| curve(f64::from(i) / 20_000.0))
            .collect();
        for w in f.ring.windows(2) {
            let m = Coord {
                x: (w[0].x + w[1].x) / 2.0,
                y: (w[0].y + w[1].y) / 2.0,
            };
            let d = dense
                .iter()
                .map(|c| (c.x - m.x).hypot(c.y - m.y))
                .fold(f64::INFINITY, f64::min);
            assert!(d <= tolerance, "{d}");
        }
        assert!(
            f.ring.len() > 8,
            "a coarser tolerance would need fewer points"
        );
    }

    #[test]
    fn truetype_frames_use_font_advances_for_every_anchor() {
        // Our synthetic font advances 500 units with a 1000-unit span. At height 2,
        // "AA BB" is 5 mm; each two-character word is 2 mm.
        let font = font_of(&[square_glyph()]);
        for horizontal in [
            HorizontalAnchor::Left,
            HorizontalAnchor::Center,
            HorizontalAnchor::Right,
        ] {
            for vertical in [
                VerticalAnchor::Top,
                VerticalAnchor::Center,
                VerticalAnchor::Bottom,
            ] {
                for (width, content, expected) in [
                    (5.0, "AA BB", "AA BB"),
                    (4.99, "AA BB", "AA\nBB"),
                    (1.0, "AAAAAA", "AAAAAA"),
                    (4.99, "AA BB\r\n\nAA", "AA\nBB\r\n\nAA"),
                ] {
                    let mut t = text_in_font();
                    t.height = 2.0;
                    t.content = content.into();
                    t.anchor = board_model::TextAnchor {
                        horizontal,
                        vertical,
                    };
                    t.wrap_width = Some(width);
                    let actual = outline(&t, &font, 10_000).ok().unwrap().unwrap();
                    t.wrap_width = Some(100.0);
                    t.content = expected.into();
                    let expected = outline(&t, &font, 10_000).ok().unwrap().unwrap();
                    assert_eq!(
                        actual.areas, expected.areas,
                        "{horizontal:?} {vertical:?} {width}"
                    );
                    assert_eq!(actual.cut, 0);
                }
            }
        }
    }

    fn be(out: &mut Vec<u8>, v: u32, bytes: usize) {
        out.extend_from_slice(v.to_be_bytes().get(4 - bytes..).unwrap());
    }

    /// A 100 x 100 square as a simple glyph.
    fn square_glyph() -> Vec<u8> {
        let mut g = Vec::new();
        for v in [1u32, 0, 0, 100, 100] {
            be(&mut g, v, 2); // contours, then the box
        }
        be(&mut g, 3, 2); // last point of the one contour
        be(&mut g, 0, 2); // no instructions
        g.extend_from_slice(&[1, 1, 1, 1]); // on-curve, 16-bit deltas
        for dx in [0i32, 100, 0, -100] {
            g.extend_from_slice(&(dx as i16).to_be_bytes());
        }
        for dy in [0i32, 0, 100, 0] {
            g.extend_from_slice(&(dy as i16).to_be_bytes());
        }
        g
    }

    /// A composite glyph made of `parts` uses of glyph `child`.
    fn composite_glyph(child: u16, parts: usize) -> Vec<u8> {
        let mut g = Vec::new();
        be(&mut g, 0xffff, 2);
        g.extend_from_slice(&[0; 8]);
        for i in 0..parts {
            let more = if i + 1 < parts { 0x20 } else { 0 };
            be(&mut g, 0x02 | more, 2);
            be(&mut g, u32::from(child), 2);
            g.extend_from_slice(&[0, 0]);
        }
        g
    }

    /// A font by hand: glyph 0 (which every character maps to, as there is no `cmap`) is the
    /// first of `glyphs`.
    fn font_of(glyphs: &[Vec<u8>]) -> Vec<u8> {
        font_with(glyphs, false)
    }

    /// [`font_of`] with a short `loca` (offsets halved, 16 bits) when `short`.
    fn font_with(glyphs: &[Vec<u8>], short: bool) -> Vec<u8> {
        font_tables(glyphs, short, None)
    }

    /// [`font_with`] with an `OS/2` table that states this Windows ascent and descent.
    fn font_tables(glyphs: &[Vec<u8>], short: bool, cell: Option<(u16, u16)>) -> Vec<u8> {
        let n = glyphs.len() as u32;
        let (mut glyf, mut loca) = (Vec::new(), Vec::new());
        let offset = |loca: &mut Vec<u8>, at: usize| {
            if short {
                be(loca, (at / 2) as u32, 2);
            } else {
                be(loca, at as u32, 4);
            }
        };
        for g in glyphs {
            offset(&mut loca, glyf.len());
            glyf.extend_from_slice(g);
            while !glyf.len().is_multiple_of(4) {
                glyf.push(0);
            }
        }
        offset(&mut loca, glyf.len());
        let mut head = vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        be(&mut head, 0x5f0f3cf5, 4);
        be(&mut head, 0, 2);
        be(&mut head, 1000, 2); // units per em
        head.extend_from_slice(&[0; 16]);
        head.extend_from_slice(&[0; 8]);
        head.extend_from_slice(&[0; 6]); // mac style .. direction hint
        be(&mut head, u32::from(!short), 2); // 1: long loca
        be(&mut head, 0, 2);
        let mut hhea = vec![0, 1, 0, 0];
        for v in [800u32, 0xff38, 0, 1000] {
            be(&mut hhea, v, 2); // ascender 800, descender -200
        }
        hhea.extend_from_slice(&[0; 22]);
        be(&mut hhea, n, 2);
        let mut maxp = vec![0, 1, 0, 0];
        be(&mut maxp, n, 2);
        let mut hmtx = Vec::new();
        for _ in 0..n {
            be(&mut hmtx, 500, 2);
            be(&mut hmtx, 0, 2);
        }
        let mut tables = vec![
            (b"glyf", glyf),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
            (b"loca", loca),
            (b"maxp", maxp),
        ];
        if let Some((ascent, descent)) = cell {
            // Version 0, 78 bytes; the two numbers are its last four.
            let mut os2 = vec![0; 74];
            be(&mut os2, u32::from(ascent), 2);
            be(&mut os2, u32::from(descent), 2);
            tables.insert(0, (b"OS/2", os2));
        }
        let mut file = vec![0, 1, 0, 0];
        be(&mut file, tables.len() as u32, 2);
        file.extend_from_slice(&[0; 6]);
        let mut at = 12 + 16 * tables.len();
        for (tag, data) in &tables {
            file.extend_from_slice(*tag);
            be(&mut file, 0, 4);
            be(&mut file, at as u32, 4);
            be(&mut file, data.len() as u32, 4);
            at += data.len().div_ceil(4) * 4;
        }
        for (_, data) in &tables {
            file.extend_from_slice(data);
            while !file.len().is_multiple_of(4) {
                file.push(0);
            }
        }
        file
    }

    /// Glyph 0 uses glyph 1 twice, glyph 1 glyph 2 twice, and so on down to a square.
    fn chain_font(levels: usize) -> Vec<u8> {
        let mut glyphs: Vec<Vec<u8>> = (0..levels)
            .map(|i| composite_glyph(u16::try_from(i + 1).unwrap(), 2))
            .collect();
        glyphs.push(square_glyph());
        font_of(&glyphs)
    }

    fn text_in_font() -> Text {
        let mut t = text("A", 0.0, false);
        t.font = TextFont::TrueType {
            name: "Test".into(),
            bold: false,
            italic: false,
        };
        t
    }

    #[test]
    fn true_type_wrapping_uses_font_advances() {
        let font = font_of(&[square_glyph()]);
        let mut boxed = text_in_font();
        boxed.content = "AA AA AA".into();
        // Each advance is 500 units at 2.1 mm per 1000 units; two words
        // plus the intervening space occupy 5.25 mm.
        boxed.wrap_width = Some(5.3);
        // Frame text has its own line pitch, so the explicit breaks sit in a frame
        // too wide to wrap: only the break points differ between the two.
        let mut explicit = boxed.clone();
        explicit.wrap_width = Some(1000.0);
        explicit.content = "AA AA\nAA".into();
        let a = outline(&boxed, &font, 10_000).ok().unwrap().unwrap();
        let b = outline(&explicit, &font, 10_000).ok().unwrap().unwrap();
        assert_eq!(a.areas, b.areas);
    }

    #[test]
    fn a_hand_made_font_draws_a_square() {
        let o = outline(&text_in_font(), &font_of(&[square_glyph()]), 1_000)
            .ok()
            .unwrap()
            .unwrap();
        // 100 units of 1000 per em, with a text height of 2.1 over the 1000 unit span.
        assert_eq!((o.areas.len(), o.failed, o.missing), (1, 0, 1));
        let w = o.areas[0]
            .exterior()
            .0
            .iter()
            .map(|c| c.x)
            .fold(0.0, f64::max);
        assert!(close(w - 10.0, 0.21), "{w}");
    }

    #[test]
    fn a_width_apart_from_the_height_stretches_the_letters_along_the_line() {
        let font = font_of(&[square_glyph()]);
        let size = |width: Option<f64>| {
            let mut t = text_in_font();
            t.width = width;
            let o = outline(&t, &font, 1_000).ok().unwrap().unwrap();
            let points = &o.areas[0].exterior().0;
            let max = |v: fn(&Coord) -> f64| points.iter().map(v).fold(f64::MIN, f64::max);
            (max(|c| c.x) - 10.0, max(|c| c.y) - 10.0)
        };
        // The square is 0.21 mm each way in a text 2.1 mm high.
        let (square, narrow, wide) = (size(None), size(Some(1.05)), size(Some(4.2)));
        assert!(close(narrow.0, 0.105) && close(wide.0, 0.42), "{narrow:?}");
        assert!(close(narrow.1, square.1) && close(wide.1, square.1));
        // A width that is no size leaves the letters as they are.
        assert_eq!(size(Some(0.0)), square);
        assert_eq!(size(Some(f64::NAN)), square);
    }

    #[test]
    fn a_shallow_composite_is_drawn() {
        // Four levels of two parts: 16 squares, 4 deep.
        let o = outline(&text_in_font(), &chain_font(4), 1_000)
            .ok()
            .unwrap()
            .unwrap();
        assert_eq!((o.areas.len(), o.failed), (1, 0));
    }

    #[test]
    fn composites_too_wide_or_too_deep_are_refused_before_they_are_outlined() {
        // Seven levels of two parts: 128 squares, over the 64 allowed.
        let wide = outline(&text_in_font(), &chain_font(7), 1_000);
        let wide = wide.ok().unwrap().unwrap();
        assert_eq!((wide.areas.len(), wide.failed), (0, 1));
        // 31 levels of two parts would take 2^31 steps if outlined; it returns at once.
        let deep = outline(&text_in_font(), &chain_font(31), 1_000);
        let deep = deep.ok().unwrap().unwrap();
        assert_eq!((deep.areas.len(), deep.failed), (0, 1));
        // A refused glyph still costs a point.
        assert_eq!(deep.points, 1);
    }

    #[test]
    fn a_composite_that_uses_itself_is_refused() {
        let glyphs = [composite_glyph(0, 1), square_glyph()];
        let o = outline(&text_in_font(), &font_of(&glyphs), 1_000)
            .ok()
            .unwrap()
            .unwrap();
        assert_eq!((o.areas.len(), o.failed), (0, 1));
    }

    #[test]
    fn a_glyph_table_without_a_location_table_is_unusable() {
        let mut font = font_of(&[square_glyph()]);
        // Rename the `loca` table's tag.
        let at = font.windows(4).position(|w| w == b"loca").unwrap();
        font[at..at + 4].copy_from_slice(b"lopa");
        assert!(outline(&text_in_font(), &font, 1_000).is_err());
    }

    fn ring(points: &[(f64, f64)]) -> Vec<Coord> {
        points.iter().map(|&(x, y)| Coord { x, y }).collect()
    }

    #[test]
    fn two_separate_rings_of_opposite_winding_are_both_filled() {
        let ccw = ring(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        let cw = ring(&[(5.0, 0.0), (5.0, 1.0), (6.0, 1.0), (6.0, 0.0)]);
        let areas = glyph_areas(&[ccw, cw], &|c| c).unwrap();
        assert_eq!(areas.len(), 2, "{areas:?}");
        assert!(areas.iter().all(|a| a.interiors().is_empty()));
    }

    #[test]
    fn a_ring_of_opposite_winding_inside_another_is_a_hole() {
        let outer = ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        let inner = ring(&[(1.0, 1.0), (1.0, 3.0), (3.0, 3.0), (3.0, 1.0)]);
        let areas = glyph_areas(&[outer.clone(), inner], &|c| c).unwrap();
        assert_eq!((areas.len(), areas[0].interiors().len()), (1, 1));
        // The same winding inside is no hole.
        let same = ring(&[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)]);
        let areas = glyph_areas(&[outer, same], &|c| c).unwrap();
        assert_eq!((areas.len(), areas[0].interiors().len()), (1, 0));
    }

    #[test]
    fn a_glyph_with_too_many_points_is_not_united() {
        let big: Vec<Coord> = (0..=MAX_UNION_POINTS)
            .map(|i| Coord {
                x: i as f64,
                y: (i % 7) as f64,
            })
            .collect();
        assert!(glyph_areas(&[big], &|c| c).is_none());
    }

    #[test]
    fn a_glyph_that_crosses_itself_everywhere_is_not_united() {
        // A star of `count` points, each edge across nearly half of the others.
        let star = |count: usize| -> Vec<Coord> {
            (0..count)
                .map(|i| {
                    let place = i * (count / 2) % count;
                    let turn = std::f64::consts::TAU * place as f64 / count as f64;
                    Coord {
                        x: turn.cos(),
                        y: turn.sin(),
                    }
                })
                .collect()
        };
        // An edge of a star of 2n + 1 points crosses 2n - 2 others.
        assert!(!crosses_more_than(&[star(5)], 5));
        assert!(crosses_more_than(&[star(5)], 4));
        assert!(glyph_areas(&[star(5)], &|c| c).is_some());
        assert!(glyph_areas(&[star(301)], &|c| c).is_none());
        // Two overlapping parts, as some letters are drawn, stay one area.
        let bar = |x: f64, y: f64| ring(&[(-x, -y), (x, -y), (x, y), (-x, y)]);
        let plus = glyph_areas(&[bar(3.0, 1.0), bar(1.0, 3.0)], &|c| c).unwrap();
        assert_eq!(plus.len(), 1);
    }

    /// A composite glyph from records of (flags, part, bytes after the part number).
    fn records_glyph(records: &[(u16, u16, usize)]) -> Vec<u8> {
        let mut g = Vec::new();
        be(&mut g, 0xffff, 2);
        g.extend_from_slice(&[0; 8]);
        for (i, &(flags, part, tail)) in records.iter().enumerate() {
            let more = if i + 1 < records.len() { 0x20 } else { 0 };
            be(&mut g, u32::from(flags | more), 2);
            be(&mut g, u32::from(part), 2);
            g.extend(std::iter::repeat_n(0u8, tail));
        }
        g
    }

    fn draws_one_square(font: &[u8]) -> bool {
        let o = outline(&text_in_font(), font, 1_000).ok().unwrap().unwrap();
        (o.areas.len(), o.failed) == (1, 0)
    }

    fn refuses(font: &[u8]) -> bool {
        let o = outline(&text_in_font(), font, 1_000).ok().unwrap().unwrap();
        (o.areas.len(), o.failed) == (0, 1)
    }

    fn measure(font: &[u8], gid: u16) -> Option<(u32, u64)> {
        let face = Face::parse(font, 0).ok().unwrap();
        let mut table = Composites::new(&face).ok().unwrap().unwrap();
        table.visit(gid, 0).ok()
    }

    #[test]
    fn short_location_tables_are_read() {
        let mut glyphs: Vec<Vec<u8>> = (0..4)
            .map(|i| composite_glyph(u16::try_from(i + 1).unwrap(), 2))
            .collect();
        glyphs.push(square_glyph());
        let font = font_with(&glyphs, true);
        assert!(draws_one_square(&font));
        assert_eq!(measure(&font, 0), Some((4, 16)));
    }

    #[test]
    fn every_kind_of_component_record_is_skipped_by_its_own_length() {
        // (flags, bytes after the part number): 2-byte arguments; 4-byte (words); a scale;
        // an x and y scale; a two by two. The second record, found only if the first is
        // skipped by exactly its length, uses glyph 1; a misread one would read zero flags
        // and part 0, the glyph itself.
        for (flags, tail) in [
            (0x0002u16, 2usize),
            (0x0003, 4),
            (0x000a, 4),
            (0x0042, 6),
            (0x0082, 10),
        ] {
            let glyphs = [
                records_glyph(&[(flags, 1, tail), (0x0002, 1, 2)]),
                square_glyph(),
            ];
            let font = font_of(&glyphs);
            assert!(draws_one_square(&font), "flags {flags:#06x}");
            assert_eq!(measure(&font, 0), Some((1, 2)), "flags {flags:#06x}");
        }
    }

    #[test]
    fn a_part_used_twice_through_two_paths_is_counted_each_time() {
        // 0 uses 1 and 2; both use 3, a square: a diamond of two parts, two levels deep.
        let glyphs = [
            records_glyph(&[(0x0002, 1, 2), (0x0002, 2, 2)]),
            records_glyph(&[(0x0002, 3, 2)]),
            records_glyph(&[(0x0002, 3, 2)]),
            square_glyph(),
        ];
        let font = font_of(&glyphs);
        assert_eq!(measure(&font, 0), Some((2, 2)));
        assert!(draws_one_square(&font));
    }

    #[test]
    fn a_part_that_does_not_exist_is_refused() {
        let font = font_of(&[records_glyph(&[(0x0002, 99, 2)]), square_glyph()]);
        assert!(refuses(&font));
        // A record cut short by the end of the glyph.
        let mut cut = records_glyph(&[(0x0002, 1, 2)]);
        cut.truncate(cut.len() - 3);
        assert!(refuses(&font_of(&[cut, square_glyph()])));
    }

    #[test]
    fn nine_levels_of_composites_are_too_deep_and_eight_are_not() {
        let chain = |levels: usize| {
            let mut glyphs: Vec<Vec<u8>> = (0..levels)
                .map(|i| composite_glyph(u16::try_from(i + 1).unwrap(), 1))
                .collect();
            glyphs.push(square_glyph());
            font_of(&glyphs)
        };
        assert!(draws_one_square(&chain(8)));
        assert_eq!(measure(&chain(8), 0), Some((8, 1)));
        assert!(refuses(&chain(9)));
        assert_eq!(measure(&chain(9), 0), None);
    }
}
