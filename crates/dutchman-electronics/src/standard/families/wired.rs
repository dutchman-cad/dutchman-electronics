//! Parts on wires: resistors, diodes, and film or ceramic capacitors, light-emitting diodes,
//! crystals in a can, transistors with a metal tab, buzzers, and blade terminals.

use board_model::{Contour, Point, Segment};
use board_step::{Axis, Solid};

use super::super::{has, names_led, Look, Standard, MOLD};
use super::{made, Part, Place, View, DARK, METAL};

const RESISTOR: Look = Look {
    color: "#d3bd94",
    roughness: 0.5,
};
const CERAMIC: Look = Look {
    color: "#c9883a",
    roughness: 0.5,
};
const CLEAR: Look = Look {
    color: "#e9e9e4",
    roughness: 0.2,
};

/// How far the wires stand below the board, in mm.
const TAIL: f64 = 3.0;

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    if !part.is_wired() {
        return None;
    }
    let view = part.lined()?;
    if view.pads.len() == 2 {
        return led(part, &view)
            .or_else(|| can(part, &view))
            .or_else(|| buzzer(part, &view))
            .or_else(|| blade(part, &view))
            .or_else(|| axial(part, &view))
            .or_else(|| fuse_disc(part, &view))
            .or_else(|| film(part, &view));
    }
    to220(part, &view)
}

/// The radius of a wire that fits the holes, at most `most`.
fn wire(view: &View, most: f64) -> Option<f64> {
    let radius = (view.drill() / 2.0 - 0.035).min(most);
    (radius >= 0.1).then_some(radius)
}

fn straight(view: &View, radius: f64, top: f64) -> Vec<Solid> {
    view.pads
        .iter()
        .map(|p| view.place.post(p.x, p.y, radius, (-TAIL, top)))
        .collect()
}

/// Axial parts by a word of their name: length and diameter in mm. The four digits are the
/// usual size code of a resistor, length and diameter in tenths of an inch or in mm.
const AXIAL: [(&str, f64, f64); 9] = [
    ("0204", 3.6, 1.7),
    ("0207", 6.3, 2.5),
    ("0309", 9.0, 3.2),
    ("0411", 11.0, 4.5),
    ("0414", 11.9, 4.5),
    ("do41", 5.2, 2.7),
    ("do35", 3.9, 1.8),
    ("do15", 6.4, 3.2),
    ("do201", 8.5, 5.0),
];

fn axial(part: &Part<'_>, view: &View) -> Option<Standard> {
    if ["C", "J", "SW", "Y", "LED"].contains(&part.letters.as_str()) {
        return None;
    }
    let key = part.key();
    let (u0, u1) = view.ends();
    let gap = u1 - u0;
    let known = AXIAL.iter().find(|a| key.contains(a.0));
    let (l, d) = match known {
        Some((_, l, d)) => (*l, *d),
        None if has(&key, &["axial"]) => {
            let l = (gap - 2.0).clamp(2.0, 6.3);
            (l, (0.4 * l).max(1.6))
        }
        None => return None,
    };
    let radius = wire(view, 0.3)?;
    let diode =
        part.letters.starts_with('D') || part.letters.starts_with('Z') || part.coded(&["do"]);
    let (what, look) = if diode {
        ("axial diode", MOLD)
    } else if part.letters.starts_with('L') {
        ("axial inductor", MOLD)
    } else {
        ("axial resistor", RESISTOR)
    };
    let p = view.place;
    if gap >= l + 1.0 {
        let z = d / 2.0 + 0.1;
        let mut leads = straight(view, radius, z + radius);
        leads.push(p.rod(0.0, z, radius, (u0, -l / 2.0)));
        leads.push(p.rod(0.0, z, radius, (l / 2.0, u1)));
        let body = p.rod(0.0, z, d / 2.0, (-l / 2.0, l / 2.0));
        return Some(made(format!("{l:.1} mm {what}"), vec![body], look, leads));
    }
    if gap > 0.75 * l + 1.0 {
        return None;
    }
    // The holes are too close for it to lie down: it stands over one, and its other wire comes
    // back.
    let (low, high) = (0.8, 0.8 + l);
    let over = high + 1.0;
    let mut leads = vec![
        p.post(u0, 0.0, radius, (-TAIL, low)),
        p.post(u0, 0.0, radius, (high, over + radius)),
        p.post(u1, 0.0, radius, (-TAIL, over + radius)),
    ];
    leads.push(p.rod(0.0, over, radius, (u0, u1)));
    let body = p.post(u0, 0.0, d / 2.0, (low, high));
    Some(
        made(format!("upright {l:.1} mm {what}"), vec![body], look, leads)
            .noting("the file doesn't say over which hole it stands"),
    )
}

/// LEDs of 3 and 5 mm: diameter, the flange's diameter, and the height.
fn led(part: &Part<'_>, view: &View) -> Option<Standard> {
    let name = part.footprint.as_str();
    if !names_led(name) {
        return None;
    }
    let numbers = part.numbers();
    let (d, flange, h) = if numbers.contains(&3.0) {
        (3.0, 3.8, 5.3)
    } else if numbers.contains(&5.0) {
        (5.0, 5.8, 8.6)
    } else {
        return None;
    };
    let (u0, u1) = view.ends();
    if !(1.8..=2.8).contains(&(u1 - u0)) {
        return None;
    }
    let (p, r) = (view.place, d / 2.0);
    let radius = wire(view, 0.25)?;
    // The dome, in steps.
    let start = h - r;
    let mut body = vec![
        p.post(0.0, 0.0, flange / 2.0, (0.5, 1.5)),
        p.post(0.0, 0.0, r, (1.5, start)),
    ];
    let mut z = start;
    for step in 1..=6 {
        let angle = f64::from(step) * 15.0_f64.to_radians();
        let top = start + r * angle.sin();
        let at = (angle - 7.5_f64.to_radians()).cos();
        body.push(p.post(0.0, 0.0, r * at, (z, top)));
        z = top;
    }
    Some(
        made(
            format!("{d} mm LED"),
            body,
            CLEAR,
            straight(view, radius, 0.5),
        )
        .noting("its color is not known from the footprint, so it is clear"),
    )
}

/// A stadium: two half circles and the lines between them.
fn stadium(place: &Place, length: f64, width: f64) -> Contour {
    let r = width / 2.0;
    let half = length / 2.0 - r;
    let turn = if place.lies_along_x() { 0.0 } else { 90.0 };
    // In the direction of the place: the end at the right turns from below to above.
    let point = |u: f64, v: f64| {
        let (c, s) = if turn == 0.0 { (1.0, 0.0) } else { (0.0, 1.0) };
        Point {
            x: place.x + u * c - v * s,
            y: place.y + u * s + v * c,
        }
    };
    let arc = |u: f64, start: f64| Segment::Arc {
        center: point(u, 0.0),
        radius: r,
        start_deg: start + turn,
        end_deg: start + turn + 180.0,
        clockwise: false,
    };
    Contour {
        segments: vec![
            arc(half, -90.0),
            Segment::Line {
                from: point(half, r),
                to: point(-half, r),
            },
            arc(-half, 90.0),
            Segment::Line {
                from: point(-half, -r),
                to: point(half, -r),
            },
        ],
    }
}

/// A crystal in an HC-49 can, low or high.
fn can(part: &Part<'_>, view: &View) -> Option<Standard> {
    let key = part.key();
    if !has(&key, &["hc49", "hc46"]) {
        return None;
    }
    let (u0, u1) = view.ends();
    let gap = u1 - u0;
    let (base, top, h) = if has(&key, &["hc46"]) || gap < 4.0 {
        ((8.0, 3.6), (7.2, 2.9), 8.0)
    } else if has(&key, &["hc49s", "hc49us", "hc494h"]) {
        ((11.4, 4.7), (10.2, 3.7), 3.5)
    } else {
        ((11.4, 4.7), (10.2, 3.7), 13.5)
    };
    let radius = wire(view, 0.22)?;
    let flat = |size: (f64, f64), z: (f64, f64)| Solid {
        outline: stadium(&view.place, size.0, size.1),
        openings: Vec::new(),
        axis: Axis::Z,
        from: z.0,
        to: z.1,
    };
    let body = vec![flat(base, (0.1, 0.5)), flat(top, (0.5, h))];
    Some(
        made(
            "crystal in a metal can".to_string(),
            body,
            METAL,
            straight(view, radius, 0.1),
        )
        .noting(&format!("a nominal height of {h} mm")),
    )
}

fn buzzer(part: &Part<'_>, view: &View) -> Option<Standard> {
    if !has(&part.footprint, &["buzzer", "beeper"]) {
        return None;
    }
    let (x0, y0, x1, y1) = part.drawn?;
    let named = part
        .numbers()
        .into_iter()
        .find(|n| (8.0..=30.0).contains(n));
    let d = named.unwrap_or((x1 - x0).min(y1 - y0));
    if !(8.0..=30.0).contains(&d) {
        return None;
    }
    let (p, h) = (view.place, 0.72 * d);
    let hole = super::circle(p.x, p.y, 0.1 * d);
    let mut upper = p.post(0.0, 0.0, d / 2.0, (h - 1.5, h));
    upper.openings.push(hole);
    let body = vec![p.post(0.0, 0.0, d / 2.0, (0.2, h - 1.5)), upper];
    let radius = wire(view, 0.3)?;
    Some(
        made(
            format!("{d} mm buzzer"),
            body,
            DARK,
            straight(view, radius, 0.2),
        )
        .noting(&format!("a nominal height of {h:.1} mm")),
    )
}

/// An upright blade terminal, 6.3 or 2.8 mm wide, on two legs.
fn blade(part: &Part<'_>, view: &View) -> Option<Standard> {
    if !has(&part.footprint, &["spade", "faston"]) {
        return None;
    }
    let (u0, u1) = view.ends();
    let w = if part.numbers().contains(&2.8) {
        2.8
    } else {
        6.3
    };
    let shoulder = (u1 - u0 + 1.2).max(w);
    let p = view.place;
    let t = (-0.4, 0.4);
    let body = vec![
        p.boxed((-shoulder / 2.0, shoulder / 2.0), t, (0.0, 2.5)),
        p.boxed((-w / 2.0, w / 2.0), t, (2.5, 10.0)),
    ];
    let leg = (view.drill() - 0.2).clamp(0.4, 1.2) / 2.0;
    let legs = [u0, u1].map(|u| p.boxed((u - leg, u + leg), (-0.35, 0.35), (-TAIL, 0.0)));
    Some(made(
        format!("{w} mm blade terminal"),
        body,
        METAL,
        legs.to_vec(),
    ))
}

/// A resettable fuse: a disc on two wires.
fn fuse_disc(part: &Part<'_>, view: &View) -> Option<Standard> {
    let named = part.footprint.starts_with("mfr") || has(&part.footprint, &["polyfuse", "ptc"]);
    if !named {
        return None;
    }
    disc(part, view, "resettable fuse", 3.0)
}

/// A disc or a block between two holes, as the name or a capacitor's designator says.
fn film(part: &Part<'_>, view: &View) -> Option<Standard> {
    if part.letters != "C" {
        return None;
    }
    let (u0, u1) = view.ends();
    let gap = u1 - u0;
    // "c025-030x050": the pitch, the thickness, and the length, in tenths of a millimeter.
    let name = part.footprint.as_str();
    let numbers = part.numbers();
    if let (true, [pitch, t, l, ..]) = (
        name.starts_with("c0") || name.starts_with("c1"),
        numbers.as_slice(),
    ) {
        let (pitch, t, l) = (pitch / 10.0, t / 10.0, l / 10.0);
        if (pitch - gap).abs() < 0.3 && l > gap && (1.0..=30.0).contains(&t) {
            let h = (1.2 * l).min(2.0 * t + 4.0);
            let radius = wire(view, 0.3)?;
            let body = view
                .place
                .boxed((-l / 2.0, l / 2.0), (-t / 2.0, t / 2.0), (0.3, h));
            return Some(
                made(
                    format!("{l} x {t} mm film capacitor"),
                    vec![body],
                    CERAMIC,
                    straight(view, radius, 0.3),
                )
                .noting(&format!("a nominal height of {h:.1} mm")),
            );
        }
    }
    if gap > 10.5 || has(name, &["axial", "elec", "cp_", "cpol"]) {
        return None;
    }
    disc(part, view, "ceramic disc capacitor", 2.5)
}

fn disc(part: &Part<'_>, view: &View, what: &str, thick: f64) -> Option<Standard> {
    let (u0, u1) = view.ends();
    let gap = u1 - u0;
    let drawn = view.drawn.map_or(0.0, |d| d.2 - d.0);
    let named = part
        .numbers()
        .into_iter()
        .find(|n| *n > gap && *n < 3.0 * gap);
    let d = named.unwrap_or(drawn).clamp(1.2 * gap, 2.2 * gap).max(3.5);
    let t = view
        .drawn
        .map_or(thick, |d| (d.3 - d.1 - 0.5).clamp(1.5, thick));
    let radius = wire(view, 0.3)?;
    let z = d / 2.0 + 0.8;
    // The disc's axis runs across the line of holes.
    let body = view
        .place
        .turned()
        .rod(0.0, z, d / 2.0, (-t / 2.0, t / 2.0));
    let half = d / 2.0;
    let reach = (gap / 2.0).min(0.95 * half);
    let meets = z - (half * half - reach * reach).sqrt();
    Some(
        made(
            format!("{d:.1} mm {what}"),
            vec![body],
            CERAMIC,
            straight(view, radius, meets + 0.2),
        )
        .noting("the diameter follows the drawing and the holes"),
    )
}

/// A TO-220 with three to five leads in a line, upright or lying on the board. Typical
/// numbers: 10.2 mm wide, 4.5 mm thick, a tab 1.3 mm thick that ends 19 mm from the
/// leads' shoulders.
fn to220(part: &Part<'_>, view: &View) -> Option<Standard> {
    let key = part.key();
    if !has(&key, &["to220", "lm78", "multiwatt"]) || !(3..=7).contains(&view.pads.len()) {
        return None;
    }
    let pitch = view.pitch()?;
    let (u0, u1) = view.ends();
    if !(1.2..=2.9).contains(&pitch) || u1 - u0 > 8.5 {
        return None;
    }
    // The tab is at the side where more of the part is drawn.
    let middle = view.drawn.map_or(0.0, |d| (d.1 + d.3) / 2.0);
    let turned;
    let view = if middle < -0.2 {
        turned = view.reversed();
        &turned
    } else {
        view
    };
    let p = view.place;
    let half = 5.1;
    let deep = view.drawn.map_or(0.0, |d| d.3 - d.1);
    let side = ((view.drill() / 2.0 - 0.035) * std::f64::consts::SQRT_2).min(0.75);
    if side < 0.3 {
        return None;
    }
    let u = |x: f64| (x - side / 2.0, x + side / 2.0);
    let hole = 1.8;
    let found = if deep > 11.0 || has(&key, &["horizontal"]) {
        // Bent over, with the metal down on the board.
        let leads: Vec<Solid> = view
            .pads
            .iter()
            .map(|l| {
                let bent = [
                    (-0.25, -TAIL),
                    (0.25, -TAIL),
                    (0.25, 2.4),
                    (4.0, 2.4),
                    (4.0, 2.9),
                    (-0.25, 2.9),
                ];
                p.along(&bent, &[], u(l.x))
            })
            .collect();
        let mut tab = p.boxed((-half, half), (4.0, 19.5), (0.05, 1.35));
        let (x, y) = p.at(0.0, 16.6);
        tab.openings.push(super::circle(x, y, hole));
        let body = p.boxed((-half, half), (4.0, 13.0), (1.35, 4.55));
        made("lying TO-220".to_string(), vec![body], MOLD, leads).and("tab", vec![tab], METAL)
    } else {
        // The leads leave the plastic 2.7 mm in front of the metal's back.
        let low = 3.5;
        let leads: Vec<Solid> = view
            .pads
            .iter()
            .map(|l| p.boxed(u(l.x), (-0.25, 0.25), (-TAIL, low)))
            .collect();
        // The hole goes through the tab from front to back, so the tab is drawn along `v`.
        let across = p.turned();
        let ring = across.rod(0.0, low + 12.6, hole, (1.4, 2.7)).outline;
        let mut tab = across.along(
            &[
                (-half, low),
                (half, low),
                (half, low + 15.5),
                (-half, low + 15.5),
            ],
            &[],
            (1.4, 2.7),
        );
        tab.openings.push(ring);
        let body = p.boxed((-half, half), (-1.8, 1.4), (low, low + 9.0));
        made("upright TO-220".to_string(), vec![body], MOLD, leads).and("tab", vec![tab], METAL)
    };
    Some(if middle.abs() <= 0.2 {
        found.noting("the file doesn't say on which side the metal is")
    } else {
        found
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::StdPad;
    use super::super::{check, footprint};
    use super::*;

    fn hole(x: f64, y: f64, drill: f64) -> StdPad {
        StdPad {
            x,
            y,
            w: 1.8 * drill,
            h: 1.8 * drill,
            through: true,
            drill,
        }
    }

    fn found(
        letters: &str,
        footprint: &str,
        pads: &[StdPad],
        drawn: Option<(f64, f64, f64, f64)>,
    ) -> Option<Standard> {
        let part = Part {
            letters: letters.into(),
            footprint: footprint.into(),
            led: crate::standard::names_led(footprint),
            pads,
            drawn,
        };
        let found = recognize(&part);
        if let Some(f) = &found {
            check(f);
        }
        found
    }

    #[test]
    fn two_holes_are_the_part_that_the_name_says() {
        for (letters, name, gap, package) in [
            ("R", "0207_7", 7.62, "6.3 mm axial resistor"),
            ("R", "0207/7", 7.62, "6.3 mm axial resistor"),
            ("R", "axial-0.3", 7.62, "5.6 mm axial resistor"),
            ("R", "0207_2v", 2.54, "upright 6.3 mm axial resistor"),
            ("D", "do41-10", 10.16, "5.2 mm axial diode"),
            ("LED", "led3mm", 2.54, "3 mm LED"),
            ("D", "led_d5.0mm", 2.54, "5 mm LED"),
            ("Y", "hc49_s", 4.88, "crystal in a metal can"),
            ("X", "hc49u-v", 4.83, "crystal in a metal can"),
            ("J", "2.8mm_spade_terminal", 5.0, "2.8 mm blade terminal"),
            ("J", "faston-hole-m", 5.0, "6.3 mm blade terminal"),
            ("C", "c025-030x050", 2.54, "5 x 3 mm film capacitor"),
            ("C", "c2.5-2", 2.54, "3.5 mm ceramic disc capacitor"),
            ("F", "mfr1100", 5.1, "6.1 mm resettable fuse"),
        ] {
            for turned in [false, true] {
                let pads = [-gap / 2.0, gap / 2.0].map(|at| {
                    if turned {
                        hole(0.0, at, 0.9)
                    } else {
                        hole(at, 0.0, 0.9)
                    }
                });
                let got = found(letters, name, &pads, None).unwrap();
                assert_eq!(got.package, package, "{name}");
            }
        }
        let pads = [hole(-2.5, 0.0, 0.9), hole(2.5, 0.0, 0.9)];
        for (letters, name) in [("J", "something"), ("K", "relay"), ("C", "c_axial")] {
            assert!(found(letters, name, &pads, None).is_none(), "{name}");
        }
    }

    #[test]
    fn a_to220_has_its_metal_where_the_drawing_is_deeper() {
        let pads = [-2.54, 0.0, 2.54].map(|x| hole(x, 0.0, 1.1));
        let up = found("Q", "to220bv", &pads, Some((-5.2, -3.1, 5.2, 1.8))).unwrap();
        assert_eq!(up.package, "upright TO-220");
        assert_eq!(up.height(), 19.0);
        let (.., y1) = footprint(&up.extras[0].solids);
        assert!((y1 + 1.4).abs() < 1e-6, "{y1}");
        assert!(up.notes.is_empty());
        let flat = found("Q", "to-220", &pads, Some((-5.2, -1.0, 5.2, 20.0))).unwrap();
        assert_eq!(flat.package, "lying TO-220");
        let (x0, y0, x1, y1) = footprint(&flat.extras[0].solids);
        assert!((x1 - x0 - 10.2).abs() < 1e-6 && y0 > 3.9 && y1 < 19.6);
    }
}
