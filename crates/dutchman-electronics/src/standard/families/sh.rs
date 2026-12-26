//! Typical JST SH side-entry housing. The two hold-downs face the mating side.
use super::{made, Part, Place, Standard, StdPad, View, DARK, LIGHT};

pub(super) fn recognize(part: &Part<'_>, one: Option<StdPad>) -> Option<Standard> {
    if !(4..=17).contains(&part.pads.len())
        || !part.is_flat()
        || !(part.key().starts_with("jstsh") || part.word(&["srss"]))
        || !(part.word(&["horizontal", "side"]) || part.starts_word(&["sm"]))
        || part.word(&["vertical"])
    {
        return None;
    }
    let n = part.pads.len().checked_sub(2)?;
    for word in part.footprint.split(['_', '-']) {
        if let Some(pitch) = word.strip_prefix('p').and_then(|v| v.strip_suffix("mm")) {
            if pitch.parse::<f64>().ok()? != 1.0 {
                return None;
            }
        }
        if let Some(count) = word
            .strip_prefix("1x")
            .or_else(|| word.strip_prefix("sm")?.strip_suffix('b'))
        {
            if count.parse::<usize>().ok()? != n {
                return None;
            }
        }
    }
    let first = part.pads.iter().find(|p| p.w.min(p.h) < 0.85)?;
    let mut place = Place::new((first.x, first.y), first.w < first.h);
    let mut view = View::new(part, place);
    let [left, row @ .., right] = view.pads.as_slice() else {
        return None;
    };
    let center = (left.x + right.x) / 2.;
    let half = (n as f64 - 1.) * 0.5;
    if !(1.4..=2.3).contains(&(right.x - center - half))
        || !(2.8..=4.8).contains(&left.y.abs())
        || (left.y - right.y).abs() >= 0.1
        || ![left, right]
            .iter()
            .all(|p| (0.85..=1.8).contains(&p.w) && (1.0..=2.8).contains(&p.h))
        || !row.iter().enumerate().all(|(i, p)| {
            (p.x - center + half - i as f64).abs() < 0.04
                && p.y.abs() < 0.04
                && (0.3..=0.8).contains(&p.w)
                && (0.8..=2.5).contains(&p.h)
        })
    {
        return None;
    }
    (place.x, place.y) = place.at(center, 0.);
    if left.y < 0. {
        place = place.reversed();
    }
    view = View::new(part, place);
    let span = half + 1.5;
    let mouth = place.turned();
    let outer = [(-span, 0.1), (span, 0.1), (span, 2.9), (-span, 2.9)];
    let inner = [
        (-span + 0.4, 0.5),
        (span - 0.4, 0.5),
        (span - 0.4, 2.45),
        (-span + 0.4, 2.45),
    ];
    let body = vec![
        place.boxed((-span, span), (0.55, 1.6), (0.1, 2.9)),
        mouth.along(&outer, &[&inner], (1.6, 4.8)),
    ];
    let mut leads = Vec::new();
    for p in &view.pads {
        if p.y > 1. {
            let edge = p.x.signum() * span;
            let tip = p.x + p.x.signum() * 0.45;
            leads.push(place.boxed(
                (edge.min(tip), edge.max(tip)),
                (p.y - 0.65, p.y + 0.65),
                (0., 0.3),
            ));
        } else {
            let width = (p.x - 0.13, p.x + 0.13);
            leads.push(place.along(
                &[
                    (-0.55, 0.),
                    (0.55, 0.),
                    (0.55, 1.4),
                    (0.3, 1.4),
                    (0.3, 0.2),
                    (-0.55, 0.2),
                ],
                &[],
                width,
            ));
            leads.push(place.boxed(width, (1.6, 4.15), (1.15, 1.4)));
        }
    }
    let mut found = made(
        format!("JST SH {n}-pin side-entry header, 1.00 mm"),
        body,
        LIGHT,
        leads,
    )
    .noting("We use a typical side-entry housing without latch details.");
    if let Some(pin) = one {
        let (x, _) = place.seen(pin.x, pin.y);
        found = found.and("pin 1", vec![place.post(x, 1.05, 0.22, (2.9, 2.95))], DARK);
    } else {
        found = found.noting("We omit the pin 1 mark because the pad number is unknown.");
    }
    Some(found)
}
