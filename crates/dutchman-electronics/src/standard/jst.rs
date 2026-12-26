//! JST footprint names and pad validation. Dimensions for the solids belong beside their
//! public manufacturer drawing references; pad geometry never chooses a different family.

use super::StdPad;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Header {
    pub ph: bool,
    pub horizontal: bool,
    pub pins: usize,
}

impl Header {
    pub fn pitch(self) -> f64 {
        if self.ph {
            2.0
        } else {
            2.5
        }
    }

    /// KiCad's names give both the manufacturer's circuit count and the pad count.
    /// We require them to agree, including the pitch and entry direction tokens.
    pub fn parse(footprint: &str) -> Option<Self> {
        let name = footprint.rsplit(':').next()?.to_ascii_lowercase();
        let mut words = name.split('_');
        if words.next()? != "jst" {
            return None;
        }
        let ph = match words.next()? {
            "ph" => true,
            "xh" => false,
            _ => return None,
        };
        let model = words.next()?;
        let horizontal = match model.chars().next()? {
            's' => true,
            'b' => false,
            _ => return None,
        };
        let suffix = if ph { "b-ph-k" } else { "b-xh-a" };
        let pins: usize = model.get(1..)?.strip_suffix(suffix)?.parse().ok()?;
        if !(2..=16).contains(&pins) {
            return None;
        }
        if words.next()? != format!("1x{pins:02}")
            || words.next()? != if ph { "p2.00mm" } else { "p2.50mm" }
            || words.next()? != if horizontal { "horizontal" } else { "vertical" }
            || words.next().is_some()
        {
            return None;
        }
        Some(Self {
            ph,
            horizontal,
            pins,
        })
    }

    /// The canonical footprints have pin 1 at the origin and a row along positive X.
    /// Each center must be within 0.02 mm of its nominal position on each axis. This
    /// deliberately refuses 2.54 mm rows, missing pins, extra pads and surface pads.
    /// The placement frame has already undone board rotation and bottom-side mirroring.
    pub fn check(self, pads: &[StdPad]) -> Result<(), &'static str> {
        if pads.len() != self.pins {
            return Err("the pad count differs from the JST footprint name");
        }
        let mut sorted = pads.to_vec();
        sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
        if sorted.iter().enumerate().any(|(i, p)| {
            !p.through
                || !p.w.is_finite()
                || !p.h.is_finite()
                || !p.drill.is_finite()
                || !p.x.is_finite()
                || !p.y.is_finite()
                || (p.x - i as f64 * self.pitch()).abs() > 0.02
                || p.y.abs() > 0.02
        }) {
            return Err(
                "the through-hole pad row differs from the JST footprint pitch or origin (0.02 mm tolerance)",
            );
        }
        Ok(())
    }
}

/// Exact prisms with nominal vendor envelopes; undimensioned details are approximate.
/// JST XH Connector datasheet (eXH.pdf), p.5: pitch 2.5, A=(n-1)*2.5,
/// B=A+4.9, vertical depth 5.75, height 7, row offset 2.35, square post 0.64;
/// side entry C=9.2, height 6.1, contact axis 4.5; solder tails (3.4).
/// JST PH Connector datasheet (ePH.pdf), pp.1,3: pitch 2, A=(n-1)*2,
/// B=A+3.9, vertical depth 4.5, height 6, row offset 1.7;
/// side entry depth 7.6, height 4.8, front-to-row 6.25; tails (3.4).
/// Both specify natural (white) resin and tin-plated posts. We use #f2eee3
/// and TIN. No colorimetric values, wall/floor thicknesses, slot dimensions,
/// internal contact lengths or PH square-post size are dimensioned there.
impl Header {
    pub fn body(self) -> super::Standard {
        use super::{boxed, poly, Axis, Look, Solid, TIN};
        let span = (self.pins - 1) as f64 * self.pitch();
        let end = if self.ph { 1.95 } else { 2.45 };
        let (x0, x1) = (-end, span + end);
        let wall = if self.ph { 0.5 } else { 0.65 };
        let side = if self.ph { 0.5 } else { 0.64 };
        // u is across the mating cavity; v runs from its floor toward its mouth.
        let (u0, u1, depth, offset) = match (self.ph, self.horizontal) {
            (false, false) => (-3.4, 2.35, 7.0, 0.0),
            (true, false) => (-2.8, 1.7, 6.0, 0.0),
            (false, true) => (-4.5, 1.6, 9.2, 1.6),
            (true, true) => (-1.7, 3.1, 7.6, 1.35),
        };
        let map = |mut solid: Solid| {
            if self.horizontal {
                // Z-prism (x,u), v -> Y-prism (z,x), y: offset-v.
                for edge in &mut solid.outline.segments {
                    if let board_model::Segment::Line { from, to } = edge {
                        for p in [from, to] {
                            *p = super::pt(p.y - u0, p.x);
                        }
                    }
                }
                solid.axis = Axis::Y;
                let (lo, hi) = (offset - solid.to, offset - solid.from);
                solid.from = lo;
                solid.to = hi;
            }
            solid
        };
        // Approximate 1 mm floor, open shroud, and end-wall polarizing slots.
        // Prisms share faces, never volume; the slot is open at the mating rim.
        let floor = 1.0;
        let slot = 0.8;
        let notch = if self.ph { 1.8 } else { 2.0 };
        let slot_center = (u0 + u1) / 2.0;
        let mut body = vec![map(boxed((x0, x1), (u0, u1), (0.0, floor)))];
        body.push(map(boxed(
            (x0 + wall, x1 - wall),
            (u0, u0 + wall),
            (floor, depth),
        )));
        // A shallow notch marks the pin-1 end without enlarging the vendor envelope.
        for (x, top) in [
            ((x0 + wall, -0.2), depth),
            ((-0.2, 0.2), depth - 0.2),
            ((0.2, x1 - wall), depth),
        ] {
            body.push(map(boxed(x, (u1 - wall, u1), (floor, top))));
        }
        for x in [(x0, x0 + wall), (x1 - wall, x1)] {
            body.push(map(boxed(x, (u0, u1), (floor, depth - notch))));
            for u in [
                (u0, slot_center - slot / 2.0),
                (slot_center + slot / 2.0, u1),
            ] {
                body.push(map(boxed(x, u, (depth - notch, depth))));
            }
        }
        let mut leads = Vec::new();
        for i in 0..self.pins {
            let x = i as f64 * self.pitch();
            if self.horizontal {
                // One L-shaped prism: no overlapping boxes at the bend.
                let z = -u0;
                leads.push(Solid {
                    outline: poly(&[
                        (-side / 2.0, -3.4),
                        (side / 2.0, -3.4),
                        (side / 2.0, z + side / 2.0),
                        (offset - depth + 0.8, z + side / 2.0),
                        (offset - depth + 0.8, z - side / 2.0),
                        (-side / 2.0, z - side / 2.0),
                    ]),
                    openings: Vec::new(),
                    axis: Axis::X,
                    from: x - side / 2.0,
                    to: x + side / 2.0,
                });
            } else {
                leads.push(boxed(
                    (x - side / 2.0, x + side / 2.0),
                    (-side / 2.0, side / 2.0),
                    (-3.4, depth - 0.8),
                ));
            }
        }
        let family = if self.ph { "PH" } else { "XH" };
        let entry = if self.horizontal {
            "horizontal"
        } else {
            "vertical"
        };
        super::Standard {
            package: format!("JST {family} {}-pin {entry}, {:.2} mm",self.pins,self.pitch()),
            body, leads, body_look: Look { color: "#f2eee3", roughness: 0.6 }, leads_look: TIN,
            notes: vec![format!("JST {family} Connector datasheet (e{family}.pdf); approximate wall {wall} mm, floor 1 mm, end slot 0.8 x {notch} mm, pin-1 rim notch 0.4 x {wall} x 0.2 mm, contact tip 0.8 mm short of mouth; natural/white #f2eee3, tin pins; straight solder tails omit clinching and taper"),
                "approximate internal contact geometry and horizontal XH rear-to-row offset 1.6 mm / contact height 4.5 mm, PH contact height 1.7 mm and 0.5 mm square posts; floor pin bores, molded lettering, draft, ribs, and fillets omitted".into()],
                  extras: Vec::new(),
        }
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;
    use crate::standard::{
        tests::{assert_closed, extent, written},
        StdPad,
    };

    fn volume(solids: &[board_step::Solid]) -> f64 {
        solids
            .iter()
            .map(|s| {
                let area: f64 = s
                    .outline
                    .segments
                    .iter()
                    .map(|e| match e {
                        board_model::Segment::Line { from, to } => from.x * to.y - to.x * from.y,
                        _ => panic!("expected a prism"),
                    })
                    .sum();
                area.abs() * 0.5 * (s.to - s.from)
            })
            .sum()
    }

    #[test]
    fn vendor_envelopes_prism_volumes_and_closed_step_shells() {
        for (ph, pitch, end, wall, side) in
            [(false, 2.5, 2.45, 0.65, 0.64), (true, 2.0, 1.95, 0.5, 0.5)]
        {
            for horizontal in [false, true] {
                for pins in [2, 6, 16] {
                    let h = Header {
                        ph,
                        horizontal,
                        pins,
                    };
                    let s = h.body();
                    let width = (pins - 1) as f64 * pitch + 2.0 * end;
                    let (cross, depth, notch) = match (ph, horizontal) {
                        (false, false) => (5.75, 7.0, 2.0),
                        (false, true) => (6.1, 9.2, 2.0),
                        (true, false) => (4.5, 6.0, 1.8),
                        (true, true) => (4.8, 7.6, 1.8),
                    };
                    // Floor W*C*1, two long walls (W-2t)*t*(D-1), two
                    // end walls t*C*(D-1), minus two .8*notch*t slots and
                    // the .4*t*.2 pin-1 notch. These prisms do not overlap.
                    let want = width * cross
                        + 2.0 * (width - 2.0 * wall) * wall * (depth - 1.0)
                        + 2.0 * wall * cross * (depth - 1.0)
                        - 2.0 * 0.8 * notch * wall
                        - 0.4 * wall * 0.2;
                    assert!((volume(&s.body) - want).abs() < 1e-8);
                    // Square pins: vertical length 3.4+D-.8; horizontal L
                    // union length 3.4+axis+s/2 + (D-offset-.8)-s/2.
                    let pin_length = if horizontal {
                        let (axis, offset) = if ph { (1.7, 1.35) } else { (4.5, 1.6) };
                        3.4 + axis + depth - offset - 0.8
                    } else {
                        3.4 + depth - 0.8
                    };
                    assert!(
                        (volume(&s.leads) - pins as f64 * side * side * pin_length).abs() < 1e-8
                    );
                    let (lo, hi) = extent(&written(&s.body));
                    let expected_lo = match (ph, horizontal) {
                        (false, false) => [-end, -3.4, 0.0],
                        (true, false) => [-end, -2.8, 0.0],
                        (false, true) => [-end, -7.6, 0.0],
                        (true, true) => [-end, -6.25, 0.0],
                    };
                    for axis in 0..3 {
                        assert!((lo[axis] - expected_lo[axis]).abs() < 0.001);
                    }
                    let dims = if horizontal {
                        [width, depth, cross]
                    } else {
                        [width, cross, depth]
                    };
                    for axis in 0..3 {
                        assert!((hi[axis] - lo[axis] - dims[axis]).abs() < 0.001);
                    }
                    let (lo, _) = extent(&written(&s.leads));
                    assert!((lo[2] + 3.4).abs() < 0.001);
                    assert_closed(&s);
                    assert_eq!(s.body_look.color, "#f2eee3");
                    assert_eq!(s.leads_look.color, "#c8c8cc");
                    assert!(s.notes.iter().any(|n| n.contains("approximate")));
                }
            }
        }
    }

    #[test]
    fn hostile_or_surface_pads_and_pitch_tolerance_are_refused() {
        let h = Header {
            ph: false,
            horizontal: false,
            pins: 6,
        };
        let pads: Vec<_> = (0..6)
            .map(|i| StdPad {
                x: f64::from(i) * 2.5,
                y: 0.0,
                w: 1.7,
                h: 1.7,
                through: true,
                drill: 1.0,
            })
            .collect();
        for (x, y, through) in [
            (f64::NAN, 0.0, true),
            (0.0, f64::INFINITY, true),
            (0.0, 0.0, false),
            (0.021, 0.0, true),
        ] {
            let mut bad = pads.clone();
            bad[0].x = x;
            bad[0].y = y;
            bad[0].through = through;
            assert!(h.check(&bad).is_err());
        }
        let mut close = pads;
        close[0].x = 0.019;
        assert!(h.check(&close).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_pads_agree_for_both_families_and_entries() {
        for (family, suffix, pitch) in [("XH", "XH-A", 2.5), ("PH", "PH-K", 2.0)] {
            for (prefix, entry) in [("B", "Vertical"), ("S", "Horizontal")] {
                for pins in 2..=16 {
                    let name = format!(
                        "Connector_JST:JST_{family}_{prefix}{pins}B-{suffix}_1x{pins:02}_P{pitch:.2}mm_{entry}"
                    );
                    let header = Header::parse(&name).unwrap();
                    let mut pads: Vec<_> = (0..pins)
                        .map(|i| StdPad {
                            x: f64::from(i) * pitch,
                            y: 0.0,
                            w: 1.2,
                            h: 1.7,
                            through: true,
                            drill: 0.8,
                        })
                        .collect();
                    assert_eq!(header.check(&pads), Ok(()));
                    pads.reverse();
                    assert_eq!(header.check(&pads), Ok(()));
                    pads.pop();
                    assert!(header.check(&pads).is_err());
                }
            }
        }
    }

    #[test]
    fn names_refuse_disagreeing_counts_pitch_and_direction() {
        for name in [
            "JST_XH_B6B-XH-A_1x05_P2.50mm_Vertical",
            "JST_XH_B6B-XH-A_1x06_P2.54mm_Vertical",
            "JST_PH_S6B-PH-K_1x06_P2.00mm_Vertical",
            "JST_PH_B17B-PH-K_1x17_P2.00mm_Vertical",
        ] {
            assert!(Header::parse(name).is_none(), "{name}");
        }
        let header = Header::parse("JST_XH_B6B-XH-A_1x06_P2.50mm_Vertical").unwrap();
        for pitch in [2.0, 2.54] {
            let pads: Vec<_> = (0..6)
                .map(|i| StdPad {
                    x: f64::from(i) * pitch,
                    y: 0.0,
                    w: 1.7,
                    h: 1.7,
                    through: true,
                    drill: 1.0,
                })
                .collect();
            assert!(header.check(&pads).is_err());
        }
    }
}
