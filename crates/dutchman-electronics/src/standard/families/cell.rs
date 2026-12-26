//! Typical empty holder for a 12 mm coin cell, with a metal spring and solder tabs.
use super::{made, Part, Standard, DARK};

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    if !(2..=3).contains(&part.pads.len()) || !part.is_flat() {
        return None;
    }
    let name = part.key();
    if !(name.contains("12mm") && (name.contains("batteryholder") || name.contains("coincell")))
        && ![
            "cr1216", "cr1220", "cr1225", "cr1230", "br1225", "ml1220", "coin12mm",
        ]
        .iter()
        .any(|word| name.contains(word))
    {
        return None;
    }
    let view = part.lined()?;
    let (left, right) = view.ends();
    if !(13.0..=21.0).contains(&(right - left))
        || !view.pads.iter().all(|p| {
            (1.0..=10.0).contains(&p.w)
                && (1.0..=10.0).contains(&p.h)
                && (p.x.abs() < 0.6 || p.x.abs() >= 6.5)
        })
    {
        return None;
    }
    let place = view.place;
    let mut rim = place.post(0., 0., 7., (0.55, 3.1));
    rim.openings
        .push(place.post(0., 0., 6.35, (0.55, 3.1)).outline);
    let body = vec![place.post(0., 0., 7., (0.15, 0.55)), rim];
    let mut metal = vec![
        place.post(0., 0., 3.5, (0.55, 0.7)),
        place.boxed((-6.95, -1.), (-1.3, 1.3), (3.1, 3.35)),
    ];
    for p in &view.pads {
        let half = (0.4 * p.h).min(1.8);
        let tip = p.x + p.x.signum() * 0.35 * p.w;
        let (a, b) = if p.x.abs() < 0.6 {
            (-1., 1.)
        } else {
            (tip.min(p.x.signum() * 5.8), tip.max(p.x.signum() * 5.8))
        };
        metal.push(place.boxed((a, b), (-half, half), (0., 0.15)));
    }
    Some(
        made("12 mm coin-cell holder".into(), body, DARK, metal)
            .noting("We show a typical empty holder with a simplified retaining spring."),
    )
}
