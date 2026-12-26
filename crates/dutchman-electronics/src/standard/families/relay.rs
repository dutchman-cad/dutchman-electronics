//! Typical plastic power relay with a raised lid, a dark base, and through-hole pins.
use super::{made, Look, Part, Place, Standard, View, DARK};

pub(super) fn recognize(part: &Part<'_>) -> Option<Standard> {
    if !part.word(&["relay"])
        || !part.is_wired()
        || !(4..=8).contains(&part.pads.len())
        || (part.word(&["spdt"]) && part.pads.len() != 5)
        || !part.pads.iter().all(|p| (0.65..=2.0).contains(&p.drill))
    {
        return None;
    }
    let (x, y, u, v) = part.centers()?;
    let place = Place::new(((x + u) / 2., (y + v) / 2.), u - x > v - y);
    let view = View::new(part, place);
    let (a, b) = ((u - x).max(v - y), (u - x).min(v - y));
    if !(10.0..=32.0).contains(&a) || !(4.5..=18.).contains(&b) {
        return None;
    }
    // The coil has a pair of pins across one end, with the contacts farther along.
    if ![-1., 1.].iter().any(|side| {
        let mut end = view
            .pads
            .iter()
            .filter(|p| (p.x - side * a / 2.).abs() < 0.3);
        matches!((end.next(),end.next()),(Some(p),Some(q)) if (p.y-q.y).abs()>4.)
    }) {
        return None;
    }
    let large = part.key().contains("finder4061") || a >= 19.;
    let (w, d, h) = if large {
        (29.0_f64, 12.5_f64, 25.)
    } else {
        (19.0_f64, 15.5_f64, 15.5)
    };
    let (w, d) = (w.max(a + 3.) / 2., d.max(b + 3.) / 2.);
    let pins = view
        .pads
        .iter()
        .map(|p| place.post(p.x, p.y, (p.drill * 0.42).min(0.55), (-3.5, 0.15)))
        .collect();
    let base = place.boxed((-w, w), (-d, d), (0.15, 1.4));
    let case = place.boxed((-w, w), (-d, d), (1.4, h - 0.45));
    let lid = place.boxed((-w + 0.3, w - 0.3), (-d + 0.3, d - 0.3), (h - 0.45, h));
    Some(
        made(
            "Through-hole power relay".into(),
            vec![case, lid],
            Look {
                color: "#275789",
                roughness: 0.55,
            },
            pins,
        )
        .and("base", vec![base], DARK)
        .noting("We use a typical plastic relay case and omit the internal mechanism."),
    )
}
