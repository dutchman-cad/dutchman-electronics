//! A typical keyed 2x5 surface-mount header. Dimensions are rounded family estimates in mm,
//! rather than a particular product's dimensions: 9.0 x 5.0 x 5.0 overall, a 0.8 mm floor,
//! 0.6 mm walls, a 2.0 mm keying slot, and 0.4 mm pins on a 1.27 mm grid.

use super::super::{has, Standard, StdPad, GOLD};
use super::{made, valid_pad, Part, Place, View, DARK};

#[cfg(test)]
#[path = "smd_shroud_tests.rs"]
mod tests;

pub(super) fn named(part: &Part<'_>) -> bool {
    let key = part.key();
    part.word(&["shrouded", "shroud", "idc"])
        || key.contains("boxheader")
        || key.contains("headerbox")
        || (part.coded(&["ftsh"])
            && part
                .footprint
                .split('-')
                .skip(1)
                .any(|option| option.split('_').next() == Some("k")))
}

/// The keying slot is on the side of pad `one`; without it, on a typical side.
pub(in crate::standard) fn from_names(
    part: &Part<'_>,
    value: &str,
    one: Option<StdPad>,
) -> Option<Standard> {
    if sideways(part) {
        return None;
    }
    recognize(part, one).or_else(|| {
        if value.is_empty() || value.len() > 128 {
            return None;
        }
        recognize(&part.with_name(value), one)
    })
}

fn recognize(part: &Part<'_>, one: Option<StdPad>) -> Option<Standard> {
    if !named(part)
        || sideways(part)
        || part.pads.len() != 10
        || !part.is_flat()
        || !part.pads.iter().all(valid_pad)
        || ["R", "C", "CP", "L", "D", "F"].contains(&part.letters.as_str())
    {
        return None;
    }
    let (x0, y0, x1, y1) = part.centers()?;
    let middle = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let view = [true, false].into_iter().find_map(|along_x| {
        let view = View::new(part, Place::new(middle, along_x));
        // Each of the ten expected sites must contain exactly one pad. This also rejects
        // repeated pads, unequal rows, and a through-hole mounting lug.
        let fits = (-2..=2).all(|i| {
            [-1.0, 1.0].into_iter().all(|sign| {
                view.pads
                    .iter()
                    .filter(|pad| {
                        (pad.x - f64::from(i) * 1.27).abs() <= 0.02
                            && (1.5..=2.3).contains(&(sign * pad.y))
                            && pad.w > 0.0
                            && pad.h > 0.0
                    })
                    .count()
                    == 1
            })
        });
        // Pad centers in each row must line up across the header.
        let rows = [-1.0, 1.0].into_iter().all(|sign| {
            let mut ys = view
                .pads
                .iter()
                .filter(|pad| sign * pad.y > 0.0)
                .map(|pad| pad.y);
            let Some(first) = ys.next() else { return false };
            ys.all(|y| (y - first).abs() <= 0.02)
        });
        (fits && rows).then_some(view)
    })?;
    let p = view.place;
    // The wall with the keying slot, and the one across from it.
    let key = match one {
        Some(one) if p.seen(one.x, one.y).1 < 0.0 => -1.0,
        _ => 1.0,
    };
    let mut floor = p.boxed((-4.5, 4.5), (-2.5, 2.5), (0.2, 1.0));
    // Five disjoint wall pieces leave an open cavity and a central keying slot on one side.
    let mut body = vec![
        p.boxed((-4.5, -3.9), (-2.5, 2.5), (1.0, 5.0)),
        p.boxed((3.9, 4.5), (-2.5, 2.5), (1.0, 5.0)),
        p.boxed((-3.9, 3.9), (-2.5 * key, -1.9 * key), (1.0, 5.0)),
        p.boxed((-3.9, -1.0), (1.9 * key, 2.5 * key), (1.0, 5.0)),
        p.boxed((1.0, 3.9), (1.9 * key, 2.5 * key), (1.0, 5.0)),
    ];
    let mut leads = Vec::new();
    for pad in &view.pads {
        let pin_y = pad.y.signum() * 0.635;
        let u = (pad.x - 0.2, pad.x + 0.2);
        let v = (pin_y - 0.2, pin_y + 0.2);
        floor.openings.push(p.rect(u, v));
        leads.push(p.boxed(u, v, (0.2, 4.5)));
        let end = pad.y + pad.y.signum() * (pad.h / 2.0).min(0.35);
        leads.push(p.boxed(u, (pin_y.min(end), pin_y.max(end)), (0.0, 0.2)));
    }
    body.insert(0, floor);
    let mut found = made(
        "2x5 shrouded surface-mount pin header, 1.27 mm".to_string(),
        body,
        DARK,
        leads,
    );
    found.leads_look = GOLD;
    Some(found)
}

fn sideways(part: &Part<'_>) -> bool {
    has(
        &part.footprint,
        &[
            "_90",
            "-90",
            "/90",
            "horizontal",
            "angled",
            "socket",
            "female",
        ],
    )
}
