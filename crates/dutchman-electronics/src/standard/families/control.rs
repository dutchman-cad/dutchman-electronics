//! Parts that a hand, a cable, or a card reaches: sockets, push buttons, fuses in their holders,
//! and trimmers, and next to them crystals and inductors on flat pads.

use board_step::Solid;

use super::super::{has, middle, Look, Standard, MOLD};
use super::{made, Part, Place, DARK, LIGHT, METAL};

const GOLD_CAN: Look = Look {
    color: "#b8b4a4",
    roughness: 0.3,
};
const AMBER: Look = Look {
    color: "#c8862c",
    roughness: 0.4,
};
const FERRITE: Look = Look {
    color: "#3e3e42",
    roughness: 0.7,
};
const BLUE: Look = Look {
    color: "#2b5fa8",
    roughness: 0.5,
};

/// How far the pins stand below the board, in mm.
const TAIL: f64 = 3.0;

type Box2 = (f64, f64, f64, f64);

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    if part.pads.len() < 2 {
        return None;
    }
    if super::card::named(part) {
        return super::card::socket(part);
    }
    socket(part)
        .or_else(|| button(part))
        .or_else(|| fuse(part))
        .or_else(|| crystal(part))
        .or_else(|| trimmer(part))
        .or_else(|| inductor(part))
}

/// The box that a body fills: the drawing's, when it is not far larger than the pads, or else
/// the pads'.
fn room(part: &Part<'_>) -> Option<Box2> {
    let pads = part.copper()?;
    let (w, h) = (pads.2 - pads.0, pads.3 - pads.1);
    let drawn = part.drawn.filter(|d| {
        let (dw, dh) = (d.2 - d.0, d.3 - d.1);
        dw > 0.4 * w && dh > 0.4 * h && dw < 2.5 * w + 8.0 && dh < 2.5 * h + 12.0
    });
    let found = drawn.unwrap_or(pads);
    (found.2 - found.0 > 0.8 && found.3 - found.1 > 0.8).then_some(found)
}

fn center(b: Box2) -> (f64, f64) {
    ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)
}

/// A flat plate on each flat pad and a pin in each hole.
fn leads(part: &Part<'_>) -> Vec<Solid> {
    let place = Place::new((0.0, 0.0), true);
    part.pads
        .iter()
        .filter_map(|p| {
            if p.through {
                let r = (p.drill / 2.0 - 0.05).min(0.8);
                return (r > 0.1).then(|| place.post(p.x, p.y, r, (-TAIL, 0.1)));
            }
            let (w, h) = (0.4 * p.w, 0.4 * p.h);
            (w > 0.03 && h > 0.03)
                .then(|| place.boxed((p.x - w, p.x + w), (p.y - h, p.y + h), (0.0, 0.1)))
        })
        .collect()
}

// --- Sockets ---------------------------------------------------------------------------------

/// Sockets by words of the name: what it is, its height, the wall of its shell, and whether the
/// shell is metal. The heights are nominal ones, in mm.
struct Socket {
    words: &'static [&'static str],
    what: &'static str,
    h: f64,
    wall: f64,
    metal: bool,
}

const fn shell(
    words: &'static [&'static str],
    what: &'static str,
    (h, wall): (f64, f64),
    metal: bool,
) -> Socket {
    Socket {
        words,
        what,
        h,
        wall,
        metal,
    }
}

const SOCKETS: [Socket; 12] = [
    shell(
        &["usb_c", "usb-c", "usbc", "type-c"],
        "USB Type-C socket",
        (3.2, 0.3),
        true,
    ),
    shell(
        &[
            "micro-b",
            "usb-micro",
            "usb_micro",
            "uusb",
            "10118192",
            "usbmicro",
        ],
        "USB Micro-B socket",
        (2.6, 0.3),
        true,
    ),
    shell(
        &["usb-mini", "usb_mini", "ux60", "mini-usb"],
        "USB Mini-B socket",
        (3.9, 0.3),
        true,
    ),
    shell(&["usb-a", "usb_a"], "USB Type-A socket", (7.0, 0.4), true),
    shell(
        &[
            "microsd",
            "micro-sd",
            "micro_sd",
            "usd_skt",
            "usd-",
            "tf-card",
            "0473093751",
            "microsim",
        ],
        "microSD card socket",
        (1.6, 0.2),
        true,
    ),
    shell(
        &["sdcard", "sd-card", "sd_card"],
        "SD card socket",
        (3.0, 0.3),
        true,
    ),
    shell(
        &["rj45", "hr911105", "lpj0011", "magjack"],
        "RJ45 socket",
        (13.5, 1.0),
        true,
    ),
    shell(
        &["rj11", "rj12", "555164", "520426", "520251", "556416"],
        "modular socket",
        (12.0, 1.2),
        false,
    ),
    shell(&["hdmi"], "HDMI socket", (6.0, 0.4), true),
    shell(
        &["power_jack", "barrel", "dcjack", "dc-jack"],
        "barrel jack",
        (11.0, 1.2),
        false,
    ),
    shell(&["kpjx", "jpjx"], "round power socket", (13.0, 1.5), true),
    shell(&["fpc", "ffc"], "flat cable connector", (2.5, 0.5), false),
];

/// A shell that is open toward one side, with its contacts at the other.
pub(super) fn socket(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    let s = SOCKETS.iter().find(|s| has(name, s.words))?;
    if part.pads.len() < 4 {
        return None;
    }
    let b = room(part)?;
    let at = center(b);
    // The contacts are the many small pads; the cable or card comes from the other side.
    let area = |p: &super::StdPad| p.w * p.h;
    let mut areas: Vec<f64> = part.pads.iter().map(area).collect();
    areas.sort_by(f64::total_cmp);
    let typical = areas.get(areas.len() / 2).copied()?;
    let small: Vec<_> = part
        .pads
        .iter()
        .filter(|p| area(p) <= 1.3 * typical)
        .collect();
    let xs: Vec<f64> = small.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = small.iter().map(|p| p.y).collect();
    let span = |v: &[f64]| {
        v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
    };
    // The contacts lie in a line across the way in.
    let (dx, dy) = (middle(&xs) - at.0, middle(&ys) - at.1);
    let along_x = span(&xs) >= span(&ys);
    let place = match (along_x, dy <= 0.0, dx <= 0.0) {
        (true, true, _) => Place::new(at, true),
        (true, false, _) => Place::new(at, true).reversed(),
        (false, _, true) => Place::new(at, false).reversed(),
        (false, _, false) => Place::new(at, false),
    };
    let (w, d) = if along_x {
        (b.2 - b.0, b.3 - b.1)
    } else {
        (b.3 - b.1, b.2 - b.0)
    };
    let (half, deep) = (w / 2.0, d / 2.0);
    let wall = s.wall.min(0.2 * w).min(0.3 * s.h);
    let across = place.turned();
    let (low, high) = (0.05, s.h);
    let outline = [(-half, low), (half, low), (half, high), (-half, high)];
    let inner = [
        (-half + wall, low + wall),
        (half - wall, low + wall),
        (half - wall, high - wall),
        (-half + wall, high - wall),
    ];
    let back = -deep + 0.25 * d;
    let body = vec![
        across.along(&outline, &[], (-deep, back)),
        across.along(&outline, &[&inner], (back, deep)),
    ];
    // What holds the contacts, inside.
    let tongue = place.boxed(
        (-0.6 * half, 0.6 * half),
        (back, 0.6 * deep),
        (low + 0.35 * high, low + 0.55 * high),
    );
    let look = if s.metal { METAL } else { DARK };
    let found = made(s.what.to_string(), body, look, leads(part))
        .and("contacts", vec![tongue], DARK)
        .noting("its outline follows the drawing, and its height is a nominal one");
    let offset = if along_x { dy } else { dx };
    Some(if offset.abs() < 0.15 * d {
        found.noting("the file doesn't say clearly on which side it opens")
    } else {
        found
    })
}

// --- Push buttons ----------------------------------------------------------------------------

fn button(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    // "tact" and "tactile" start a word: "contact" has them inside.
    let named = part.starts_word(&["tact"])
        || has(
            name,
            &[
                "sw_6x6", "b3f", "b3u", "kmr2", "pts645", "tl3340", "sw_spst", "sw_side", "button",
                "push", "evq", "skhh",
            ],
        );
    if !named || part.pads.len() > 10 {
        return None;
    }
    let b = room(part)?;
    let at = center(b);
    let large = has(name, &["12mm", "12x12"]);
    let six = has(name, &["6x6", "b3f", "pts645", "tactile"]) && !large;
    let (w, d) = if large {
        (12.0, 12.0)
    } else if six {
        (6.0, 6.0)
    } else {
        ((b.2 - b.0).min(8.0), (b.3 - b.1).min(8.0))
    };
    let least = w.min(d);
    if least < 1.5 {
        return None;
    }
    let h = (0.58 * least).clamp(1.0, 4.0);
    let p = Place::new(at, true);
    let body = vec![p.boxed((-w / 2.0, w / 2.0), (-d / 2.0, d / 2.0), (0.1, h))];
    let key = p.post(0.0, 0.0, 0.29 * least, (h, h + (0.13 * least).max(0.4)));
    let found = made(
        format!("{w:.1} x {d:.1} mm push button"),
        body,
        METAL,
        leads(part),
    )
    .and("key", vec![key], DARK)
    .noting("a nominal height");
    Some(if has(name, &["side", "tl3340"]) {
        found
            .noting("the button is drawn on its top, although the name says that it is at the side")
    } else {
        found
    })
}

// --- Fuses -----------------------------------------------------------------------------------

fn fuse(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    // The short ones count as words: "atc" is in "patch", "omni" in "omnidirectional".
    let named = has(name, &["fuse", "fcb-26", "littelfuse"])
        || part.word(&["atc", "3557", "3568", "omni", "nano2", "blok"]);
    let other = !part.letters.starts_with('F') && has(name, &["match", "latch", "catch"]);
    if !named || other || part.pads.len() > 6 {
        return None;
    }
    let b = room(part)?;
    let at = center(b);
    let (w, d) = (b.2 - b.0, b.3 - b.1);
    let along_x = w >= d;
    let p = Place::new(at, along_x);
    let (l, t) = if along_x { (w, d) } else { (d, w) };
    if part.is_flat() {
        // A small block with a metal cap at each end.
        let (l, t) = (l.min(10.0), t.min(3.4));
        let (half, end) = (l / 2.0, 0.2 * l);
        let h = (0.9 * t).max(0.8);
        let v = (-t / 2.0, t / 2.0);
        let caps = vec![
            p.boxed((-half, -half + end), v, (0.0, h)),
            p.boxed((half - end, half), v, (0.0, h)),
        ];
        let body = p.boxed(
            (-half + end, half - end),
            (v.0 + 0.05, v.1 - 0.05),
            (0.05, h - 0.05),
        );
        return Some(
            made("surface-mount fuse".to_string(), vec![body], LIGHT, caps)
                .noting("a nominal height"),
        );
    }
    if !(6.0..=45.0).contains(&l) {
        return None;
    }
    // A holder for a blade fuse, with the fuse in it.
    let t = t.clamp(4.0, 10.0);
    let (half, side) = (l / 2.0, t / 2.0);
    let blade = (0.36 * l).min(9.5);
    let mut upper = p.boxed((-half, half), (-side, side), (2.0, 9.0));
    let slot = ((-blade - 0.2, blade + 0.2), (-0.32 * t, 0.32 * t));
    upper.openings.push(p.rect(slot.0, slot.1));
    let body = vec![p.boxed((-half, half), (-side, side), (0.05, 2.0)), upper];
    let link = p.boxed((-blade, blade), (-0.3 * t, 0.3 * t), (6.0, 14.0));
    Some(
        made(
            "holder for a blade fuse".to_string(),
            body,
            DARK,
            leads(part),
        )
        .and("fuse", vec![link], AMBER)
        .noting("drawn with a fuse in it; its height is a nominal one"),
    )
}

// --- Crystals --------------------------------------------------------------------------------

/// A flat crystal, resonator, or oscillator: a metal lid on a ceramic base.
fn crystal(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    let named = has(
        name,
        &[
            "xtal",
            "crystal",
            "oscillator",
            "resonator",
            "csm-",
            "cstcr",
            "hc49",
        ],
    ) || part.coded(&["abm", "ecs", "445c", "403c"]);
    // "X" is as often a connector.
    let lettered = ["Y", "XTAL"].contains(&part.letters.as_str());
    if !(named || lettered) || !part.is_flat() || part.pads.len() > 4 {
        return None;
    }
    let copper = part.copper()?;
    let at = center(copper);
    let (w, h) = (copper.2 - copper.0, copper.3 - copper.1);
    let along_x = w >= h;
    let (long, short) = if along_x { (w, h) } else { (h, w) };
    let p = Place::new(at, along_x);
    if has(name, &["hc49", "csm-"]) {
        let (l, t) = (11.4, 4.7);
        if !(6.0..=16.0).contains(&long) {
            return None;
        }
        let body = vec![
            p.boxed((-l / 2.0, l / 2.0), (-t / 2.0, t / 2.0), (0.1, 0.8)),
            p.boxed((-5.1, 5.1), (-1.85, 1.85), (0.8, 4.2)),
        ];
        return Some(made(
            "flat crystal in a metal can".to_string(),
            body,
            METAL,
            leads(part),
        ));
    }
    // "3.2x2.5" in the name is its size; without it, the pads reach a little farther than it.
    let numbers = part.numbers();
    let size = numbers.iter().zip(numbers.iter().skip(1)).find(|(a, b)| {
        **a >= **b
            && **b >= 1.0
            && (0.6 * long..=1.1 * long).contains(*a)
            && **b <= 1.3 * short + 1.5
    });
    let (l, t) = match size {
        Some((a, b)) => (*a, *b),
        None => (0.85 * long, (0.9 * short).max(0.5 * long)),
    };
    if !(1.5..=16.0).contains(&l) {
        return None;
    }
    let top = (0.28 * t).clamp(0.6, 1.8);
    let (half, side, rim) = (l / 2.0, t / 2.0, 0.06 * t + 0.05);
    let base = p.boxed((-half, half), (-side, side), (0.1, 0.75 * top));
    let lid = p.boxed(
        (-half + rim, half - rim),
        (-side + rim, side - rim),
        (0.75 * top, top),
    );
    let what = format!("{l:.1} x {t:.1} mm crystal");
    Some(
        made(what, vec![base], LIGHT, leads(part))
            .and("lid", vec![lid], GOLD_CAN)
            .noting("a nominal height"),
    )
}

// --- Trimmers --------------------------------------------------------------------------------

fn trimmer(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    let named = has(
        name,
        &["trim", "pot_", "potent", "3314", "evm3", "3362", "3296"],
    );
    let lettered = ["R", "RV", "VR", "P", "POT", "TR", "TRIM"].contains(&part.letters.as_str());
    if !(named && lettered) || !(3..=5).contains(&part.pads.len()) {
        return None;
    }
    let b = room(part)?;
    let at = center(b);
    let (w, d) = ((b.2 - b.0).min(10.0), (b.3 - b.1).min(10.0));
    let least = w.min(d);
    let h = if part.is_flat() {
        (0.45 * least).clamp(1.0, 2.5)
    } else {
        (0.8 * least).clamp(3.0, 6.0)
    };
    let p = Place::new(at, true);
    let r = 0.32 * least;
    let mut dial = p.post(0.0, 0.0, r, (h, h + 0.2));
    dial.openings
        .push(p.rect((-0.75 * r, 0.75 * r), (-0.13 * r, 0.13 * r)));
    let body = vec![p.boxed((-w / 2.0, w / 2.0), (-d / 2.0, d / 2.0), (0.1, h))];
    Some(
        made(
            format!("{w:.1} x {d:.1} mm trimmer"),
            body,
            BLUE,
            leads(part),
        )
        .and("dial", vec![dial], METAL)
        .noting("a nominal height"),
    )
}

// --- Inductors -------------------------------------------------------------------------------

/// Coils and chokes on two or four flat pads: a dark core as large as the drawing.
fn inductor(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    // "l_" starts a word: "terminal_" and "coil_" end with it.
    let named = has(
        name,
        &["we-tpc", "we-hcc", "hcc-", "bourns", "inductor", "choke"],
    ) || part.coded(&["sdr", "nr80", "srn", "srr"])
        || name.starts_with("l_")
        || name.contains("_l_");
    let lettered = ["L", "T", "FL"].contains(&part.letters.as_str());
    if !(named || lettered) || !part.is_flat() || !matches!(part.pads.len(), 2 | 4) {
        return None;
    }
    if !(lettered || part.letters.is_empty() || part.letters == "CM") {
        return None;
    }
    let copper = part.copper()?;
    let b = room(part).unwrap_or(copper);
    let at = center(b);
    let (w, d) = (b.2 - b.0, b.3 - b.1);
    let p = Place::new(at, true);
    if part.coded(&["sdr"]) {
        // A drum: two round plates and the wire between them.
        let r = w.max(d).min(14.0) / 2.0;
        let h = (1.1 * r).clamp(2.0, 8.0);
        let body = vec![
            p.post(0.0, 0.0, r, (0.1, 0.25 * h)),
            p.post(0.0, 0.0, r, (0.8 * h, h)),
        ];
        let wire = p.post(0.0, 0.0, 0.85 * r, (0.25 * h, 0.8 * h));
        return Some(
            made(
                format!("{:.1} mm drum inductor", 2.0 * r),
                body,
                FERRITE,
                leads(part),
            )
            .and("winding", vec![wire], AMBER)
            .noting("a nominal height"),
        );
    }
    let least = w.min(d);
    if !(0.8..=25.0).contains(&least) || w.max(d) > 25.0 {
        return None;
    }
    let h = (0.5 * least).clamp(0.8, 6.5);
    let body = vec![p.boxed((-w / 2.0, w / 2.0), (-d / 2.0, d / 2.0), (0.1, h))];
    Some(
        made(
            format!("{w:.1} x {d:.1} mm inductor"),
            body,
            if part.pads.len() == 4 { MOLD } else { FERRITE },
            leads(part),
        )
        .noting("its outline follows the drawing, and its height is a nominal one"),
    )
}

#[cfg(test)]
mod tests {
    use super::super::super::StdPad;
    use super::super::{check, footprint};
    use super::*;

    fn pad(x: f64, y: f64, w: f64, h: f64, drill: f64) -> StdPad {
        StdPad {
            x,
            y,
            w,
            h,
            through: drill > 0.0,
            drill,
        }
    }

    fn found(
        letters: &str,
        footprint: &str,
        pads: &[StdPad],
        drawn: Option<Box2>,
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
    fn a_short_word_is_not_looked_for_inside_longer_ones() {
        let flat = [pad(-3.0, 0.0, 2.0, 3.0, 0.0), pad(3.0, 0.0, 2.0, 3.0, 0.0)];
        // "atc" in "patch" and "batch", "omni" in "omnidirectional", "tact" in "contact", "l_"
        // in "terminal_", and "abm" in "cabm".
        for footprint in [
            "patch_antenna",
            "batch_marker",
            "omnidirectional_antenna",
            "contact_pads",
            "terminal_pair",
            "cabmount",
        ] {
            assert!(found("J", footprint, &flat, None).is_none(), "{footprint}");
        }
        for (letters, footprint) in [
            ("F", "fuseholder_atc"),
            ("SW", "sw_tactile"),
            ("L", "l_0805"),
            ("Y", "abm3"),
        ] {
            assert!(
                found(letters, footprint, &flat, None).is_some(),
                "{footprint}"
            );
        }
    }

    #[test]
    fn a_socket_opens_away_from_its_contacts() {
        // Five contacts, and two large lands for the shell on the way to the mouth.
        let mut pads: Vec<StdPad> = (-2..=2)
            .map(|i| pad(f64::from(i) * 0.65, 2.7, 0.4, 1.4, 0.0))
            .collect();
        pads.push(pad(-3.5, 0.0, 1.6, 2.0, 0.0));
        pads.push(pad(3.5, 0.0, 1.6, 2.0, 0.0));
        let drawn = Some((-4.0, -2.5, 4.0, 3.4));
        let got = found("J", "usb_micro-b_molex", &pads, drawn).unwrap();
        assert_eq!(got.package, "USB Micro-B socket");
        // The closed back is the quarter at the contacts, above the middle.
        let (_, y0, _, y1) = footprint(&got.body[..1]);
        assert!((y1 - 3.4).abs() < 1e-6 && y0 > 1.5, "{y0} {y1}");
        let turned: Vec<StdPad> = pads.iter().map(|p| pad(-p.y, p.x, p.h, p.w, 0.0)).collect();
        let got = found("J", "usb_micro-b", &turned, Some((-3.4, -4.0, 2.5, 4.0))).unwrap();
        let (x0, _, x1, _) = footprint(&got.body[..1]);
        assert!((x0 + 3.4).abs() < 1e-6 && x1 < -1.5, "{x0} {x1}");
    }

    #[test]
    fn parts_with_a_name_get_the_body_of_their_kind() {
        let four = |x: f64, y: f64, drill: f64| {
            vec![
                pad(-x, -y, 1.2, 1.2, drill),
                pad(x, -y, 1.2, 1.2, drill),
                pad(-x, y, 1.2, 1.2, drill),
                pad(x, y, 1.2, 1.2, drill),
            ]
        };
        let two = |x: f64| vec![pad(-x, 0.0, 1.5, 2.5, 0.0), pad(x, 0.0, 1.5, 2.5, 0.0)];
        for (letters, name, pads, package) in [
            (
                "S",
                "tactile_switch_smd",
                four(4.0, 2.2, 0.0),
                "6.0 x 6.0 mm push button",
            ),
            (
                "Y",
                "crystal_3.2x2.5",
                four(1.1, 0.8, 0.0),
                "3.2 x 2.5 mm crystal",
            ),
            ("Y", "ndk-xtal", two(2.0), "4.7 x 2.8 mm crystal"),
            (
                "F",
                "atc fuse",
                four(7.0, 1.7, 1.2),
                "holder for a blade fuse",
            ),
            ("F", "omni-blok", two(3.2), "surface-mount fuse"),
            ("L", "sdr1006", two(3.2), "7.9 mm drum inductor"),
            ("L", "l_8x8x4", two(2.9), "7.3 x 2.5 mm inductor"),
        ] {
            let got = found(letters, name, &pads, None).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(got.package, package, "{name}");
        }
        let mut pot = four(1.2, 1.7, 0.0);
        pot.pop();
        let got = found("R", "3314g-1", &pot, Some((-2.3, -2.3, 2.3, 2.3))).unwrap();
        assert_eq!(got.package, "4.6 x 4.6 mm trimmer");
        for (letters, name) in [
            ("U", "something"),
            ("R", "a_part"),
            ("D", "l_shape"),
            ("X", "plug"),
        ] {
            assert!(found(letters, name, &two(2.0), None).is_none(), "{name}");
        }
    }
}
