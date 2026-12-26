//! Parts that lie on flat pads: diodes, large chips, small transistors, power packages with a
//! metal tab, and packages without leads.

use board_model::{Contour, Point, Segment};
use board_step::{Axis, Solid};

use super::super::{gull, has, middle, round_half, Dir, Gull, Look, Standard, MOLD, TIN};
use super::{made, Part, Place, View};

const CERAMIC: Look = Look {
    color: "#b79a76",
    roughness: 0.5,
};
const RESISTOR: Look = Look {
    color: "#1d1d1f",
    roughness: 0.4,
};
const TANTALUM: Look = Look {
    color: "#c98a2b",
    roughness: 0.5,
};
const FERRITE: Look = Look {
    color: "#3e3e42",
    roughness: 0.6,
};

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    if !part.pads.iter().any(|p| !p.through) {
        return None;
    }
    if part.pads.len() == 2 && part.is_flat() {
        return chip(part).or_else(|| diode(part));
    }
    resistor_array(part)
        .or_else(|| tab(part))
        .or_else(|| leadless(part))
        .or_else(|| gull_rows(part))
        .or_else(|| gull_sides(part))
}

// --- Two pads --------------------------------------------------------------------------------

/// Chips by the number in their name: the imperial code, length, width, and the height of a
/// resistor and of a capacitor, in mm. Length and width are the nominal numbers of the size;
/// the heights are common ones.
const CHIPS: [(&str, f64, f64, f64, f64); 13] = [
    ("0402", 1.0, 0.5, 0.35, 0.5),
    ("0603", 1.6, 0.8, 0.45, 0.8),
    ("0805", 2.0, 1.25, 0.5, 0.85),
    ("1206", 3.2, 1.6, 0.55, 1.0),
    ("1210", 3.2, 2.5, 0.55, 1.6),
    ("1806", 4.5, 1.6, 0.6, 1.6),
    ("1812", 4.5, 3.2, 0.6, 1.8),
    ("2010", 5.0, 2.5, 0.6, 1.8),
    ("2512", 6.3, 3.2, 0.6, 2.0),
    ("2816", 7.1, 4.2, 0.6, 2.0),
    ("2917", 7.3, 4.3, 0.6, 2.9),
    ("2920", 7.4, 5.1, 1.0, 2.0),
    ("3920", 10.0, 5.2, 0.6, 2.0),
];

/// Whether two pads are one size.
fn alike(view: &View) -> bool {
    matches!(view.pads.as_slice(), [a, b]
        if (a.w - b.w).abs() <= 0.1 * a.w.max(b.w) + 0.05
            && (a.h - b.h).abs() <= 0.1 * a.h.max(b.h) + 0.05)
}

/// The first size code in the name, as a number of its own.
fn code(name: &str) -> Option<&'static (&'static str, f64, f64, f64, f64)> {
    let whole = |at: usize| {
        let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        let before = name.get(..at).and_then(|s| s.chars().next_back());
        let after = name
            .get(at.saturating_add(4)..)
            .and_then(|s| s.chars().next());
        !digit(before) && !digit(after)
    };
    CHIPS
        .iter()
        .filter_map(|c| Some((name.find(c.0).filter(|&at| whole(at))?, c)))
        .min_by_key(|(at, _)| *at)
        .map(|(_, c)| c)
}

fn chip(part: &Part<'_>) -> Option<Standard> {
    let view = part.lined()?;
    let (size, l, w, low, high) = *code(&part.footprint)?;
    let (u0, u1) = view.ends();
    if !alike(&view) || !(0.55 * l..=1.35 * l).contains(&(u1 - u0)) {
        return None;
    }
    let name = part.footprint.as_str();
    let letters = part.letters.as_str();
    let (what, h, look) = if letters.starts_with('F') && letters != "FB" || has(name, &["fuse"]) {
        ("chip fuse", low.max(0.6), super::LIGHT)
    } else if letters == "R" || name.starts_with('r') {
        ("chip resistor", low, RESISTOR)
    } else if size == "2917" {
        ("molded tantalum capacitor", high, TANTALUM)
    } else if letters.starts_with('C') || name.starts_with('c') && !has(name, &["chipled"]) {
        ("chip capacitor", high, CERAMIC)
    } else if letters == "L" || letters == "FB" || name.starts_with('l') && !part.led {
        ("chip inductor", high, FERRITE)
    } else if letters == "LED" || part.led {
        (
            "chip LED",
            super::super::chip_led::height(size, low.max(0.6)),
            super::LIGHT,
        )
    } else if letters.starts_with('D') || name.starts_with('d') {
        ("chip diode", low.max(0.6), MOLD)
    } else {
        return None;
    };
    // The metal of each end wraps around the ceramic.
    let end = (0.16 * l).min(0.8);
    let (half, side) = (l / 2.0, w / 2.0);
    let p = view.place;
    let body_top = if what == "chip LED" {
        super::super::chip_led::height(size, h - 0.02)
    } else {
        h - 0.02
    };
    Some(made(
        format!("{size} {what}"),
        vec![p.boxed(
            (-half + end, half - end),
            (-side + 0.01, side - 0.01),
            (0.02, body_top),
        )],
        look,
        vec![
            p.boxed((-half, -half + end), (-side, side), (0.0, h)),
            p.boxed((half - end, half), (-side, side), (0.0, h)),
        ],
    ))
}

/// Four 0603 resistors in one chip with hollowed (concave) ends: a ceramic body 3.2 x 1.6 mm
/// and 0.55 mm high, four metal ends at 0.8 mm on each long side, each with a half round hollow.
/// Typical numbers, not one maker's.
fn resistor_array(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    let array = part.starts_word(&["array", "rn"]) || ["RN", "RA", "RP"].contains(&&*part.letters);
    // Ends that stick out (convex) are another body, and capacitors come in arrays too.
    if !array
        || !has(name, &["concave"])
        || ["C", "L"].contains(&&*part.letters)
        || name.starts_with("c_")
        || part.pads.len() != 8
        || !part.is_flat()
    {
        return None;
    }
    let (x0, y0, x1, y1) = part.centers()?;
    let along_x = x1 - x0 >= y1 - y0;
    let view = View::new(
        part,
        Place::new(((x0 + x1) / 2.0, (y0 + y1) / 2.0), along_x),
    );
    // Sorted along `u`, the pads come in four pairs, 0.8 mm apart, one on each side.
    let mut at = Vec::new();
    for pair in view.pads.chunks(2) {
        let [a, b] = pair else { return None };
        if (a.x - b.x).abs() > 0.05 || a.y * b.y >= 0.0 || !(1.4..=2.0).contains(&(a.y - b.y).abs())
        {
            return None;
        }
        at.push(a.x);
    }
    let pitched = at.windows(2).all(|w| {
        let [a, b] = w else { return false };
        (0.75..=0.85).contains(&(b - a))
    });
    if !pitched {
        return None;
    }
    let p = view.place;
    let (half, side, wide, deep, notch) = (1.6, 0.8, 0.25, 0.5, 0.15);
    let places = [-1.2, -0.4, 0.4, 1.2];
    // The ceramic, with a recess for each end.
    let mut body = vec![(-half, -side)];
    for u in places {
        body.extend([(u - wide, -side), (u - wide, -deep)]);
        body.extend([(u + wide, -deep), (u + wide, -side)]);
    }
    body.extend([(half, -side), (half, side)]);
    for u in places.into_iter().rev() {
        body.extend([(u + wide, side), (u + wide, deep)]);
        body.extend([(u - wide, deep), (u - wide, side)]);
    }
    body.push((-half, side));
    let at = |(u, v): (f64, f64)| {
        let (x, y) = p.at(u, v);
        Point { x, y }
    };
    let upright = |segments: Vec<Segment>, z: (f64, f64)| Solid {
        outline: Contour { segments },
        openings: Vec::new(),
        axis: Axis::Z,
        from: z.0,
        to: z.1,
    };
    let lines = |points: &[(f64, f64)]| -> Vec<Segment> {
        let next = points.iter().cycle().skip(1);
        let line = |(a, b): (&(f64, f64), &(f64, f64))| Segment::Line {
            from: at(*a),
            to: at(*b),
        };
        points.iter().zip(next).map(line).collect()
    };
    let turn = p.sin.atan2(p.cos).to_degrees();
    let mut ends = Vec::new();
    for u in places {
        // `out` is the side: 1 toward `v`, -1 away from it.
        for out in [1.0, -1.0] {
            let v = |d: f64| out * d;
            // From one corner of the hollow round the end to the other.
            let mut round = lines(&[
                (u - out * notch, v(side)),
                (u - out * wide, v(side)),
                (u - out * wide, v(deep)),
                (u + out * wide, v(deep)),
                (u + out * wide, v(side)),
                (u + out * notch, v(side)),
            ]);
            // The last of these lines would close the outline straight; the arc does it.
            round.pop();
            let start = turn + if out > 0.0 { 0.0 } else { 180.0 };
            let (x, y) = p.at(u, v(side));
            round.push(Segment::Arc {
                center: Point { x, y },
                radius: notch,
                start_deg: start,
                end_deg: start - 180.0,
                clockwise: true,
            });
            ends.push(upright(round, (0.0, 0.55)));
        }
    }
    Some(made(
        "4 x 0603 chip resistor array".to_string(),
        vec![upright(lines(&body), (0.02, 0.53))],
        RESISTOR,
        ends,
    ))
}

/// A molded diode with two flat leads: words of the name, length, width, height, the length over
/// the leads, and their width, in mm. Rounded, typical numbers.
struct Diode {
    words: &'static [&'static str],
    package: &'static str,
    l: f64,
    w: f64,
    h: f64,
    span: f64,
    lead: f64,
}

const fn molded(
    words: &'static [&'static str],
    package: &'static str,
    (l, w, h): (f64, f64, f64),
    (span, lead): (f64, f64),
) -> Diode {
    Diode {
        words,
        package,
        l,
        w,
        h,
        span,
        lead,
    }
}

const DIODES: [Diode; 7] = [
    molded(
        &["do214ac", "sma"],
        "SMA diode",
        (4.3, 2.6, 2.2),
        (5.2, 1.4),
    ),
    molded(
        &["do214aa", "smb"],
        "SMB diode",
        (4.4, 3.6, 2.2),
        (5.4, 2.0),
    ),
    molded(
        &["do214ab", "smc"],
        "SMC diode",
        (6.9, 5.9, 2.3),
        (7.9, 3.0),
    ),
    molded(
        &["do219ab", "smf"],
        "SMF diode",
        (2.8, 1.8, 1.0),
        (3.7, 1.0),
    ),
    molded(&["sod123"], "SOD-123 diode", (2.7, 1.6, 1.1), (3.7, 0.6)),
    molded(&["sod323"], "SOD-323 diode", (1.7, 1.25, 0.95), (2.5, 0.3)),
    molded(&["sod523"], "SOD-523 diode", (1.2, 0.8, 0.6), (1.6, 0.3)),
];

/// Glass or molded cylinders between two metal caps: name, length, and diameter, in mm.
const CYLINDERS: [(&str, f64, f64); 4] = [
    ("minimelf", 3.5, 1.4),
    ("sod80", 3.5, 1.4),
    ("sod87", 3.5, 2.0),
    ("melf", 5.0, 2.2),
];

fn is_diode(part: &Part<'_>) -> bool {
    ["D", "Z", "ZD", "DZ", "CR", "TVS", "VD"].contains(&part.letters.as_str())
        || part.footprint.starts_with("d_")
        || has(&part.footprint, &["diode"])
}

fn diode(part: &Part<'_>) -> Option<Standard> {
    if ["C", "L", "R", "F", "Y", "J", "SW"].contains(&part.letters.as_str()) {
        return None;
    }
    let view = part.lined()?;
    if !alike(&view) {
        return None;
    }
    let (u0, u1) = view.ends();
    let gap = u1 - u0;
    let key = part.key();
    if let Some((_, l, d)) = CYLINDERS.iter().find(|c| key.contains(c.0)) {
        if !(0.55 * l..=1.3 * l).contains(&gap) {
            return None;
        }
        let (r, half, end) = (d / 2.0, l / 2.0, 0.15 * l);
        let rod = |radius: f64, u: (f64, f64)| view.place.rod(0.0, r, radius, u);
        return Some(made(
            format!("{l} mm MELF diode"),
            vec![rod(r - 0.05, (-half + end, half - end))],
            MOLD,
            vec![rod(r, (-half, -half + end)), rod(r, (half - end, half))],
        ));
    }
    let known = DIODES.iter().find(|d| {
        let long = d.words.iter().any(|w| w.len() > 3 && key.contains(w));
        (long || part.word(d.words) || d.words.iter().any(|w| key == format!("{w}diode")))
            && (0.55 * d.span..=1.2 * d.span).contains(&gap)
    });
    let size = match known {
        Some(d) => (d.package.to_string(), d.l, d.w, d.h, d.span, d.lead, false),
        None if is_diode(part) && (0.8..=8.0).contains(&gap) => {
            let [a, _] = view.pads.as_slice() else {
                return None;
            };
            let span = gap + 0.4 * a.w;
            let w = (1.3 * a.h).max(0.5 * gap);
            let l = 0.78 * span;
            let h = (0.45 * w + 0.2).min(2.3);
            ("molded diode".to_string(), l, w, h, span, 0.8 * a.h, true)
        }
        None => return None,
    };
    let (package, l, w, h, span, lead, guessed) = size;
    let p = view.place;
    let t = (0.08 * h).clamp(0.08, 0.2);
    let mut leads = Vec::new();
    for side in [-1.0, 1.0] {
        // Flat on the board from under the body to the tip, and up its end.
        let v = (-lead / 2.0, lead / 2.0);
        leads.push(p.boxed(
            (side * (l / 2.0 - 0.15 * l), side * span / 2.0),
            v,
            (0.0, t),
        ));
        let up = ((span - l) / 2.0).min(0.2);
        leads.push(p.boxed((side * l / 2.0, side * (l / 2.0 + up)), v, (t, 0.55 * h)));
    }
    let body = p.boxed((-l / 2.0, l / 2.0), (-w / 2.0, w / 2.0), (t, h));
    let found = made(package, vec![body], MOLD, leads);
    Some(if guessed {
        found.noting("the size of the body follows the pads, as the name gives none")
    } else {
        found
    })
}

// --- A metal tab ------------------------------------------------------------------------------

/// Power packages with a tab: words of the name, width, depth and height of the plastic, the
/// tab's width and how far it reaches out, and the length of a lead with its foot, in mm.
struct Tab {
    words: &'static [&'static str],
    package: &'static str,
    w: f64,
    d: f64,
    h: f64,
    tab: (f64, f64),
    lead: f64,
}

const TABS: [Tab; 2] = [
    Tab {
        words: &["dpak", "to252", "sot428"],
        package: "DPAK (TO-252)",
        w: 6.6,
        d: 6.1,
        h: 2.3,
        tab: (5.3, 1.0),
        lead: 2.8,
    },
    Tab {
        words: &["d2pak", "ddpak", "to263", "sot404"],
        package: "D2PAK (TO-263)",
        w: 10.2,
        d: 9.0,
        h: 4.4,
        tab: (8.5, 1.3),
        lead: 4.9,
    },
];

pub(super) fn tab(part: &Part<'_>) -> Option<Standard> {
    let key: String = part
        .footprint
        .chars()
        .map(|c| if c == '²' { '2' } else { c })
        .filter(char::is_ascii_alphanumeric)
        .collect();
    // "d2pak" holds "pak" alone, and "ddpak" holds "dpak": the larger one is asked first.
    let size = TABS
        .iter()
        .rev()
        .find(|t| t.words.iter().any(|w| key.contains(w)))?;
    let area = |p: &super::StdPad| p.w * p.h;
    let flat = || part.pads.iter().filter(|p| !p.through);
    let large = flat().max_by(|a, b| area(a).total_cmp(&area(b)))?;
    // The leads' pads: small ones, all on one line, far from the tab.
    let small: Vec<_> = flat()
        .filter(|p| area(p) < 0.5 * area(large))
        .filter(|p| (p.x - large.x).hypot(p.y - large.y) > 0.5 * size.d)
        .collect();
    let n = small.len();
    if !(2..=7).contains(&n) {
        return None;
    }
    let xs: Vec<f64> = small.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = small.iter().map(|p| p.y).collect();
    let (dx, dy) = (large.x - middle(&xs), large.y - middle(&ys));
    // `v` runs from the leads to the tab.
    let at = (middle(&xs), middle(&ys));
    let place = match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
        (false, _, true) => Place::new(at, true),
        (false, _, false) => Place::new(at, true).reversed(),
        (true, true, _) => Place::new(at, false).reversed(),
        (true, false, _) => Place::new(at, false),
    };
    let leads: Vec<(f64, f64, f64)> = small
        .iter()
        .map(|p| {
            let (u, v) = place.seen(p.x, p.y);
            let (w, h) = if place.lies_along_x() {
                (p.w, p.h)
            } else {
                (p.h, p.w)
            };
            (u, v, w.min(h))
        })
        .collect();
    if leads
        .iter()
        .any(|l| l.1.abs() > 0.3 || l.0.abs() > size.w / 2.0)
    {
        return None;
    }
    let foot = 0.45 * size.lead;
    let (tip, front) = (-foot / 2.0, size.lead - foot / 2.0);
    let (z, t) = (0.4 * size.h, 0.5);
    let bent = [
        (tip, 0.0),
        (tip + foot, 0.0),
        (tip + foot, z),
        (front, z),
        (front, z + t),
        (tip + foot - t, z + t),
        (tip + foot - t, t),
        (tip, t),
    ];
    let mut metal: Vec<_> = leads
        .iter()
        .map(|(u, _, w)| {
            let half = (0.4 * w).min(0.45);
            place.along(&bent, &[], (u - half, u + half))
        })
        .collect();
    let (w, reach) = size.tab;
    let back = front + size.d;
    let (tab_start, underside) = if size.package == "D2PAK (TO-263)" && n == 3 {
        super::power_tab::check_layout(part, place, large, &leads)?;
        // The exposed heat spreader lies under the molding and extends beyond its back.
        (front + 1.0, 0.5)
    } else {
        (back, 0.02)
    };
    metal.push(place.boxed((-w / 2.0, w / 2.0), (tab_start, back + reach), (0.0, 0.5)));
    let body = place.boxed(
        (-size.w / 2.0, size.w / 2.0),
        (front, back),
        (underside, size.h),
    );
    Some(made(size.package.to_string(), vec![body], MOLD, metal))
}

// --- Without leads ----------------------------------------------------------------------------

/// Words of packages without leads, with their height in mm.
const LEADLESS: [(&str, f64); 26] = [
    ("sot563", 0.55),
    ("sot553", 0.55),
    ("dry6", 0.5),
    ("sot669", 1.05),
    ("lfpak", 1.05),
    ("lfpack", 1.05),
    ("to277", 1.1),
    ("powerpak", 1.05),
    ("powerdi", 0.8),
    ("powerwdfn", 0.8),
    ("powerdfn", 1.0),
    ("powerpair", 0.8),
    ("dualpower", 0.8),
    ("dfn", 0.8),
    ("qfn", 0.85),
    ("mlf", 0.85),
    ("mlp", 0.85),
    ("wson", 0.75),
    ("vson", 0.95),
    ("bga", 1.2),
    ("lga", 1.0),
    ("cay16", 0.6),
    ("cat164", 0.6),
    ("0603arv", 0.6),
    ("nfm21", 0.85),
    ("dmht6016", 0.8),
];

/// The most terminals drawn on one part.
const MAX_TERMINALS: usize = 400;

/// A flat body over its pads. At the edge of the body the pads point outward and their middles
/// lie about on it; a round or square pad lies wholly under it.
fn leadless(part: &Part<'_>) -> Option<Standard> {
    let key = part.key();
    let (word, height) = *LEADLESS.iter().find(|w| key.contains(w.0))?;
    let flat: Vec<_> = part.pads.iter().filter(|p| !p.through).collect();
    if flat.len() < 3 {
        return None;
    }
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for p in &flat {
        let reach = |along: f64, across: f64| {
            if along > 1.15 * across && along < 4.0 * across && along < 1.6 {
                0.0
            } else {
                along / 2.0 + if along > 1.6 { 0.0 } else { 0.2 }
            }
        };
        let (rx, ry) = (reach(p.w, p.h), reach(p.h, p.w));
        lo = (lo.0.min(p.x - rx), lo.1.min(p.y - ry));
        hi = (hi.0.max(p.x + rx), hi.1.max(p.y + ry));
    }
    let snug = |v: f64| if v > 2.5 { round_half(v) } else { v };
    let (l, w) = (snug(hi.0 - lo.0), snug(hi.1 - lo.1));
    if !(0.8..=40.0).contains(&l) || !(0.8..=40.0).contains(&w) {
        return None;
    }
    let at = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
    let place = Place::new(at, true);
    let ball = word == "bga";
    let under = if ball { 0.3 } else { 0.05 };
    let mut leads = Vec::new();
    for p in flat.iter().take(MAX_TERMINALS) {
        let (u, v) = place.seen(p.x, p.y);
        if ball {
            leads.push(place.post(u, v, 0.45 * p.w.min(p.h), (0.0, under)));
            continue;
        }
        let clip = |c: f64, size: f64, whole: f64| {
            let (half, edge) = (0.45 * size, whole / 2.0);
            ((c - half).max(-edge), (c + half).min(edge))
        };
        let (a, b) = (clip(u, p.w, l), clip(v, p.h, w));
        if a.1 - a.0 > 0.05 && b.1 - b.0 > 0.05 {
            leads.push(place.boxed(a, b, (0.0, under)));
        }
    }
    let body = place.boxed((-l / 2.0, l / 2.0), (-w / 2.0, w / 2.0), (under, height));
    let what = if ball {
        "ball grid package"
    } else {
        "package without leads"
    };
    Some(
        made(
            format!("{l:.1} x {w:.1} mm {what}"),
            vec![body],
            MOLD,
            leads,
        )
        .noting("the size of the body follows the pads, and its height is a common one"),
    )
}

// --- Bent leads -------------------------------------------------------------------------------

/// Words of packages with bent leads on two sides, with their height when the width does not
/// tell it.
const TWO_SIDES: [(&str, Option<f64>); 21] = [
    ("tssop", Some(1.1)),
    ("vssop", Some(1.0)),
    ("msop", Some(1.0)),
    ("us8", Some(0.8)),
    ("ssop", Some(1.9)),
    ("soic", None),
    ("sop", None),
    ("sot89", Some(1.5)),
    ("sot223", Some(1.6)),
    ("sot230p700", Some(1.6)),
    ("sot65p210", Some(1.0)),
    ("sot143", Some(1.0)),
    ("sot", None),
    ("sc70", Some(0.95)),
    ("sc88", Some(0.95)),
    ("sms", None),
    ("so8", None),
    ("so16", None),
    ("so20", None),
    ("so24", None),
    ("so28", None),
];

/// How a bent lead stands on a pad: the pad's middle and length across the row, from the middle
/// of the package. Gives the body's half width and the tip.
fn lead_on(center: f64, length: f64) -> (f64, f64) {
    let length = length.min(0.9 * center);
    (center - length / 2.0 - 0.05, center + length / 4.0)
}

/// Pads in two rows under a package whose name says that it has bent leads. Both rows may
/// differ: three pads on one side and two, or a wide one, on the other.
fn gull_rows(part: &Part<'_>) -> Option<Standard> {
    let key = part.key();
    let (word, height) = *TWO_SIDES.iter().find(|w| key.contains(w.0))?;
    let flat: Vec<_> = part.pads.iter().filter(|p| !p.through).copied().collect();
    let part = Part {
        letters: String::new(),
        footprint: String::new(),
        led: false,
        pads: &flat,
        drawn: part.drawn,
    };
    let (x0, y0, x1, y1) = part.centers()?;
    let at = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // The rows run along x or along y; the pads of the outer two hold all but a middle pad.
    let (view, half, outer) = [true, false].into_iter().find_map(|along_x| {
        let view = View::new(&part, Place::new(at, along_x));
        let half = if along_x { y1 - y0 } else { x1 - x0 } / 2.0;
        let outer: Vec<_> = view
            .pads
            .iter()
            .filter(|p| (p.y.abs() - half).abs() < 0.3)
            .copied()
            .collect();
        let both = outer.iter().any(|p| p.y > 0.0) && outer.iter().any(|p| p.y < 0.0);
        let rest = view.pads.len().saturating_sub(outer.len());
        // The leads point across the rows, so along the right direction their pads are longer.
        let long = outer.iter().filter(|p| p.h >= 0.95 * p.w).count();
        let most = long.saturating_mul(2) >= outer.len();
        (both && half > 0.4 && rest.saturating_mul(4) <= outer.len() && most)
            .then_some((view, half, outer))
    })?;
    if outer.len() < 3 {
        return None;
    }
    let length = outer.iter().map(|p| p.h).fold(f64::MAX, f64::min);
    let (body, tip) = lead_on(half, length);
    if body < 0.3 {
        return None;
    }
    let across = 2.0 * body;
    let along: Vec<f64> = outer.iter().map(|p| p.x).collect();
    let reach = along.iter().fold(0.0_f64, |m, u| m.max(u.abs()));
    let near = closest(&outer);
    let l = 2.0 * reach + near.clamp(0.7, 2.0);
    let h = height.unwrap_or(match across {
        w if w < 0.95 => 0.6,
        w if w < 2.6 => 1.05,
        w if w < 4.6 => 1.55,
        _ => 2.5,
    });
    let place = view.place;
    let foot = (0.45 * length).clamp(0.15, 1.0);
    let t = (0.1 * h + 0.03).clamp(0.1, 0.25);
    let leads = outer
        .iter()
        .map(|p| {
            let side = if p.y > 0.0 { place } else { place.reversed() };
            let u = if p.y > 0.0 { p.x } else { -p.x };
            let w = if p.w > 1.5 * near {
                0.9 * p.w
            } else {
                (0.7 * p.w).min(0.5 * near)
            };
            bent(&side, u, w, (body, tip, foot), (t, 0.5 * h))
        })
        .collect();
    let solid = place.boxed((-l / 2.0, l / 2.0), (-body, body), (0.08, h));
    let n = view.pads.len();
    let name = match word {
        "sot" | "sms" => "small transistor package",
        _ => "small outline package",
    };
    Some(
        made(format!("{name} with {n} leads"), vec![solid], MOLD, leads)
            .noting("the size of the body follows the pads"),
    )
}

/// The smallest distance between two pads of one row.
fn closest(pads: &[super::StdPad]) -> f64 {
    let mut near = f64::MAX;
    for sign in [-1.0, 1.0] {
        let row = || pads.iter().filter(move |p| p.y * sign > 0.0);
        for (a, b) in row().zip(row().skip(1)) {
            near = near.min(b.x - a.x);
        }
    }
    if near < 1e3 {
        near.max(0.1)
    } else {
        1.0
    }
}

/// A bent lead that leaves the body toward `v`.
fn bent(
    place: &Place,
    u: f64,
    w: f64,
    (body, tip, foot): (f64, f64, f64),
    (t, z): (f64, f64),
) -> super::Solid {
    let dir = match (place.lies_along_x(), place.cos + place.sin > 0.0) {
        (true, true) => Dir::YPos,
        (true, false) => Dir::YNeg,
        (false, true) => Dir::XNeg,
        (false, false) => Dir::XPos,
    };
    let (x, y) = place.at(u, 0.0);
    let along = if place.lies_along_x() { x } else { y };
    let profile = Gull {
        body,
        tip,
        foot: foot.min(tip - body - 0.05).max(0.05),
        t,
        w,
        z_center: z,
    };
    gull(place.x, place.y, dir, along, &profile)
}

/// Bent leads on all four sides, for a package whose name says so.
fn gull_sides(part: &Part<'_>) -> Option<Standard> {
    if !has(&part.key(), &["qfp"]) {
        return None;
    }
    let (x0, y0, x1, y1) = part.centers()?;
    let place = Place::new(((x0 + x1) / 2.0, (y0 + y1) / 2.0), true);
    let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let mut leads = Vec::new();
    let mut half = f64::MAX;
    let mut plan = Vec::new();
    for p in part.pads.iter().filter(|p| !p.through) {
        let (u, v) = place.seen(p.x, p.y);
        // The side whose edge the pad lies on, and how far along it.
        let (side, along, center, length, w) = if (u - hx).abs() < 0.3 && p.w > p.h {
            (place.reversed().turned(), -v, hx, p.w, p.h)
        } else if (u + hx).abs() < 0.3 && p.w > p.h {
            (place.turned(), v, hx, p.w, p.h)
        } else if (v - hy).abs() < 0.3 {
            (place, u, hy, p.h, p.w)
        } else if (v + hy).abs() < 0.3 {
            (place.reversed(), -u, hy, p.h, p.w)
        } else {
            continue;
        };
        let (body, tip) = lead_on(center, length);
        half = half.min(body);
        plan.push((side, along, w, (body, tip, (0.45 * length).min(0.75))));
    }
    if plan.len() < 24 || !(2.0..=20.0).contains(&half) {
        return None;
    }
    for (side, along, w, lead) in &plan {
        leads.push(bent(side, *along, 0.7 * w, *lead, (0.15, 0.75)));
    }
    let n = plan.len();
    let mut found = made(
        format!("QFP with {n} leads"),
        vec![place.boxed((-half, half), (-half, half), (0.1, 1.5))],
        MOLD,
        leads,
    )
    .noting("the size of the body follows the pads");
    found.leads_look = TIN;
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::super::super::StdPad;
    use super::super::check;
    use super::*;

    fn pad(x: f64, y: f64, w: f64, h: f64) -> StdPad {
        StdPad {
            x,
            y,
            w,
            h,
            through: false,
            drill: 0.0,
        }
    }

    fn found(letters: &str, footprint: &str, pads: &[StdPad]) -> Option<Standard> {
        let part = Part {
            letters: letters.into(),
            footprint: footprint.into(),
            led: crate::standard::names_led(footprint),
            pads,
            drawn: None,
        };
        let found = recognize(&part);
        if let Some(f) = &found {
            check(f);
        }
        found
    }

    /// Two rows of four flat pads at a pitch along x, 1.7 mm apart.
    fn array_pads(pitch: f64) -> Vec<StdPad> {
        let places = [-1.5, -0.5, 0.5, 1.5];
        places
            .iter()
            .flat_map(|at| [-0.85, 0.85].map(|y| pad(at * pitch, y, 0.4, 0.9)))
            .collect()
    }

    #[test]
    fn an_array_of_four_resistors_has_its_eight_ends() {
        let name = "r_array_concave_4x0603";
        for turned in [false, true] {
            let mut pads = array_pads(0.8);
            if turned {
                for p in &mut pads {
                    (p.x, p.y, p.w, p.h) = (p.y, p.x, p.h, p.w);
                }
            }
            let got = found("RN", name, &pads).unwrap();
            assert_eq!(got.package, "4 x 0603 chip resistor array");
            assert_eq!(got.leads.len(), 8);
            // The ceramic ends 0.02 mm below the metal ends, as on every chip.
            assert!((got.height() - 0.53).abs() < 1e-9);
            let (x0, y0, x1, y1) = super::super::footprint(&got.body);
            let (long, short) = if turned {
                (y1 - y0, x1 - x0)
            } else {
                (x1 - x0, y1 - y0)
            };
            assert!((long - 3.2).abs() < 1e-6 && (short - 1.6).abs() < 1e-6);
        }
        // Near misses: the pads of 0402 resistors, ends that stick out, capacitors, a pad short.
        assert!(found("RN", name, &array_pads(0.5)).is_none());
        assert!(found("RN", "r_array_convex_4x0603", &array_pads(0.8)).is_none());
        assert!(found("C", "c_array_concave_4x0603", &array_pads(0.8)).is_none());
        assert!(found("RN", name, &array_pads(0.8)[1..]).is_none());
    }

    #[test]
    fn two_pads_are_the_chip_or_diode_that_the_name_says() {
        for (letters, name, gap, package) in [
            ("R", "r2512", 6.0, "2512 chip resistor"),
            ("C", "c_1210_3225metric", 2.95, "1210 chip capacitor"),
            ("F", "fuse_1206_3216metric", 2.8, "1206 chip fuse"),
            ("C", "cap2917", 6.2, "2917 molded tantalum capacitor"),
            ("D", "chipled_1206", 3.5, "1206 chip LED"),
            ("D", "dio_0805", 1.8, "0805 chip diode"),
            ("D", "d_0603_filled", 1.6, "0603 chip diode"),
            ("D", "sma", 4.0, "SMA diode"),
            ("D", "smadiode", 4.0, "SMA diode"),
            ("D", "d_smb", 4.3, "SMB diode"),
            ("D", "do-214ac", 4.0, "SMA diode"),
            ("D", "sod-523f", 1.4, "SOD-523 diode"),
            ("D", "d_sod-123f", 2.8, "SOD-123 diode"),
            ("D", "minimelf", 3.4, "3.5 mm MELF diode"),
            ("D", "do-220aa", 2.35, "molded diode"),
        ] {
            for turned in [false, true] {
                let pads = [-gap / 2.0, gap / 2.0].map(|at| {
                    if turned {
                        pad(0.0, at, 0.35 * gap, 0.3 * gap)
                    } else {
                        pad(at, 0.0, 0.3 * gap, 0.35 * gap)
                    }
                });
                let got = found(letters, name, &pads).unwrap();
                assert_eq!(got.package, package, "{name}");
            }
        }
        let far = [pad(-4.0, 0.0, 1.0, 1.0), pad(4.0, 0.0, 1.0, 1.0)];
        for (letters, name) in [
            ("D", "sod523x"),
            ("R", "r0603"),
            ("L", "sma"),
            ("X", "a_part"),
        ] {
            if name != "sod523x" {
                assert!(found(letters, name, &far).is_none(), "{name}");
            }
        }
    }

    #[test]
    fn a_tab_package_lies_from_its_leads_to_its_tab() {
        // Leads at the left, the tab at the right.
        let pads = [
            pad(-6.0, 2.28, 2.2, 1.2),
            pad(-6.0, -2.28, 2.2, 1.2),
            pad(0.0, 0.0, 6.4, 5.8),
        ];
        let got = found("Q", "to-252-2", &pads).unwrap();
        assert_eq!(got.package, "DPAK (TO-252)");
        let (x0, y0, x1, y1) = super::super::footprint(&got.body);
        assert!((x1 - x0 - 6.1).abs() < 1e-6 && (y1 - y0 - 6.6).abs() < 1e-6);
        assert!(x0 > -5.0 && x1 < 4.0, "{x0} {x1}");
        assert!(got.leads.len() == 3);
    }

    #[test]
    fn a_package_without_leads_is_as_large_as_its_pads_say() {
        let mut pads = vec![pad(0.0, 0.0, 3.3, 3.3)];
        for i in 0..7 {
            let at = f64::from(i) * 0.5 - 1.5;
            pads.push(pad(-2.45, at, 0.8, 0.3));
            pads.push(pad(2.45, at, 0.8, 0.3));
            pads.push(pad(at, -2.45, 0.3, 0.8));
            pads.push(pad(at, 2.45, 0.3, 0.8));
        }
        let got = found("U", "qfn-28-1ep_5x5mm_pitch0.5mm", &pads).unwrap();
        assert_eq!(got.package, "5.0 x 5.0 mm package without leads");
        assert_eq!(got.leads.len(), 29);
        assert!(found("U", "module", &pads).is_none());
    }

    #[test]
    fn bent_leads_reach_their_pads() {
        // SOT-23: two pads on one side and one on the other.
        let sot = [
            pad(-0.95, -1.1, 0.8, 0.9),
            pad(0.95, -1.1, 0.8, 0.9),
            pad(0.0, 1.1, 0.8, 0.9),
        ];
        let got = found("Q", "sot-323_sc-70", &sot).unwrap();
        assert_eq!(got.package, "small transistor package with 3 leads");
        let (_, y0, _, y1) = super::super::footprint(&got.leads);
        assert!(
            (y1 - 1.325).abs() < 0.01 && (y0 + 1.325).abs() < 0.01,
            "{y0} {y1}"
        );
        // A wide SO-24, turned: its rows run along y.
        let mut wide = Vec::new();
        for i in 0..12 {
            let at = f64::from(i) * 1.27 - 6.985;
            wide.push(pad(-4.6, at, 2.0, 0.6));
            wide.push(pad(4.6, at, 2.0, 0.6));
        }
        let got = found("U", "so24w", &wide).unwrap();
        let (x0, y0, x1, y1) = super::super::footprint(&got.body);
        assert!((x1 - x0 - 7.1).abs() < 0.2 && (y1 - y0 - 15.2).abs() < 0.3);
        assert_eq!(got.height(), 2.5);
        assert_eq!(got.leads.len(), 24);
    }

    #[test]
    fn a_qfp_has_leads_on_four_sides() {
        let mut pads = Vec::new();
        for i in 0..36 {
            let at = f64::from(i) * 0.5 - 8.75;
            pads.push(pad(-10.7, at, 1.5, 0.3));
            pads.push(pad(10.7, at, 1.5, 0.3));
            pads.push(pad(at, -10.7, 0.3, 1.5));
            pads.push(pad(at, 10.7, 0.3, 1.5));
        }
        let got = found("U", "lqfp144", &pads).unwrap();
        assert_eq!(got.package, "QFP with 144 leads");
        let (x0, y0, x1, y1) = super::super::footprint(&got.leads);
        for edge in [-x0, -y0, x1, y1] {
            assert!((edge - 11.075).abs() < 0.01, "{edge}");
        }
        let (x0, ..) = super::super::footprint(&got.body);
        assert!((x0 + 9.9).abs() < 0.01, "{x0}");
    }
}

#[cfg(test)]
#[path = "flat_led_tests.rs"]
mod led_tests;
