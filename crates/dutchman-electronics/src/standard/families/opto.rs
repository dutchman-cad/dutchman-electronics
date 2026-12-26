//! Wide DIP-4 optocouplers. Typical molded case and bent tin leads, in mm.
use super::{made, Part, Place, Standard, StdPad, View, DARK, LIGHT};

pub(super) fn recognize(part: &Part<'_>, one: Option<StdPad>) -> Option<Standard> {
    if part.pads.len() != 4
        || !part.is_wired()
        || !(part
            .key()
            .strip_prefix("dip4")
            .is_some_and(|tail| !tail.starts_with(|c: char| c.is_ascii_digit()))
            || part.starts_word(&["opto", "pc817", "ltv817", "el817"])
            || part.word(&["dip4"]))
    {
        return None;
    }
    let (x, y, u, v) = part.centers()?;
    let place = Place::new(((x + u) / 2., (y + v) / 2.), u - x > v - y);
    let view = View::new(part, place);
    let mut leads = Vec::new();
    for side in [-1., 1.] {
        for end in [-1., 1.] {
            let p = view.pads.iter().find(|p| {
                (p.x - 5.08 * side).abs() < 0.06
                    && (p.y - 1.27 * end).abs() < 0.06
                    && (0.6..=1.4).contains(&p.drill)
            })?;
            let x = p.x;
            let edge = side * 3.25;
            let profile = [
                (x - 0.15 * side, -3.),
                (x + 0.15 * side, -3.),
                (x + 0.15 * side, 2.5),
                (edge, 2.5),
                (edge, 2.2),
                (x - 0.15 * side, 2.2),
            ];
            leads.push(place.turned().along(
                &profile.map(|(x, z)| (-x, z)),
                &[],
                (p.y - 0.2, p.y + 0.2),
            ));
        }
    }
    let case = place.boxed((-3.25, 3.25), (-2.3, 2.3), (0.7, 4.2));
    let (a, b) = one.map_or((-1., 1.), |p| place.seen(p.x, p.y));
    let dot = place.post(2.35 * a.signum(), 1.45 * b.signum(), 0.35, (4.2, 4.25));
    let found = made(
        "DIP-4 optocoupler, 10.16 mm".into(),
        vec![case],
        DARK,
        leads,
    )
    .and("pin 1", vec![dot], LIGHT)
    .noting("We use a typical wide DIP-4 case with simplified lead bends.");
    Some(if one.is_none() {
        found.noting("We assume pin 1 is at the upper left of the case.")
    } else {
        found
    })
}
