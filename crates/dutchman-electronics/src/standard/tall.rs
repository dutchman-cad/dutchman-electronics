//! Tall parts: connectors, switches, and power inductors, which matter most to a mechanical
//! model. Each is recognized from its pads alone (how many, their pitch, their drills, and
//! their sizes), with no footprint name needed; a designator or name can only refuse one.
//!
//! The bodies are simple envelopes, a box or a few boxes. Their dimensions are nominal typical
//! values for the named product families, not a standard's numbers and not any one maker's
//! part, so they say how much room a part takes and not what it looks like. Each doc comment
//! below gives the numbers and the family they are typical of. What the pads cannot say (which
//! side an actuator or a locking wall faces) is left out and named in a note.
//!
//! A recognizer takes only a pattern that fits all of its numbers, so a part it is unsure of
//! is left to the other recognizers or to no body.

use board_step::{Axis, Solid};

use super::{boxed, has, kind_of, names_led, rect, Kind, Look, Standard, StdPad, GOLD, MOLD, TIN};

/// How far the pin tails of a through-hole part stand below the board face, mm.
const TAIL: f64 = 3.0;

/// The standard body of a through-hole part that is one of the tall families.
pub(super) fn through(designator: &str, name: &str, pads: &[StdPad]) -> Option<Standard> {
    if !pads.iter().all(|p| p.through && p.drill > 0.0) {
        return None;
    }
    usb_b(pads)
        .or_else(|| tact_right_angle(designator, pads))
        .or_else(|| screw_terminal(designator, name, pads))
        .or_else(|| locking_header(designator, &name.to_ascii_lowercase(), pads))
}

// --- A frame for a part's own directions ------------------------------------------------------

/// Axis-aligned directions of a part: `u` along a line of pads and `v` across it, from
/// `origin`. Both are unit vectors along x or y, so boxes stay boxes.
#[derive(Clone, Copy, Debug)]
struct Frame {
    origin: (f64, f64),
    u: (f64, f64),
    v: (f64, f64),
}

impl Frame {
    fn point(&self, u: f64, v: f64) -> (f64, f64) {
        (
            self.origin.0 + u * self.u.0 + v * self.v.0,
            self.origin.1 + u * self.u.1 + v * self.v.1,
        )
    }

    fn boxed(&self, u: (f64, f64), v: (f64, f64), z: (f64, f64)) -> Solid {
        let (a, b) = (self.point(u.0, v.0), self.point(u.1, v.1));
        boxed((a.0, b.0), (a.1, b.1), z)
    }

    /// A square pin of side `side` at (u, v).
    fn pin(&self, u: f64, v: f64, side: f64, z: (f64, f64)) -> Solid {
        let h = side / 2.0;
        self.boxed((u - h, u + h), (v - h, v + h), z)
    }
}

/// The side of a square pin that stays inside a plated hole of this drill, at most `max`
/// (the bore is the drill less 0.025 mm of copper all round, and 0.01 mm is left).
fn pin_side(drill: f64, max: f64) -> f64 {
    ((drill / 2.0 - 0.025 - 0.01) * std::f64::consts::SQRT_2).min(max)
}

/// Whether the designator says a part is something that is not a connector or a switch,
/// whatever its pads look like (a radial capacitor or a trimmer has two round pads too).
fn refused_designator(designator: &str) -> bool {
    let letters: String = designator
        .trim()
        .to_ascii_uppercase()
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    [
        "R", "RV", "VR", "RT", "POT", "C", "L", "D", "LED", "F", "FB", "Y", "TP", "Q", "U", "IC",
        "K", "RL", "RLY",
    ]
    .contains(&letters.as_str())
}

/// Whether two pads are the same size and drill, within 0.05 mm.
fn alike(a: &StdPad, b: &StdPad) -> bool {
    (a.w - b.w).abs() <= 0.05 && (a.h - b.h).abs() <= 0.05 && (a.drill - b.drill).abs() <= 0.05
}

/// Pads that are one straight line along x or y, sorted along it, with their direction.
fn line(pads: &[StdPad]) -> Option<(bool, Vec<StdPad>)> {
    let first = pads.first()?;
    let horizontal = pads.iter().all(|p| (p.y - first.y).abs() <= 0.05);
    let vertical = pads.iter().all(|p| (p.x - first.x).abs() <= 0.05);
    if horizontal == vertical {
        return None;
    }
    let mut sorted = pads.to_vec();
    sorted.sort_by(|a, b| {
        if horizontal {
            a.x.total_cmp(&b.x)
        } else {
            a.y.total_cmp(&b.y)
        }
    });
    Some((horizontal, sorted))
}

/// The frame of a line of pads: `u` along it, from the middle of its ends, `v` to its left.
fn line_frame(horizontal: bool, pads: &[StdPad]) -> Option<Frame> {
    let (a, b) = (pads.first()?, pads.last()?);
    let origin = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (u, v) = if horizontal {
        ((1.0, 0.0), (0.0, 1.0))
    } else {
        ((0.0, 1.0), (-1.0, 0.0))
    };
    Some(Frame { origin, u, v })
}

/// The gaps between neighbors of a sorted line, when every one is `pitch` within 0.05 mm.
fn spaced(horizontal: bool, pads: &[StdPad], pitch: f64) -> bool {
    pads.iter().zip(pads.iter().skip(1)).all(|(a, b)| {
        let gap = if horizontal { b.x - a.x } else { b.y - a.y };
        (gap - pitch).abs() <= 0.05
    })
}

// --- USB Type B -------------------------------------------------------------------------------

/// A right-angle through-hole USB Type B receptacle: four signal pins in a 2.5 x 2.0 mm
/// rectangle (drill 0.6 to 1.3 mm) and two shell pins (drill 1.8 to 2.8 mm) 12.04 mm apart,
/// 3.71 mm beyond the signal pins' center toward the mouth.
///
/// Nominal body, typical of USB 2.0 Series B receptacle datasheets: 12.0 mm wide, 16.0 mm
/// deep (from 2.5 mm behind the signal pins' center to the mouth) and 10.9 mm high.
fn usb_b(pads: &[StdPad]) -> Option<Standard> {
    if pads.len() != 6 {
        return None;
    }
    let shell: Vec<&StdPad> = pads.iter().filter(|p| p.drill >= 1.8).collect();
    let signal: Vec<&StdPad> = pads
        .iter()
        .filter(|p| (0.6..=1.3).contains(&p.drill))
        .collect();
    let ([a, b], 4) = (shell.as_slice(), signal.len()) else {
        return None;
    };
    if a.drill > 2.8 || b.drill > 2.8 {
        return None;
    }
    let horizontal = (a.y - b.y).abs() <= 0.1;
    let vertical = (a.x - b.x).abs() <= 0.1;
    if horizontal == vertical {
        return None;
    }
    let apart = if horizontal {
        (a.x - b.x).abs()
    } else {
        (a.y - b.y).abs()
    };
    if !(11.5..=12.5).contains(&apart) {
        return None;
    }
    let count = signal.len() as f64;
    let center = (
        signal.iter().map(|p| p.x).sum::<f64>() / count,
        signal.iter().map(|p| p.y).sum::<f64>() / count,
    );
    let shell_mid = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (across, along) = if horizontal {
        (shell_mid.1 - center.1, shell_mid.0 - center.0)
    } else {
        (shell_mid.0 - center.0, shell_mid.1 - center.1)
    };
    if along.abs() > 0.2 || !(3.2..=4.2).contains(&across.abs()) {
        return None;
    }
    let sign = if across > 0.0 { 1.0 } else { -1.0 };
    let (u, v) = if horizontal {
        ((1.0, 0.0), (0.0, sign))
    } else {
        ((0.0, 1.0), (sign, 0.0))
    };
    let frame = Frame {
        origin: center,
        u,
        v,
    };
    // Four corners of a 2.5 (along the shell pins' line) x 2.0 rectangle, each once.
    let mut corners = std::collections::BTreeSet::new();
    for p in &signal {
        let (du, dv) = (p.x - center.0, p.y - center.1);
        let (du, dv) = if horizontal { (du, dv) } else { (dv, du) };
        if (du.abs() - 1.25).abs() > 0.15 || (dv.abs() - 1.0).abs() > 0.15 {
            return None;
        }
        corners.insert((du > 0.0, dv > 0.0));
    }
    if corners.len() != 4 {
        return None;
    }
    let mut leads = Vec::new();
    for (p, max) in signal
        .iter()
        .map(|p| (p, 0.6))
        .chain([a, b].map(|p| (p, 1.2)))
    {
        let h = pin_side(p.drill, max) / 2.0;
        leads.push(boxed((p.x - h, p.x + h), (p.y - h, p.y + h), (-TAIL, 0.0)));
    }
    Some(Standard {
        package: "USB-B receptacle".to_string(),
        body: vec![frame.boxed((-6.0, 6.0), (-2.5, 13.5), (0.0, 10.9))],
        body_look: TIN,
        leads,
        leads_look: TIN,
        notes: vec!["a nominal 12.0 x 16.0 x 10.9 mm envelope, without its mouth".to_string()],
        extras: Vec::new(),
    })
}

// --- Right-angle tactile switch ---------------------------------------------------------------

/// A right-angle 6 x 6 mm tactile switch: two signal pins 4.5 mm apart (drill 0.7 to 1.15 mm)
/// and two bracket pins 7.0 mm apart (drill 1.2 to 1.6 mm) in a line 2.5 mm to one side.
///
/// Nominal body, typical of the 6 x 6 mm right-angle families (C&K PTS645 and alike): a
/// 6.0 mm wide, 3.5 mm deep housing 7.0 mm high, from 0.5 mm behind the signal pins toward
/// the brackets. The actuator is not drawn: the pads do not say which side it faces.
fn tact_right_angle(designator: &str, pads: &[StdPad]) -> Option<Standard> {
    if pads.len() != 4 || refused_designator(designator) {
        return None;
    }
    let signal: Vec<StdPad> = pads
        .iter()
        .filter(|p| (0.7..=1.15).contains(&p.drill))
        .copied()
        .collect();
    let bracket: Vec<StdPad> = pads
        .iter()
        .filter(|p| (1.2..=1.6).contains(&p.drill))
        .copied()
        .collect();
    if signal.len() != 2 || bracket.len() != 2 {
        return None;
    }
    let (h_signal, signal) = line(&signal)?;
    let (h_bracket, bracket) = line(&bracket)?;
    if h_signal != h_bracket {
        return None;
    }
    let width = |list: &[StdPad]| match (list.first(), list.last()) {
        (Some(a), Some(b)) => Some((b.x - a.x) + (b.y - a.y)),
        _ => None,
    };
    if (width(&signal)? - 4.5).abs() > 0.1 || (width(&bracket)? - 7.0).abs() > 0.15 {
        return None;
    }
    let mut frame = line_frame(h_signal, &signal)?;
    let mid = line_frame(h_bracket, &bracket)?.origin;
    let (dx, dy) = (mid.0 - frame.origin.0, mid.1 - frame.origin.1);
    let offset = dx * frame.v.0 + dy * frame.v.1;
    let along = dx * frame.u.0 + dy * frame.u.1;
    if along.abs() > 0.1 || (offset.abs() - 2.5).abs() > 0.2 {
        return None;
    }
    if offset < 0.0 {
        frame.v = (-frame.v.0, -frame.v.1);
    }
    let mut leads = Vec::new();
    for (list, max, v) in [(&signal, 0.6, 0.0), (&bracket, 0.8, offset.abs())] {
        for p in list.iter() {
            let du = (p.x - frame.origin.0) * frame.u.0 + (p.y - frame.origin.1) * frame.u.1;
            leads.push(frame.pin(du, v, pin_side(p.drill, max), (-TAIL, 0.0)));
        }
    }
    Some(Standard {
        package: "right-angle 6 x 6 mm tactile switch".to_string(),
        body: vec![frame.boxed((-3.0, 3.0), (-0.5, 3.0), (0.0, 7.0))],
        body_look: MOLD,
        leads,
        leads_look: TIN,
        notes: vec![
            "a nominal 6.0 x 3.5 x 7.0 mm housing; the actuator is not drawn, as the pads do not \
             say which side it faces"
                .to_string(),
        ],
        extras: Vec::new(),
    })
}

// --- Screw terminals --------------------------------------------------------------------------

/// A screw terminal family: the pitches, the drills and round pads that mark it, and its
/// nominal body.
struct Terminal {
    pitches: &'static [f64],
    drill: (f64, f64),
    pad: (f64, f64),
    depth: f64,
    height: f64,
}

/// Nominal bodies typical of PCB screw terminal blocks: the 5.0 / 5.08 mm class (Phoenix
/// Contact MKDS 1,5 and alike) 8.1 mm deep and 10.0 mm high, the 3.5 / 3.81 mm class 7.0 mm
/// deep and 8.5 mm high. Each block is as wide as its positions times its pitch and centered
/// on the pins.
const TERMINALS: [Terminal; 2] = [
    Terminal {
        pitches: &[5.0, 5.08],
        drill: (1.25, 1.8),
        pad: (2.3, 3.6),
        depth: 8.1,
        height: 10.0,
    },
    Terminal {
        pitches: &[3.5, 3.81],
        drill: (1.15, 1.6),
        pad: (2.0, 2.8),
        depth: 7.0,
        height: 8.5,
    },
];

/// A screw terminal of 2 or 3 positions: a line of alike round pads at a terminal pitch, with
/// drills and pads larger than a capacitor's or a resistor's. The wire entry side is not
/// known from the pads, so the block is a plain box.
fn screw_terminal(designator: &str, footprint: &str, pads: &[StdPad]) -> Option<Standard> {
    let name = &footprint.to_ascii_lowercase();
    if !(2..=3).contains(&pads.len())
        || refused_designator(designator)
        || super::families::named_xt30(name)
        || has(name, &["cap", "cp_", "radial", "res", "fuse", "relay"])
        || names_led(footprint)
    {
        return None;
    }
    let (horizontal, sorted) = line(pads)?;
    let first = *sorted.first()?;
    if (first.w - first.h).abs() > 0.05 || !sorted.iter().all(|p| alike(p, &first)) {
        return None;
    }
    let (family, pitch) = TERMINALS.iter().find_map(|t| {
        if !(t.drill.0..=t.drill.1).contains(&first.drill)
            || !(t.pad.0..=t.pad.1).contains(&first.w)
        {
            return None;
        }
        t.pitches
            .iter()
            .find(|&&p| spaced(horizontal, &sorted, p))
            .map(|&p| (t, p))
    })?;
    let frame = line_frame(horizontal, &sorted)?;
    let n = sorted.len();
    let half = n as f64 * pitch / 2.0;
    let leads = sorted
        .iter()
        .map(|p| {
            let du = (p.x - frame.origin.0) * frame.u.0 + (p.y - frame.origin.1) * frame.u.1;
            frame.pin(du, 0.0, pin_side(p.drill, 1.0), (-TAIL, 0.0))
        })
        .collect();
    Some(Standard {
        package: format!("1x{n} screw terminal, {pitch} mm"),
        body: vec![frame.boxed(
            (-half, half),
            (-family.depth / 2.0, family.depth / 2.0),
            (0.0, family.height),
        )],
        body_look: Look {
            color: "#2f6b3a",
            roughness: 0.6,
        },
        leads,
        leads_look: TIN,
        notes: vec![format!(
            "a nominal {:.1} mm deep, {:.1} mm high block; the screws and the wire entry side \
             are not drawn",
            family.depth, family.height
        )],
        extras: Vec::new(),
    })
}

// --- Locking wire-to-board headers ------------------------------------------------------------

/// A 2.54 mm locking (friction lock) wire-to-board header of 1x2 or 1x3: the same pitch as a
/// plain pin header, but with drills of 1.15 to 1.45 mm and alike pads at least 1.15 times as
/// long across the line as along it, the larger lands these connectors' square pins take.
///
/// Nominal body, typical of the Molex KK 254 vertical friction lock family: a base 5.8 mm
/// deep and 3.2 mm high, 2.54 mm to a position, centered on the pins, and 0.64 mm square gold
/// pins from 3.0 mm below the board to 11.5 mm above it (the height the lock wall reaches).
/// The lock wall is not drawn: the pads do not say which side it is on.
fn locking_header(designator: &str, name: &str, pads: &[StdPad]) -> Option<Standard> {
    const PITCH: f64 = 2.54;
    if !(2..=3).contains(&pads.len())
        || refused_designator(designator)
        || has(
            name,
            &["pinheader", "pin_header", "terminal", "screw", "phoenix"],
        )
    {
        return None;
    }
    let (horizontal, sorted) = line(pads)?;
    let first = *sorted.first()?;
    let (along, across) = if horizontal {
        (first.w, first.h)
    } else {
        (first.h, first.w)
    };
    if !(1.15..=1.45).contains(&first.drill)
        || !(1.5..=2.1).contains(&along)
        || across > 2.6
        || across < 1.15 * along
        || !sorted.iter().all(|p| alike(p, &first))
        || !spaced(horizontal, &sorted, PITCH)
    {
        return None;
    }
    let frame = line_frame(horizontal, &sorted)?;
    let n = sorted.len();
    let half = n as f64 * PITCH / 2.0;
    let side = pin_side(first.drill, 0.64);
    let mut openings = Vec::new();
    let mut leads = Vec::new();
    for p in &sorted {
        let h = side / 2.0;
        openings.push(rect(p.x - h, p.y - h, p.x + h, p.y + h));
        let du = (p.x - frame.origin.0) * frame.u.0 + (p.y - frame.origin.1) * frame.u.1;
        leads.push(frame.pin(du, 0.0, side, (-TAIL, 11.5)));
    }
    let base = frame.boxed((-half, half), (-2.9, 2.9), (0.0, 3.2));
    Some(Standard {
        package: format!("1x{n} locking wire-to-board header, 2.54 mm"),
        body: vec![Solid {
            openings,
            axis: Axis::Z,
            ..base
        }],
        body_look: Look {
            color: "#e8e4d8",
            roughness: 0.6,
        },
        leads,
        leads_look: GOLD,
        notes: vec![
            "a nominal base and pins; the lock wall is not drawn, as the pads do not say which \
             side it is on"
                .to_string(),
        ],
        extras: Vec::new(),
    })
}

// --- SMD power inductors ----------------------------------------------------------------------

/// A shielded SMD power inductor of 4 to 7 mm square: two alike large pads in line, on a part
/// the designator (`L`) or name says is an inductor (a 2220 capacitor has pads much like
/// these, so the pads alone cannot say).
///
/// The body is square, as large as the pads' outer length or width (the larger, rounded to
/// 0.5 mm), and nominal high as typical of the Bourns SRN series: 2.0 mm up to 4.5 mm square,
/// 3.0 mm up to 5.5 mm and 4.5 mm above that. Its terminals are the pads, 0.1 mm thick.
pub(super) fn power_inductor(
    designator: &str,
    footprint: &str,
    pads: &[StdPad],
) -> Option<Standard> {
    let [a, b] = pads else { return None };
    let name = &footprint.to_ascii_lowercase();
    let ferrite = designator.trim().to_ascii_uppercase().starts_with("FB");
    if ferrite
        || kind_of(designator, footprint) != Some(Kind::Inductor)
        || has(name, &["cap", "res", "diode", "tant", "ferrite"])
        || (a.w - b.w).abs() > 0.05
        || (a.h - b.h).abs() > 0.05
    {
        return None;
    }
    let (horizontal, sorted) = line(pads)?;
    let (first, last) = (sorted.first()?, sorted.last()?);
    let (apart, len, cross) = if horizontal {
        (last.x - first.x, first.w, first.h)
    } else {
        (last.y - first.y, first.h, first.w)
    };
    let outer = apart + len;
    let size = outer.max(cross);
    if !(1.0..=3.5).contains(&len)
        || !(2.5..=7.25).contains(&cross)
        || !(4.0..=7.25).contains(&outer)
        || apart - len < 0.5
    {
        return None;
    }
    let side = (size * 2.0).round() / 2.0;
    let height = if side <= 4.5 {
        2.0
    } else if side <= 5.5 {
        3.0
    } else {
        4.5
    };
    let frame = line_frame(horizontal, &sorted)?;
    let half = side / 2.0;
    let terminal = |du: f64| {
        let reach = (du + len / 2.0).min(half);
        let start = (du - len / 2.0).max(-half);
        let w = cross.min(side) / 2.0;
        frame.boxed((start, reach), (-w, w), (0.0, 0.1))
    };
    Some(Standard {
        package: format!("{side:.1} x {side:.1} mm power inductor"),
        body: vec![frame.boxed((-half, half), (-half, half), (0.1, height))],
        body_look: Look {
            color: "#3e3e42",
            roughness: 0.6,
        },
        leads: vec![terminal(-apart / 2.0), terminal(apart / 2.0)],
        leads_look: TIN,
        notes: vec![format!("a nominal height of {height:.1} mm")],
        extras: Vec::new(),
    })
}
