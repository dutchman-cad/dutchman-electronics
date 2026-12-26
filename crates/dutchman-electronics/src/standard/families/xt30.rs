//! Typical XT30 housing with a keyed end and two recessed gold contacts.
use super::super::{poly, GOLD};
use super::{made, Look, Part, Standard};

pub(in crate::standard) fn named(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| matches!(word, "xt30" | "xt30u" | "xt30pw" | "xt30upb" | "xt30pb"))
}

pub(super) fn recognize(part: &Part<'_>, one: Option<super::StdPad>) -> Option<Standard> {
    if !named(&part.footprint)
        || part.pads.len() != 2
        || !part.is_wired()
        || !part.pads.iter().all(|p| (1.2..=3.2).contains(&p.drill))
    {
        return None;
    }
    let view = part.lined()?;
    if (view.pitch()? - 5.0).abs() > 0.05 {
        return None;
    }
    let flat = part.word(&["horizontal", "xt30pw", "angled"]);
    let offset = view.drawn.map_or(0.0, |b| b.1 + b.3);
    let place = if flat && offset > 0.2 {
        view.place.reversed()
    } else {
        view.place
    };
    let axis = place.turned();
    // The same typical 10.2 by 5.6 mm face stands up or looks out over the edge.
    // Keep the keyed end opposite pin 1 when the file numbers the pins.
    let sign = if one.is_some_and(|p| place.seen(p.x, p.y).0 > 0.) {
        -1.
    } else {
        1.
    };
    let face = [
        (-5.1, -2.8),
        (4.0, -2.8),
        (5.1, -1.7),
        (5.1, 1.7),
        (4.0, 2.8),
        (-5.1, 2.8),
    ]
    .map(|(x, y)| (sign * x, y));
    let shell = |range| {
        if flat {
            axis.along(&face.map(|(x, y)| (-x, y + 3.0)), &[], range)
        } else {
            let mut block = place.boxed((-5.1, 5.1), (-2.8, 2.8), range);
            block.outline = poly(&face.map(|(x, y)| place.at(x, y)));
            block
        }
    };
    let base = shell(if flat { (-5.0, -1.2) } else { (0.2, 4.0) });
    let mut rim = shell(if flat { (-12.0, -5.0) } else { (4.0, 11.0) });
    let mut contacts = Vec::new();
    for pad in part.pads {
        let (x, y) = place.seen(pad.x, pad.y);
        let r = (pad.drill * 0.43).min(0.95);
        contacts.push(place.post(x, y, r, (-3.0, if flat { 3.0 } else { 0.2 })));
        if flat {
            contacts.push(axis.rod(-x, 3.0, r, (-1.2, y)));
        }
        let rod = |radius| {
            if flat {
                axis.rod(-x, 3.0, radius, (-11.4, -5.0))
            } else {
                place.post(x, 0.0, radius, (4.0, 10.4))
            }
        };
        rim.openings.push(rod(1.85).outline);
        let mut contact = rod(1.3);
        if part.word(&["f", "female"]) {
            contact.openings.push(rod(0.95).outline);
        }
        contacts.push(contact);
    }
    let mut found = made(
        format!(
            "XT30 {} power connector",
            if flat { "horizontal" } else { "vertical" }
        ),
        vec![base, rim],
        Look {
            color: "#efb621",
            roughness: 0.5,
        },
        contacts,
    )
    .noting("We use a typical XT30 housing and simplified contacts without spring slots.");
    found.leads_look = GOLD;
    if flat && offset.abs() <= 0.2 {
        found = found.noting("We assume the opening faces the negative side of the pad row.");
    }
    Some(found)
}
