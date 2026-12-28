//! Standard bodies: realistic exact solids for the common packages, for parts that have no
//! usable 3D model (`read --bodies file|standard`; `--bodies none` gives no bodies at all).
//!
//! A package is recognized from its pads first (how many, how they sit, their pitch and the
//! distance between the rows) and the footprint's name second: the name only breaks a tie
//! (`QFN` or `QFP`, which family a two-pad part is) or refuses a part whose pads look like a
//! chip but that is something else (a diode, a tantalum). Nothing is read from a vendor's CAD
//! file: each package below gives, in its doc comment, the public standard and the nominal
//! numbers its solid is drawn from. A body is written as exact solids (`board_step::solids`):
//! boxes, and one prism for each gull-wing lead, so nothing is a mesh.
//!
//! Feet and terminations stand on z = 0, the board face, so they overlap the copper (0.035 mm)
//! and the mask (0.020 mm) overlays by their thickness: the standard outlines give no
//! standoff for them, and that overlap is a nominal.
//!
//! A part in the manifest has one color, so a package gives two models: the body, and the
//! leads or terminations (tin gray; gold for pins), which `package` writes as a second part
//! named "<designator> leads" beside the first.

pub(crate) mod chip_led;
mod families;
mod jst;
pub(crate) mod moving;
pub use moving::Motion;
mod tall;

pub(crate) use families::Bare;

/// The box (x0, y0, x1, y1) that the solids of a standard body cover on the board.
pub(crate) fn seen_from_above(solids: &[Solid]) -> (f64, f64, f64, f64) {
    families::footprint(solids)
}

use std::collections::{BTreeMap, BTreeSet};

use board_model::{Board, Contour, CopperItem, Placement, Point, Segment, Side};
use board_step::{Axis, Solid};

/// Which bodies `read` writes for the parts of a board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bodies {
    /// The board's own models; a part with none at all (no embedded model, no linked model
    /// found, no extruded body) gets a standard body when its package is recognized.
    File,
    /// As `File`, and a plain extruded body of a recognized package is replaced by the standard
    /// body too (the default). An embedded or linked STEP model is always kept.
    #[default]
    Standard,
    /// No bodies at all: the parts are placed on the board but get no embedded or linked model,
    /// no extruded body and no standard body, and no missing-model notes, as for a part whose
    /// models are all hidden. Linked models are not looked for or downloaded.
    None,
}

impl Bodies {
    /// Accepted command-line values and their policies.
    pub const OPTIONS: &'static [(&'static str, Self)] = &[
        ("standard", Self::Standard),
        ("file", Self::File),
        ("none", Self::None),
    ];

    /// Parses an advertised command-line value.
    pub fn parse(value: &str) -> Option<Self> {
        Self::OPTIONS
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, policy)| *policy)
    }

    /// The advertised command-line name of this policy.
    pub fn name(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|(_, policy)| *policy == self)
            .map(|(name, _)| *name)
            .unwrap_or_default()
    }
}

/// How a body or its leads look: a color and how rough the surface is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: &'static str,
    pub roughness: f64,
}

/// A piece of a package that is neither its body nor its leads.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    /// What it is, in one or two words: it names the part "<designator> <name>".
    pub name: &'static str,
    pub solids: Vec<Solid>,
    pub look: Look,
    /// Motion in the component frame; absent on fixed pieces.
    pub motion: Option<Motion>,
}

/// The body of a recognized package, in the part's own frame (z up from the board face).
#[derive(Clone, Debug, PartialEq)]
pub struct Standard {
    /// What it was recognized as, such as "0603 chip resistor" or "SOIC-8".
    pub package: String,
    pub body: Vec<Solid>,
    pub body_look: Look,
    /// Leads, terminations or pins: a second model, since a part has one color.
    pub leads: Vec<Solid>,
    pub leads_look: Look,
    /// Further pieces of another color, such as the metal can over a capacitor's plastic base.
    pub extras: Vec<Extra>,
    /// Things left out or assumed, for an Info note on the parts.
    pub notes: Vec<String>,
}

impl Standard {
    /// How high the body stands: the top of its highest solid above the board face, in mm. The
    /// pieces of another color count too.
    pub fn height(&self) -> f64 {
        let extras = self.extras.iter().flat_map(|e| &e.solids);
        self.body
            .iter()
            .chain(extras)
            .map(|s| match s.axis {
                Axis::Z => s.from.max(s.to),
                _ => sideways_top(s),
            })
            .fold(0.0, f64::max)
    }

    /// The same package with its body `height` mm high (a part's [`Placement::height`]): every
    /// body solid that reaches the body's top ends at `height` instead, so the outline seen from
    /// above and the underside stay as they are. The leads stay too, except that an upright
    /// lead (a chip's termination, a pin) taller than `height` is cut to it; a height below a
    /// bent lead's top (a gull wing) is refused, as is one at or below the underside of a body
    /// solid or an upright lead. An error says why it cannot be.
    pub fn with_height(&self, height: f64) -> Result<Standard, String> {
        if !height.is_finite() || height <= 0.0 {
            return Err(format!("{height} mm is not a height"));
        }
        if !self.extras.is_empty() {
            return Err("the body is made of several pieces".into());
        }
        if self.body.is_empty() || self.body.iter().any(|s| s.axis != Axis::Z) {
            return Err("the body is not drawn upward from the board".into());
        }
        let top = self.height();
        let mut body = self.body.clone();
        for s in &mut body {
            let (low, high) = (s.from.min(s.to), s.from.max(s.to));
            if (high - top).abs() > 1e-9 {
                continue;
            }
            if height <= low + 1e-6 {
                return Err(format!(
                    "{height:.3} mm is not above the body's underside at {low:.3} mm"
                ));
            }
            (s.from, s.to) = (low, height);
        }
        let mut leads = self.leads.clone();
        for s in &mut leads {
            if s.axis == Axis::Z {
                let (low, high) = (s.from.min(s.to), s.from.max(s.to));
                if high <= height {
                    continue;
                }
                if height <= low + 1e-6 {
                    return Err(format!(
                        "{height:.3} mm is not above a lead's underside at {low:.3} mm"
                    ));
                }
                (s.from, s.to) = (low, height);
            } else {
                let top = sideways_top(s);
                if top > height + 1e-6 {
                    return Err(format!(
                        "{height:.3} mm is below the top of the leads at {top:.3} mm"
                    ));
                }
            }
        }
        Ok(Standard {
            body,
            leads,
            ..self.clone()
        })
    }
}

/// The top of a solid drawn along X or Y: its outline's highest z (the outline is sketched in
/// (y, z) along X and in (z, x) along Y).
fn sideways_top(s: &Solid) -> f64 {
    let z = |p: &Point| match s.axis {
        Axis::Y => p.x,
        _ => p.y,
    };
    s.outline
        .segments
        .iter()
        .map(|seg| match seg {
            Segment::Line { from, to } => z(from).max(z(to)),
            // An arc reaches at most its center's height plus its radius.
            Segment::Arc { center, radius, .. } => z(center) + radius.abs(),
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// A pad in the part's own frame, as the recognizers see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StdPad {
    pub x: f64,
    pub y: f64,
    /// Its extent along x and along y.
    pub w: f64,
    pub h: f64,
    /// Has a drill.
    pub through: bool,
    /// The drill's diameter, 0 for a pad with none.
    pub drill: f64,
}

const TIN: Look = Look {
    color: "#c8c8cc",
    roughness: 0.35,
};
const GOLD: Look = Look {
    color: "#d6bd78",
    roughness: 0.45,
};
const MOLD: Look = Look {
    color: "#26262a",
    roughness: 0.6,
};

// ---------------------------------------------------------------------------------------------
// Pads of a part
// ---------------------------------------------------------------------------------------------

/// The most pads a part may have to be looked at: more than any package here (the biggest, a
/// 100-pin QFP, has 100; a QFN with its ground pad a few more).
const MAX_PADS: usize = 512;

/// Finds each part's pads on the board, by the designator they are owned by.
pub struct Recognizer<'a> {
    /// The board is a tscircuit board: only its renderer's generic bodies are used.
    board: &'a Board,
    tscircuit: bool,
    kicad: bool,
    legacy_buttons: bool,
    pads: BTreeMap<&'a str, Vec<&'a CopperItem>>,
    /// Designators that more than one part has: their pads cannot be told apart.
    shared: BTreeSet<&'a str>,
}

impl<'a> Recognizer<'a> {
    pub fn new(board: &'a Board) -> Self {
        let mut pads: BTreeMap<&str, Vec<&CopperItem>> = BTreeMap::new();
        for item in &board.copper {
            let owner = match item {
                CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => owner,
                _ => continue,
            };
            if let Some(owner) = owner.as_deref() {
                pads.entry(owner).or_default().push(item);
            }
        }
        let mut seen = BTreeSet::new();
        let mut shared = BTreeSet::new();
        for p in &board.components {
            let d = p.designator.as_str();
            if !seen.insert(d) {
                shared.insert(d);
            }
        }
        Self {
            board,
            pads,
            shared,
            tscircuit: false,
            kicad: false,
            legacy_buttons: false,
        }
    }

    /// A conservative footprint box in the component frame, without package assumptions.
    pub(crate) fn footprint_box(&self, part: &Placement) -> Option<Solid> {
        use board_model::{Graphic, LayerKind, LayerPurpose};
        // tscircuit parts take only its supported generic bodies, never ones inferred from pads.
        if self.tscircuit || self.shared.contains(part.designator.as_str()) {
            return None;
        }
        let (sin, cos) = part.rotation_deg.to_radians().sin_cos();
        let flip = if part.side == Side::Bottom { -1.0 } else { 1.0 };
        let local = |p: Point| Point {
            x: (p.x - part.at.x) * cos + (p.y - part.at.y) * sin,
            y: flip * (-(p.x - part.at.x) * sin + (p.y - part.at.y) * cos),
        };
        let mut lo = Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut hi = Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        let mut valid = true;
        let mut take = |p: Point| {
            valid &= p.x.is_finite() && p.y.is_finite();
            lo.x = lo.x.min(p.x);
            lo.y = lo.y.min(p.y);
            hi.x = hi.x.max(p.x);
            hi.y = hi.y.max(p.y);
        };
        let take_segment = |segment: Segment, take: &mut dyn FnMut(Point)| match segment {
            Segment::Line { from, to } => {
                take(local(from));
                take(local(to));
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let sweep = if clockwise {
                    start_deg - end_deg
                } else {
                    end_deg - start_deg
                }
                .rem_euclid(360.0);
                for angle in [
                    start_deg,
                    end_deg,
                    part.rotation_deg,
                    part.rotation_deg + 90.0,
                    part.rotation_deg + 180.0,
                    part.rotation_deg + 270.0,
                ] {
                    if angle == start_deg
                        || angle == end_deg
                        || sweep == 0.0
                        || (if clockwise {
                            start_deg - angle
                        } else {
                            angle - start_deg
                        })
                        .rem_euclid(360.0)
                            <= sweep
                    {
                        let (s, c) = angle.to_radians().sin_cos();
                        take(local(Point {
                            x: center.x + radius * c,
                            y: center.y + radius * s,
                        }));
                    }
                }
            }
        };
        let mut through = false;
        if let Some(pads) = self.pads.get(part.designator.as_str()) {
            for item in pads {
                if let CopperItem::PolygonPad { shapes, hole, .. } = item {
                    through |= hole.is_some();
                    for contour in shapes {
                        for segment in &contour.segments {
                            take_segment(segment.clone(), &mut take);
                        }
                    }
                    continue;
                }
                let pad = in_part_frame_exact(item, part);
                through |= pad.through;
                take(Point {
                    x: pad.x - pad.w / 2.0,
                    y: pad.y - pad.h / 2.0,
                });
                take(Point {
                    x: pad.x + pad.w / 2.0,
                    y: pad.y + pad.h / 2.0,
                });
            }
        }
        let owned = |g: &&Graphic| match g {
            Graphic::Line { owner, .. }
            | Graphic::Arc { owner, .. }
            | Graphic::Path { owner, .. }
            | Graphic::Area { owner, .. } => owner.as_deref() == Some(part.designator.as_str()),
        };
        let layer_index = |g: &Graphic| match g {
            Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. } => *layer,
        };
        let courtyard = self.board.graphics.iter().filter(owned).any(|g| {
            self.board
                .layers
                .get(layer_index(g))
                .is_some_and(|l| l.purpose == Some(LayerPurpose::Courtyard))
        });
        for g in self.board.graphics.iter().filter(owned) {
            let Some(layer) = self.board.layers.get(layer_index(g)) else {
                continue;
            };
            let include = if courtyard {
                layer.purpose == Some(LayerPurpose::Courtyard)
            } else {
                layer.kind == LayerKind::Silkscreen
                    || matches!(
                        layer.purpose,
                        Some(LayerPurpose::Assembly | LayerPurpose::ComponentOutline)
                    )
            };
            if !include {
                continue;
            }
            let segments = match g {
                Graphic::Line { from, to, .. } => vec![Segment::Line {
                    from: *from,
                    to: *to,
                }],
                Graphic::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    ..
                } => vec![Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }],
                Graphic::Path { contour, .. } | Graphic::Area { contour, .. } => {
                    contour.segments.clone()
                }
            };
            for segment in segments {
                take_segment(segment, &mut take);
            }
        }

        if !valid || hi.x <= lo.x || hi.y <= lo.y {
            return None;
        }
        Some(boxed(
            (lo.x, hi.x),
            (lo.y, hi.y),
            (0.0, if through { 3.0 } else { 1.0 }),
        ))
    }

    /// Sets whether the board is a tscircuit board, whose parts use its supported generic
    /// bodies (see [`Recognizer::generic`]) instead of bodies inferred from pads.
    pub fn with_tscircuit(mut self, enabled: bool) -> Self {
        self.tscircuit = enabled;
        self
    }

    /// Enables vendor bodies for KiCad names; other format output stays unchanged.
    pub fn with_kicad(mut self, enabled: bool) -> Self {
        self.kicad = enabled;
        self
    }

    /// Keeps historical Altium button geometry and names for package byte compatibility.
    pub fn with_legacy_buttons(mut self, enabled: bool) -> Self {
        self.legacy_buttons = enabled;
        self
    }

    /// Explains a refused JST body instead of silently dropping its geometry.
    pub fn rejection_note(&self, part: &Placement) -> Option<String> {
        if !self.kicad || !part.footprint.to_ascii_lowercase().contains("jst_") {
            return None;
        }
        if self.recognize(part).is_some() {
            return None;
        }
        Some(format!(
            "{}: JST standard body refused: unsupported name or pad count, through-hole pitch/origin mismatch (0.02 mm tolerance), or ambiguous ownership",
            part.designator
        ))
    }

    /// The generic body tscircuit draws for a part's footprint string and kind, on a tscircuit
    /// board.
    #[cfg(feature = "tscircuit")]
    pub fn generic(&self, part: &Placement) -> Option<crate::tsc_bodies::Body> {
        if !self.tscircuit {
            return None;
        }
        crate::tsc_bodies::body_for(&part.footprint, &part.source_kind)
    }

    /// Why a part gets no body and no box, `None` when it gets one.
    pub(crate) fn bare(&self, part: &Placement) -> Option<Bare> {
        // On a board whose pads name no part, a part without a pad says nothing.
        if self.tscircuit || self.pads.is_empty() {
            return None;
        }
        // Parts that share a designator share their pads too, so only the name can say it.
        if self.shared.contains(part.designator.as_str()) {
            let named = families::is_named_bare(&families::Part::new(part, &[], None));
            return named.then_some(Bare::Named);
        }
        families::bare(&families::Part::new(part, &self.pads_of(part), None))
    }

    /// The pads of a part in its own frame. Copper of one pad on several layers is one pad (the
    /// same place to 0.01 mm).
    fn pads_of(&self, part: &Placement) -> Vec<StdPad> {
        let mut seen: BTreeSet<(i64, i64)> = BTreeSet::new();
        let items = self.pads.get(part.designator.as_str());
        items
            .into_iter()
            .flatten()
            .map(|item| in_part_frame(item, part))
            .filter(|pad| {
                seen.insert((
                    (pad.x * 100.0).round() as i64,
                    (pad.y * 100.0).round() as i64,
                ))
            })
            .collect()
    }

    /// The standard body of a part that the file has no body for, when its pads or its name are
    /// a package we know.
    pub fn recognize(&self, part: &Placement) -> Option<Standard> {
        self.recognize_with(part, true)
    }

    /// The standard body that replaces a part's plain extruded body, when its pads are a package
    /// we know. The families, which give typical bodies, are not among these: where this finds
    /// none, the package writer weighs a family's body against the file's.
    pub fn recognize_over_body(&self, part: &Placement) -> Option<Standard> {
        self.recognize_with(part, false)
    }

    fn recognize_with(&self, part: &Placement, families: bool) -> Option<Standard> {
        // The tscircuit viewer does not infer bodies from pad spacing. Its supported
        // footprint bodies are handled by generic(); guessing here adds invisible parts.
        if self.tscircuit {
            return None;
        }
        let designator = part.designator.as_str();
        if designator.trim().is_empty() || self.shared.contains(designator) {
            return None;
        }
        // No package here has this many pads; a part with more is not one.
        let count = self.pads.get(designator).map_or(0, Vec::len);
        if count > MAX_PADS {
            return None;
        }
        let pads = self.pads_of(part);
        let family = || {
            if !families {
                return None;
            }
            let drawn = self.footprint_box(part).and_then(|b| extent(&b.outline));
            let candidate = families::Part::new(part, &pads, drawn);
            let one = families::pin_one(self, part, true);
            families::shrouded_smd(&candidate, &part.comment, one)
                .or_else(|| {
                    families::recognize(
                        &candidate,
                        families::pin_one(self, part, candidate.polarized_can()),
                    )
                })
                .or_else(|| families::from_value(&candidate, &part.comment))
        };
        if part.footprint.to_ascii_lowercase().contains("jst") {
            // A name that says exactly which header it is gives its exact body.
            if let Some(header) = jst::Header::parse(&part.footprint).filter(|_| self.kicad) {
                header.check(&pads).ok()?;
                return Some(header.body());
            }
            return family();
        }
        // Controls use the conservative family/block comparison, even when their pad grid
        // also resembles an older chip or header package.
        if let Some(found) = families::switches(&families::Part::new(part, &pads, None)) {
            return families.then_some(found);
        }
        let found = recognize(&part.designator, &part.footprint, &pads).or_else(family)?;
        Some(if self.legacy_buttons {
            found
        } else {
            moving::buttons(found, &pads)
        })
    }
}

/// A pad's center and extents in the part's frame: the board point less the part's place, turned
/// back by its rotation, and for a bottom-side part (flipped about its X axis) with y negated.
fn in_part_frame(item: &CopperItem, part: &Placement) -> StdPad {
    let pad = in_part_frame_exact(item, part);
    // Pads read as 1e-6 mm numbers, so equal packages give equal solids and share a model.
    let round = |v: f64| (v * 1e6).round() / 1e6;
    StdPad {
        x: round(pad.x),
        y: round(pad.y),
        w: round(pad.w),
        h: round(pad.h),
        ..pad
    }
}

fn in_part_frame_exact(item: &CopperItem, part: &Placement) -> StdPad {
    let (sin, cos) = part.rotation_deg.to_radians().sin_cos();
    let flip = if part.side == Side::Bottom { -1.0 } else { 1.0 };
    let frame = |p: Point| {
        let (dx, dy) = (p.x - part.at.x, p.y - part.at.y);
        (dx * cos + dy * sin, flip * (-dx * sin + dy * cos))
    };
    match item {
        CopperItem::Pad {
            at,
            size_x,
            size_y,
            rotation_deg,
            hole,
            ..
        } => {
            let (x, y) = frame(*at);
            let (s, c) = (rotation_deg - part.rotation_deg).to_radians().sin_cos();
            StdPad {
                x,
                y,
                w: (size_x * c).abs() + (size_y * s).abs(),
                h: (size_x * s).abs() + (size_y * c).abs(),
                through: hole.is_some(),
                drill: hole.map_or(0.0, |h| h.width()),
            }
        }
        CopperItem::PolygonPad {
            at, shapes, hole, ..
        } => {
            let (x, y) = frame(*at);
            let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
            let mut take = |p: Point| {
                let (px, py) = frame(p);
                lo = (lo.0.min(px), lo.1.min(py));
                hi = (hi.0.max(px), hi.1.max(py));
            };
            for contour in shapes {
                for segment in &contour.segments {
                    match segment {
                        Segment::Line { from, to } => {
                            take(*from);
                            take(*to);
                        }
                        Segment::Arc { center, radius, .. } => {
                            take(Point {
                                x: center.x - radius,
                                y: center.y - radius,
                            });
                            take(Point {
                                x: center.x + radius,
                                y: center.y + radius,
                            });
                        }
                    }
                }
            }
            let (w, h) = if hi.0 >= lo.0 && hi.1 >= lo.1 {
                (hi.0 - lo.0, hi.1 - lo.1)
            } else {
                (0.0, 0.0)
            };
            StdPad {
                x,
                y,
                w,
                h,
                through: hole.is_some(),
                drill: hole.map_or(0.0, |h| h.width()),
            }
        }
        _ => StdPad {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            through: false,
            drill: 0.0,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Solids
// ---------------------------------------------------------------------------------------------

/// The corners (x0, y0, x1, y1) of the box around a contour of straight lines.
fn extent(contour: &Contour) -> Option<(f64, f64, f64, f64)> {
    let mut out: Option<(f64, f64, f64, f64)> = None;
    for segment in &contour.segments {
        let Segment::Line { from, to } = segment else {
            return None;
        };
        for p in [from, to] {
            let (x0, y0, x1, y1) = out.unwrap_or((p.x, p.y, p.x, p.y));
            out = Some((x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)));
        }
    }
    out
}

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// A closed polygon of straight edges.
fn poly(points: &[(f64, f64)]) -> Contour {
    let mut segments = Vec::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        let (nx, ny) = points
            .get(i.saturating_add(1))
            .or_else(|| points.first())
            .copied()
            .unwrap_or((x, y));
        segments.push(Segment::Line {
            from: pt(x, y),
            to: pt(nx, ny),
        });
    }
    Contour { segments }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// A box between the corners (x0, y0, z0) and (x1, y1, z1), any order.
fn boxed(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Solid {
    Solid {
        outline: rect(x.0.min(x.1), y.0.min(y.1), x.0.max(x.1), y.0.max(y.1)),
        openings: Vec::new(),
        axis: Axis::Z,
        from: z.0.min(z.1),
        to: z.0.max(z.1),
    }
}

/// A box of size `(w, h)` about the center `(cx, cy)`.
fn centered(cx: f64, cy: f64, w: f64, h: f64, z: (f64, f64)) -> Solid {
    boxed(
        (cx - w / 2.0, cx + w / 2.0),
        (cy - h / 2.0, cy + h / 2.0),
        z,
    )
}

/// Which way a lead leaves the body.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dir {
    XPos,
    XNeg,
    YPos,
    YNeg,
}

/// A gull-wing lead, measured from the body's center outward: the lead leaves the body's side
/// `body` from the center, at height `z_center`, runs out to the riser, drops to the board and
/// ends at `tip` with a flat foot of length `foot`. Thickness `t`, width `w`.
#[derive(Clone, Copy, Debug)]
struct Gull {
    body: f64,
    tip: f64,
    foot: f64,
    t: f64,
    w: f64,
    z_center: f64,
}

/// One gull-wing lead as a single prism: its side profile extruded across the lead's width.
/// `along` is the lead's center along the body's side, `(cx, cy)` the body's center.
fn gull(cx: f64, cy: f64, dir: Dir, along: f64, g: &Gull) -> Solid {
    let riser = (g.tip - g.foot).max(g.body + 0.05);
    let (t, zc) = (g.t, g.z_center);
    // The profile in (distance out from the body's center, height).
    let profile = [
        (g.body, zc + t / 2.0),
        (riser + t, zc + t / 2.0),
        (riser + t, t),
        (g.tip, t),
        (g.tip, 0.0),
        (riser, 0.0),
        (riser, zc - t / 2.0),
        (g.body, zc - t / 2.0),
    ];
    let (axis, sign, base, along_center) = match dir {
        Dir::XPos => (Axis::Y, 1.0, cx, along),
        Dir::XNeg => (Axis::Y, -1.0, cx, along),
        Dir::YPos => (Axis::X, 1.0, cy, along),
        Dir::YNeg => (Axis::X, -1.0, cy, along),
    };
    // Axis::Y sketches in (z, x); Axis::X in (y, z).
    let points: Vec<(f64, f64)> = profile
        .iter()
        .map(|&(d, z)| {
            let outward = base + sign * d;
            match axis {
                Axis::Y => (z, outward),
                _ => (outward, z),
            }
        })
        .collect();
    Solid {
        outline: poly(&points),
        openings: Vec::new(),
        axis,
        from: along_center - g.w / 2.0,
        to: along_center + g.w / 2.0,
    }
}

// ---------------------------------------------------------------------------------------------
// Reading pads
// ---------------------------------------------------------------------------------------------

/// A line of pads sharing one cross coordinate.
#[derive(Clone, Debug)]
struct Row {
    cross: f64,
    /// Positions along the row, ascending.
    along: Vec<f64>,
    /// Mean pad extent across the row (a pad's length) and along it (its width).
    cross_size: f64,
    along_size: f64,
}

/// Groups pads into rows that run along x (`horizontal`) or along y.
fn rows(pads: &[StdPad], horizontal: bool) -> Vec<Row> {
    // (cross, along, cross size, along size)
    let mut v: Vec<(f64, f64, f64, f64)> = pads
        .iter()
        .map(|p| {
            if horizontal {
                (p.y, p.x, p.h, p.w)
            } else {
                (p.x, p.y, p.w, p.h)
            }
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups: Vec<Vec<(f64, f64, f64, f64)>> = Vec::new();
    for item in v {
        match groups.last_mut() {
            Some(g) if g.first().is_some_and(|f| (item.0 - f.0).abs() <= 0.3) => g.push(item),
            _ => groups.push(vec![item]),
        }
    }
    groups
        .into_iter()
        .map(|g| {
            let n = g.len() as f64;
            let mean = |f: fn(&(f64, f64, f64, f64)) -> f64| g.iter().map(f).sum::<f64>() / n;
            let mut along: Vec<f64> = g.iter().map(|i| i.1).collect();
            along.sort_by(f64::total_cmp);
            Row {
                cross: mean(|i| i.0),
                along,
                cross_size: mean(|i| i.2),
                along_size: mean(|i| i.3),
            }
        })
        .collect()
}

/// The common spacing of positions, when every gap is the same within 10 percent.
fn pitch(along: &[f64]) -> Option<f64> {
    let gaps: Vec<f64> = along
        .iter()
        .zip(along.iter().skip(1))
        .map(|(a, b)| b - a)
        .collect();
    if gaps.is_empty() {
        return None;
    }
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    (mean > 0.05 && gaps.iter().all(|g| (g - mean).abs() <= 0.1 * mean + 0.02)).then_some(mean)
}

fn middle(values: &[f64]) -> f64 {
    let lo = values.iter().copied().fold(f64::MAX, f64::min);
    let hi = values.iter().copied().fold(f64::MIN, f64::max);
    (lo + hi) / 2.0
}

fn round_half(v: f64) -> f64 {
    (v * 2.0).round() / 2.0
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0.0, 0usize), |(s, n), v| (s + v, n.saturating_add(1)));
    if n == 0 {
        0.0
    } else {
        sum / n as f64
    }
}

fn has(name: &str, words: &[&str]) -> bool {
    words.iter().any(|w| name.contains(w))
}

/// Whether a name says that its part is a light-emitting diode: a word of it starts with "led",
/// as "led3" and "ledchip" do, or with a usual compound such as "chipled". In a name of mixed
/// case, "Led" or "LED" after a small letter also starts a word ("PowerLed", "StatusLED"), and
/// so it does after a digit ("0603LED"). Other letters inside a word say nothing: "filled",
/// "FILLED", "sealed", "controlled", "pulled", "oled", and "oLED" name no LED. Give the name as
/// the file writes it, not in lower case.
pub(crate) fn names_led(name: &str) -> bool {
    const STARTS: [&str; 6] = ["led", "chipled", "smdled", "smtled", "smartled", "rgbled"];
    let lower = name.to_ascii_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| STARTS.iter().any(|start| word.starts_with(start)))
        || starts_led_inside(name)
}

/// Whether "Led" or "LED" starts a word inside a run of letters and digits.
fn starts_led_inside(name: &str) -> bool {
    let mut before = name.chars();
    let mut two_before = None;
    for (at, c) in name.char_indices().skip(1) {
        let Some(previous) = before.next() else {
            return false;
        };
        let rest = name.get(at..).unwrap_or_default();
        // "oLED" and "AMoLED" are displays; "MicroLED" is not.
        let display = previous == 'o' && !two_before.is_some_and(|p: char| p.is_ascii_lowercase());
        if c == 'L'
            && (rest.starts_with("Led") || rest.starts_with("LED"))
            && (previous.is_ascii_digit() || (previous.is_ascii_lowercase() && !display))
        {
            return true;
        }
        two_before = Some(previous);
    }
    false
}

// ---------------------------------------------------------------------------------------------
// Recognition
// ---------------------------------------------------------------------------------------------

/// The standard body for a part with these pads (in its own frame), or `None`. The geometry
/// decides; the footprint name only breaks ties and refuses lookalikes.
/// KiCad vendor bodies are handled by [`Recognizer`] before this generic path.
pub fn recognize(designator: &str, footprint: &str, pads: &[StdPad]) -> Option<Standard> {
    let name = footprint.to_ascii_lowercase();
    if pads
        .iter()
        .any(|p| !(p.x.is_finite() && p.y.is_finite() && p.w.is_finite() && p.h.is_finite()))
    {
        return None;
    }
    if pads.iter().any(|p| p.through) {
        return tall::through(designator, footprint, pads)
            .or_else(|| header(designator, footprint, pads));
    }
    let (perimeter, exposed) = split_exposed(pads);
    match perimeter.len() {
        2 => chip(designator, footprint, &perimeter)
            .or_else(|| tall::power_inductor(designator, footprint, &perimeter)),
        3 | 5 | 6 => sot23(&perimeter).or_else(|| dual(&name, &perimeter, exposed.as_ref())),
        _ => dual(&name, &perimeter, exposed.as_ref())
            .or_else(|| quad(&name, &perimeter, exposed.as_ref())),
    }
}

/// Splits off an exposed pad: one far larger than the rest and in the middle of them.
fn split_exposed(pads: &[StdPad]) -> (Vec<StdPad>, Option<StdPad>) {
    let area = |p: &StdPad| p.w * p.h;
    let biggest = pads
        .iter()
        .enumerate()
        .max_by(|a, b| area(a.1).total_cmp(&area(b.1)));
    if let Some((i, ep)) = biggest {
        let others: Vec<StdPad> = pads
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, p)| *p)
            .collect();
        if others.len() >= 4 {
            let typical = mean(others.iter().map(area));
            let (cx, cy) = (
                middle(&others.iter().map(|p| p.x).collect::<Vec<_>>()),
                middle(&others.iter().map(|p| p.y).collect::<Vec<_>>()),
            );
            if area(ep) > 3.0 * typical && (ep.x - cx).abs() < 0.5 && (ep.y - cy).abs() < 0.5 {
                return (others, Some(*ep));
            }
        }
    }
    (pads.to_vec(), None)
}

// --- Chips -----------------------------------------------------------------------------------

/// What a two-pad chip is, from its designator and footprint name.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Resistor,
    Capacitor,
    Inductor,
    Led,
}

fn kind_of(designator: &str, name: &str) -> Option<Kind> {
    let d = designator.trim().to_ascii_uppercase();
    // The letters of the designator, when a digit follows them: "R12" has "R", "RN" does not
    // count as a chip resistor's "R", and "REF" has no digit after its letters.
    let letters: String = d.chars().take_while(char::is_ascii_alphabetic).collect();
    let numbered = d
        .chars()
        .nth(letters.chars().count())
        .is_some_and(|c| c.is_ascii_digit());
    // Words of the name: "LED_0603", "CAPC1608X90" and "R0603" start with a kind's word.
    let lower = name.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let word = |prefix: &str| words.iter().any(|w| w.starts_with(prefix));
    let led = names_led(name) || letters == "LED";
    if numbered {
        match letters.as_str() {
            "CN" | "CON" | "J" | "P" | "SW" | "TP" | "Y" | "X" | "U" | "Q" | "T" => return None,
            "D" => return led.then_some(Kind::Led),
            "LED" => return Some(Kind::Led),
            "R" => return Some(Kind::Resistor),
            "C" => return Some(Kind::Capacitor),
            "L" | "FB" => return Some(Kind::Inductor),
            _ => {}
        }
    }
    if led {
        Some(Kind::Led)
    } else if word("cap") {
        Some(Kind::Capacitor)
    } else if word("res") {
        Some(Kind::Resistor)
    } else if word("ind") {
        Some(Kind::Inductor)
    } else {
        None
    }
}

/// An EIA chip size.
struct ChipSize {
    /// The imperial code in the name, and the metric one.
    imperial: &'static str,
    metric: &'static str,
    /// Nominal length, width, thickness of a resistor and of a ceramic capacitor, and each end
    /// termination's length.
    l: f64,
    w: f64,
    h_resistor: f64,
    h_capacitor: f64,
    t: f64,
    /// Center-to-center distance of the pads this size is recognized from.
    pitch: (f64, f64),
}

/// Chip resistors and capacitors: the EIA/IEC 60115-8 and EIA-198 sizes. Length and width are
/// the standard's nominal numbers (0201 0.6 x 0.3, 0402 1.0 x 0.5, 0603 1.6 x 0.8, 0805
/// 2.0 x 1.25, 1206 3.2 x 1.6 mm); the end terminations are the nominal band widths (0.12, 0.2,
/// 0.3, 0.4, 0.5 mm). The standards give no single thickness: a resistor's is the usual
/// datasheet nominal (0.23, 0.35, 0.45, 0.5, 0.55 mm) and a ceramic capacitor's the common
/// general-purpose one (0.3, 0.5, 0.8, 0.85, 0.85 mm).
const CHIPS: [ChipSize; 5] = [
    ChipSize {
        imperial: "0201",
        metric: "0603m",
        l: 0.6,
        w: 0.3,
        h_resistor: 0.23,
        h_capacitor: 0.3,
        t: 0.12,
        pitch: (0.5, 0.85),
    },
    ChipSize {
        imperial: "0402",
        metric: "1005",
        l: 1.0,
        w: 0.5,
        h_resistor: 0.35,
        h_capacitor: 0.5,
        t: 0.2,
        pitch: (0.85, 1.35),
    },
    ChipSize {
        imperial: "0603",
        metric: "1608",
        l: 1.6,
        w: 0.8,
        h_resistor: 0.45,
        h_capacitor: 0.8,
        t: 0.3,
        pitch: (1.35, 1.85),
    },
    ChipSize {
        imperial: "0805",
        metric: "2012",
        l: 2.0,
        w: 1.25,
        h_resistor: 0.5,
        h_capacitor: 0.85,
        t: 0.4,
        pitch: (1.85, 2.6),
    },
    ChipSize {
        imperial: "1206",
        metric: "3216",
        l: 3.2,
        w: 1.6,
        h_resistor: 0.55,
        h_capacitor: 0.85,
        t: 0.5,
        pitch: (2.6, 3.9),
    },
];

/// Two pads on one line: a chip resistor, capacitor, inductor or LED of an EIA size, a dark or
/// tan body between two tin end terminations. A diode package (SOD, SMA...) or a tantalum, whose
/// pads can look the same, is refused by its name.
fn chip(designator: &str, footprint: &str, pads: &[StdPad]) -> Option<Standard> {
    let [a, b] = pads else { return None };
    let name = &footprint.to_ascii_lowercase();
    if has(
        name,
        &[
            "sod", "sma", "smb", "smc", "do-", "do2", "tant", "case", "elec", "melf", "sot", "usb",
            "cappm", "capp", "pol", "diom",
        ],
    ) {
        return None;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let horizontal = dx.abs() >= dy.abs();
    let (d, off) = if horizontal {
        (dx.abs(), dy.abs())
    } else {
        (dy.abs(), dx.abs())
    };
    let (len_a, cross_a) = if horizontal { (a.w, a.h) } else { (a.h, a.w) };
    let (len_b, cross_b) = if horizontal { (b.w, b.h) } else { (b.h, b.w) };
    if off > 0.1 * d + 0.05
        || (len_a - len_b).abs() > 0.2 * len_a.max(len_b) + 0.05
        || (cross_a - cross_b).abs() > 0.2 * cross_a.max(cross_b) + 0.05
        || cross_a > 2.4
        || len_a > 2.4
        || len_a >= d
    {
        return None;
    }
    let by_pads = CHIPS.iter().find(|c| d >= c.pitch.0 && d < c.pitch.1)?;
    // A size the name says, when the pads allow it, wins over the dividing line between sizes.
    let size = CHIPS
        .iter()
        .find(|c| {
            (name.contains(c.imperial) || name.contains(c.metric))
                && d >= c.pitch.0 * 0.8
                && d < c.pitch.1 * 1.25
        })
        .unwrap_or(by_pads);
    let kind = kind_of(designator, footprint)?;
    let h = match kind {
        Kind::Capacitor => size.h_capacitor,
        Kind::Led => chip_led::height(size.imperial, size.h_resistor),
        _ => size.h_resistor,
    };
    let (cx, cy) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (length, width) = (size.l, size.w);
    let inner = length / 2.0 - size.t;
    let z = (0.0, h);
    let (body, end_a, end_b) = if horizontal {
        (
            centered(cx, cy, 2.0 * inner, width, z),
            boxed(
                (cx - length / 2.0, cx - inner),
                (cy - width / 2.0, cy + width / 2.0),
                z,
            ),
            boxed(
                (cx + inner, cx + length / 2.0),
                (cy - width / 2.0, cy + width / 2.0),
                z,
            ),
        )
    } else {
        (
            centered(cx, cy, width, 2.0 * inner, z),
            boxed(
                (cx - width / 2.0, cx + width / 2.0),
                (cy - length / 2.0, cy - inner),
                z,
            ),
            boxed(
                (cx - width / 2.0, cx + width / 2.0),
                (cy + inner, cy + length / 2.0),
                z,
            ),
        )
    };
    let (what, color) = match kind {
        Kind::Resistor => ("resistor", "#1a1a1a"),
        Kind::Capacitor => ("capacitor", "#b08850"),
        Kind::Inductor => ("inductor", "#3e3e42"),
        Kind::Led => ("LED", "#efe8b8"),
    };
    let package = format!("{} chip {what}", size.imperial);
    Some(Standard {
        package,
        body: vec![body],
        body_look: Look {
            color,
            roughness: 0.6,
        },
        leads: vec![end_a, end_b],
        leads_look: TIN,
        notes: Vec::new(),
        extras: Vec::new(),
    })
}

// --- SOT-23 ----------------------------------------------------------------------------------

/// SOT-23-3, -5 and -6: two rows of pads 0.95 mm apart along the row, the three positions
/// -0.95, 0 and +0.95 (3 pads: two in one row and one opposite; 5: three and two; 6: three
/// and three).
///
/// SOT-23-3 follows JEDEC TO-236 (variant AB): body 2.92 x 1.30 mm, 1.0 mm above the board with
/// the body bottom 0.05 mm up (A 1.0 nominal, A1 0.05), leads 0.40 mm wide, 0.15 thick, 0.45
/// long on the board, tip to tip 2.4 mm. SOT-23-5 and -6 follow JEDEC MO-178: body
/// 2.90 x 1.60 mm, 1.1 mm high with the body bottom 0.05 mm up, same leads, tip to tip 2.8 mm.
fn sot23(pads: &[StdPad]) -> Option<Standard> {
    let n = pads.len();
    for horizontal in [true, false] {
        let r = rows(pads, horizontal);
        let [a, b] = r.as_slice() else { continue };
        let mut counts = [a.along.len(), b.along.len()];
        counts.sort_unstable();
        if !matches!((n, counts), (3, [1, 2]) | (5, [2, 3]) | (6, [3, 3])) {
            continue;
        }
        // The three positions along the rows: -p, 0 and p.
        let mut all: Vec<f64> = a.along.iter().chain(&b.along).copied().collect();
        all.sort_by(f64::total_cmp);
        let mut distinct: Vec<f64> = Vec::new();
        for v in all {
            if distinct.last().is_none_or(|l| v - l > 0.2) {
                distinct.push(v);
            }
        }
        let Some(p) = (distinct.len() == 3).then(|| pitch(&distinct)).flatten() else {
            continue;
        };
        let sep = (b.cross - a.cross).abs();
        if !(0.85..=1.05).contains(&p) || !(1.9..=3.4).contains(&sep) {
            continue;
        }
        let along_center = middle(&distinct);
        let cross_center = (a.cross + b.cross) / 2.0;
        let (cx, cy) = if horizontal {
            (along_center, cross_center)
        } else {
            (cross_center, along_center)
        };
        let (length, width, top, tip, name) = if n == 3 {
            (2.92, 1.30, 1.0, 1.2, "SOT-23-3")
        } else if n == 5 {
            (2.90, 1.60, 1.1, 1.4, "SOT-23-5")
        } else {
            (2.90, 1.60, 1.1, 1.4, "SOT-23-6")
        };
        let z = (0.05, top);
        let body = if horizontal {
            centered(cx, cy, length, width, z)
        } else {
            centered(cx, cy, width, length, z)
        };
        let g = Gull {
            body: width / 2.0,
            tip,
            foot: 0.45,
            t: 0.15,
            w: 0.40,
            z_center: (z.0 + z.1) / 2.0,
        };
        let mut leads = Vec::new();
        for row in [a, b] {
            let outward = row.cross > cross_center;
            let dir = match (horizontal, outward) {
                (true, true) => Dir::YPos,
                (true, false) => Dir::YNeg,
                (false, true) => Dir::XPos,
                (false, false) => Dir::XNeg,
            };
            for &along in &row.along {
                leads.push(gull(cx, cy, dir, along, &g));
            }
        }
        return Some(Standard {
            package: name.to_string(),
            body: vec![body],
            body_look: MOLD,
            leads,
            leads_look: TIN,
            notes: Vec::new(),
            extras: Vec::new(),
        });
    }
    None
}

// --- Two rows: SOIC, TSSOP, DFN --------------------------------------------------------------

/// Two mirrored rows of pads at one pitch: SOIC (1.27 mm), TSSOP (0.65 mm) or a DFN.
///
/// SOIC-8, -14 and -16, JEDEC MS-012 (150 mil body): body 3.90 mm wide and 4.90, 8.65 and
/// 9.90 mm long, body 0.175 to 1.55 mm above the board (A 1.55, A1 0.175 nominal), leads
/// 0.41 mm wide, 0.21 thick, 0.835 long on the board, tip to tip 6.00 mm.
///
/// TSSOP-8 to -28, JEDEC MO-153: body 4.40 mm wide and 3.0 (8), 5.0 (14, 16), 6.5 (20),
/// 7.8 (24), 9.7 (28) mm long, body 0.1 to 1.1 mm above the board, leads 0.245 wide, 0.15
/// thick, 0.60 long, tip to tip 6.40 mm.
///
/// DFN, JEDEC MO-229 (WDFN): a body 0.75 mm thick, with a 0.4 mm long, 0.05 mm proud terminal
/// at each pad, flush with the body edge; the terminal width is half the pitch (0.18 to 0.35
/// mm). The body size is not fixed by the standard: it is the pad rows' distance and length
/// rounded to the 0.5 mm steps the standard's sizes come in.
fn dual(name: &str, pads: &[StdPad], exposed: Option<&StdPad>) -> Option<Standard> {
    for horizontal in [true, false] {
        let r = rows(pads, horizontal);
        let [a, b] = r.as_slice() else { continue };
        let per_row = a.along.len();
        if per_row < 2
            || per_row != b.along.len()
            || !a
                .along
                .iter()
                .zip(&b.along)
                .all(|(x, y)| (x - y).abs() < 0.15)
        {
            continue;
        }
        let Some(p) = pitch(&a.along) else { continue };
        let sep = (b.cross - a.cross).abs();
        let n = pads.len();
        let along_center = middle(&a.along);
        let cross_center = (a.cross + b.cross) / 2.0;
        let (cx, cy) = if horizontal {
            (along_center, cross_center)
        } else {
            (cross_center, along_center)
        };
        let soic = (1.2..=1.33).contains(&p) && (4.6..=6.6).contains(&sep);
        let tssop = (0.6..=0.7).contains(&p) && (5.0..=6.6).contains(&sep);
        let gull_spec = if soic {
            let length = match n {
                8 => 4.90,
                14 => 8.65,
                16 => 9.90,
                _ => continue,
            };
            Some((
                format!("SOIC-{n}"),
                length,
                3.90,
                (0.175, 1.55),
                Gull {
                    body: 1.95,
                    tip: 3.0,
                    foot: 0.835,
                    t: 0.21,
                    w: 0.41,
                    z_center: 0.86,
                },
            ))
        } else if tssop {
            let length = match n {
                8 => 3.0,
                14 | 16 => 5.0,
                20 => 6.5,
                24 => 7.8,
                28 => 9.7,
                _ => continue,
            };
            Some((
                format!("TSSOP-{n}"),
                length,
                4.40,
                (0.1, 1.1),
                Gull {
                    body: 2.2,
                    tip: 3.2,
                    foot: 0.6,
                    t: 0.15,
                    w: 0.245,
                    z_center: 0.6,
                },
            ))
        } else {
            None
        };
        if let Some((package, length, width, z, g)) = gull_spec {
            let body = if horizontal {
                centered(cx, cy, length, width, z)
            } else {
                centered(cx, cy, width, length, z)
            };
            let mut leads = Vec::new();
            for row in [a, b] {
                let dir = match (horizontal, row.cross > cross_center) {
                    (true, true) => Dir::YPos,
                    (true, false) => Dir::YNeg,
                    (false, true) => Dir::XPos,
                    (false, false) => Dir::XNeg,
                };
                for &along in &row.along {
                    leads.push(gull(cx, cy, dir, along, &g));
                }
            }
            return Some(Standard {
                package,
                body: vec![body],
                body_look: MOLD,
                leads,
                leads_look: TIN,
                notes: if exposed.is_some() {
                    vec!["its exposed pad is not drawn".to_string()]
                } else {
                    Vec::new()
                },
                extras: Vec::new(),
            });
        }
        // A DFN: short pads, fine pitch, rows close together; or a name that says so.
        let named = has(name, &["dfn", "son", "mlf"]);
        let flat = a.cross_size < 1.2 && b.cross_size < 1.2;
        // Fine-pitch gull-wing packages (SC-70, SOT-363, MSOP, SSOP, TSOT...) have pads like a
        // DFN's; one is a DFN only with an exposed pad or the name that says so.
        if !((0.35..=0.85).contains(&p) && sep <= 4.6 && flat && (named || exposed.is_some())) {
            continue;
        }
        if has(
            name,
            &[
                "qfp", "sop", "sot", "sc70", "sc-70", "sc88", "msop", "ssop", "tsot", "vssop",
                "tssop", "soic",
            ],
        ) {
            continue;
        }
        let across = round_half(sep).max(1.0);
        let extent = (per_row as f64 - 1.0) * p + a.along_size;
        let along_len = ((extent + 0.9) * 2.0).floor() / 2.0;
        let along_len = along_len.max(1.0);
        let (bx, by) = if horizontal {
            (along_len, across)
        } else {
            (across, along_len)
        };
        let mut leads = Vec::new();
        let term = (0.5 * p).clamp(0.18, 0.35);
        for row in [a, b] {
            let out = if row.cross > cross_center { 1.0 } else { -1.0 };
            for &along in &row.along {
                let reach = out * across / 2.0;
                let inward = reach - out * 0.4;
                let (x, y) = if horizontal {
                    (
                        (along - term / 2.0, along + term / 2.0),
                        (cy + inward, cy + reach),
                    )
                } else {
                    (
                        (cx + inward, cx + reach),
                        (along - term / 2.0, along + term / 2.0),
                    )
                };
                leads.push(boxed(x, y, (0.0, 0.05)));
            }
        }
        leads.extend(exposed_pad(exposed, bx, by));
        return Some(Standard {
            package: format!("DFN-{n} ({bx:.1} x {by:.1} mm)"),
            body: vec![centered(cx, cy, bx, by, (0.05, 0.75))],
            body_look: MOLD,
            leads,
            leads_look: TIN,
            notes: Vec::new(),
            extras: Vec::new(),
        });
    }
    None
}

/// The exposed pad's terminal: the pad less 0.2 mm each way, as thick as the other terminals.
fn exposed_pad(exposed: Option<&StdPad>, body_x: f64, body_y: f64) -> Option<Solid> {
    let ep = exposed?;
    let (w, h) = (
        (ep.w - 0.2).max(0.5).min(body_x),
        (ep.h - 0.2).max(0.5).min(body_y),
    );
    Some(centered(ep.x, ep.y, w, h, (0.0, 0.05)))
}

// --- Four sides: QFP, QFN --------------------------------------------------------------------

/// A TQFP or LQFP in the sizes people use.
struct Qfp {
    pins: usize,
    pitch: f64,
    /// Body and tip-to-tip size, a square.
    body: f64,
    span: f64,
    /// Lead width.
    w: f64,
}

/// TQFP and LQFP, JEDEC MS-026: a square body, leads on four sides with a 0.6 mm foot, 0.15 mm
/// thick (c 0.09 to 0.20), the body bottom 0.1 mm above the board (A1 0.05 to 0.15). Sizes:
/// 32 pins at 0.8 mm 7 x 7 mm body, 9 x 9 mm over the leads; 44 at 0.8 mm 10 x 10 and 12 x 12;
/// 48 at 0.5 mm 7 x 7 and 9 x 9; 64 at 0.5 mm 10 x 10 and 12 x 12; 64 at 0.8 mm 14 x 14 and
/// 16 x 16; 100 at 0.5 mm 14 x 14 and 16 x 16. The lead width is 0.37 mm at 0.8 mm pitch and
/// 0.22 mm at 0.5 mm. A thin body (TQFP) is 1.0 mm thick; a low-profile one (LQFP, and the
/// 14 x 14 mm bodies) 1.4 mm.
const QFPS: [Qfp; 6] = [
    Qfp {
        pins: 32,
        pitch: 0.8,
        body: 7.0,
        span: 9.0,
        w: 0.37,
    },
    Qfp {
        pins: 44,
        pitch: 0.8,
        body: 10.0,
        span: 12.0,
        w: 0.37,
    },
    Qfp {
        pins: 48,
        pitch: 0.5,
        body: 7.0,
        span: 9.0,
        w: 0.22,
    },
    Qfp {
        pins: 64,
        pitch: 0.5,
        body: 10.0,
        span: 12.0,
        w: 0.22,
    },
    Qfp {
        pins: 64,
        pitch: 0.8,
        body: 14.0,
        span: 16.0,
        w: 0.37,
    },
    Qfp {
        pins: 100,
        pitch: 0.5,
        body: 14.0,
        span: 16.0,
        w: 0.22,
    },
];

/// Pads on four sides: a QFP or a QFN, told apart by an exposed pad, the pads' length and the
/// name. QFN, JEDEC MO-220 (VQFN): a body 0.85 mm thick, 0.05 mm above the board, with 0.4 mm
/// long terminals 0.05 mm proud of it flush with each edge, as wide as half the pitch (0.18 to
/// 0.35 mm), and the exposed pad 0.2 mm smaller than its land. The body is as large as the ring
/// of pads (their centers sit on its edge) rounded to the standard's 0.5 mm steps.
fn quad(name: &str, pads: &[StdPad], exposed: Option<&StdPad>) -> Option<Standard> {
    let n = pads.len();
    let (cx, cy) = (
        middle(&pads.iter().map(|p| p.x).collect::<Vec<_>>()),
        middle(&pads.iter().map(|p| p.y).collect::<Vec<_>>()),
    );
    let side = |keep: fn(f64, f64) -> bool| -> Vec<StdPad> {
        pads.iter()
            .filter(|p| keep(p.x - cx, p.y - cy))
            .copied()
            .collect()
    };
    let left = side(|dx, dy| dx < 0.0 && dx.abs() > dy.abs());
    let right = side(|dx, dy| dx >= 0.0 && dx.abs() > dy.abs());
    let bottom = side(|dx, dy| dy < 0.0 && dy.abs() >= dx.abs());
    let top = side(|dx, dy| dy >= 0.0 && dy.abs() >= dx.abs());
    let (a, b) = (left.len(), bottom.len());
    if a < 2 || b < 2 || right.len() != a || top.len() != b {
        return None;
    }
    let along_of = |list: &[StdPad], x: bool| -> Vec<f64> {
        let mut v: Vec<f64> = list.iter().map(|p| if x { p.x } else { p.y }).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let (la, ra) = (along_of(&left, false), along_of(&right, false));
    let (ba, ta) = (along_of(&bottom, true), along_of(&top, true));
    let pitches = [pitch(&la)?, pitch(&ra)?, pitch(&ba)?, pitch(&ta)?];
    let p = mean(pitches.iter().copied());
    if pitches.iter().any(|q| (q - p).abs() > 0.05 * p) {
        return None;
    }
    let rx = mean(left.iter().chain(&right).map(|q| (q.x - cx).abs()));
    let ry = mean(bottom.iter().chain(&top).map(|q| (q.y - cy).abs()));
    // No package here has a ring of pads this wide, whatever the name says.
    if rx > 8.0 || ry > 8.0 {
        return None;
    }
    // How far the pads reach out from their rows: a QFP's land is long, a QFN's short.
    let length = mean(
        left.iter()
            .chain(&right)
            .map(|q| q.w)
            .chain(bottom.iter().chain(&top).map(|q| q.h)),
    );
    let wants_qfn = has(name, &["qfn", "dfn", "mlf", "vqfn", "wqfn", "lga"]);
    let wants_qfp = has(name, &["qfp"]);
    let as_qfp = wants_qfp || (!wants_qfn && exposed.is_none() && length >= 1.0);
    if as_qfp {
        let q = QFPS.iter().find(|q| {
            q.pins == n
                && (q.pitch - p).abs() < 0.1
                && (rx - q.span / 2.0).abs().max((ry - q.span / 2.0).abs()) < 1.0
                && rx >= q.span / 2.0 - 1.0
                && ry >= q.span / 2.0 - 1.0
        })?;
        let thick = if has(name, &["tqfp"]) {
            1.0
        } else if has(name, &["lqfp"]) || q.body >= 14.0 {
            1.4
        } else {
            1.0
        };
        let z = (0.1, 0.1 + thick);
        let g = Gull {
            body: q.body / 2.0,
            tip: q.span / 2.0,
            foot: 0.6,
            t: 0.15,
            w: q.w,
            z_center: 0.1 + thick / 2.0,
        };
        let mut leads = Vec::new();
        for (list, dir) in [
            (&la, Dir::XNeg),
            (&ra, Dir::XPos),
            (&ba, Dir::YNeg),
            (&ta, Dir::YPos),
        ] {
            for &along in list {
                leads.push(gull(cx, cy, dir, along, &g));
            }
        }
        let family = if thick > 1.2 { "LQFP" } else { "TQFP" };
        return Some(Standard {
            package: format!("{family}-{n} ({:.0} x {:.0} mm)", q.body, q.body),
            body: vec![centered(cx, cy, q.body, q.body, z)],
            body_look: MOLD,
            leads,
            leads_look: TIN,
            notes: Vec::new(),
            extras: Vec::new(),
        });
    }
    if !(0.3..=1.0).contains(&p) || n < 8 || length > 1.2 {
        return None;
    }
    let (bx, by) = (round_half(2.0 * rx).max(1.0), round_half(2.0 * ry).max(1.0));
    let term = (0.5 * p).clamp(0.18, 0.35);
    let mut leads = Vec::new();
    for (list, dir) in [
        (&la, Dir::XNeg),
        (&ra, Dir::XPos),
        (&ba, Dir::YNeg),
        (&ta, Dir::YPos),
    ] {
        for &along in list {
            let (x, y) = match dir {
                Dir::XPos => (
                    (cx + bx / 2.0 - 0.4, cx + bx / 2.0),
                    (along - term / 2.0, along + term / 2.0),
                ),
                Dir::XNeg => (
                    (cx - bx / 2.0, cx - bx / 2.0 + 0.4),
                    (along - term / 2.0, along + term / 2.0),
                ),
                Dir::YPos => (
                    (along - term / 2.0, along + term / 2.0),
                    (cy + by / 2.0 - 0.4, cy + by / 2.0),
                ),
                Dir::YNeg => (
                    (along - term / 2.0, along + term / 2.0),
                    (cy - by / 2.0, cy - by / 2.0 + 0.4),
                ),
            };
            leads.push(boxed(x, y, (0.0, 0.05)));
        }
    }
    leads.extend(exposed_pad(exposed, bx, by));
    Some(Standard {
        package: format!("QFN-{n} ({bx:.1} x {by:.1} mm)"),
        body: vec![centered(cx, cy, bx, by, (0.05, 0.85))],
        body_look: MOLD,
        leads,
        leads_look: TIN,
        notes: Vec::new(),
        extras: Vec::new(),
    })
}

// --- Pin headers -----------------------------------------------------------------------------

// These connector families need bodies other than a plain pin header. Match substrings of the
// lowercased footprint name; the PH/EH/VH/SH/ZH/PA markers keep their separator to avoid
// matching ordinary header names.
const HEADER_LOOKALIKES: &[&str] = &[
    "jst",
    "molex",
    "xh",
    "ph_",
    "_ph",
    "eh_",
    "vh_",
    "sh_",
    "zh_",
    "pa_",
    "picoblade",
    "microfit",
    "micro-fit",
    "minifit",
    "mini-fit",
    "kk",
    "terminal",
    "terminalblock",
    "screw",
    "phoenix",
    "wago",
    "usb",
    "barrel",
    "jack",
    "rj45",
    "rj11",
    "dsub",
    "d-sub",
    "idc",
    "box",
    "shrouded",
    "fpc",
    "ffc",
];

/// A 2.54 mm (0.100 inch) pin header, one or two rows. No standard fixes the numbers; these are
/// the common 0.100 inch header's: a black plastic strip 2.54 mm to a pin and 2.5 mm high, and
/// 0.64 mm (0.025 inch) square gold pins from 3.0 mm below the board to 6.0 mm above the
/// plastic. Recognized from through-hole pads on a 2.54 mm grid in one or two rows, in a part
/// whose designator (J, P, H, X, CN, CON, JP) or footprint name (header, pin, conn, socket)
/// says it is a connector, unless its footprint names another connector family. We allow only
/// 0.02 mm of variation in the pitch and two-row spacing: 2.50 mm connectors (JST XH and
/// others) are 0.04 mm away from 2.54 mm.
fn header(designator: &str, footprint: &str, pads: &[StdPad]) -> Option<Standard> {
    let name = &footprint.to_ascii_lowercase();
    let d = designator.trim().to_ascii_uppercase();
    let by_designator = ["J", "P", "H", "X", "CN", "CON", "JP"]
        .iter()
        .any(|p| d.starts_with(p));
    let by_name = has(name, &["header", "hdr", "pin", "conn", "socket"]);
    if !(by_designator || by_name)
        || has(name, &["dip", "cap", "res", "xtal"])
        || names_led(footprint)
        || HEADER_LOOKALIKES.iter().any(|family| name.contains(family))
    {
        return None;
    }
    if pads.len() < 2 || !pads.iter().all(|p| p.through) {
        return None;
    }
    const PITCH: f64 = 2.54;
    // The pin stays inside the plated hole: the plating's bore is the drill less 0.025 mm of
    // copper all round, and a square pin's corner reaches its side times the square root of 2
    // over 2 from the center. Leave 0.01 mm.
    let drill = pads.iter().map(|p| p.drill).fold(f64::MAX, f64::min);
    let room = (drill / 2.0 - 0.025 - 0.01) * 2.0 / std::f64::consts::SQRT_2;
    let side = if drill > 0.0 { room.min(0.64) } else { 0.64 };
    if side < 0.3 {
        return None;
    }
    let mut notes = Vec::new();
    if side < 0.64 {
        notes.push(format!(
            "the pins are {side:.2} mm square, not 0.64, to stay inside the plated holes"
        ));
    }
    for horizontal in [true, false] {
        let r = rows(pads, horizontal);
        let ok = match r.as_slice() {
            [a] => a.along.len() >= 2,
            [a, b] => {
                a.along.len() == b.along.len()
                    && (((b.cross - a.cross).abs() - PITCH).abs() < 0.02)
                    && a.along
                        .iter()
                        .zip(&b.along)
                        .all(|(x, y)| (x - y).abs() < 0.1)
            }
            _ => false,
        };
        if !ok {
            continue;
        }
        let spaced = r.iter().all(|row| {
            row.along.len() < 2 || pitch(&row.along).is_some_and(|p| (p - PITCH).abs() < 0.02)
        });
        if !spaced {
            continue;
        }
        let (Some(first), Some(count)) = (r.first(), r.first().map(|row| row.along.len())) else {
            continue;
        };
        if count > 40 {
            continue;
        }
        let along_lo = first.along.first().copied()? - PITCH / 2.0;
        let along_hi = first.along.last().copied()? + PITCH / 2.0;
        let cross_values: Vec<f64> = r.iter().map(|row| row.cross).collect();
        let cross_lo = cross_values.iter().copied().fold(f64::MAX, f64::min) - PITCH / 2.0;
        let cross_hi = cross_values.iter().copied().fold(f64::MIN, f64::max) + PITCH / 2.0;
        let square = |c: (f64, f64)| -> Contour {
            let (x, y) = if horizontal { (c.0, c.1) } else { (c.1, c.0) };
            rect(
                x - side / 2.0,
                y - side / 2.0,
                x + side / 2.0,
                y + side / 2.0,
            )
        };
        let mut openings = Vec::new();
        let mut pins = Vec::new();
        for row in &r {
            for &along in &row.along {
                openings.push(square((along, row.cross)));
                let (x, y) = if horizontal {
                    (along, row.cross)
                } else {
                    (row.cross, along)
                };
                pins.push(centered(x, y, side, side, (-3.0, 8.5)));
            }
        }
        let outline = if horizontal {
            rect(along_lo, cross_lo, along_hi, cross_hi)
        } else {
            rect(cross_lo, along_lo, cross_hi, along_hi)
        };
        let rows_n = r.len();
        return Some(Standard {
            package: format!("{rows_n}x{count} pin header, 2.54 mm"),
            body: vec![Solid {
                outline,
                openings,
                axis: Axis::Z,
                from: 0.0,
                to: 2.5,
            }],
            body_look: Look {
                color: "#1a1a1a",
                roughness: 0.6,
            },
            leads: pins,
            leads_look: GOLD,
            notes,
            extras: Vec::new(),
        });
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A pad of a size, centered, SMD.
    fn smd(x: f64, y: f64, w: f64, h: f64) -> StdPad {
        StdPad {
            x,
            y,
            w,
            h,
            through: false,
            drill: 0.0,
        }
    }

    fn thru(x: f64, y: f64) -> StdPad {
        StdPad {
            x,
            y,
            w: 1.7,
            h: 1.7,
            through: true,
            drill: 1.0,
        }
    }

    /// The topology of a STEP file's solids from its text alone: every edge used once in each
    /// direction, every loop closed head to tail, V - E + F = 2 for each closed shell with the
    /// number of openings counted in (a face with a hole adds one to the genus-free count).
    /// Returns the number of solids.
    fn closed_solids(text: &str) -> usize {
        use std::collections::HashMap;
        let mut all: HashMap<usize, (String, String)> = HashMap::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix('#') else {
                continue;
            };
            let Some((id, body)) = rest.split_once('=') else {
                continue;
            };
            let Some((name, args)) = body.trim_end_matches(';').split_once('(') else {
                continue;
            };
            if let Ok(id) = id.parse() {
                all.insert(id, (name.to_string(), args.to_string()));
            }
        }
        let refs = |args: &str| -> Vec<usize> {
            args.split('#')
                .skip(1)
                .filter_map(|s| {
                    s.split(|c: char| !c.is_ascii_digit())
                        .next()
                        .and_then(|d| d.parse().ok())
                })
                .collect()
        };
        let of = |name: &'static str| all.iter().filter(move |(_, (n, _))| n == name);
        let edges: HashMap<usize, (usize, usize)> = of("EDGE_CURVE")
            .map(|(id, (_, args))| {
                let r = refs(args);
                (*id, (r[0], r[1]))
            })
            .collect();
        let oriented: HashMap<usize, (usize, bool)> = of("ORIENTED_EDGE")
            .map(|(id, (_, args))| (*id, (refs(args)[0], args.contains(".T."))))
            .collect();
        let mut uses: HashMap<usize, (usize, usize)> = HashMap::new();
        for (edge, forward) in oriented.values() {
            let u = uses.entry(*edge).or_default();
            if *forward {
                u.0 += 1;
            } else {
                u.1 += 1;
            }
        }
        assert_eq!(uses.len(), edges.len(), "every edge is used");
        for (edge, u) in &uses {
            assert_eq!(*u, (1, 1), "edge #{edge} must be used once each way");
        }
        for (id, (_, args)) in of("EDGE_LOOP") {
            let chain: Vec<(usize, usize)> = refs(args)
                .iter()
                .map(|o| {
                    let (edge, forward) = oriented[o];
                    let (a, b) = edges[&edge];
                    if forward {
                        (a, b)
                    } else {
                        (b, a)
                    }
                })
                .collect();
            for (k, step) in chain.iter().enumerate() {
                assert_eq!(step.1, chain[(k + 1) % chain.len()].0, "loop #{id}");
            }
        }
        // Every face's bounds are loops; the shell closes when every edge is used twice (above).
        let shells = of("CLOSED_SHELL").count();
        let solids = of("MANIFOLD_SOLID_BREP").count();
        assert_eq!(shells, solids);
        solids
    }

    /// The extent of every point in a STEP file: (min, max) per axis, over the vertices only.
    pub(crate) fn extent(text: &str) -> ([f64; 3], [f64; 3]) {
        let mut vertex_points = std::collections::HashSet::new();
        let mut points = std::collections::HashMap::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix('#') else {
                continue;
            };
            let Some((id, body)) = rest.split_once('=') else {
                continue;
            };
            if body.starts_with("CARTESIAN_POINT") {
                let nums: Vec<f64> = body
                    .split(['(', ')', ','])
                    .filter_map(|s| s.parse().ok())
                    .collect();
                points.insert(id.to_string(), nums);
            } else if body.starts_with("VERTEX_POINT") {
                if let Some(p) = body.split('#').nth(1) {
                    vertex_points.insert(p.trim_end_matches([')', ';']).to_string());
                }
            }
        }
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for id in vertex_points {
            for (k, v) in points[&id].iter().enumerate() {
                lo[k] = lo[k].min(*v);
                hi[k] = hi[k].max(*v);
            }
        }
        (lo, hi)
    }

    pub(super) fn written(solids: &[Solid]) -> String {
        board_step::solids(solids, "test", "Standard body")
            .unwrap()
            .text
    }

    /// Both models of a standard body are closed solids, as many as the list holds.
    pub(super) fn assert_closed(s: &Standard) {
        assert_eq!(closed_solids(&written(&s.body)), s.body.len());
        assert_eq!(closed_solids(&written(&s.leads)), s.leads.len());
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn chips_are_recognized_by_their_pad_distance_in_either_direction() {
        // (code, pad centers distance, pad size along, across)
        for (code, d, la, lc) in [
            ("0201", 0.66, 0.35, 0.35),
            ("0402", 1.0, 0.5, 0.6),
            ("0603", 1.6, 0.9, 1.0),
            ("0805", 2.1, 1.2, 1.4),
            ("1206", 3.2, 1.2, 1.8),
        ] {
            for horizontal in [true, false] {
                let pads = if horizontal {
                    vec![smd(-d / 2.0, 0.0, la, lc), smd(d / 2.0, 0.0, la, lc)]
                } else {
                    vec![smd(0.0, -d / 2.0, lc, la), smd(0.0, d / 2.0, lc, la)]
                };
                let s = recognize("R1", "", &pads).unwrap();
                assert_eq!(s.package, format!("{code} chip resistor"), "{code}");
                assert_eq!((s.body.len(), s.leads.len()), (1, 2));
                assert_closed(&s);
                let (lo, hi) = extent(&written(&s.leads));
                let long = if horizontal { 0 } else { 1 };
                let size = CHIPS.iter().find(|c| c.imperial == code).unwrap();
                assert!(near(hi[long] - lo[long], size.l), "{code} {lo:?} {hi:?}");
                assert!(near(hi[2] - lo[2], size.h_resistor));
            }
        }
    }

    #[test]
    fn a_chip_is_a_resistor_a_capacitor_an_inductor_or_an_led_by_its_designator_and_name() {
        let pads = [smd(-0.8, 0.0, 0.9, 1.0), smd(0.8, 0.0, 0.9, 1.0)];
        let colors: Vec<(String, &str)> = [("R1", ""), ("C1", ""), ("L1", ""), ("D1", "LED_0603")]
            .iter()
            .map(|(d, n)| {
                let s = recognize(d, n, &pads).unwrap();
                (s.package, s.body_look.color)
            })
            .collect();
        assert_eq!(colors[0], ("0603 chip resistor".into(), "#1a1a1a"));
        assert_eq!(colors[1], ("0603 chip capacitor".into(), "#b08850"));
        assert_eq!(colors[2], ("0603 chip inductor".into(), "#3e3e42"));
        assert_eq!(colors[3], ("0603 chip LED".into(), "#efe8b8"));
        // A capacitor is thicker than a resistor of its size.
        let c = recognize("C1", "", &pads).unwrap();
        let r = recognize("R1", "", &pads).unwrap();
        assert!(extent(&written(&c.body)).1[2] > extent(&written(&r.body)).1[2]);
    }

    #[test]
    fn a_parts_height_raises_or_lowers_the_body_only() {
        let pads = [smd(-0.8, 0.0, 0.9, 1.0), smd(0.8, 0.0, 0.9, 1.0)];
        let r = recognize("R1", "", &pads).unwrap();
        let tall = r.with_height(1.25).unwrap();
        let (lo, hi) = extent(&written(&tall.body));
        let (r_lo, r_hi) = extent(&written(&r.body));
        assert!((hi[2] - 1.25).abs() < 1e-9 && (tall.height() - 1.25).abs() < 1e-9);
        // The outline seen from above, the underside and the leads stay.
        assert_eq!((lo, [hi[0], hi[1]]), (r_lo, [r_hi[0], r_hi[1]]));
        assert_eq!(tall.leads, r.leads);
        assert!((r.with_height(0.2).unwrap().height() - 0.2).abs() < 1e-9);
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(r.with_height(bad).is_err(), "{bad}");
        }
        // Not above the underside of a body standing off the board.
        let soic = Standard {
            body: vec![centered(0.0, 0.0, 4.0, 5.0, (0.1, 1.5))],
            ..r.clone()
        };
        assert!(soic.with_height(0.05).is_err());
    }

    #[test]
    fn a_height_below_the_leads_cuts_upright_leads_and_refuses_gull_wings() {
        // A chip's terminations are as tall as its body: a lower part cuts them too.
        let pads = [smd(-0.8, 0.0, 0.9, 1.0), smd(0.8, 0.0, 0.9, 1.0)];
        let r = recognize("R1", "", &pads).unwrap();
        let low = r.with_height(0.2).unwrap();
        let top = |solids: &[Solid]| extent(&written(solids)).1[2];
        assert!((top(&low.leads) - 0.2).abs() < 1e-9 && (top(&low.body) - 0.2).abs() < 1e-9);
        // A taller part keeps the terminations as they are.
        assert_eq!(r.with_height(1.25).unwrap().leads, r.leads);
        // SOIC-8's gull wings rise to about half the body: a height below them is refused,
        // one above them keeps them.
        let s = recognize("U1", "", &dual_pads(8, 1.27, 5.3, 1.5, 0.6)).unwrap();
        let lead_top = s.leads.iter().map(sideways_top).fold(0.0, f64::max);
        assert!((lead_top - top(&s.leads)).abs() < 1e-9, "{lead_top}");
        assert!(lead_top > 0.3 && lead_top < s.height(), "{lead_top}");
        let why = s.with_height(lead_top - 0.05).unwrap_err();
        assert!(why.contains("below the top of the leads"), "{why}");
        assert_eq!(s.with_height(lead_top + 0.05).unwrap().leads, s.leads);
    }

    #[test]
    fn the_footprint_name_picks_the_size_near_a_dividing_line_and_refuses_lookalikes() {
        // 1.86 mm apart is 0805 by the pads; the name says 0603, and the pads allow it.
        let pads = [smd(-0.93, 0.0, 0.9, 1.0), smd(0.93, 0.0, 0.9, 1.0)];
        assert_eq!(
            recognize("R1", "", &pads).unwrap().package,
            "0805 chip resistor"
        );
        assert_eq!(
            recognize("R1", "R0603", &pads).unwrap().package,
            "0603 chip resistor"
        );
        // 3.3 mm apart is 1206, but a SOD-123 diode has pads there too.
        let diode = [smd(-1.65, 0.0, 1.0, 1.2), smd(1.65, 0.0, 1.0, 1.2)];
        // An unnamed D1 is not taken for a chip: nothing says it is an LED.
        assert!(recognize("D1", "", &diode).is_none());
        assert_eq!(
            recognize("R1", "", &diode).unwrap().package,
            "1206 chip resistor"
        );
        assert!(recognize("D1", "SOD-123", &diode).is_none());
        // Two pads that are not a chip: too far apart, or not in line, or not alike.
        assert!(recognize(
            "R1",
            "",
            &[smd(-3.0, 0.0, 1.0, 1.0), smd(3.0, 0.0, 1.0, 1.0)]
        )
        .is_none());
        assert!(recognize(
            "R1",
            "",
            &[smd(-0.8, 0.0, 0.9, 1.0), smd(0.8, 1.0, 0.9, 1.0)]
        )
        .is_none());
        assert!(recognize(
            "R1",
            "",
            &[smd(-0.8, 0.0, 0.9, 1.0), smd(0.8, 0.0, 0.3, 0.3)]
        )
        .is_none());
    }

    fn sot_pads(n: usize, sep: f64) -> Vec<StdPad> {
        let top = |x: f64| smd(x, sep / 2.0, 0.6, 1.0);
        let bottom = |x: f64| smd(x, -sep / 2.0, 0.6, 1.0);
        match n {
            3 => vec![bottom(-0.95), bottom(0.95), top(0.0)],
            5 => vec![
                bottom(-0.95),
                bottom(0.0),
                bottom(0.95),
                top(-0.95),
                top(0.95),
            ],
            _ => vec![
                bottom(-0.95),
                bottom(0.0),
                bottom(0.95),
                top(-0.95),
                top(0.0),
                top(0.95),
            ],
        }
    }

    #[test]
    fn sot23_with_three_five_and_six_pads() {
        for (n, sep, leads) in [(3, 2.3, 3), (5, 2.6, 5), (6, 2.6, 6)] {
            let s = recognize("Q1", "", &sot_pads(n, sep)).unwrap();
            assert_eq!(s.package, format!("SOT-23-{n}"));
            assert_eq!((s.body.len(), s.leads.len()), (1, leads));
            assert_closed(&s);
            // The body is 2.9 mm long along the rows and the leads reach their tip span across.
            let (lo, hi) = extent(&written(&s.body));
            assert!((hi[0] - lo[0] - if n == 3 { 2.92 } else { 2.90 }).abs() < 1e-6);
            let (lo, hi) = extent(&written(&s.leads));
            assert!(
                near(hi[1] - lo[1], if n == 3 { 2.4 } else { 2.8 }),
                "{lo:?} {hi:?}"
            );
            assert!(near(lo[2], 0.0), "the feet stand on the board");
        }
        // The same part turned a quarter turn.
        let turned: Vec<StdPad> = sot_pads(5, 2.6)
            .iter()
            .map(|p| smd(-p.y, p.x, p.h, p.w))
            .collect();
        let s = recognize("Q1", "", &turned).unwrap();
        assert_eq!(s.package, "SOT-23-5");
        let (lo, hi) = extent(&written(&s.leads));
        assert!(near(hi[0] - lo[0], 2.8), "{lo:?} {hi:?}");
        assert_closed(&s);
        // Pitch 0.65 is not a SOT-23.
        let sc70 = [
            smd(-0.65, 1.0, 0.4, 0.6),
            smd(0.65, 1.0, 0.4, 0.6),
            smd(0.0, -1.0, 0.4, 0.6),
        ];
        assert!(recognize("Q1", "", &sc70).is_none());
    }

    fn dual_pads(n: usize, pitch: f64, sep: f64, len: f64, width: f64) -> Vec<StdPad> {
        let per = n / 2;
        let x0 = -(per as f64 - 1.0) * pitch / 2.0;
        let mut v = Vec::new();
        for i in 0..per {
            let x = x0 + i as f64 * pitch;
            v.push(smd(x, sep / 2.0, width, len));
            v.push(smd(x, -sep / 2.0, width, len));
        }
        v
    }

    #[test]
    fn soic_and_tssop_with_their_pin_counts() {
        for (n, name) in [(8, "SOIC-8"), (14, "SOIC-14"), (16, "SOIC-16")] {
            let s = recognize("U1", "", &dual_pads(n, 1.27, 5.3, 1.5, 0.6)).unwrap();
            assert_eq!(s.package, name);
            assert_eq!(s.leads.len(), n);
            assert_closed(&s);
            let (lo, hi) = extent(&written(&s.leads));
            assert!(near(hi[1] - lo[1], 6.0), "{lo:?} {hi:?}");
        }
        for (n, length) in [
            (8, 3.0),
            (14, 5.0),
            (16, 5.0),
            (20, 6.5),
            (24, 7.8),
            (28, 9.7),
        ] {
            let s = recognize("U1", "", &dual_pads(n, 0.65, 5.7, 1.5, 0.4)).unwrap();
            assert_eq!(s.package, format!("TSSOP-{n}"));
            assert_closed(&s);
            let (lo, hi) = extent(&written(&s.body));
            assert!(
                near(hi[0] - lo[0], length) && near(hi[1] - lo[1], 4.4),
                "{n}"
            );
        }
        // Rows running along y.
        let turned: Vec<StdPad> = dual_pads(8, 1.27, 5.3, 1.5, 0.6)
            .iter()
            .map(|p| smd(p.y, p.x, p.h, p.w))
            .collect();
        let s = recognize("U1", "", &turned).unwrap();
        assert_eq!(s.package, "SOIC-8");
        let (lo, hi) = extent(&written(&s.leads));
        assert!(near(hi[0] - lo[0], 6.0), "{lo:?} {hi:?}");
        assert_closed(&s);
        // A pin count the standard does not list is not recognized.
        assert!(recognize("U1", "", &dual_pads(12, 1.27, 5.3, 1.5, 0.6)).is_none());
    }

    fn quad_pads(per_side: usize, pitch: f64, ring: f64, len: f64, width: f64) -> Vec<StdPad> {
        let x0 = -(per_side as f64 - 1.0) * pitch / 2.0;
        let mut v = Vec::new();
        for i in 0..per_side {
            let t = x0 + i as f64 * pitch;
            v.push(smd(-ring, t, len, width));
            v.push(smd(ring, t, len, width));
            v.push(smd(t, -ring, width, len));
            v.push(smd(t, ring, width, len));
        }
        v
    }

    #[test]
    fn tqfp_and_lqfp_in_their_pin_counts() {
        for (per, pitch, ring, n, body) in [
            (8, 0.8, 4.2, 32, 7.0),
            (11, 0.8, 5.7, 44, 10.0),
            (12, 0.5, 4.2, 48, 7.0),
            (16, 0.5, 5.7, 64, 10.0),
        ] {
            let s = recognize("U1", "", &quad_pads(per, pitch, ring, 1.5, 0.3)).unwrap();
            assert_eq!(s.package, format!("TQFP-{n} ({body:.0} x {body:.0} mm)"));
            assert_eq!((s.body.len(), s.leads.len()), (1, n));
            assert_closed(&s);
            let (lo, hi) = extent(&written(&s.leads));
            assert!(near(hi[0] - lo[0], body + 2.0) && near(hi[1] - lo[1], body + 2.0));
        }
        // A low-profile name makes the body thicker.
        let s = recognize("U1", "LQFP-48", &quad_pads(12, 0.5, 4.2, 1.5, 0.3)).unwrap();
        assert!(s.package.starts_with("LQFP-48"));
        let (lo, hi) = extent(&written(&s.body));
        assert!(near(hi[2] - lo[2], 1.4));
    }

    #[test]
    fn qfn_follows_the_ring_of_pads_and_gets_an_exposed_pad() {
        let mut pads = quad_pads(4, 0.5, 1.5, 0.8, 0.25);
        let s = recognize("U1", "", &pads).unwrap();
        assert_eq!(s.package, "QFN-16 (3.0 x 3.0 mm)");
        assert_eq!(s.leads.len(), 16);
        assert_closed(&s);
        pads.push(smd(0.0, 0.0, 1.8, 1.8));
        let s = recognize("U1", "", &pads).unwrap();
        assert_eq!(s.package, "QFN-16 (3.0 x 3.0 mm)");
        assert_eq!(s.leads.len(), 17, "the exposed pad");
        assert_closed(&s);
        // The same ring of pads, long ones, with no exposed pad and a QFN name stays a QFN.
        let long = quad_pads(4, 0.5, 1.5, 1.2, 0.25);
        assert!(recognize("U1", "QFN-16", &long)
            .unwrap()
            .package
            .starts_with("QFN-16"));
    }

    #[test]
    fn dfn_is_two_rows_of_short_pads_close_together() {
        let mut pads = dual_pads(8, 0.65, 2.9, 0.8, 0.3);
        pads.push(smd(0.0, 0.0, 1.6, 2.2));
        let s = recognize("U1", "", &pads).unwrap();
        assert_eq!(s.package, "DFN-8 (3.0 x 3.0 mm)");
        assert_eq!(s.leads.len(), 9);
        assert_closed(&s);
    }

    #[test]
    fn pin_headers_of_one_and_two_rows() {
        let one: Vec<StdPad> = (0..4).map(|i| thru(i as f64 * 2.54, 0.0)).collect();
        let s = recognize("J1", "", &one).unwrap();
        assert_eq!(s.package, "1x4 pin header, 2.54 mm");
        assert_eq!((s.body.len(), s.leads.len()), (1, 4));
        assert_closed(&s);
        let (lo, hi) = extent(&written(&s.body));
        assert!(near(hi[0] - lo[0], 4.0 * 2.54) && near(hi[1] - lo[1], 2.54));
        let (lo, hi) = extent(&written(&s.leads));
        assert!(near(lo[2], -3.0) && near(hi[2], 8.5));
        let two: Vec<StdPad> = (0..3)
            .flat_map(|i| [thru(0.0, i as f64 * 2.54), thru(2.54, i as f64 * 2.54)])
            .collect();
        let s = recognize("P1", "", &two).unwrap();
        assert_eq!(s.package, "2x3 pin header, 2.54 mm");
        assert_eq!(s.leads.len(), 6);
        assert_closed(&s);
        // The same pads on a part that is not a connector, or at another pitch, are not one.
        assert!(recognize("R1", "AXIAL", &one).is_none());
        let wide: Vec<StdPad> = (0..4).map(|i| thru(i as f64 * 5.08, 0.0)).collect();
        assert!(recognize("J1", "", &wide).is_none());
    }

    #[test]
    fn header_names_refuse_other_connector_families() {
        let jst = "Connector_JST:JST_XH_B4B-XH-A_1x04_P2.50mm_Vertical";
        for pitch in [2.50, 2.54] {
            let pads: Vec<StdPad> = (0..4).map(|i| thru(f64::from(i) * pitch, 0.0)).collect();
            assert!(recognize("J1", jst, &pads).is_none(), "{pitch}");
        }
        let pads: Vec<StdPad> = (0..4).map(|i| thru(f64::from(i) * 2.54, 0.0)).collect();
        for name in [
            "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical",
            "PinHeader_1x04_P2.54mm_Vertical",
            "Header",
            "Conn_01x04",
        ] {
            assert_eq!(
                recognize("J1", name, &pads).unwrap().package,
                "1x4 pin header, 2.54 mm",
                "{name}"
            );
        }
        // Every refusal also applies at header pitch, including names in mixed case.
        for family in HEADER_LOOKALIKES {
            let name = format!("Conn_{}_1x04", family.to_ascii_uppercase());
            assert!(recognize("J1", &name, &pads).is_none(), "{name}");
        }
        let idc: Vec<StdPad> = (0..5)
            .flat_map(|i| {
                [
                    thru(f64::from(i) * 2.54, 0.0),
                    thru(f64::from(i) * 2.54, 2.54),
                ]
            })
            .collect();
        assert!(recognize(
            "J1",
            "Connector_IDC:IDC-Header_2x05_P2.54mm_Vertical_Box",
            &idc
        )
        .is_none());
    }

    #[test]
    fn header_pitch_and_row_spacing_exclude_2_50_mm_connectors() {
        // Distances from 2.54 mm: 2.555 differs by 0.015 (accepted); 2.57 by 0.03
        // and 2.50 by 0.04 (refused). Check each spacing independently in both orientations.
        for (spacing, accepted) in [(2.54, true), (2.555, true), (2.57, false), (2.50, false)] {
            for horizontal in [true, false] {
                let pad = |along, cross| {
                    if horizontal {
                        thru(along, cross)
                    } else {
                        thru(cross, along)
                    }
                };
                let one: Vec<StdPad> = (0..4).map(|i| pad(f64::from(i) * spacing, 0.0)).collect();
                assert_eq!(recognize("J1", "Header", &one).is_some(), accepted);
                for (pitch, separation) in [(spacing, 2.54), (2.54, spacing)] {
                    let two: Vec<StdPad> = (0..5)
                        .flat_map(|i| {
                            [
                                pad(f64::from(i) * pitch, 0.0),
                                pad(f64::from(i) * pitch, separation),
                            ]
                        })
                        .collect();
                    assert_eq!(
                        recognize("J1", "Header", &two).is_some(),
                        accepted,
                        "pitch {pitch}, separation {separation}, horizontal {horizontal}"
                    );
                }
            }
        }
    }

    #[test]
    fn what_is_not_a_known_package_is_not_recognized() {
        assert!(recognize("U1", "", &[]).is_none());
        assert!(recognize("U1", "", &[smd(0.0, 0.0, 1.0, 1.0)]).is_none());
        assert!(recognize(
            "U1",
            "",
            &[smd(f64::NAN, 0.0, 1.0, 1.0), smd(1.0, 0.0, 1.0, 1.0)]
        )
        .is_none());
        let scatter = [
            smd(0.0, 0.0, 1.0, 1.0),
            smd(3.7, 1.1, 1.0, 1.0),
            smd(-2.0, 4.0, 1.0, 1.0),
            smd(5.0, -3.0, 1.0, 1.0),
        ];
        assert!(recognize("U1", "", &scatter).is_none());
    }

    #[test]
    fn chip_lookalikes_are_refused_by_designator_and_name() {
        let pads = [smd(-0.8, 0.0, 0.9, 1.0), smd(0.8, 0.0, 0.9, 1.0)];
        for d in [
            "CN1", "CON1", "J1", "P1", "SW1", "TP1", "Y1", "U1", "D1", "F1", "REF",
        ] {
            assert!(recognize(d, "", &pads).is_none(), "{d}");
        }
        for name in ["CAPPM3216", "CAPP_5x5", "C_POL_0603", "DIOM5226"] {
            assert!(recognize("C1", name, &pads).is_none(), "{name}");
        }
        // A letter prefix needs its digit: "RN" and "CAL" are not R and C.
        assert!(recognize("RN", "", &pads).is_none());
        // "led" counts as a word's start, not inside a word.
        for name in [
            "led",
            "LED3",
            "ledchip",
            "D_LED_0603",
            "Package:led-0805",
            "chipled_1206",
            "SMDLED",
            "smtled0603",
            "x_smartled",
            "RGBLED-5050",
            "PowerLed",
            "StatusLED",
            "0603LED",
            "Status0603Led",
            "MicroLED_0402",
        ] {
            assert!(names_led(name), "{name}");
        }
        for name in [
            "D_0603_Filled",
            "sealed",
            "controlled",
            "pulled_up",
            "OLED_128x64",
            "SOLEDAD",
            "angled",
            "FILLED",
            "redled",
            "0603led",
            "oLED_128x64",
            "AMoLED",
            "",
        ] {
            assert!(!names_led(name), "{name}");
        }
        assert_eq!(
            recognize("D1", "LED_0603", &pads).unwrap().package,
            "0603 chip LED"
        );
        assert!(recognize("D1", "SOLEDAD", &pads).is_none());
        // The name reaches the check as the file writes it.
        assert_eq!(
            recognize("D1", "PowerLed_0603", &pads).unwrap().package,
            "0603 chip LED"
        );
        // The name stands in for a designator that says nothing.
        assert_eq!(
            recognize("Z1", "CAPC1608X90", &pads).unwrap().package,
            "0603 chip capacitor"
        );
    }

    #[test]
    fn parts_with_too_many_pads_or_too_wide_a_ring_are_not_looked_at() {
        // A 200 mm ring of QFN-like pads is no package, even named one.
        let ring = quad_pads(4, 0.5, 100.0, 0.8, 0.25);
        assert!(recognize("U1", "QFN-16", &ring).is_none());
        // Long pads are no QFN either.
        assert!(recognize("U1", "QFN-16", &quad_pads(4, 0.5, 1.5, 2.0, 0.25)).is_none());
        // A part with 20000 pads is refused before anything is compared.
        let board = Board {
            components: vec![Placement {
                models_hidden: false,
                footprint_library: None,
                hidden_models: Vec::new(),
                source_kind: String::new(),
                designator: "U1".into(),
                footprint: String::new(),
                at: Point { x: 0.0, y: 0.0 },
                rotation_deg: 0.0,
                side: Side::Top,
                models: Vec::new(),
                comment: String::new(),
                fitted: true,
                height: None,
                properties: Default::default(),
            }],
            copper: (0..20_000)
                .map(|i| CopperItem::Pad {
                    number: None,
                    net: None,
                    inner: Vec::new(),
                    bottom: None,
                    layer: 0,
                    at: Point {
                        x: f64::from(i) * 0.5,
                        y: 0.0,
                    },
                    shape: board_model::PadShape::Rectangle,
                    size_x: 0.3,
                    size_y: 0.3,
                    rotation_deg: 0.0,
                    hole: None,
                    plated: false,
                    owner: Some("U1".into()),
                    tented: [None, None],
                    mask_expansion: [None, None],
                })
                .collect(),
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        assert!(recognizer.recognize(&board.components[0]).is_none());
    }

    #[test]
    fn fine_pitch_gull_wing_packages_are_not_dfns() {
        // An 8-pad, 0.65 mm pitch, 4 mm row distance part (MSOP-like): no exposed pad, no DFN
        // name, so no body; with the name that says so, a DFN.
        let pads = dual_pads(8, 0.65, 2.9, 0.8, 0.3);
        assert!(recognize("U1", "", &pads).is_none());
        assert!(recognize("U1", "MSOP-8", &pads).is_none());
        assert_eq!(
            recognize("U1", "DFN-8", &pads).unwrap().package,
            "DFN-8 (3.0 x 3.0 mm)"
        );
        // SC-70 style: three pads at 0.65 mm are not a SOT-23 and not a DFN.
        let sc70 = [
            smd(-0.65, 1.0, 0.4, 0.6),
            smd(0.65, 1.0, 0.4, 0.6),
            smd(0.0, -1.0, 0.4, 0.6),
        ];
        assert!(recognize("Q1", "SC-70", &sc70).is_none());
    }

    #[test]
    fn a_soic_with_an_exposed_pad_says_it_is_not_drawn_and_tqfp_keeps_its_height() {
        let mut pads = dual_pads(8, 1.27, 5.3, 1.5, 0.6);
        pads.push(smd(0.0, 0.0, 2.4, 3.0));
        let s = recognize("U1", "", &pads).unwrap();
        assert_eq!(s.package, "SOIC-8");
        assert_eq!(s.notes, ["its exposed pad is not drawn"]);
        assert!(recognize("U1", "", &dual_pads(8, 1.27, 5.3, 1.5, 0.6))
            .unwrap()
            .notes
            .is_empty());
        // A 14 mm body named TQFP stays 1.0 mm thick; named nothing it is 1.4; LQFP 1.4.
        for (name, thick) in [("TQFP-64", 1.0), ("", 1.4), ("LQFP-64", 1.4)] {
            let s = recognize("U1", name, &quad_pads(16, 0.8, 7.2, 1.5, 0.4)).unwrap();
            let (lo, hi) = extent(&written(&s.body));
            assert!(near(hi[2] - lo[2], thick), "{name}");
        }
    }

    #[test]
    fn header_pins_stay_inside_small_plated_holes_and_pads_are_rounded() {
        let mut small: Vec<StdPad> = (0..2).map(|i| thru(f64::from(i) * 2.54, 0.0)).collect();
        for p in &mut small {
            p.drill = 0.8;
        }
        let s = recognize("J1", "", &small).unwrap();
        assert_eq!(s.notes.len(), 1, "{:?}", s.notes);
        let (lo, hi) = extent(&written(&s.leads));
        // Half the diagonal of the pin: no more than the bore (0.4 - 0.025) less 0.01.
        let side = (hi[0] - lo[0]).min(hi[1] - lo[1]);
        assert!(
            side * std::f64::consts::SQRT_2 / 2.0 <= 0.365 + 1e-9,
            "{side}"
        );
        // A drill with no room for a pin is no header.
        for p in &mut small {
            p.drill = 0.3;
        }
        assert!(recognize("J1", "", &small).is_none());
    }
}
