//! Aluminum electrolytic capacitors: upright cans with two wires, and cans on a square base for
//! surface mounting.

use super::super::{centered, has, Extra, Look, Standard, TIN};
use super::{cylinder, Part};

/// The sleeve of a can.
const SLEEVE: Look = Look {
    color: "#20242c",
    roughness: 0.5,
};
/// Bare aluminum: the top of a can, and a can without a sleeve.
const ALUMINUM: Look = Look {
    color: "#c4c6ca",
    roughness: 0.3,
};
/// The plastic base of a surface-mount can.
const BASE: Look = Look {
    color: "#1c1c1e",
    roughness: 0.6,
};

/// Radial cans: diameter, height, and the distance between the wires, in mm. The three numbers of
/// a line are the usual ones of general-purpose series; a diameter comes in several heights, and
/// we take a low and common one, which a note says.
const RADIAL: [(f64, f64, f64); 10] = [
    (4.0, 7.0, 1.5),
    (5.0, 11.0, 2.0),
    (6.3, 11.0, 2.5),
    (8.0, 11.5, 3.5),
    (10.0, 12.5, 5.0),
    (12.5, 20.0, 5.0),
    (13.0, 20.0, 5.0),
    (16.0, 25.0, 7.5),
    (18.0, 35.5, 7.5),
    (22.0, 40.0, 10.0),
];

/// Surface-mount cans: diameter, height, and the side of the square base, in mm.
const MOUNTED: [(f64, f64, f64); 6] = [
    (4.0, 5.4, 4.3),
    (5.0, 5.4, 5.3),
    (6.3, 5.4, 6.6),
    (8.0, 10.2, 8.3),
    (10.0, 10.2, 10.3),
    (12.5, 13.5, 13.0),
];

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    let [a, b] = part.pads else { return None };
    if part.letters != "C" && part.letters != "CP" {
        return None;
    }
    let (cx, cy) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let gap = (b.x - a.x).hypot(b.y - a.y);
    let span = part.drawn.map(|(x0, y0, x1, y1)| (x1 - x0).min(y1 - y0));
    if a.through && b.through {
        radial(part, (cx, cy), gap, span?)
    } else if !a.through && !b.through {
        mounted(part, (cx, cy), gap, span?)
    } else {
        None
    }
}

/// Two round holes, and a round part drawn around them.
fn radial(part: &Part<'_>, at: (f64, f64), gap: f64, span: f64) -> Option<Standard> {
    // A film or ceramic capacitor has the same two holes, but a long, thin drawing.
    let name = part.footprint.as_str();
    let named = has(name, &["cpol", "radial", "elko", "polar"])
        || electrolytic(part)
        || is_pitch_and_diameter(part, gap);
    if !named || has(name, &["disc", "rect", "axial"]) {
        return None;
    }
    let size = nearest(&RADIAL, &part.numbers(), span, |diameter| diameter > gap)?;
    let (diameter, height, _) = size;
    let wire = (part.pads.iter().map(|p| p.drill).fold(f64::MAX, f64::min) - 0.07).min(0.6);
    if wire < 0.2 {
        return None;
    }
    let wires = part
        .pads
        .iter()
        .map(|p| cylinder(p.x, p.y, wire / 2.0, (-3.0, 0.3)))
        .collect();
    Some(Standard {
        package: format!("{diameter} mm radial electrolytic capacitor"),
        body: vec![cylinder(at.0, at.1, diameter / 2.0, (0.3, height - 0.1))],
        body_look: SLEEVE,
        leads: wires,
        leads_look: TIN,
        extras: vec![Extra {
            motion: None,
            name: "top",
            solids: vec![cylinder(
                at.0,
                at.1,
                diameter / 2.0 - 0.6,
                (height - 0.1, height),
            )],
            look: ALUMINUM,
        }],
        notes: vec![format!(
            "the height of {height} mm is a common one for this diameter, and the file gives none"
        )],
    })
}

/// "e2,5-6": the letter E, the distance between the wires, and the diameter.
fn is_pitch_and_diameter(part: &Part<'_>, gap: f64) -> bool {
    let mut letters = part.footprint.chars();
    let start = letters.next() == Some('e') && letters.next().is_some_and(|c| c.is_ascii_digit());
    let numbers = part.numbers();
    start
        && matches!(numbers.as_slice(), [pitch, diameter, ..]
            if (pitch - gap).abs() < 0.3 && diameter > pitch)
}

/// Whether the name says "electrolytic": "cp" or "elec" as a word. "scp_" and "select" have
/// them inside.
fn electrolytic(part: &Part<'_>) -> bool {
    let name = part.footprint.as_str();
    name.starts_with("cp_")
        || name.contains("_cp_")
        || part.word(&["elec"])
        || part.starts_word(&["electrolytic"])
}

/// Two flat pads under a round can on a square base.
fn mounted(part: &Part<'_>, at: (f64, f64), gap: f64, span: f64) -> Option<Standard> {
    let name = part.footprint.as_str();
    let named = has(
        name,
        &["panasonic", "cpol", "smd_can", "capae", "nichicon", "oscon"],
    ) || electrolytic(part)
        || part.coded(&["clv", "rvt"]);
    if !named {
        return None;
    }
    let size = nearest(&MOUNTED, &part.numbers(), span, |diameter| {
        diameter > gap * 0.7
    })?;
    let (diameter, height, side) = size;
    let base = 0.9;
    let [a, b] = part.pads else { return None };
    let along_x = (b.x - a.x).abs() >= (b.y - a.y).abs();
    // A flat lead comes out from under the base on each side, on its pad.
    let (reach, width) = ((side / 2.0) + 0.4, 0.8);
    let lead = |sign: f64| {
        let middle = sign * (reach - 0.6);
        if along_x {
            centered(at.0 + middle, at.1, 1.2, width, (0.0, 0.15))
        } else {
            centered(at.0, at.1 + middle, width, 1.2, (0.0, 0.15))
        }
    };
    Some(Standard {
        package: format!("{diameter} mm surface-mount electrolytic capacitor"),
        body: vec![centered(at.0, at.1, side, side, (0.15, base))],
        body_look: BASE,
        leads: vec![lead(-1.0), lead(1.0)],
        leads_look: TIN,
        extras: vec![Extra {
            motion: None,
            name: "can",
            solids: vec![cylinder(at.0, at.1, diameter / 2.0, (base, height))],
            look: ALUMINUM,
        }],
        notes: vec![format!(
            "the height of {height} mm is a common one for this diameter, and the file gives none"
        )],
    })
}

/// The size whose diameter the name gives, or else the largest that fits the drawing.
fn nearest(
    sizes: &[(f64, f64, f64)],
    numbers: &[f64],
    span: f64,
    fits: impl Fn(f64) -> bool,
) -> Option<(f64, f64, f64)> {
    let possible = |s: &&(f64, f64, f64)| fits(s.0) && s.0 <= span + 0.6;
    let by_name = numbers.iter().find_map(|n| {
        sizes
            .iter()
            .filter(possible)
            .find(|s| (s.0 - n).abs() < 0.05)
    });
    by_name
        .or_else(|| {
            sizes
                .iter()
                .filter(possible)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|s| s.0 > span * 0.7)
        })
        .copied()
}

#[cfg(test)]
mod tests {
    use super::super::super::StdPad;
    use super::*;

    fn pad(x: f64, drill: f64) -> StdPad {
        StdPad {
            x,
            y: 0.0,
            w: 1.6,
            h: 1.6,
            through: drill > 0.0,
            drill,
        }
    }

    fn part<'a>(letters: &str, footprint: &str, pads: &'a [StdPad], half: f64) -> Part<'a> {
        Part {
            letters: letters.into(),
            footprint: footprint.into(),
            led: crate::standard::names_led(footprint),
            pads,
            drawn: Some((-half, -half, half, half)),
        }
    }

    #[test]
    fn electrolytic_is_a_word_of_the_name() {
        let says = |footprint: &str| {
            electrolytic(&Part {
                letters: String::new(),
                footprint: footprint.into(),
                led: crate::standard::names_led(footprint),
                pads: &[],
                drawn: None,
            })
        };
        assert!(says("cp_radial_d8.0mm") && says("c_elec_6.3x5.4") && says("electrolytic"));
        assert!(!says("scp_2") && !says("select_2") && !says("electret_mic"));
    }

    #[test]
    fn a_radial_can_takes_its_diameter_from_the_name_or_the_drawing() {
        let pads = [pad(-1.27, 0.8), pad(1.27, 0.8)];
        for (name, half, diameter) in [
            ("e2,5-6", 3.3, 6.3),
            ("cp_radial_d5.0mm_p2.50mm", 3.0, 5.0),
            ("cpol-8mm", 4.1, 8.0),
        ] {
            let found = recognize(&part("C", name, &pads, half)).unwrap();
            assert_eq!(
                found.package,
                format!("{diameter} mm radial electrolytic capacitor"),
                "{name}"
            );
            assert_eq!(found.leads.len(), 2);
            assert!(found.height() > diameter);
            board_step::solids(&found.body, "b", "b").unwrap();
            board_step::solids(&found.extras[0].solids, "t", "t").unwrap();
            board_step::solids(&found.leads, "l", "l").unwrap();
        }
    }

    #[test]
    fn a_mounted_can_stands_on_its_base() {
        let pads = [pad(-2.7, 0.0), pad(2.7, 0.0)];
        let found = recognize(&part("C", "cp_elec_6.3x5.4", &pads, 4.0)).unwrap();
        assert_eq!(found.body.len(), 1);
        assert_eq!(found.extras[0].name, "can");
        assert_eq!(found.height(), 5.4);
        for name in ["capae-6.6x6.6h5.7", "ud-6,3x7,7_nichicon", "rvt4x5.5"] {
            assert!(recognize(&part("C", name, &pads, 4.0)).is_some(), "{name}");
        }
    }

    #[test]
    fn other_two_pad_parts_are_left_alone() {
        let holes = [pad(-2.5, 0.8), pad(2.5, 0.8)];
        for (letters, name) in [
            ("C", "c050-025x075"),
            ("C", "c_disc_d8.0mm_w2.5mm_p5.00mm"),
            ("L", "l_radial_d8.0mm"),
            ("R", "e5-8"),
        ] {
            assert!(
                recognize(&part(letters, name, &holes, 4.5)).is_none(),
                "{name}"
            );
        }
        // The drawing is smaller than any can around these holes.
        assert!(recognize(&part("C", "cpol", &holes, 1.0)).is_none());
    }
}
