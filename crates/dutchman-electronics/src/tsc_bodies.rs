//! The generic 3D bodies of tscircuit parts, as exact solids.
//!
//! A tscircuit board does not carry a 3D model for a part drawn from a footprint string
//! (`soic8`, `res0603`, `pinrow4_female`, ...): tscircuit builds the body when it shows or
//! exports the board. This module builds the same bodies, a port of the body generator of
//! jscad-electronics (`lib/*.tsx` and `lib/materials.ts`), which tscircuit uses for that. The
//! footprint strings' default sizes (pin pitch, lead length, body width) are those of
//! tscircuit's footprinter.
//!
//! Sources, both MIT, Copyright (c) 2024 tscircuit Inc.: github.com/tscircuit/jscad-electronics
//! at commit 92900cbe9f8ca21981c398da21d1e744cdef3b1d, and github.com/tscircuit/footprinter. The
//! notices are in `THIRD-PARTY-tscircuit.md`.
//!
//! What differs from the source, each said in a note where it applies: a body is a solid of
//! planar faces and extrusions written to STEP, not a mesh; a pin-1 dimple is a round pit whose
//! center is moved into the flat top of the body when jscad's lies on the sloped edge; the
//! entry flare of a female header socket and the 0.02 mm rounding of an LED body are left
//! square; and the metal finish is as non-metallic as everywhere else in this package (see
//! `colors.rs`), with materials.ts's roughness.

use std::collections::{BTreeMap, BTreeSet};

use board_step::{Polyhedron, Shape};

mod geometry;
#[cfg(test)]
mod tests;

use geometry::{
    box_corners, contour, cuboid, cuboid_at, cut, expanded_stroke, hull, lead, pit, shift, slab,
    tube, turn_x, Lead, Toward, V3,
};

/// How rough the molded plastic is (materials.ts `moldedPlastic`).
const PLASTIC: f64 = 0.7;
/// A tinned lead (`tinnedLead`).
const TIN: f64 = 0.55;
/// A gold contact (`goldContact`).
const GOLD: f64 = 0.25;
/// What jscad draws with no color given, and tscircuit's own view shows white.
const UNCOLORED: &str = "#ffffff";

/// The most pins a generic body is drawn for.
const MAX_PINS: usize = 256;

/// One color of a body: its solids, with the color and roughness.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// What the group is: "" for the main body, then `leads`, `pins`, `marking`, `lens`. The
    /// part of the group is named "<designator> <label>".
    pub label: &'static str,
    pub shapes: Vec<Shape>,
    pub color: String,
    pub roughness: f64,
}

/// The generic body of a footprint string: groups of solids in the part's frame (z up from the
/// board face, the origin at the footprint's center).
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// What it is, such as "0603 chip" or "SOIC-8".
    pub package: String,
    pub groups: Vec<Group>,
    /// Things drawn differently from the source, for an Info note on the parts.
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// The footprint string
// ---------------------------------------------------------------------------------------------

/// The names of the footprints with a body, longest first, so `sod123fl` is not `sod123`.
const NAMES: &[&str] = &[
    "pinheader",
    "pinrow",
    "sod123fl",
    "sod123f",
    "sod123w",
    "sod123",
    "sot223",
    "sot23",
    "diode",
    "tssop",
    "tqfp",
    "lqfp",
    "msop",
    "soic",
    "res",
    "cap",
    "led",
    "qfn",
    "qfp",
    "dip",
];

/// Options that name something other than a size and change no body.
const IGNORED: &[&str] = &[
    "nonpolarized",
    "polarized",
    "anodepin",
    "cathodepin",
    "nosquareplating",
    "nopin",
    "silkscreen",
    "pinlabel",
    "nopinlabels",
    "faceup",
];

/// A parsed footprint string such as `soic8_w7.5mm`, `pinrow6_p2.54`, `cap0603_nonpolarized`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Footprint {
    /// `soic`, `pinrow`, ...; empty for a bare chip size (`0402`).
    name: &'static str,
    /// What follows the name in its first part: the pin count, or a chip size (`0603`).
    count: String,
    /// A bare number option (`sot23_5`).
    pins: Option<usize>,
    /// Sizes in mm: `p` pitch, `w` width, `pl` lead length, `pw` lead width, `rows`.
    numbers: BTreeMap<String, f64>,
    flags: BTreeSet<String>,
    color: Option<String>,
    /// Options this module does not understand.
    unknown: Vec<String>,
}

/// A number with an optional unit: `2.54mm`, `0.1in`, `40mil`, `5`, in mm.
fn quantity(text: &str) -> Option<f64> {
    let (number, unit) = if let Some(n) = text.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = text.strip_suffix("mil") {
        (n, 0.0254)
    } else if let Some(n) = text.strip_suffix("in") {
        (n, 25.4)
    } else {
        (text, 1.0)
    };
    let value = number.parse::<f64>().ok()? * unit;
    (value.is_finite() && value > 0.0 && value < 1_000.0).then_some(value)
}

impl Footprint {
    fn parse(footprint: &str) -> Option<Footprint> {
        let lower = footprint.trim().to_ascii_lowercase();
        let mut parts = lower.split('_');
        let first = parts.next()?;
        let mut out = Footprint::default();
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        if digits(first) {
            out.count = first.into();
        } else {
            let (name, rest) = NAMES
                .iter()
                .find_map(|name| first.strip_prefix(name).map(|rest| (*name, rest)))?;
            if !(rest.is_empty() || digits(rest)) {
                return None;
            }
            out.name = name;
            out.count = rest.into();
        }
        for part in parts {
            if let Some(color) = part
                .strip_prefix("color(")
                .and_then(|c| c.strip_suffix(')'))
            {
                out.color = Some(color.into());
            } else if digits(part) {
                out.pins = part.parse().ok();
            } else if matches!(part, "female" | "male" | "invert" | "smd" | "rightangle") {
                out.flags.insert(part.into());
            } else if IGNORED.iter().any(|i| part.starts_with(i)) {
                // No size in it.
            } else {
                let split = part
                    .find(|c: char| c.is_ascii_digit() || c == '.')
                    .unwrap_or(part.len());
                let (key, value) = part.split_at(split);
                match (key, quantity(value)) {
                    ("p" | "w" | "h" | "pl" | "pw" | "rows", Some(v)) => {
                        out.numbers.insert(key.into(), v);
                    }
                    _ => out.unknown.push(part.into()),
                }
            }
        }
        Some(out)
    }

    fn number(&self, key: &str) -> Option<f64> {
        self.numbers.get(key).copied()
    }

    /// The pin count: the number after the name.
    fn pin_count(&self) -> Option<usize> {
        self.count
            .parse()
            .ok()
            .filter(|n| (1..=MAX_PINS).contains(n))
    }
}

/// A color as `#rrggbb`: a `#rgb` or `#rrggbb` value, or a CSS color name.
fn css_color(text: &str) -> Option<String> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        return match hex.len() {
            6 if hex.chars().all(|c| c.is_ascii_hexdigit()) => Some(format!("#{hex}")),
            3 if hex.chars().all(|c| c.is_ascii_hexdigit()) => {
                let long: String = hex.chars().flat_map(|c| [c, c]).collect();
                Some(format!("#{long}"))
            }
            _ => None,
        };
    }
    let hex = match text.as_str() {
        "black" => "000000",
        "white" => "ffffff",
        "red" => "ff0000",
        "green" => "008000",
        "blue" => "0000ff",
        "yellow" => "ffff00",
        "orange" => "ffa500",
        "purple" => "800080",
        "pink" => "ffc0cb",
        "brown" => "a52a2a",
        "gray" | "grey" => "808080",
        "cyan" | "aqua" => "00ffff",
        "magenta" | "fuchsia" => "ff00ff",
        "lime" => "00ff00",
        "gold" => "ffd700",
        "silver" => "c0c0c0",
        "navy" => "000080",
        "teal" => "008080",
        "maroon" => "800000",
        "olive" => "808000",
        _ => return None,
    };
    Some(format!("#{hex}"))
}

// ---------------------------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------------------------

fn group(label: &'static str, shapes: Vec<Shape>, color: &str, roughness: f64) -> Group {
    Group {
        label,
        shapes,
        color: color.into(),
        roughness,
    }
}

/// jscad-electronics' `ChipBody`: a molded body that swells from its foot to its full size
/// partway up and tapers to its top, with chamfered corners and a pin-1 dimple when asked.
#[derive(Clone, Copy, Debug)]
struct ChipBody {
    center: V3,
    /// Along x.
    width: f64,
    /// Along y.
    length: f64,
    height: f64,
    above: f64,
    taper: f64,
    face: f64,
    straight: f64,
    notch: bool,
    notch_radius: Option<f64>,
    /// Where the dimple's axis is, in the body's own frame: x, y, z of its middle.
    notch_at: Option<V3>,
    chamfer: f64,
}

impl ChipBody {
    fn new(center: V3, width: f64, length: f64, height: f64) -> ChipBody {
        ChipBody {
            center,
            width,
            length,
            height,
            above: 0.15,
            taper: 0.12,
            face: 0.75,
            straight: 0.5,
            notch: true,
            notch_radius: None,
            notch_at: None,
            chamfer: 0.0,
        }
    }

    /// The solid; a note when a wanted dimple did not fit in the top face.
    fn solid(&self, notes: &mut Vec<String>) -> Option<Shape> {
        let (w, l, h) = (self.width, self.length, self.height);
        let straight = h * self.straight;
        let taper_height = h - straight;
        let inset = w.min(l) * self.taper;
        let (face_w, face_l) = (
            (w - inset).max(w * self.face),
            (l - inset).max(l * self.face),
        );
        // Three thin slabs: the foot, the widest part, the top. Their hull is the body.
        let mut points = slab(0.0, 0.0, 0.005, face_w, face_l);
        points.extend(slab(0.0, 0.0, straight, w, l));
        points.extend(slab(0.0, 0.0, straight + taper_height, face_w, face_l));
        let mut body = hull(&points)?;
        if self.chamfer > 0.0 {
            let k = std::f64::consts::FRAC_1_SQRT_2;
            let d = (w / 2.0 + l / 2.0 - self.chamfer) * k;
            let planes: Vec<(V3, f64)> = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
                .iter()
                .map(|(sx, sy)| ([sx * k, sy * k, 0.0], d))
                .collect();
            body = cut(&body, &planes)?;
        }
        if self.notch {
            let radius = self.notch_radius.unwrap_or(w.min(l) * 0.12);
            let at = self.notch_at.unwrap_or([0.0, l / 2.0 - radius * 0.25, h]);
            // jscad's dimple is a cylinder 0.25 mm tall about its middle.
            if !pit(&mut body, (at[0], at[1]), radius, at[2] - 0.125) {
                notes.push("a pin-1 dimple did not fit in the flat top and was left out".into());
            } else if body
                .pits
                .last()
                .is_some_and(|p| (p.center[0] - at[0]).hypot(p.center[1] - at[1]) > 1e-7)
            {
                notes.push("the pin-1 dimple was moved into the flat top instead of cutting the sloped edge".into());
            }
        }
        let by = [self.center[0], self.center[1], self.center[2] + self.above];
        Some(Shape::Polyhedron(moved(body, by)))
    }
}

/// The solid moved by `by`.
fn moved(mut p: Polyhedron, by: V3) -> Polyhedron {
    for face in &mut p.faces {
        for c in face.iter_mut() {
            *c = [c[0] + by[0], c[1] + by[1], c[2] + by[2]];
        }
    }
    for hole in &mut p.pits {
        hole.center = [hole.center[0] + by[0], hole.center[1] + by[1]];
    }
    p
}

/// The solid hulled from the points, or `None`.
fn hulled(points: &[V3]) -> Option<Shape> {
    hull(points).map(Shape::Polyhedron)
}

/// Sub-assemblies come back as `None` when a solid cannot be built, which leaves the part to
/// the next kind of body.
type Built = Option<Body>;

fn body(package: impl Into<String>, groups: Vec<Group>, notes: Vec<String>) -> Built {
    Some(Body {
        package: package.into(),
        groups,
        notes,
    })
}

// ---------------------------------------------------------------------------------------------
// Chips
// ---------------------------------------------------------------------------------------------

/// A two-terminal chip: (overall length, width, height, terminal length) in mm, by EIA size
/// (jscad-electronics' `A01005` ... `A2512`).
fn chip_size(size: &str) -> Option<(f64, f64, f64, f64)> {
    Some(match size {
        "01005" => (0.4, 0.2, 0.13, 0.07),
        "0201" => (0.6, 0.3, 0.33, 0.1),
        "0402" => (1.0, 0.5, 0.5, 0.2),
        "0603" => (1.6, 0.85, 0.6, 0.3),
        "0805" => (2.0, 1.25, 0.55, 0.5),
        "1206" => (3.2, 1.6, 0.9, 0.5),
        "1210" => (3.2, 2.5, 1.0, 0.6),
        "2010" => (5.0, 2.5, 1.4, 0.6),
        "2512" => (6.3, 3.2, 1.8, 0.8),
        _ => return None,
    })
}

fn chip(size: &str, color: &str) -> Built {
    let (full, width, height, term) = chip_size(size)?;
    let inner = full - 2.0 * term;
    let half = full / 2.0;
    let body_box = cuboid(
        [-inner / 2.0, -width / 2.0, 0.0],
        [inner / 2.0, width / 2.0, height],
    );
    let ends = vec![
        cuboid(
            [half - term, -width / 2.0, 0.0],
            [half, width / 2.0, height],
        ),
        cuboid(
            [-half, -width / 2.0, 0.0],
            [term - half, width / 2.0, height],
        ),
    ];
    body(
        format!("{size} chip"),
        vec![
            group("", vec![body_box], color, PLASTIC),
            group("leads", ends, "#cccccc", TIN),
        ],
        Vec::new(),
    )
}

/// A flat-top two-contact LED (`SmdLED`).
fn smd_led(size: &str, lens: &str, notes: Vec<String>) -> Built {
    let mut notes = notes;
    let (shapes_body, ends, aperture) = if size == "0603" {
        notes.push("the 0.02 mm rounded edges of the LED body are drawn square".into());
        (
            vec![cuboid_at([0.0, 0.0, 0.31], [1.2, 0.79, 0.6])],
            [-1.0, 1.0]
                .iter()
                .map(|s| cuboid_at([s * 0.705, 0.0, 0.11], [0.21, 0.8, 0.22]))
                .collect::<Vec<_>>(),
            vec![cuboid_at([0.0, 0.0, 0.61], [0.72, 0.52, 0.01])],
        )
    } else {
        let (length, width, height, term_len) = match size {
            "0402" => (1.0, 0.5, 0.5, 0.2),
            _ => (2.0, 1.25, 0.75, 0.35),
        };
        let thickness = 0.1f64.min(height / 4.0);
        let hole = 0.02;
        (
            vec![cuboid_at(
                [0.0, 0.0, (height + thickness - hole) / 2.0],
                [length, width, height - thickness - hole],
            )],
            [-1.0, 1.0]
                .iter()
                .map(|s| {
                    cuboid_at(
                        [s * (length - term_len) / 2.0, 0.0, thickness / 2.0],
                        [term_len, width, thickness],
                    )
                })
                .collect::<Vec<_>>(),
            vec![cuboid_at(
                [0.0, 0.0, height - hole / 2.0],
                [length * 0.45, width * 0.65, hole],
            )],
        )
    };
    body(
        format!("{size} LED"),
        vec![
            group("", shapes_body, "#f0eee7", PLASTIC),
            group("leads", ends, "#c7c9ca", TIN),
            group("lens", aperture, lens, PLASTIC),
        ],
        notes,
    )
}

// ---------------------------------------------------------------------------------------------
// Gull-wing packages
// ---------------------------------------------------------------------------------------------

const LEAD_COLOR: &str = "#c4c7ca";
const MOLD_COLOR: &str = "#555555";

fn leads_group(shapes: Vec<Shape>) -> Group {
    group("leads", shapes, LEAD_COLOR, TIN)
}

/// The leads of a small-outline body: two rows, `tip_x` out from the middle, one lead for each
/// pair of pins.
fn rows(spec: &Lead, tip_x: f64, z: f64, pins: usize, pitch: f64) -> Vec<Shape> {
    let per_side = pins.div_ceil(2);
    let offset = per_side.saturating_sub(1) as f64 * pitch / 2.0;
    let mut leads = Vec::new();
    for i in 0..per_side {
        let y = i as f64 * pitch - offset;
        leads.push(lead(spec, [-tip_x, y, z], Toward::East));
        leads.push(lead(spec, [tip_x, y, z], Toward::West));
    }
    leads
}

/// A molded body and its leads as a part.
fn molded(b: &ChipBody, leads: Vec<Shape>, package: String) -> Built {
    let mut notes = Vec::new();
    let solid = b.solid(&mut notes)?;
    body(
        package,
        vec![
            group("", vec![solid], MOLD_COLOR, PLASTIC),
            leads_group(leads),
        ],
        notes,
    )
}

fn soic(f: &Footprint, pins: usize) -> Built {
    let width = f.number("w").unwrap_or(5.3);
    let pitch = f.number("p").unwrap_or(1.27);
    let lead_width = f.number("pw").unwrap_or(0.6);
    let lead_len = f.number("pl").unwrap_or(1.0);
    let per_side = pins.div_ceil(2);
    let full = pitch * per_side.saturating_sub(1) as f64 + lead_width + 0.2;
    let thickness = 0.25;
    let spec = Lead {
        width: lead_width,
        thickness,
        contact: lead_len / 2.0,
        distance: lead_len + 0.3,
        height: 0.8,
        curve: None,
    };
    let b = ChipBody::new([0.0, 0.0, thickness / 2.0], width * 0.55, full, 1.0);
    let leads = rows(&spec, width / 2.0, thickness / 2.0, pins, pitch);
    molded(&b, leads, format!("SOIC-{pins}"))
}

fn tssop(f: &Footprint, pins: usize) -> Built {
    let width = f.number("w").unwrap_or(3.0);
    let pitch = f.number("p").unwrap_or(0.5);
    let lead_width = f.number("pw").unwrap_or(0.3);
    let lead_len = f.number("pl").unwrap_or(1.45);
    let per_side = pins.div_ceil(2);
    let small = per_side <= 4;
    let length = pitch * per_side.saturating_sub(1) as f64 + if small { 1.5 } else { 1.15 };
    let visual = width - if small { 0.66 } else { 0.58 };
    let thickness = 0.15;
    let height = 1.22;
    let contact = lead_len * 0.5;
    let reach = contact + 0.22f64.max(0.4f64.min(lead_len * 0.65));
    let spec = Lead {
        width: lead_width,
        thickness,
        contact,
        distance: reach,
        height: 0.8,
        curve: Some(reach * 0.1),
    };
    let inset = (visual.min(length) * 0.18).min(1.0);
    let radius = (visual.min(length) * 0.12).min(0.45);
    let mut b = ChipBody::new([0.0, 0.0, 0.0], visual, length, height);
    b.notch_radius = Some(radius);
    b.notch_at = Some([
        -(visual / 2.0 - inset - 0.2),
        length / 2.0 - inset - 0.2,
        height,
    ]);
    let leads = rows(
        &spec,
        width / 2.0 + lead_len / 2.0,
        thickness / 2.0,
        pins,
        pitch,
    );
    molded(&b, leads, format!("TSSOP-{pins}"))
}

fn msop(f: &Footprint, pins: usize) -> Built {
    let contact = f.number("pl").unwrap_or(0.4);
    let lead_width = f.number("pw").unwrap_or(0.2);
    let pitch = f.number("p").unwrap_or(0.65);
    let width = f.number("w").unwrap_or(3.0);
    let thickness = 0.2;
    let spec = Lead {
        width: lead_width,
        thickness,
        contact,
        distance: contact + 0.4,
        height: 0.6,
        curve: None,
    };
    let mut b = ChipBody::new([0.0, 0.0, thickness / 2.0], width, width, 1.1);
    b.notch_radius = Some(0.35);
    b.above = 0.1;
    b.taper = 0.09;
    let leads = rows(
        &spec,
        width / 2.0 + contact + 0.3,
        thickness / 2.0,
        pins,
        pitch,
    );
    molded(&b, leads, format!("MSOP-{pins}"))
}

/// SOT-23 with three leads: two on the left, one on the right.
fn sot23_3(color: &str) -> Built {
    let (full_width, body_width) = (2.9, 1.3);
    let spec = Lead {
        width: 0.4,
        thickness: 0.15,
        contact: 0.4,
        distance: (full_width - body_width) / 2.0 + 0.3,
        height: 0.95,
        curve: None,
    };
    let z = 0.075;
    let leads = vec![
        lead(&spec, [-full_width / 2.0, 0.95, z], Toward::East),
        lead(&spec, [-full_width / 2.0, -0.95, z], Toward::East),
        lead(&spec, [full_width / 2.0, 0.0, z], Toward::West),
    ];
    let mut notes = Vec::new();
    let solid = ChipBody::new([0.0; 3], body_width, 2.9, 1.1).solid(&mut notes)?;
    body(
        "SOT-23",
        vec![group("", vec![solid], color, PLASTIC), leads_group(leads)],
        notes,
    )
}

/// SOT-23-5: three leads on the left, two on the right.
fn sot23_5() -> Built {
    let (full_width, body_width) = (2.8, 1.6);
    let distance = full_width - body_width;
    let spec = Lead {
        width: 0.4,
        thickness: 0.15,
        contact: 0.5,
        distance,
        height: 0.95,
        curve: None,
    };
    let (x, z) = (full_width / 2.0 + distance / 4.0, 0.075);
    let mut leads = vec![
        lead(&spec, [x, -1.0, z], Toward::West),
        lead(&spec, [x, 1.0, z], Toward::West),
    ];
    for y in [0.0, -1.0, 1.0] {
        leads.push(lead(&spec, [-x, y, z], Toward::East));
    }
    molded(
        &ChipBody::new([0.0; 3], body_width, 2.9, 1.2),
        leads,
        "SOT-23-5".into(),
    )
}

/// SOT-223: three leads on the left, one wide tab lead on the right.
fn sot223() -> Built {
    let (full_width, body_width, pitch) = (6.6, 3.5, 2.3);
    let distance = full_width - body_width;
    let thickness = 0.25;
    let narrow = Lead {
        width: 0.7,
        thickness,
        contact: 0.5,
        distance,
        height: 0.75,
        curve: None,
    };
    let tab = Lead {
        width: 3.0,
        ..narrow
    };
    let (x, z) = (full_width / 2.0 + distance / 4.0, thickness / 2.0);
    let mut leads = vec![lead(&tab, [x, 0.0, z], Toward::West)];
    for y in [0.0, -pitch, pitch] {
        leads.push(lead(&narrow, [-x, y, z], Toward::East));
    }
    let mut b = ChipBody::new([0.0; 3], body_width, 6.5, 1.7);
    b.notch = false;
    b.taper = 0.06;
    b.straight = 0.45;
    molded(&b, leads, "SOT-223".into())
}

/// SOD-123 (the Vishay 1N4148W drawing's nominal size).
fn sod123() -> Built {
    let (full_width, full_length) = (3.7, 1.55);
    let body_width = full_width - 1.0;
    let package_height = 1.175;
    let standoff = 0.1;
    let spec = Lead {
        width: 0.55,
        thickness: 0.12,
        contact: 0.25,
        distance: (full_width - body_width) / 2.0,
        height: 0.35,
        curve: Some(0.2),
    };
    let z = 0.06;
    let leads = vec![
        lead(&spec, [-full_width / 2.0, 0.0, z], Toward::East),
        lead(&spec, [full_width / 2.0, 0.0, z], Toward::West),
    ];
    let mut b = ChipBody::new([0.0; 3], body_width, full_length, package_height - standoff);
    b.above = standoff;
    b.notch = false;
    b.taper = 0.06;
    b.straight = 0.6;
    let mut notes = Vec::new();
    let solid = b.solid(&mut notes)?;
    let marking = cuboid_at(
        [-body_width / 4.0, 0.0, package_height],
        [0.45, full_length - 0.15, 0.02],
    );
    body(
        "SOD-123",
        vec![
            group("", vec![solid], "#222222", PLASTIC),
            leads_group(leads),
            group("marking", vec![marking], "#777777", PLASTIC),
        ],
        notes,
    )
}

/// The flat-lead SOD-123 variants: a box and a tapered top (a hull of both), two pads, and a
/// strip.
fn sod123_flat(variant: &str) -> Built {
    let (full_width, length, height, pad, taper, straight) = match variant {
        "sod123f" => (2.7, 1.6, 1.1, (1.0, 0.6, 0.12, 1.3), 0.2, 0.5),
        "sod123fl" => (
            2.75,
            1.8,
            1.0,
            (1.0, 0.9, 0.2, 2.75 / 2.0 - 0.075),
            0.4,
            0.2,
        ),
        _ => {
            let (bw, bl) = (2.6, 1.7);
            (
                bw,
                bl,
                1.0,
                (bw * 0.35, bl * 0.53, 0.2, bw / 2.0 - 0.075),
                0.4,
                0.2,
            )
        }
    };
    let (pad_len, pad_width, pad_thick, pad_x) = pad;
    let pads = vec![
        cuboid_at(
            [-pad_x, 0.0, pad_thick / 2.0],
            [pad_len, pad_width, pad_thick],
        ),
        cuboid_at(
            [pad_x, 0.0, pad_thick / 2.0],
            [pad_len, pad_width, pad_thick],
        ),
    ];
    let sh = height * straight;
    let mut solids: Vec<Shape> = Vec::new();
    let mut top = slab(0.0, 0.0, height, full_width - taper, length - taper);
    if variant == "sod123w" {
        // A flat lower hull, and the tapered upper one on top of it.
        let mut lower = slab(0.0, 0.0, sh, full_width - 0.05, length - 0.05);
        lower.extend(slab(0.0, 0.0, 0.01, full_width - 0.1, length - 0.1));
        solids.extend(hulled(&lower));
        let mut upper = slab(0.0, 0.0, sh, full_width, length);
        upper.append(&mut top);
        solids.extend(hulled(&upper));
    } else {
        let mut points = box_corners([0.0, 0.0, sh / 2.0], [full_width, length, sh]);
        points.append(&mut top);
        solids.extend(hulled(&points));
    }
    if solids.is_empty() {
        return None;
    }
    let mut groups = vec![
        group("", solids, "#222222", PLASTIC),
        group("leads", pads, "#cccccc", TIN),
    ];
    match variant {
        "sod123fl" => groups.push(group(
            "marking",
            vec![cuboid_at(
                [-pad_x + taper, 0.0, height],
                [pad_thick, length - taper, 0.01],
            )],
            "#777777",
            PLASTIC,
        )),
        "sod123w" => groups.push(group(
            "marking",
            vec![cuboid_at(
                [-pad_x + taper, 0.0, height],
                [pad_thick * 2.7, length - taper, 0.02],
            )],
            "#777777",
            PLASTIC,
        )),
        _ => {}
    }
    body(
        variant.to_ascii_uppercase().replace("SOD", "SOD-"),
        groups,
        Vec::new(),
    )
}

// ---------------------------------------------------------------------------------------------
// Dual in-line, quad
// ---------------------------------------------------------------------------------------------

fn dip(f: &Footprint, pins: usize) -> Built {
    if pins < 2 || !pins.is_multiple_of(2) {
        return None;
    }
    let pitch = f.number("p").unwrap_or(2.54);
    let width = f.number("w").unwrap_or(7.62);
    let per_side = pins / 2;
    let spacing = if width >= 7.0 { width } else { width + 1.22 };
    let body_width = if width >= 7.0 { spacing - 1.22 } else { width };
    const PIN_HEIGHT: f64 = 5.47;
    const ABOVE: f64 = 0.5;
    // The leg's shoulder and pin, from jscad-electronics' SVG path, scaled to 5.47 mm tall.
    let k = 5.47 / 16.0;
    let leg: Vec<(f64, f64)> = [
        (20.0, 109.0),
        (20.0, 102.0),
        (26.0, 102.0),
        (26.0, 109.0),
        (24.0, 111.0),
        (24.0, 118.0),
        (22.0, 118.0),
        (22.0, 111.0),
    ]
    .iter()
    .map(|(x, y)| ((x - 23.0) * k, (y - 102.0) * k))
    .collect();
    let bend = expanded_stroke(&[(0.0, 0.0), (-1.0, 0.0), (-1.0, -1.0)], 0.25);
    let mut legs = Vec::new();
    for i in 0..pins {
        let row = i % per_side;
        let side = if i / per_side == 0 { -1.0 } else { 1.0 };
        let x = side * spacing / 2.0;
        let y = row as f64 * pitch - (per_side as f64 - 1.0) / 2.0 * pitch;
        let z = PIN_HEIGHT / 2.0 + ABOVE;
        // The shoulder and pin: a thin plate across the row, extruded 0.25 mm along x.
        legs.push(Shape::Extrusion(board_step::Solid {
            outline: contour(
                &leg.iter()
                    .map(|(px, py)| (y + px, z - py))
                    .collect::<Vec<_>>(),
            ),
            openings: Vec::new(),
            axis: board_step::Axis::X,
            from: x - 0.125,
            to: x + 0.125,
        }));
        // The bent strap beside it, 2 mm along y.
        let toward = if x > 0.0 { 1.0 } else { -1.0 };
        legs.push(Shape::Extrusion(board_step::Solid {
            outline: contour(
                &bend
                    .iter()
                    .map(|(sx, sy)| (z - sx, x + toward * sy))
                    .collect::<Vec<_>>(),
            ),
            openings: Vec::new(),
            axis: board_step::Axis::Y,
            from: y - 1.0,
            to: y + 1.0,
        }));
    }
    let mut b = ChipBody::new(
        [0.0, 0.0, ABOVE],
        body_width,
        per_side as f64 * pitch + 0.5,
        PIN_HEIGHT - ABOVE,
    );
    b.above = ABOVE;
    let mut notes = Vec::new();
    let solid = b.solid(&mut notes)?;
    body(
        format!("DIP-{pins}"),
        vec![
            group("", vec![solid], MOLD_COLOR, PLASTIC),
            group("pins", legs, UNCOLORED, TIN),
        ],
        notes,
    )
}

/// The pin position of a quad package: (x, y, along x), jscad-electronics' `getQuadCoords`.
fn quad_pin(
    pins: usize,
    n: usize,
    (w, h): (f64, f64),
    pitch: f64,
    pad_len: f64,
    outside: bool,
) -> Option<(f64, f64, bool)> {
    let per_side = pins / 4;
    if per_side == 0 {
        return None;
    }
    let side = n / per_side;
    let pos = (n % per_side) as f64;
    let span = pitch * (per_side - 1) as f64;
    let edge = if outside {
        pad_len / 2.0
    } else {
        -pad_len / 2.0
    };
    Some(match side {
        0 => (-w / 2.0 - edge, span / 2.0 - pos * pitch, true),
        1 => (-span / 2.0 + pos * pitch, -h / 2.0 - edge, false),
        2 => (w / 2.0 + edge, -span / 2.0 + pos * pitch, true),
        _ => (span / 2.0 - pos * pitch, h / 2.0 + edge, false),
    })
}

fn qfn(f: &Footprint, pins: usize) -> Built {
    if pins < 8 || !pins.is_multiple_of(4) {
        return None;
    }
    let pitch = f.number("p").unwrap_or(0.5);
    let per_side = pins / 4;
    let size = pitch * (per_side as f64 + 4.0);
    let (w, h) = (f.number("w").unwrap_or(size), f.number("h").unwrap_or(size));
    let (pad_len, pad_width) = (
        f.number("pl").unwrap_or(0.875),
        f.number("pw").unwrap_or(0.25),
    );
    let mut pads = Vec::new();
    for n in 0..pins {
        let (x, y, along_x) = quad_pin(pins, n, (w, h), pitch, pad_len, false)?;
        let (sx, sy) = if along_x {
            (pad_len, pad_width)
        } else {
            (pad_width, pad_len)
        };
        pads.push(cuboid_at([x, y, 0.025], [sx, sy, 0.05]));
    }
    body(
        format!("QFN-{pins}"),
        vec![
            group(
                "",
                vec![cuboid_at([0.0, 0.0, 0.4], [w, h, 0.8])],
                "#808080",
                TIN,
            ),
            group("pins", pads, UNCOLORED, PLASTIC),
        ],
        Vec::new(),
    )
}

/// The four sides of leads of a quad package: `fullwidth` tip to tip, the first lead of each side.
fn quad_leads(spec: &Lead, pins: usize, pitch: f64, full: f64, z: f64) -> Vec<Shape> {
    let per_side = pins / 4;
    let offset = per_side.saturating_sub(1) as f64 * pitch / 2.0;
    let mut leads = Vec::new();
    for i in 0..per_side {
        let along = i as f64 * pitch - offset;
        leads.push(lead(spec, [-full / 2.0, along, z], Toward::East));
        leads.push(lead(spec, [full / 2.0, along, z], Toward::West));
        leads.push(lead(spec, [along, -full / 2.0, z], Toward::North));
        leads.push(lead(spec, [along, full / 2.0, z], Toward::South));
    }
    leads
}

/// The pitch, lead width, lead length and body width footprinter gives a QFP of `pins` pins.
fn qfp_defaults(pins: usize) -> (f64, f64, f64, f64) {
    let (pitch, lead_width, lead_len) = match pins {
        44 | 64 => (0.8, 0.5, 2.25),
        52 => (0.65, 0.55, 2.25),
        208 => (0.5, 0.3, 1.65),
        _ => (0.5, 0.25, 1.0),
    };
    (
        pitch,
        lead_width,
        lead_len,
        pitch * ((pins / 4) as f64 + 4.0),
    )
}

fn qfp(f: &Footprint, pins: usize) -> Built {
    if pins < 8 || !pins.is_multiple_of(4) {
        return None;
    }
    let (p0, w0, l0, b0) = qfp_defaults(pins);
    let pitch = f.number("p").unwrap_or(p0);
    let lead_width = f.number("pw").unwrap_or(w0);
    let contact_len = f.number("pl").unwrap_or(l0);
    let body_width = f.number("w").unwrap_or(if f.number("p").is_some() {
        pitch * ((pins / 4) as f64 + 4.0)
    } else {
        b0
    });
    let reach = contact_len * 0.5;
    let full = body_width + 2.0 * reach;
    let spec = Lead {
        width: lead_width,
        thickness: 0.15,
        contact: reach * 0.5,
        distance: reach,
        height: 0.8,
        curve: Some(reach * 0.18),
    };
    let leads = quad_leads(&spec, pins, pitch, full, 0.075);
    let mut b = ChipBody::new([0.0; 3], body_width, body_width, 1.5);
    b.taper = 0.03;
    b.chamfer = 0.7;
    b.notch_at = Some([-(body_width / 2.0 - 1.5), body_width / 2.0 - 1.5, 1.5]);
    b.notch_radius = Some(0.75);
    molded(&b, leads, format!("QFP-{pins}"))
}

/// tscircuit draws one 64-lead body for every `tqfp`.
fn tqfp() -> Built {
    let (pins, pitch, body_width, contact) = (64, 0.5, 9.0, 0.45);
    let full = body_width + 2.0 * contact + 0.6;
    let spec = Lead {
        width: 0.2,
        thickness: 0.25,
        contact,
        distance: (full - body_width) / 2.0 + 0.2,
        height: 0.65,
        curve: None,
    };
    let leads = quad_leads(&spec, pins, pitch, full, 0.125);
    let mut b = ChipBody::new([0.0; 3], body_width, body_width, 1.2);
    b.chamfer = 0.7;
    b.taper = 0.05;
    b.notch_at = Some([-3.5, 3.5, 1.2]);
    b.notch_radius = Some(0.6);
    let mut built = molded(&b, leads, "TQFP".into())?;
    built.notes.push(
        "tscircuit draws the same 64-lead, 9 mm body for every TQFP, whatever its pin count".into(),
    );
    Some(built)
}

fn lqfp(pins: usize) -> Built {
    if pins < 8 || !pins.is_multiple_of(4) {
        return None;
    }
    let (pitch, contact, lead_width) = (0.5, 0.6, 0.22);
    let body_width = pitch * ((pins / 4) as f64 + 4.0);
    let full = body_width + 3.3 * contact;
    let spec = Lead {
        width: lead_width,
        thickness: 0.2,
        contact,
        distance: (full - body_width) / 2.0 + 0.4,
        height: 0.8,
        curve: None,
    };
    let leads = quad_leads(&spec, pins, pitch, full + 0.72, 0.1);
    let mut b = ChipBody::new([0.0; 3], body_width, body_width, 1.5);
    b.above = 0.1;
    b.taper = 0.04;
    b.chamfer = 0.7;
    b.notch_at = Some([-(body_width / 2.0 - 1.5), body_width / 2.0 - 1.5, 1.5]);
    b.notch_radius = Some(0.75);
    molded(&b, leads, format!("LQFP-{pins}"))
}

// ---------------------------------------------------------------------------------------------
// Pin headers
// ---------------------------------------------------------------------------------------------

const PIN_METAL: &str = "#c0c0c0";

/// A hull of two boxes (a pin that tapers to its tip), or `None`.
fn tapered(a: (V3, V3), b: (V3, V3)) -> Option<Shape> {
    let mut points = box_corners(a.0, a.1);
    points.extend(box_corners(b.0, b.1));
    hulled(&points)
}

fn pin_row(f: &Footprint, pins: usize) -> Built {
    let pitch = f.number("p").unwrap_or(2.54);
    let rows = f
        .number("rows")
        .map_or(1, |r| r.round().clamp(1.0, 8.0) as usize);
    let smd = f.flags.contains("smd");
    let right_angle = f.flags.contains("rightangle");
    let invert = f.flags.contains("invert");
    let (thickness, body_height, row_spacing, short, long) = (0.63, 2.0, 2.54, 3.0, 6.0);
    let per_row = pins.div_ceil(rows);
    let x0 = -(per_row.saturating_sub(1) as f64) / 2.0 * pitch;
    let through = !smd && !right_angle;
    let flipped = if through { !invert } else { invert };
    let flip = |z: f64| if flipped { -z + body_height } else { z };
    let (mut bodies, mut metal) = (Vec::new(), Vec::new());
    for i in 0..pins {
        let (row, col) = (i / per_row, i % per_row);
        let x = x0 + col as f64 * pitch;
        let y = ((rows - 1) as f64 / 2.0 - row as f64) * row_spacing;
        bodies.push(cuboid_at(
            [
                x,
                y + if right_angle { -3.0 } else { 0.0 },
                flip(body_height / 2.0),
            ],
            [2.54, 2.54, body_height],
        ));
        if smd {
            let spec = Lead {
                width: thickness,
                thickness,
                contact: 2.0,
                distance: 3.0,
                height: thickness,
                curve: None,
            };
            metal.push(lead(&spec, [x, y + 1.0, thickness / 2.0], Toward::South));
        } else {
            metal.extend(tapered(
                (
                    [x, y, flip(body_height * 0.9 + body_height / 2.0)],
                    [thickness, thickness, short * 0.9],
                ),
                (
                    [x, y, flip(body_height + body_height / 2.0)],
                    [thickness / 1.8, thickness / 1.8, short],
                ),
            ));
        }
        let mut points = box_corners(
            [x, y, flip(-long / 2.0 * 0.9)],
            [thickness, thickness, long * 0.9],
        );
        points.extend(box_corners(
            [x, y, flip(-long / 2.0)],
            [thickness / 1.8, thickness / 1.8, long],
        ));
        if right_angle {
            points = shift(&turn_x(&points, -90.0), [0.0, -3.9, 1.0]);
        }
        metal.extend(hulled(&points));
    }
    let mut notes = Vec::new();
    if f.flags.contains("female") {
        notes.push("a male header was drawn for a footprint that is both".into());
    }
    body(
        format!("{rows}x{per_row} pin header, {pitch} mm"),
        vec![
            group("", bodies, "#222222", PLASTIC),
            group("pins", metal, PIN_METAL, GOLD),
        ],
        notes,
    )
}

fn female_row(f: &Footprint, pins: usize) -> Built {
    let pitch = f.number("p").unwrap_or(2.54);
    let rows = f
        .number("rows")
        .map_or(1, |r| r.round().clamp(1.0, 8.0) as usize);
    let per_row = pins.div_ceil(rows);
    let (body_height, legs, inner) = (5.0, 3.0, 0.945);
    let thickness = inner / 1.5;
    let gap = thickness * 1.6;
    let x0 = -(per_row.saturating_sub(1) as f64) / 2.0 * pitch;
    let (mut bodies, mut metal) = (Vec::new(), Vec::new());
    for i in 0..pins {
        let (row, col) = (i / per_row, i % per_row);
        let x = x0 + col as f64 * pitch;
        let y = ((rows - 1) as f64 / 2.0 - row as f64) * 2.54;
        bodies.push(tube(
            [x - pitch / 2.0, y - pitch / 2.0, 0.0],
            [x + pitch / 2.0, y + pitch / 2.0, body_height],
            inner,
        ));
        metal.extend(tapered(
            (
                [x, y, -legs / 2.0 * 0.9],
                [thickness, thickness, legs * 0.9],
            ),
            (
                [x, y, -legs / 2.0],
                [thickness / 1.8, thickness / 1.8, legs],
            ),
        ));
        metal.push(cuboid_at([x, y, gap / 4.0], [gap, gap, gap * 0.5]));
    }
    body(
        format!("{rows}x{per_row} female header, {pitch} mm"),
        vec![
            group("", bodies, "#1a1a1a", PLASTIC),
            group("pins", metal, UNCOLORED, TIN),
        ],
        vec!["the flared entry of each socket is drawn as a straight bore".into()],
    )
}

// ---------------------------------------------------------------------------------------------
// The entry point
// ---------------------------------------------------------------------------------------------

/// The generic body tscircuit draws for a footprint string, `kind` the source component's type
/// (`simple_led`, `simple_resistor`, ...). `None` when tscircuit draws no body for it, or this
/// module does not port that one.
///
/// A bare chip size (`0402`, `0603`) is the size of a resistor, as in tscircuit; the kind picks
/// the color a part of that kind would have when the string names none: a capacitor is brown.
pub fn body_for(footprint: &str, kind: &str) -> Option<Body> {
    let f = Footprint::parse(footprint)?;
    let color = f.color.as_deref().and_then(css_color);
    let mut notes: Vec<String> = f
        .unknown
        .iter()
        .map(|u| format!("the footprint option \"{u}\" is not drawn"))
        .collect();
    if f.color.is_some() && color.is_none() {
        notes.push(format!(
            "the footprint color \"{}\" is not one this body knows",
            f.color.as_deref().unwrap_or_default()
        ));
    }
    let chip_color = |fixed: Option<&str>| {
        fixed
            .map(str::to_string)
            .or_else(|| color.clone())
            .unwrap_or_else(|| {
                if kind == "simple_capacitor" && f.name.is_empty() {
                    "#856c4d".into()
                } else {
                    "#333333".into()
                }
            })
    };
    let pins = f.pins.or_else(|| f.pin_count());
    let mut built = match f.name {
        "res" | "diode" | "" => chip(&f.count, &chip_color(None)),
        "cap" => chip(&f.count, &chip_color(Some("#856c4d"))),
        "led" => {
            if matches!(f.count.as_str(), "0402" | "0603" | "0805") {
                smd_led(
                    &f.count,
                    &color.clone().unwrap_or_else(|| "#ffe8a0".into()),
                    Vec::new(),
                )
            } else {
                chip(&f.count, &chip_color(None))
            }
        }
        "soic" => soic(&f, pins?),
        "tssop" => tssop(&f, pins?),
        "msop" => msop(&f, pins?),
        "sot23" => match pins {
            Some(5) => sot23_5(),
            Some(3) | None => sot23_3(&color.clone().unwrap_or_else(|| MOLD_COLOR.into())),
            _ => None,
        },
        "sot223" => sot223(),
        "sod123" => sod123(),
        "sod123f" | "sod123fl" | "sod123w" => sod123_flat(f.name),
        "dip" => dip(&f, pins?),
        "qfn" => qfn(&f, pins?),
        "qfp" => qfp(&f, pins?),
        "tqfp" => tqfp(),
        "lqfp" => lqfp(pins?),
        "pinrow" | "pinheader" => {
            if f.flags.contains("female") {
                female_row(&f, pins?)
            } else {
                pin_row(&f, pins?)
            }
        }
        _ => None,
    }?;
    built.notes.splice(0..0, notes);
    Some(built)
}

/// The smallest box about a body's solids, for checks: (min, max).
#[cfg(test)]
pub(crate) fn extent(groups: &[Group]) -> Option<(V3, V3)> {
    let all: Vec<Shape> = groups
        .iter()
        .flat_map(|g| g.shapes.iter().cloned())
        .collect();
    geometry::extent(&all)
}
