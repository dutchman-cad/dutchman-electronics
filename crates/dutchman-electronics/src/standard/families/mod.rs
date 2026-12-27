//! Bodies for parts that their pads alone do not name: capacitors, transistors, connectors, and
//! switches. Each family looks at the footprint's name as well, and at the box around what is
//! drawn for the part, which says where the body sits and how large it is.
//!
//! These recognizers run after all others, on parts that would get a plain box over their
//! footprint. A family takes a part only when its name and its pads agree. The dimensions are
//! typical values of a product family, rounded, and not one maker's numbers or a standard's.
//! What they cannot say is left out and named in a note.

mod bare;
mod can_mark;
mod card;
mod cell;
mod connect;
mod control;
mod flat;
mod opto;
mod power_tab;
mod radial;
mod relay;
mod sh;
mod smd_shroud;
mod switches;
pub(super) use switches::recognize as switches;
mod value;
mod wired;
mod xt30;
pub(super) use smd_shroud::from_names as shrouded_smd;
pub(super) use value::{from_value, pin_one};
pub(super) use xt30::named as named_xt30;
#[cfg(test)]
mod package_tests;

use board_model::{Contour, Placement, Point, Segment};
use board_step::{Axis, Solid};

use super::{boxed, names_led, Extra, Look, Standard, StdPad};

pub(crate) use bare::Bare;
pub(super) use bare::{bare, is_named_bare};

/// A part as the families see it, in its own frame.
pub(super) struct Part<'a> {
    /// The letters that the designator starts with, in upper case: "C" for "C12". Empty for a
    /// designator of words, such as "Y-MOT" or "D-EXT1", whose first letter names no kind of part.
    pub letters: String,
    /// The footprint's name in lower case, without the library in front of it.
    pub footprint: String,
    /// Whether the footprint's name, as the file writes it, says that the part is an LED.
    pub led: bool,
    pub pads: &'a [StdPad],
    /// The corners (x0, y0, x1, y1) of the box around the courtyard, or else around the pads,
    /// the silkscreen, and the assembly drawing.
    pub drawn: Option<(f64, f64, f64, f64)>,
}

impl<'a> Part<'a> {
    pub fn new(
        part: &Placement,
        pads: &'a [StdPad],
        drawn: Option<(f64, f64, f64, f64)>,
    ) -> Part<'a> {
        let name = part.footprint.to_lowercase();
        Part {
            letters: letters(&part.designator),
            footprint: name.rsplit(':').next().unwrap_or_default().to_string(),
            led: names_led(part.footprint.rsplit(':').next().unwrap_or_default()),
            pads,
            drawn,
        }
    }

    /// The numbers in the footprint's name, in their order: "e2,5-6" has 2.5 and 6. A comma
    /// between two digits is a decimal comma.
    pub fn numbers(&self) -> Vec<f64> {
        let letters: Vec<char> = self.footprint.chars().collect();
        let digit = |i: usize| letters.get(i).is_some_and(char::is_ascii_digit);
        let (mut out, mut text) = (Vec::new(), String::new());
        for (i, c) in letters.iter().enumerate() {
            let point = matches!(c, '.' | ',')
                && digit(i.wrapping_sub(1))
                && digit(i.saturating_add(1))
                && !text.contains('.');
            if c.is_ascii_digit() {
                text.push(*c);
            } else if point {
                text.push('.');
            } else if !text.is_empty() {
                out.extend(std::mem::take(&mut text).parse::<f64>());
            }
        }
        out.extend(text.parse::<f64>());
        out
    }
}

/// The letters in front of a designator's number, in upper case. A sign and a word after them say
/// that it is a phrase: "Y-MOT" is the connector of a motor, not a crystal.
fn letters(designator: &str) -> String {
    let text = designator.trim();
    let end = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (letters, rest) = text.split_at(end);
    let mut rest = rest.chars();
    let phrase = matches!(rest.next(), Some('-' | '_' | ' '))
        && rest.next().is_some_and(|c| c.is_ascii_alphabetic());
    if phrase {
        String::new()
    } else {
        letters.to_ascii_uppercase()
    }
}

fn valid_pad(p: &StdPad) -> bool {
    [p.x, p.y, p.w, p.h, p.drill].iter().all(|v| v.is_finite())
}

/// The body of a part whose family we know.
pub(super) fn recognize(part: &Part<'_>, one: Option<StdPad>) -> Option<Standard> {
    if !part.pads.iter().all(valid_pad) {
        return None;
    }
    relay::recognize(part)
        .or_else(|| cell::recognize(part))
        .or_else(|| sh::recognize(part, one))
        .or_else(|| opto::recognize(part, one))
        .or_else(|| xt30::recognize(part, one))
        .or_else(|| radial::recognize(part).map(|found| can_mark::apply(part, one, found)))
        .or_else(|| flat::recognize(part))
        .or_else(|| wired::recognize(part))
        .or_else(|| connect::recognize(part))
        .or_else(|| control::recognize(part))
}

/// A plain dark plastic, a light one, and sheet metal.
const DARK: Look = Look {
    color: "#1c1c1e",
    roughness: 0.6,
};
const LIGHT: Look = Look {
    color: "#e8e4d8",
    roughness: 0.6,
};
const METAL: Look = Look {
    color: "#c4c6ca",
    roughness: 0.3,
};

/// A body of one color with its leads.
fn made(package: String, body: Vec<Solid>, look: Look, leads: Vec<Solid>) -> Standard {
    Standard {
        package,
        body,
        body_look: look,
        leads,
        leads_look: super::TIN,
        extras: Vec::new(),
        notes: Vec::new(),
    }
}

impl Standard {
    fn and(mut self, name: &'static str, solids: Vec<Solid>, look: Look) -> Standard {
        if !solids.is_empty() {
            self.extras.push(Extra {
                name,
                solids,
                look,
                motion: None,
            });
        }
        self
    }

    fn noting(mut self, note: &str) -> Standard {
        self.notes.push(note.to_string());
        self
    }
}

/// The directions of a part: `u` along a line of pads, for example, and `v` to its left. Both
/// run along x or y, so a box stays a box.
#[derive(Clone, Copy, Debug)]
struct Place {
    x: f64,
    y: f64,
    /// The direction of `u`: one of the two is 0, the other 1 or -1.
    cos: f64,
    sin: f64,
}

impl Place {
    fn new(at: (f64, f64), along_x: bool) -> Place {
        let (cos, sin) = if along_x { (1.0, 0.0) } else { (0.0, 1.0) };
        Place {
            x: at.0,
            y: at.1,
            cos,
            sin,
        }
    }

    /// Turned to the left by a quarter: its `u` is the `v` of this one, and its `v` runs against
    /// the `u`.
    fn turned(&self) -> Place {
        Place {
            cos: -self.sin,
            sin: self.cos,
            ..*self
        }
    }

    /// Turned by a half, so that `u` and `v` run the other way.
    fn reversed(&self) -> Place {
        self.turned().turned()
    }

    fn at(&self, u: f64, v: f64) -> (f64, f64) {
        (
            self.x + u * self.cos - v * self.sin,
            self.y + u * self.sin + v * self.cos,
        )
    }

    /// The place of a point of the part in `u` and `v`.
    fn seen(&self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.x, y - self.y);
        (dx * self.cos + dy * self.sin, dy * self.cos - dx * self.sin)
    }

    fn boxed(&self, u: (f64, f64), v: (f64, f64), z: (f64, f64)) -> Solid {
        let (a, b) = (self.at(u.0, v.0), self.at(u.1, v.1));
        boxed((a.0, b.0), (a.1, b.1), z)
    }

    /// The outline of an upright box, for an opening.
    fn rect(&self, u: (f64, f64), v: (f64, f64)) -> Contour {
        self.boxed(u, v, (0.0, 1.0)).outline
    }

    /// A square pin about a point.
    fn pin(&self, u: f64, v: f64, side: f64, z: (f64, f64)) -> Solid {
        let h = side / 2.0;
        self.boxed((u - h, u + h), (v - h, v + h), z)
    }

    fn post(&self, u: f64, v: f64, radius: f64, z: (f64, f64)) -> Solid {
        let (x, y) = self.at(u, v);
        cylinder(x, y, radius, z)
    }

    /// A profile, given in (v, z), drawn along `u`. `openings` are cut all the way through.
    fn along(&self, profile: &[(f64, f64)], openings: &[&[(f64, f64)]], u: (f64, f64)) -> Solid {
        let sketch = |points: &[(f64, f64)]| {
            let turned: Vec<(f64, f64)> = points
                .iter()
                .map(|&(v, z)| {
                    let (x, y) = self.at(0.0, v);
                    if self.lies_along_x() {
                        (y, z)
                    } else {
                        (z, x)
                    }
                })
                .collect();
            super::poly(&turned)
        };
        self.drawn_along(
            sketch(profile),
            openings.iter().map(|o| sketch(o)).collect(),
            u,
        )
    }

    /// A round rod along `u`.
    fn rod(&self, v: f64, z: f64, radius: f64, u: (f64, f64)) -> Solid {
        let (x, y) = self.at(0.0, v);
        let outline = if self.lies_along_x() {
            circle(y, z, radius)
        } else {
            circle(z, x, radius)
        };
        self.drawn_along(outline, Vec::new(), u)
    }

    fn lies_along_x(&self) -> bool {
        self.cos.abs() > 0.5
    }

    fn drawn_along(&self, outline: Contour, openings: Vec<Contour>, u: (f64, f64)) -> Solid {
        let (a, b) = (self.at(u.0, 0.0), self.at(u.1, 0.0));
        let (axis, from, to) = if self.lies_along_x() {
            (Axis::X, a.0, b.0)
        } else {
            (Axis::Y, a.1, b.1)
        };
        Solid {
            outline,
            openings,
            axis,
            from: from.min(to),
            to: from.max(to),
        }
    }
}

/// The pads and the drawing of a part as seen from a [`Place`].
struct View {
    place: Place,
    /// Sorted along `u`.
    pads: Vec<StdPad>,
    /// The corners (u0, v0, u1, v1) of the drawing.
    drawn: Option<(f64, f64, f64, f64)>,
}

impl View {
    fn new(part: &Part<'_>, place: Place) -> View {
        let mut pads: Vec<StdPad> = part
            .pads
            .iter()
            .map(|p| {
                let (x, y) = place.seen(p.x, p.y);
                let (w, h) = if place.lies_along_x() {
                    (p.w, p.h)
                } else {
                    (p.h, p.w)
                };
                StdPad { x, y, w, h, ..*p }
            })
            .collect();
        pads.sort_by(|a, b| a.x.total_cmp(&b.x));
        let drawn = part.drawn.map(|(x0, y0, x1, y1)| {
            let (a, b) = (place.seen(x0, y0), place.seen(x1, y1));
            (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
        });
        View { place, pads, drawn }
    }

    /// The same part from the other side.
    fn reversed(&self) -> View {
        let mut pads: Vec<StdPad> = self
            .pads
            .iter()
            .map(|p| StdPad {
                x: -p.x,
                y: -p.y,
                ..*p
            })
            .collect();
        pads.reverse();
        View {
            place: self.place.reversed(),
            pads,
            drawn: self.drawn.map(|(a, b, c, d)| (-c, -d, -a, -b)),
        }
    }

    /// The distance between neighbors, when all are the same.
    fn pitch(&self) -> Option<f64> {
        let along: Vec<f64> = self.pads.iter().map(|p| p.x).collect();
        super::pitch(&along)
    }

    /// The first and the last pad's place along the line.
    fn ends(&self) -> (f64, f64) {
        let first = self.pads.first().map_or(0.0, |p| p.x);
        (first, self.pads.last().map_or(0.0, |p| p.x))
    }

    /// The smallest drill.
    fn drill(&self) -> f64 {
        let drills = self.pads.iter().filter(|p| p.through).map(|p| p.drill);
        drills.fold(f64::MAX, f64::min)
    }

    /// Where a body `depth` deep lies across the line of pads: about the middle of the drawing
    /// when that is about as deep, or else about the pads.
    fn across(&self, depth: f64) -> (f64, f64) {
        let middle = self
            .drawn
            .filter(|d| d.3 - d.1 > 0.6 * depth && d.3 - d.1 < 2.0 * depth)
            .map(|d| (d.1 + d.3) / 2.0)
            .filter(|m| m.abs() < depth / 2.0)
            .unwrap_or(0.0);
        (middle - depth / 2.0, middle + depth / 2.0)
    }
}

impl Part<'_> {
    /// The footprint's name with its letters and digits alone: "to220ab" for "TO-220_AB".
    fn key(&self) -> String {
        let name = self.footprint.chars();
        name.filter(char::is_ascii_alphanumeric).collect()
    }

    /// Whether one of the words of the footprint's name is one of these.
    fn word(&self, words: &[&str]) -> bool {
        self.footprint
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| words.contains(&w))
    }

    /// Whether a word of the footprint's name starts with one of these.
    fn starts_word(&self, starts: &[&str]) -> bool {
        self.footprint
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| starts.iter().any(|s| w.starts_with(s)))
    }

    /// Whether a word of the footprint's name is one of these codes, alone or with its number:
    /// "sdr" and "sdr0604", but not "sdram".
    fn coded(&self, codes: &[&str]) -> bool {
        let numbered = |rest: &str| rest.chars().next().is_none_or(|c| c.is_ascii_digit());
        self.footprint
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| {
                codes
                    .iter()
                    .any(|c| w.strip_prefix(c).is_some_and(numbered))
            })
    }

    fn is_flat(&self) -> bool {
        !self.pads.is_empty() && self.pads.iter().all(|p| !p.through)
    }

    fn is_wired(&self) -> bool {
        !self.pads.is_empty() && self.pads.iter().all(|p| p.through && p.drill > 0.0)
    }

    /// The part along its line of pads, about the middle between the first and the last. `None`
    /// when the pads are not one straight line along x or y.
    fn lined(&self) -> Option<View> {
        let (x0, y0, x1, y1) = self.centers()?;
        let along_x = x1 - x0 >= y1 - y0;
        if (x1 - x0).min(y1 - y0) > 0.15 || (x1 - x0).max(y1 - y0) < 0.3 {
            return None;
        }
        let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        Some(View::new(self, Place::new(middle, along_x)))
    }

    /// The box around the pads' centers.
    fn centers(&self) -> Option<(f64, f64, f64, f64)> {
        let first = self.pads.first()?;
        let start = (first.x, first.y, first.x, first.y);
        Some(self.pads.iter().fold(start, |b, p| {
            (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))
        }))
    }

    /// The box around the pads.
    fn copper(&self) -> Option<(f64, f64, f64, f64)> {
        let first = self.pads.first()?;
        let start = (first.x, first.y, first.x, first.y);
        Some(self.pads.iter().fold(start, |b, p| {
            let (w, h) = (p.w / 2.0, p.h / 2.0);
            (
                b.0.min(p.x - w),
                b.1.min(p.y - h),
                b.2.max(p.x + w),
                b.3.max(p.y + h),
            )
        }))
    }
}

/// A circle, as two half turns.
fn circle(x: f64, y: f64, radius: f64) -> Contour {
    let half = |start_deg: f64| Segment::Arc {
        center: Point { x, y },
        radius,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    Contour {
        segments: vec![half(0.0), half(180.0)],
    }
}

/// An upright cylinder.
fn cylinder(x: f64, y: f64, radius: f64, z: (f64, f64)) -> Solid {
    Solid {
        outline: circle(x, y, radius),
        openings: Vec::new(),
        axis: Axis::Z,
        from: z.0,
        to: z.1,
    }
}

/// The box (x0, y0, x1, y1) that solids cover on the board.
pub(super) fn footprint(solids: &[Solid]) -> (f64, f64, f64, f64) {
    let mut out = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for s in solids {
        let mut take = |a: f64, b: f64| {
            // The sketch of a solid along X lies in (y, z), and along Y in (z, x).
            let (x, y) = match s.axis {
                Axis::Z => ((a, a), (b, b)),
                Axis::X => ((s.from, s.to), (a, a)),
                Axis::Y => ((b, b), (s.from, s.to)),
            };
            out = (
                out.0.min(x.0),
                out.1.min(y.0),
                out.2.max(x.1),
                out.3.max(y.1),
            );
        };
        for segment in &s.outline.segments {
            match segment {
                Segment::Line { from, .. } => take(from.x, from.y),
                Segment::Arc { center, radius, .. } => {
                    take(center.x - radius, center.y - radius);
                    take(center.x + radius, center.y + radius);
                }
            }
        }
    }
    out
}

/// Every piece of a body can be written, and the body has a sensible height.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
fn check(found: &Standard) {
    let pieces = [&found.body, &found.leads];
    for solids in pieces
        .into_iter()
        .chain(found.extras.iter().map(|e| &e.solids))
    {
        if !solids.is_empty() {
            board_step::solids(solids, "piece", "piece").unwrap();
        }
        assert!(solids.iter().all(|s| s.to > s.from), "{}", found.package);
    }
    assert!(!found.body.is_empty());
    let height = found.height();
    assert!((0.3..60.0).contains(&height), "{} {height}", found.package);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_a_word_alone_or_with_its_number() {
        let coded = |footprint: &str| {
            Part {
                letters: String::new(),
                footprint: footprint.into(),
                led: false,
                pads: &[],
                drawn: None,
            }
            .coded(&["sdr", "do"])
        };
        assert!(coded("sdr0604") && coded("x_sdr") && coded("diode_do-41"));
        assert!(!coded("sdram_tsop") && !coded("module_window"));
    }

    #[test]
    fn a_place_turns_boxes_profiles_and_rods_alike() {
        for along_x in [true, false] {
            for place in [
                Place::new((3.0, -2.0), along_x),
                Place::new((3.0, -2.0), along_x).reversed(),
            ] {
                let (u, v, z) = ((1.0, 4.0), (0.5, 2.0), (0.0, 1.0));
                let a = place.boxed(u, v, z);
                let b = place.along(&[(0.5, 0.0), (2.0, 0.0), (2.0, 1.0), (0.5, 1.0)], &[], u);
                let c = place.rod(1.25, 0.75, 0.75, u);
                let near = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| {
                    (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs() + (a.3 - b.3).abs()
                        < 1e-9
                };
                let boxed = footprint(&[a]);
                assert!(near(boxed, footprint(&[b])) && near(boxed, footprint(&[c])));
                let (x, y) = place.at(1.5, -0.5);
                let (u, v) = place.seen(x, y);
                assert!((u - 1.5).abs() < 1e-9 && (v + 0.5).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_designator_of_words_names_no_kind_of_part() {
        for (designator, want) in [
            ("C12", "C"),
            ("led3", "LED"),
            ("Y1", "Y"),
            ("U", "U"),
            ("Y-MOT", ""),
            ("D-EXT1", ""),
            ("Y_MIN", ""),
            ("C-12", "C"),
            ("", ""),
        ] {
            assert_eq!(letters(designator), want, "{designator}");
        }
    }

    #[test]
    fn the_numbers_of_a_name_are_read_with_a_point_or_a_comma() {
        let numbers = |name: &str| {
            Part {
                letters: String::new(),
                footprint: name.into(),
                led: false,
                pads: &[],
                drawn: None,
            }
            .numbers()
        };
        assert_eq!(numbers("e2,5-6"), [2.5, 6.0]);
        assert_eq!(numbers("cp_radial_d8.0mm_p3.50mm"), [8.0, 3.5]);
        assert_eq!(numbers("to220,5"), [220.5]);
        assert_eq!(numbers("a.5,,6."), [5.0, 6.0]);
        assert_eq!(numbers("1.2.3"), [1.2, 3.0]);
        assert!(numbers("mini").is_empty());
    }
}
