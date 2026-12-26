//! Connectors that need their name to be known: pin headers with an unusual designator or pitch,
//! sockets for modules, shrouded headers, wire-to-board headers, and terminal blocks.

use board_step::Solid;

use super::super::{has, header, Look, Standard, StdPad, GOLD};
use super::{made, Part, Place, View, DARK, LIGHT, METAL};

const GREEN: Look = Look {
    color: "#2f7d3a",
    roughness: 0.6,
};

/// How far the pins stand below the board, in mm.
const TAIL: f64 = 3.0;

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    let holes: Vec<StdPad> = part.pads.iter().filter(|p| p.through).copied().collect();
    if ["R", "C", "L", "D", "F"].contains(&part.letters.as_str()) {
        return None;
    }
    if part.is_flat() {
        return super::smd_shroud::recognize(part).or_else(|| smd_pins(part));
    }
    if holes.len() < 2 {
        return None;
    }
    module(part, &holes)
        .or_else(|| shrouded(part))
        .or_else(|| power_header(part))
        .or_else(|| wire_header(part))
        .or_else(|| terminals(part))
        .or_else(|| pins(part))
}

/// The side of a square pin that fits a hole, at most `most`.
fn pin_side(drill: f64, most: f64) -> Option<f64> {
    let side = ((drill / 2.0 - 0.035) * std::f64::consts::SQRT_2).min(most);
    (side >= 0.25).then_some(side)
}

/// The part with its longer side along `u`, about the middle of the pads.
fn along(part: &Part<'_>) -> Option<View> {
    let (x0, y0, x1, y1) = part.centers()?;
    let place = Place::new(((x0 + x1) / 2.0, (y0 + y1) / 2.0), x1 - x0 >= y1 - y0);
    Some(View::new(part, place))
}

/// The distinct places of the pads along `u` and `v`.
fn grid(view: &View) -> (Vec<f64>, Vec<f64>) {
    let distinct = |values: Vec<f64>| {
        let mut values = values;
        values.sort_by(f64::total_cmp);
        values.dedup_by(|a, b| (*a - *b).abs() < 0.1);
        values
    };
    (
        distinct(view.pads.iter().map(|p| p.x).collect()),
        distinct(view.pads.iter().map(|p| p.y).collect()),
    )
}

// --- Pin headers -----------------------------------------------------------------------------

/// Whether the name is one of a plain pin header, such as "1x04", "ma05-2", "jp7q", "p4", and
/// "pinheader_1x04".
fn is_header(part: &Part<'_>) -> bool {
    let name = part.footprint.as_str();
    let sized = |word: &str| {
        word.split_once('x').is_some_and(|(rows, count)| {
            let number =
                |s: &str| !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit());
            number(rows) && number(count)
        })
    };
    let numbered = |prefix: &str| {
        name.strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    // "p4", "h6", and "08p": a letter and the number of pins.
    let digits = |s: &str| !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit());
    let counted = name.strip_prefix(['p', 'h']).is_some_and(digits)
        || name.strip_suffix('p').is_some_and(digits);
    counted
        || name.split(['_', '-', ' ', '/']).any(sized)
        || numbered("ma0")
        || numbered("ma1")
        || numbered("jp")
        || has(
            name,
            &[
                "pinheader",
                "pin_header",
                "pin_array",
                "header",
                "icsp",
                "254p",
                "pol254",
                "ftsh",
                "jumper",
            ],
        )
}

fn pins(part: &Part<'_>) -> Option<Standard> {
    if !is_header(part) || !part.is_wired() {
        return None;
    }
    let name = part.footprint.as_str();
    if has(name, &["_90", "-90", "/90", "horizontal", "angled"]) {
        return angled(part);
    }
    // The usual header, whatever its designator is.
    if let Some(found) = header("J1", "pin", part.pads) {
        return Some(found);
    }
    // A header of another pitch.
    let view = along(part)?;
    let (us, vs) = grid(&view);
    if us.len().saturating_mul(vs.len()) != view.pads.len() || vs.len() > 3 || us.len() > 50 {
        return None;
    }
    let pitch = super::super::pitch(&us)?;
    if !(0.95..=3.0).contains(&pitch) {
        return None;
    }
    let scale = pitch / 2.54;
    let side = pin_side(view.drill(), 0.64 * scale.max(0.6))?;
    let (half, deep) = (us.len() as f64 * pitch / 2.0, vs.len() as f64 * pitch / 2.0);
    let top = 2.5 * scale.max(0.6);
    let p = view.place;
    let mut body = p.boxed((-half, half), (-deep, deep), (0.0, top));
    let mut leads = Vec::new();
    for pad in &view.pads {
        let h = side / 2.0;
        let (u, v) = ((pad.x - h, pad.x + h), (pad.y - h, pad.y + h));
        body.openings.push(p.rect(u, v));
        leads.push(p.boxed(u, v, (-TAIL, top + 6.0 * scale.max(0.6))));
    }
    let (r, n) = (vs.len(), us.len());
    let mut found = made(
        format!("{r}x{n} pin header, {pitch:.2} mm"),
        vec![body],
        DARK,
        leads,
    );
    found.leads_look = GOLD;
    Some(found)
}

/// An upright header of two rows at 1.27 mm that is soldered on flat pads: a tail of each pin
/// runs flat under the strip to its pad. Typical numbers, not one maker's: a strip 1.27 mm to a
/// pin, 2.6 mm wide and 1.5 mm high on 0.2 mm tails, with 0.4 mm square gold pins 3.0 mm above it.
fn smd_pins(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    let other = [
        "_90",
        "-90",
        "/90",
        "horizontal",
        "angled",
        "box",
        "idc",
        "shroud",
        "socket",
        "female",
    ];
    if (!is_header(part) && !part.word(&["swd"]))
        || has(name, &other)
        || super::smd_shroud::named(part)
    {
        return None;
    }
    // A header of two or three positions is wider than it is long, so both directions are asked.
    let (x0, y0, x1, y1) = part.centers()?;
    let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (view, n) = [true, false].into_iter().find_map(|along_x| {
        let view = View::new(part, Place::new(middle, along_x));
        let (us, vs) = grid(&view);
        let [low, high] = vs.as_slice() else {
            return None;
        };
        let n = us.len();
        let pitch = super::super::pitch(&us)?;
        let fits = (2..=50).contains(&n)
            && view.pads.len() == 2 * n
            && (1.25..=1.29).contains(&pitch)
            && (3.0..=4.6).contains(&(high - low))
            // One pad at each place of each row.
            && us.iter().all(|u| {
                let at = view.pads.iter().filter(|p| (p.x - u).abs() < 0.1);
                let rows: Vec<bool> = at.map(|p| p.y > 0.0).collect();
                rows.len() == 2 && rows.first() != rows.last()
            });
        fits.then_some((view, n))
    })?;
    let p = view.place;
    let (half, side, row) = (n as f64 * 1.27 / 2.0, 0.2, 0.635);
    let mut body = p.boxed((-half, half), (-1.3, 1.3), (0.2, 1.7));
    let mut leads = Vec::new();
    for pad in &view.pads {
        let out = pad.y.signum();
        let u = (pad.x - side, pad.x + side);
        let pin = (out * (row - side), out * (row + side));
        let pin = (pin.0.min(pin.1), pin.0.max(pin.1));
        let end = out * (pad.y.abs() + 0.35);
        let start = out * (row - side);
        body.openings.push(p.rect(u, pin));
        leads.push(p.boxed(u, pin, (0.2, 4.7)));
        leads.push(p.boxed(u, (start.min(end), start.max(end)), (0.0, 0.2)));
    }
    let mut found = made(
        format!("2x{n} surface-mount pin header, 1.27 mm"),
        vec![body],
        DARK,
        leads,
    );
    found.leads_look = GOLD;
    Some(found)
}

/// A single row of pins that leave the board to the side.
fn angled(part: &Part<'_>) -> Option<Standard> {
    let view = part.lined()?;
    let pitch = view.pitch().filter(|p| (2.4..=2.7).contains(p))?;
    let middle = view.drawn.map_or(0.0, |d| (d.1 + d.3) / 2.0);
    let turned;
    let view = if middle < 0.0 {
        turned = view.reversed();
        &turned
    } else {
        &view
    };
    let side = pin_side(view.drill(), 0.64)?;
    let (p, z, h) = (view.place, 1.27, side / 2.0);
    let bent = [
        (-h, -TAIL),
        (h, -TAIL),
        (h, z - h),
        (10.0, z - h),
        (10.0, z + h),
        (-h, z + h),
    ];
    let leads = view
        .pads
        .iter()
        .map(|l| p.along(&bent, &[], (l.x - h, l.x + h)))
        .collect();
    let n = view.pads.len();
    let half = n as f64 * pitch / 2.0;
    let body = p.boxed((-half, half), (1.5, 4.0), (0.0, 2.54));
    let mut found = made(
        format!("1x{n} pin header to the side, 2.54 mm"),
        vec![body],
        DARK,
        leads,
    );
    found.leads_look = GOLD;
    Some(if middle.abs() < 0.3 {
        found.noting("the file doesn't say to which side the pins point")
    } else {
        found
    })
}

// --- Sockets for modules ---------------------------------------------------------------------

/// Boards that stand on this one, such as motor drivers: the sockets that they plug into, 8.5 mm
/// high. Every straight line of three or more holes at 2.54 mm is one socket.
fn module(part: &Part<'_>, holes: &[StdPad]) -> Option<Standard> {
    let name = part.footprint.as_str();
    let driver = has(
        name,
        &[
            "a4988",
            "a4983",
            "pololu",
            "stepper",
            "botstep",
            "sd8825",
            "drv8825",
            "stepstick",
            "breakout",
            "carrier",
        ],
    );
    let shield = has(name, &["arduino", "shield", "expansion"]);
    if !(driver || shield) || holes.len() < 6 {
        return None;
    }
    let runs = lines(holes);
    let count: usize = runs.iter().map(|(_, n)| n.len()).sum();
    if count.saturating_mul(4) < holes.len().saturating_mul(3) {
        return None;
    }
    let (mut body, mut leads) = (Vec::new(), Vec::new());
    for (along_x, run) in &runs {
        let (a, b) = (run.first()?, run.last()?);
        let p = Place::new(((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), *along_x);
        let half = run.len() as f64 * 1.27;
        body.push(p.boxed((-half, half), (-1.25, 1.25), (0.0, 1.5)));
        let mut upper = p.boxed((-half, half), (-1.25, 1.25), (1.5, 8.5));
        for pad in run {
            let (u, _) = p.seen(pad.x, pad.y);
            upper.openings.push(p.rect((u - 0.4, u + 0.4), (-0.4, 0.4)));
            let side = pin_side(pad.drill, 0.6)?;
            leads.push(p.pin(u, 0.0, side, (-TAIL, 0.0)));
        }
        body.push(upper);
    }
    let what = if driver {
        "sockets for a driver module"
    } else {
        "sockets for another board"
    };
    let mut found = made(what.to_string(), body, DARK, leads);
    found.leads_look = GOLD;
    Some(found.noting("the board that plugs into the sockets is not drawn"))
}

/// Straight lines of holes 2.54 mm apart, the longer ones first. Each hole is in one of them.
fn lines(holes: &[StdPad]) -> Vec<(bool, Vec<StdPad>)> {
    const PITCH: f64 = 2.54;
    let mut left = holes.to_vec();
    let mut out: Vec<(bool, Vec<StdPad>)> = Vec::new();
    loop {
        let mut best: (bool, Vec<StdPad>) = (true, Vec::new());
        for along_x in [true, false] {
            let key = |p: &StdPad| if along_x { (p.y, p.x) } else { (p.x, p.y) };
            let mut sorted = left.clone();
            sorted.sort_by(|a, b| {
                let (a, b) = (key(a), key(b));
                let line = |v: f64| (v / 0.2).round();
                line(a.0).total_cmp(&line(b.0)).then(a.1.total_cmp(&b.1))
            });
            let mut run: Vec<StdPad> = Vec::new();
            for pad in sorted {
                let next = run.last().is_some_and(|last| {
                    let (a, b) = (key(last), key(&pad));
                    (a.0 - b.0).abs() < 0.1 && (b.1 - a.1 - PITCH).abs() < 0.06
                });
                if !next {
                    run.clear();
                }
                run.push(pad);
                if run.len() > best.1.len() {
                    best = (along_x, run.clone());
                }
            }
        }
        if best.1.len() < 3 || out.len() >= 40 {
            return out;
        }
        left.retain(|p| !best.1.contains(p));
        out.push(best);
    }
}

// --- Headers in a shroud ---------------------------------------------------------------------

/// An open box about `u` and `v`, with a floor.
fn tray(
    p: &Place,
    (u, v): ((f64, f64), (f64, f64)),
    wall: f64,
    (floor, top): (f64, f64),
) -> Vec<Solid> {
    let mut upper = p.boxed(u, v, (floor, top));
    upper
        .openings
        .push(p.rect((u.0 + wall, u.1 - wall), (v.0 + wall, v.1 - wall)));
    vec![p.boxed(u, v, (0.0, floor)), upper]
}

/// A shrouded header of two rows for a ribbon cable. Typical numbers of a 2.54 mm box
/// header: 10.2 mm longer than its row of pins, 8.9 mm deep and high.
fn shrouded(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    let ml = name
        .strip_prefix("ml")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    if !(ml || has(name, &["idc", "shroud", "box_header", "boxheader"])) || !part.is_wired() {
        return None;
    }
    let view = along(part)?;
    let (us, vs) = grid(&view);
    let deep = vs.last()? - vs.first()?;
    let pitch = super::super::pitch(&us)?;
    if vs.len() != 2
        || (deep - 2.54).abs() > 0.1
        || (pitch - 2.54).abs() > 0.1
        || us.len().saturating_mul(2) != view.pads.len()
    {
        return None;
    }
    let side = pin_side(view.drill(), 0.64)?;
    let half = (us.len().saturating_sub(1) as f64 * 2.54 + 10.2) / 2.0;
    let p = view.place;
    let body = tray(&p, ((-half, half), (-4.45, 4.45)), 1.2, (2.3, 8.9));
    let leads = view
        .pads
        .iter()
        .flat_map(|l| {
            [
                p.pin(l.x, l.y, side, (-TAIL, 0.0)),
                p.pin(l.x, l.y, side, (2.3, 8.0)),
            ]
        })
        .collect();
    let n = us.len();
    let mut found = made(format!("2x{n} box header, 2.54 mm"), body, DARK, leads);
    found.leads_look = GOLD;
    Some(found.noting("the notch in its wall is not drawn"))
}

/// Two rows of pins, each in a square chamber: the 4.2 mm and the 3.0 mm power connectors.
fn power_header(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    if !has(
        name,
        &[
            "5566",
            "39-29",
            "minifit",
            "mini-fit",
            "micro-fit",
            "microfit",
            "43045",
            "43650",
            "4304502",
            "436500",
        ],
    ) {
        return None;
    }
    let holes: Vec<StdPad> = part.pads.iter().filter(|p| p.through).copied().collect();
    let part = Part {
        letters: String::new(),
        footprint: String::new(),
        led: false,
        pads: &holes,
        drawn: part.drawn,
    };
    let (x0, y0, x1, y1) = part.centers()?;
    // The row with the pitch of the family runs along `u`.
    let (view, us, vs, pitch, gap) = [true, false].into_iter().find_map(|along_x| {
        let place = Place::new(((x0 + x1) / 2.0, (y0 + y1) / 2.0), along_x);
        let mut view = View::new(&part, place);
        let (us, vs) = grid(&view);
        let [low, high] = vs.as_slice() else {
            return None;
        };
        let gap = high - low;
        let pitch = [(4.2, 5.5), (3.0, 3.0)]
            .into_iter()
            .find(|(_, row)| (gap - row).abs() < 0.1)?
            .0;
        // A peg for alignment has a hole too, off the grid.
        let first = us.first().copied()?;
        view.pads.retain(|p| {
            let steps = (p.x - first) / pitch;
            (steps - steps.round()).abs() < 0.05
        });
        let regular =
            us.len() < 2 || super::super::pitch(&us).is_some_and(|p| (p - pitch).abs() < 0.1);
        regular.then_some((view, us, vs, pitch, gap))
    })?;
    let large = pitch > 4.0;
    let (over, deep, h, chamber) = if large {
        (1.2, 9.6, 12.8, 3.6)
    } else {
        (3.6, 7.0, 9.9, 2.4)
    };
    let half = (us.len() as f64 * pitch + over) / 2.0;
    let v = view.across(deep);
    let p = view.place;
    let mut upper = p.boxed((-half, half), v, (3.0, h));
    let mut leads = Vec::new();
    let side = pin_side(view.drill(), if large { 1.1 } else { 0.64 })?;
    let c = chamber / 2.0;
    // The chambers touch the pins' rows, and stay inside the block.
    let shift = (v.0 + v.1) / 2.0;
    for pad in &view.pads {
        let row = shift + (gap.min(4.4) / 2.0).copysign(pad.y);
        upper
            .openings
            .push(p.rect((pad.x - c, pad.x + c), (row - c + 0.2, row + c - 0.2)));
        leads.push(p.pin(pad.x, pad.y, side, (-TAIL, 0.0)));
        leads.push(p.pin(pad.x, row, side, (3.0, h - 2.0)));
    }
    let body = vec![p.boxed((-half, half), v, (0.0, 3.0)), upper];
    let (r, n) = (vs.len(), us.len());
    let look = if large { LIGHT } else { DARK };
    Some(
        made(
            format!("{r}x{n} power connector, {pitch} mm"),
            body,
            look,
            leads,
        )
        .noting("the latch is not drawn"),
    )
}

/// Headers for a plug with wires, by family: words of the name, the pitch, how much longer the
/// housing is than the line of its pins (0 for one pitch to a pin), its depth and height, and its wall. The numbers
/// are nominal ones of the families, in mm.
struct Family {
    words: &'static [&'static str],
    name: &'static str,
    pitch: f64,
    over: f64,
    deep: f64,
    h: f64,
    /// An open housing around the pins, or a low base with a wall behind them.
    housed: bool,
}

const fn family(
    words: &'static [&'static str],
    name: &'static str,
    (pitch, over): (f64, f64),
    (deep, h): (f64, f64),
    housed: bool,
) -> Family {
    Family {
        words,
        name,
        pitch,
        over,
        deep,
        h,
        housed,
    }
}

const FAMILIES: [Family; 8] = [
    family(
        &["jst_vh", "vh-", "-vh"],
        "VH",
        (3.96, 3.9),
        (8.5, 9.4),
        false,
    ),
    family(
        &["jst_xh", "xh-", "-xh"],
        "XH",
        (2.5, 2.4),
        (5.75, 7.0),
        true,
    ),
    family(
        &["jst_eh", "eh-", "-eh"],
        "EH",
        (2.5, 2.5),
        (3.8, 6.0),
        true,
    ),
    family(
        &["jst_ph", "jst-ph", "ph-", "-ph"],
        "PH",
        (2.0, 1.9),
        (4.5, 6.0),
        true,
    ),
    family(
        &["jst_zh", "zh-", "-zh", "zr-"],
        "ZH",
        (1.5, 1.5),
        (3.5, 4.3),
        true,
    ),
    family(
        &["kk-156", "kk_156", "kk_396", "3.96"],
        "3.96 mm friction lock",
        (3.96, 0.0),
        (7.6, 12.0),
        false,
    ),
    family(
        &[
            "kk", "molex-1x", "molex_1x", "619", "6410", "fanpin", "fan_pin",
        ],
        "2.54 mm friction lock",
        (2.54, 0.0),
        (5.8, 11.5),
        false,
    ),
    family(
        &["conn", "molex"],
        "2.54 mm friction lock",
        (2.54, 0.0),
        (5.8, 11.5),
        false,
    ),
];

/// Whether the name names a family of wire headers. A word with a hyphen at one end, such as
/// "-ph", is a word of the name: "-phoenix" and "graph-" have it inside.
fn says_family(part: &Part<'_>, words: &[&str]) -> bool {
    words.iter().any(
        |w| match w.strip_prefix('-').or_else(|| w.strip_suffix('-')) {
            Some(code) => part.word(&[code]),
            None => part.footprint.contains(w),
        },
    )
}

fn wire_header(part: &Part<'_>) -> Option<Standard> {
    let holes: Vec<StdPad> = part.pads.iter().filter(|p| p.through).copied().collect();
    let name = part.footprint.as_str();
    let part = Part {
        letters: String::new(),
        footprint: name.to_string(),
        led: crate::standard::names_led(name),
        pads: &holes,
        drawn: part.drawn,
    };
    let view = part.lined()?;
    let (u0, u1) = view.ends();
    let n = view.pads.len();
    let pitch = view.pitch()?;
    let f = FAMILIES
        .iter()
        .find(|f| says_family(&part, f.words) && (pitch - f.pitch).abs() < 0.06)?;
    if n > 20 {
        return None;
    }
    let side = pin_side(view.drill(), if f.pitch > 3.0 { 1.1 } else { 0.64 })?;
    let over = if f.over > 0.0 { f.over } else { f.pitch };
    let half = (u1 - u0 + over) / 2.0;
    // The names of the headers that open to the side: "S2B-EH", "horizontal".
    let lying = has(
        name,
        &["horizontal", "90deg", "_s2b", "_s3b", "_s4b", "right"],
    );
    let middle = view.drawn.map_or(0.0, |d| (d.1 + d.3) / 2.0);
    let turned;
    let view = if middle < -0.05 {
        turned = view.reversed();
        &turned
    } else {
        &view
    };
    let p = view.place;
    let what = format!("1x{n} {} header", f.name);
    if lying {
        return Some(sideways(view, f, half, side, what));
    }
    let v = view.across(f.deep);
    let floor = 0.3 * f.h;
    let pin = |l: &StdPad, z: (f64, f64)| p.pin(l.x, l.y, side, z);
    let mut leads: Vec<Solid> = view.pads.iter().map(|l| pin(l, (-TAIL, 0.0))).collect();
    let body = if f.housed {
        let wall = (0.12 * f.deep).clamp(0.4, 0.8);
        leads.extend(view.pads.iter().map(|l| pin(l, (floor, f.h - 0.8))));
        tray(&p, ((-half, half), v), wall, (floor, f.h))
    } else {
        // A base, and behind the pins the wall that the plug snaps over.
        let base = 0.28 * f.h;
        leads.extend(view.pads.iter().map(|l| pin(l, (base, f.h))));
        let back = (v.0, (v.0 + 1.0).min(-side / 2.0 - 0.1));
        let wall = (half - 0.5 * f.pitch).max(0.6 * half);
        vec![
            p.boxed((-half, half), v, (0.0, base)),
            p.boxed((-wall, wall), back, (base, 0.9 * f.h)),
        ]
    };
    let mut found = made(what, body, LIGHT, leads);
    if f.pitch < 3.0 {
        found.leads_look = GOLD;
    }
    Some(if f.housed || middle.abs() > 0.3 {
        found
    } else {
        found.noting("the file doesn't say on which side its wall is")
    })
}

/// A header whose plug comes from the side: a housing open toward `v`.
fn sideways(view: &View, f: &Family, half: f64, side: f64, what: String) -> Standard {
    let p = view.place;
    let end = view.drawn.map_or(f.h, |d| d.3).clamp(0.7 * f.h, 2.0 * f.h);
    let start = -0.8;
    let floor = start + 0.35 * (end - start);
    let (high, wall) = (f.deep, (0.12 * f.deep).clamp(0.4, 0.8));
    let z = high / 2.0;
    let across = p.turned();
    let outline = [(-half, 0.0), (half, 0.0), (half, high), (-half, high)];
    let inner = [
        (-half + wall, wall),
        (half - wall, wall),
        (half - wall, high - wall),
        (-half + wall, high - wall),
    ];
    let body = vec![
        across.along(&outline, &[], (start, floor)),
        across.along(&outline, &[&inner], (floor, end)),
    ];
    let h = side / 2.0;
    let mut leads = Vec::new();
    for l in &view.pads {
        leads.push(p.pin(l.x, l.y, side, (-TAIL, 0.0)));
        leads.push(p.boxed((l.x - h, l.x + h), (floor, end - 0.8), (z - h, z + h)));
    }
    let mut found = made(format!("{what} to the side"), body, LIGHT, leads);
    found.leads_look = GOLD;
    found
}

// --- Terminal blocks -------------------------------------------------------------------------

/// Blocks with screws, and headers for a pluggable one.
pub(super) fn terminals(part: &Part<'_>) -> Option<Standard> {
    let name = part.footprint.as_str();
    if !has(
        name,
        &[
            "terminal", "tblock", "screwt", "mkds", "mstb", "phoenix", "weidm", "w237", "mors",
            "term_", "28283", "28439", "1715", "9090-", "12-5,08", "3.5mm_", "5.08mm", "barrier",
        ],
    ) || !part.is_wired()
    {
        return None;
    }
    let view = along(part)?;
    // A block with more than one hole to a contact counts once along its length.
    let (us, vs) = grid(&view);
    let deep = vs.last()? - vs.first()?;
    if deep > 6.0 || us.len() > 24 {
        return None;
    }
    let single: Vec<f64> = us.iter().fold(Vec::new(), |mut out: Vec<f64>, u| {
        if out.last().is_none_or(|last| u - last > 2.4) {
            out.push(*u);
        }
        out
    });
    let pitch = super::super::pitch(&single).filter(|p| (2.45..=12.0).contains(p))?;
    let n = single.len();
    let (first, last) = (*single.first()?, *single.last()?);
    let middle = view.drawn.map_or(0.0, |d| (d.1 + d.3) / 2.0);
    let turned;
    let mut center = (first + last) / 2.0;
    let view = if middle < -0.2 {
        turned = view.reversed();
        center = -center;
        &turned
    } else {
        &view
    };
    let p = view.place;
    let half = n as f64 * pitch / 2.0;
    let side = pin_side(view.drill(), 1.0)?;
    let leads: Vec<Solid> = view
        .pads
        .iter()
        .map(|l| p.pin(l.x, l.y, side, (-TAIL, 0.0)))
        .collect();
    let u = (center - half, center + half);
    if has(name, &["mstb"]) {
        return Some(pluggable(view, u, (n, pitch), leads, name));
    }
    let (depth, h) = match pitch {
        x if x < 3.0 => (6.5, 8.5),
        x if x < 4.5 => (7.0, 8.5),
        x if x < 7.0 => (8.1, 10.0),
        _ => (11.0, 13.0),
    };
    let v = view.across(depth);
    // Each screw sits in a round opening of the top, and each wire in a square one of the front.
    let row = (v.0 + v.1) / 2.0;
    let r = (0.32 * pitch).min(2.2);
    let mut upper = p.boxed(u, v, (h - 1.5, h));
    let mut screws = Vec::new();
    let mut slots = Vec::new();
    let across = p.turned();
    let z = (1.2, 1.2 + (0.6 * pitch).min(3.6));
    let mouths: Vec<[(f64, f64); 4]> = (0..n)
        .map(|i| {
            let at = center - half + (i as f64 + 0.5) * pitch;
            let (x, y) = p.at(at, row);
            upper.openings.push(super::circle(x, y, r));
            screws.push(super::cylinder(x, y, r - 0.1, (h - 1.5, h - 0.5)));
            let w = 0.3 * pitch;
            // Along the turned place, `v` runs against this one's `u`.
            [
                (-at - w, z.0),
                (-at + w, z.0),
                (-at + w, z.1),
                (-at - w, z.1),
            ]
        })
        .collect();
    slots.extend(mouths.iter().map(|m| m.as_slice()));
    let outline = [(-u.1, 0.0), (-u.0, 0.0), (-u.0, h - 1.5), (-u.1, h - 1.5)];
    let front = v.1 - 0.4 * depth;
    let body = vec![
        across.along(&outline, &[], (v.0, front)),
        across.along(&outline, &slots, (front, v.1)),
        upper,
    ];
    let found = made(
        format!("1x{n} screw terminal, {pitch:.2} mm"),
        body,
        GREEN,
        leads,
    )
    .and("screws", screws, METAL);
    Some(if middle.abs() <= 0.2 {
        found.noting("the file doesn't say from which side the wires come")
    } else {
        found
    })
}

/// The part of a pluggable terminal block that stays on the board: upright (a "V" in the name)
/// or open to the side. Typical numbers for 5.08 mm: 12 mm by 8.6 mm.
fn pluggable(
    view: &View,
    u: (f64, f64),
    (n, pitch): (usize, f64),
    mut leads: Vec<Solid>,
    name: &str,
) -> Standard {
    let p = view.place;
    let wall = 1.0;
    let pins: Vec<f64> = view.pads.iter().map(|l| l.x).collect();
    let what = format!("1x{n} header for a pluggable terminal, {pitch:.2} mm");
    if has(name, &["mstbv"]) {
        let v = view.across(8.6);
        let row = (v.0 + v.1) / 2.0;
        leads.extend(pins.iter().map(|x| p.pin(*x, row, 1.0, (3.0, 10.5))));
        return made(what, tray(&p, (u, v), wall, (3.0, 12.0)), GREEN, leads);
    }
    let v = view.across(12.0);
    let across = p.turned();
    let h = 8.6;
    let outline = [(-u.1, 0.0), (-u.0, 0.0), (-u.0, h), (-u.1, h)];
    let inner = [
        (-u.1 + wall, wall),
        (-u.0 - wall, wall),
        (-u.0 - wall, h - wall),
        (-u.1 + wall, h - wall),
    ];
    let back = v.0 + 3.0;
    let body = vec![
        across.along(&outline, &[], (v.0, back)),
        across.along(&outline, &[&inner], (back, v.1)),
    ];
    leads.extend(
        pins.iter()
            .map(|x| p.boxed((x - 0.5, x + 0.5), (back, v.1 - 1.5), (3.8, 4.8))),
    );
    made(what, body, GREEN, leads)
}

#[cfg(test)]
mod tests {
    use super::super::{check, footprint};
    use super::*;

    /// Rows of holes: how many along x and y, the two pitches, and the drill.
    fn holes(n: (u32, u32), pitch: (f64, f64), drill: f64) -> Vec<StdPad> {
        let mut out = Vec::new();
        let start = |n: u32, p: f64| -f64::from(n.saturating_sub(1)) * p / 2.0;
        for j in 0..n.1 {
            for i in 0..n.0 {
                out.push(StdPad {
                    x: start(n.0, pitch.0) + f64::from(i) * pitch.0,
                    y: start(n.1, pitch.1) + f64::from(j) * pitch.1,
                    w: 1.6 * drill,
                    h: 1.6 * drill,
                    through: true,
                    drill,
                });
            }
        }
        out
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

    /// Flat pads of two rows: so many positions at 1.27 mm, the rows so far apart.
    fn flat_rows(n: u32, apart: f64) -> Vec<StdPad> {
        holes((n, 2), (1.27, apart), 0.5)
            .into_iter()
            .map(|p| StdPad {
                w: 0.74,
                h: 2.4,
                through: false,
                drill: 0.0,
                ..p
            })
            .collect()
    }

    #[test]
    fn a_header_of_two_rows_on_flat_pads_stands_on_its_tails() {
        let name = "pinheader_2x05_p1.27mm_vertical_smd";
        // Also one that is wider than it is long, and one that is turned.
        for n in [2, 5, 20] {
            for turned in [false, true] {
                let mut pads = flat_rows(n, 3.9);
                if turned {
                    for p in &mut pads {
                        (p.x, p.y, p.w, p.h) = (p.y, p.x, p.h, p.w);
                    }
                }
                let got = found("J", name, &pads, None).unwrap();
                assert_eq!(
                    got.package,
                    format!("2x{n} surface-mount pin header, 1.27 mm")
                );
                assert_eq!(got.leads.len(), 4 * n as usize);
                let (x0, y0, x1, y1) = footprint(&got.body);
                let (long, wide) = (f64::from(n) * 1.27, 2.6);
                let (along, across) = if turned {
                    (y1 - y0, x1 - x0)
                } else {
                    (x1 - x0, y1 - y0)
                };
                assert!((along - long).abs() < 1e-6 && (across - wide).abs() < 1e-6);
            }
        }
        // Near misses: rows as far apart as a gull wing package's, a pad short, another name,
        // and a header that faces the side.
        assert!(found("J", name, &flat_rows(5, 5.3), None).is_none());
        assert!(found("J", name, &flat_rows(5, 3.9)[1..], None).is_none());
        assert!(found("J", "conn_custom", &flat_rows(5, 3.9), None).is_none());
        let angled = "pinheader_2x05_p1.27mm_horizontal_smd";
        assert!(found("J", angled, &flat_rows(5, 3.9), None).is_none());
    }

    #[test]
    fn a_family_of_headers_is_a_word_of_the_name() {
        let says = |footprint: &str| {
            let part = Part {
                letters: String::new(),
                footprint: footprint.into(),
                led: crate::standard::names_led(footprint),
                pads: &[],
                drawn: None,
            };
            says_family(&part, &["jst_ph", "jst-ph", "ph-", "-ph"])
        };
        assert!(says("jst_ph_b2b-ph-k") && says("s2b-ph-k"));
        assert!(!says("conn-phoenix_2") && !says("graph-paper"));
    }

    #[test]
    fn a_connector_is_told_by_its_name_and_its_pitch() {
        for (name, n, pitch, package) in [
            ("1x04", (4, 1), 2.54, "1x4 pin header, 2.54 mm"),
            ("ma05-2", (5, 2), 2.54, "2x5 pin header, 2.54 mm"),
            ("jp7q", (7, 2), 2.54, "2x7 pin header, 2.54 mm"),
            ("p4", (4, 1), 2.54, "1x4 pin header, 2.54 mm"),
            ("08p", (8, 1), 2.54, "1x8 pin header, 2.54 mm"),
            ("micro_5x2", (5, 2), 1.27, "2x5 pin header, 1.27 mm"),
            (
                "1x04_90",
                (4, 1),
                2.54,
                "1x4 pin header to the side, 2.54 mm",
            ),
            ("ml10", (5, 2), 2.54, "2x5 box header, 2.54 mm"),
            (
                "idc-header_2x05_p2.54mm",
                (5, 2),
                2.54,
                "2x5 box header, 2.54 mm",
            ),
            (
                "molex-1x4",
                (4, 1),
                2.54,
                "1x4 2.54 mm friction lock header",
            ),
            (
                "conn_kk_2.54_4w",
                (4, 1),
                2.54,
                "1x4 2.54 mm friction lock header",
            ),
            ("kk-156-4", (4, 1), 3.96, "1x4 3.96 mm friction lock header"),
            ("jst_vh_b2p-vh-b_1x02", (2, 1), 3.96, "1x2 VH header"),
            ("jst-ph-3p", (3, 1), 2.0, "1x3 PH header"),
            (
                "jst_eh_s3b-eh_1x03_horizontal",
                (3, 1),
                2.5,
                "1x3 EH header to the side",
            ),
            (
                "screwterminal-5mm-2",
                (2, 1),
                5.0,
                "1x2 screw terminal, 5.00 mm",
            ),
            (
                "6pos tblock 5mm",
                (6, 1),
                5.0,
                "1x6 screw terminal, 5.00 mm",
            ),
            (
                "mstbv4",
                (4, 1),
                5.08,
                "1x4 header for a pluggable terminal, 5.08 mm",
            ),
            (
                "mstba2",
                (2, 1),
                5.08,
                "1x2 header for a pluggable terminal, 5.08 mm",
            ),
        ] {
            let pads = holes(n, (pitch, pitch), 1.1);
            let turned: Vec<StdPad> = pads
                .iter()
                .map(|p| StdPad {
                    x: -p.y,
                    y: p.x,
                    ..*p
                })
                .collect();
            for pads in [&pads, &turned] {
                let got = found("X", name, pads, None).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(got.package, package, "{name}");
            }
        }
        let pads = holes((4, 1), (2.54, 2.54), 1.0);
        for (letters, name) in [("X", "relay"), ("R", "1x04"), ("X", "mstb4")] {
            let far = holes((2, 1), (30.0, 2.54), 1.0);
            let pads = if name == "mstb4" { &far } else { &pads };
            assert!(found(letters, name, pads, None).is_none(), "{name}");
        }
    }

    #[test]
    fn a_driver_module_stands_on_two_sockets() {
        let pads = holes((8, 2), (2.54, 12.7), 1.0);
        let got = found("U", "a4988breakout", &pads, None).unwrap();
        assert_eq!(got.package, "sockets for a driver module");
        assert_eq!((got.body.len(), got.leads.len()), (4, 16));
        let (x0, y0, x1, y1) = footprint(&got.body);
        assert!((x1 - x0 - 20.32).abs() < 1e-6 && (y1 - y0 - 15.2).abs() < 1e-6);
        assert_eq!(got.height(), 8.5);
    }

    #[test]
    fn a_power_connector_has_a_chamber_for_each_pin() {
        let pads = holes((3, 2), (4.2, 5.5), 1.8);
        let got = found("J", "5566-6", &pads, None).unwrap();
        assert_eq!(got.package, "2x3 power connector, 4.2 mm");
        assert_eq!(got.body[1].openings.len(), 6);
    }

    #[test]
    fn a_header_faces_the_way_it_is_drawn() {
        let pads = holes((3, 1), (2.5, 2.5), 0.9);
        for down in [false, true] {
            let drawn = if down {
                (-5.0, -7.0, 5.0, 1.0)
            } else {
                (-5.0, -1.0, 5.0, 7.0)
            };
            let got = found("J", "jst_eh_s3b-eh_1x03", &pads, Some(drawn)).unwrap();
            let (_, y0, _, y1) = footprint(&got.body);
            let (near, far) = if down { (y1, -y0) } else { (-y0, y1) };
            assert!((near - 0.8).abs() < 1e-6 && (far - 7.0).abs() < 1e-6);
        }
    }
}
