//! Bodies for parts that their pads alone do not name: capacitors, transistors, connectors, and
//! switches. Each family looks at the footprint's name as well, and at the box around what is
//! drawn for the part, which says where the body sits and how large it is.
//!
//! These recognizers run after all others, on parts that would get a plain box over their
//! footprint. A family takes a part only when its name and its pads agree. The dimensions are
//! nominal: typical values of the product family, with their source in the family's comment.
//! What they cannot say is left out and named in a note.

mod bare;
mod radial;

use board_model::{Contour, Placement, Point, Segment};
use board_step::{Axis, Solid};

use super::{Standard, StdPad};

pub(super) use bare::is_bare;

/// A part as the families see it, in its own frame.
pub(super) struct Part<'a> {
    /// The letters that the designator starts with, in upper case: "C" for "C12".
    pub letters: String,
    /// The footprint's name in lower case, without the library in front of it.
    pub footprint: String,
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
            letters: part
                .designator
                .trim()
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .map(|c| c.to_ascii_uppercase())
                .collect(),
            footprint: name.rsplit(':').next().unwrap_or_default().to_string(),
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

/// The body of a part whose family we know.
pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    let finite = |p: &StdPad| [p.x, p.y, p.w, p.h, p.drill].iter().all(|v| v.is_finite());
    if !part.pads.iter().all(finite) {
        return None;
    }
    radial::recognize(part)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_a_name_are_read_with_a_point_or_a_comma() {
        let numbers = |name: &str| {
            Part {
                letters: String::new(),
                footprint: name.into(),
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
