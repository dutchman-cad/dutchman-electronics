//! Hand controls. All body dimensions are rounded typical values, not maker dimensions.
//! We require a matching pad pattern and a control name; neither is sufficient alone.
use super::{made, Part, Place, Standard, StdPad, View, DARK, LIGHT, METAL};
use crate::standard::{moving::Motion, Extra, Look};
use board_step::Solid;

const RED: Look = Look {
    color: "#a52a28",
    roughness: 0.6,
};
const LEVERS: [&str; 12] = [
    "lever 1", "lever 2", "lever 3", "lever 4", "lever 5", "lever 6", "lever 7", "lever 8",
    "lever 9", "lever 10", "lever 11", "lever 12",
];

pub(in crate::standard) fn recognize(part: &Part<'_>) -> Option<Standard> {
    if !(3..=24).contains(&part.pads.len())
        || !part.pads.iter().all(|p| {
            [p.x, p.y, p.w, p.h, p.drill]
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 1000.)
                && p.w > 0.1
                && p.h > 0.1
                && (!p.through || (0.4..=3.).contains(&p.drill))
        })
    {
        return None;
    }
    let named_switch = part.word(&["switch", "sw"]);
    if part.word(&["encoder"]) || part.coded(&["ec11", "ec12"]) {
        return encoder(part);
    }
    if (part.word(&["dip"]) && named_switch) || part.word(&["dipswitch"]) {
        return dip(part);
    }
    if !named_switch || part.starts_word(&["pot", "trim"]) {
        return None;
    }
    if part.word(&["slide"]) {
        return slide(part);
    }
    if part.word(&["toggle"]) {
        return toggle(part);
    }
    None
}

fn moving(
    found: &mut Standard,
    name: &'static str,
    solids: Vec<Solid>,
    look: Look,
    motion: Motion,
) {
    found.extras.push(Extra {
        name,
        solids,
        look,
        motion: Some(motion),
    });
}

fn axis(place: Place, u: f64, v: f64, z: f64) -> [f64; 3] {
    [
        u * place.cos - v * place.sin,
        u * place.sin + v * place.cos,
        z,
    ]
}
fn point(place: Place, u: f64, v: f64, z: f64) -> [f64; 3] {
    let (x, y) = place.at(u, v);
    [x, y, z]
}

/// A line's pitch, with a tolerance of 0.08 mm on every gap.
fn pitch(pads: &[StdPad]) -> Option<f64> {
    let first = pads.first()?;
    let next = pads.get(1)?;
    let pitch = next.x - first.x;
    (pitch > 0.5
        && pads
            .windows(2)
            .all(|pair| matches!(pair, [a,b] if (b.x-a.x-pitch).abs() <= 0.08)))
    .then_some(pitch)
}

/// Aligned rows, sorted along their length; every pad must belong to one of the rows.
fn rows(view: &View) -> Option<Vec<Vec<StdPad>>> {
    let mut rows: Vec<Vec<StdPad>> = Vec::new();
    for pad in &view.pads {
        if let Some(row) = rows
            .iter_mut()
            .find(|r| r.first().is_some_and(|p| (p.y - pad.y).abs() < 0.08))
        {
            row.push(*pad);
        } else {
            rows.push(vec![*pad]);
        }
    }
    rows.sort_by(|a, b| {
        a.first()
            .map_or(0., |p| p.y)
            .total_cmp(&b.first().map_or(0., |p| p.y))
    });
    (rows.len() <= 2).then_some(rows)
}

/// Try both orientations: the row direction is not always the longest dimension.
fn row_view(part: &Part<'_>, count: usize) -> Option<(View, Vec<Vec<StdPad>>)> {
    let (x, y, u, v) = part.centers()?;
    for along_x in [true, false] {
        let view = View::new(part, Place::new(((x + u) / 2., (y + v) / 2.), along_x));
        let Some(rows) = rows(&view) else {
            continue;
        };
        if rows.iter().all(|r| r.len() == count && pitch(r).is_some()) {
            if let (Some(a), Some(b)) = (rows.first(), rows.get(1)) {
                if !a.iter().zip(b).all(|(p, q)| (p.x - q.x).abs() < 0.08) {
                    continue;
                }
            }
            return Some((view, rows));
        }
    }
    None
}

fn pins(part: &Part<'_>) -> Vec<Solid> {
    // Pins stop below every case, so separate materials do not overlap.
    let place = Place::new((0., 0.), true);
    part.pads
        .iter()
        .map(|p| {
            if p.through {
                place.post(p.x, p.y, (0.4 * p.drill).min(0.6), (-3., 0.15))
            } else {
                let (w, h) = ((0.4 * p.w).min(0.3), (0.4 * p.h).min(0.3));
                place.boxed((p.x - w, p.x + w), (p.y - h, p.y + h), (0., 0.15))
            }
        })
        .collect()
}

fn typical(found: Standard) -> Standard {
    found.noting("We use rounded typical dimensions and travel; the file does not establish the internal mechanism, exact travel, or switch position.")
}

/// Typical 12 mm square case, 7 mm threaded bush, and 6 mm slotted shaft.
fn encoder(part: &Part<'_>) -> Option<Standard> {
    if part.word(&["horizontal", "rightangle"])
        || !part.is_wired()
        || !matches!(part.pads.len(), 5 | 7)
    {
        return None;
    }
    let wide = |p: &&StdPad| p.drill >= 1.4 && p.w.max(p.h) >= 2.2;
    let tabs: Vec<_> = part.pads.iter().filter(wide).collect();
    let (a, b) = match tabs.as_slice() {
        [a, b] => (*a, *b),
        _ => return None,
    };
    let (dx, dy) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    if dx.min(dy) > 0.1 || !(10.0..=15.0).contains(&dx.max(dy)) {
        return None;
    }
    let place = Place::new(((a.x + b.x) / 2., (a.y + b.y) / 2.), dx > dy);
    let view = View::new(part, place);
    let small: Vec<_> = view
        .pads
        .iter()
        .filter(|p| p.drill < 1.4)
        .copied()
        .collect();
    let signal = [-1., 1.].into_iter().find_map(|side| {
        let row: Vec<_> = small
            .iter()
            .filter(|p| side * p.y > 4. && side * p.y < 9.)
            .copied()
            .collect();
        let pitch = pitch(&row)?;
        (row.len() == 3
            && (2.0..=3.0).contains(&pitch)
            && row
                .iter()
                .all(|p| (p.y - row.first().map_or(0., |p| p.y)).abs() < 0.1)
            && row
                .first()
                .zip(row.last())
                .is_some_and(|(a, b)| (a.x + b.x).abs() < 0.2))
        .then_some(side)
    })?;
    let push: Vec<_> = small.iter().filter(|p| signal * p.y < 0.).collect();
    if small.len() != 3 + push.len() || !matches!(push.len(), 0 | 2) {
        return None;
    }
    if let [a, b] = push.as_slice() {
        if (a.y - b.y).abs() > 0.1
            || !(4.0..=9.).contains(&a.y.abs())
            || !(4.0..=8.).contains(&(b.x - a.x))
            || (a.x + b.x).abs() > 0.2
        {
            return None;
        }
    }
    let body = place.boxed((-6., 6.), (-6., 6.), (0.2, 4.));
    let mut lid = place.boxed((-6., 6.), (-6., 6.), (4., 4.5));
    lid.openings.push(place.post(0., 0., 3.1, (0., 1.)).outline);
    let mut bush = place.post(0., 0., 3.5, (4.5, 9.));
    bush.openings
        .push(place.post(0., 0., 3.1, (0., 1.)).outline);
    let mut shaft = vec![place.post(0., 0., 3., (4., 13.))];
    // A real open slot: two closed upper half profiles, with no crossing hole boundary.
    for side in [-1., 1.] {
        let (x, y) = place.at(0., 0.);
        // Radius 3 mm, slot half-width 0.4 mm, represented by an arc and a chord.
        let theta = (0.4_f64 / 3.).asin().to_degrees();
        let (start, end) = if side > 0. {
            (theta, 180. - theta)
        } else {
            (180. + theta, 360. - theta)
        };
        let start = start + place.sin.atan2(place.cos).to_degrees();
        let end = end + place.sin.atan2(place.cos).to_degrees();
        let at = |deg: f64| {
            let (s, c) = deg.to_radians().sin_cos();
            board_model::Point {
                x: x + 3. * c,
                y: y + 3. * s,
            }
        };
        shaft.push(Solid {
            outline: board_model::Contour {
                segments: vec![
                    board_model::Segment::Arc {
                        center: board_model::Point { x, y },
                        radius: 3.,
                        start_deg: start,
                        end_deg: end,
                        clockwise: false,
                    },
                    board_model::Segment::Line {
                        from: at(end),
                        to: at(start),
                    },
                ],
            },
            openings: Vec::new(),
            axis: board_step::Axis::Z,
            from: 13.,
            to: 14.,
        });
    }
    // Raised annular bands suggest a thread without pretending to model its helix.
    let mut metal = vec![lid, bush];
    for i in 0..5 {
        let z = 4.8 + f64::from(i) * 0.8;
        let mut ridge = place.post(0., 0., 3.75, (z, z + 0.25));
        ridge
            .openings
            .push(place.post(0., 0., 3.5, (0., 1.)).outline);
        metal.push(ridge);
    }
    let leads = view
        .pads
        .iter()
        .map(|pad| {
            if pad.drill >= 1.4 {
                place.boxed(
                    (pad.x - 0.35, pad.x + 0.35),
                    (pad.y - 0.7, pad.y + 0.7),
                    (-3., 0.15),
                )
            } else {
                place.post(pad.x, pad.y, 0.4 * pad.drill, (-3., 0.15))
            }
        })
        .collect();
    let mut found = made("vertical rotary encoder".into(),vec![body],DARK,leads)
        .and("shell",metal,METAL)
        .noting("We suggest the bush thread with annular bands and omit its helix, detents, and push action; the shaft has a typical slot.");
    moving(
        &mut found,
        "shaft",
        shaft,
        METAL,
        Motion::new("turn", [0., 0., 1.], point(place, 0., 0., 4.), None),
    );
    Some(typical(found))
}

/// Typical metal shell with a 2 mm plastic slide lever above an open slot.
fn slide(part: &Part<'_>) -> Option<Standard> {
    if !matches!(part.pads.len(), 3 | 6) || !(part.is_wired() || part.is_flat()) {
        return None;
    }
    let (view, rows) = row_view(part, 3)?;
    let pitch = pitch(rows.first()?)?;
    if !(1.27..=5.08).contains(&pitch) || part.pads.iter().any(|p| p.w.max(p.h) > 3.) {
        return None;
    }
    let separation = rows.first()?.first()?.y.abs() * 2.;
    if rows.len() == 2 && !(1.5..=6.).contains(&separation) {
        return None;
    }
    let p = view.place;
    let (half, depth) = (pitch + 1.5, (separation / 2. + 0.7).max(1.8));
    let base = p.boxed((-half, half), (-depth, depth), (0.2, 1.));
    let mut shell = p.boxed((-half, half), (-depth, depth), (1., 3.));
    shell
        .openings
        .push(p.rect((-half + 0.5, half - 0.5), (-0.8, 0.8)));
    let lever = p.boxed((-0.6, 0.6), (-0.6, 0.6), (1.1, 5.));
    let mut found =
        made("slide switch".into(), vec![base], DARK, pins(part)).and("shell", vec![shell], METAL);
    moving(
        &mut found,
        "lever",
        vec![lever],
        DARK,
        Motion::new("slide", axis(p, 1., 0., 0.), point(p, 0., 0., 3.), Some(2.)),
    );
    Some(typical(found))
}

/// Typical red case, white sliders, and an opening for each way. No invented ON legend.
fn dip(part: &Part<'_>) -> Option<Standard> {
    let ways = part.pads.len() / 2;
    if !part.pads.len().is_multiple_of(2)
        || !(2..=12).contains(&ways)
        || !(part.is_wired() || part.is_flat())
    {
        return None;
    }
    let (view, rows) = row_view(part, ways)?;
    if rows.len() != 2 {
        return None;
    }
    let pitch = pitch(rows.first()?)?;
    if ![1.27, 2.54].iter().any(|v| (pitch - v).abs() < 0.04) {
        return None;
    }
    let separation = rows.first()?.first()?.y.abs() * 2.;
    if !(3.0..=10.5).contains(&separation) {
        return None;
    }
    let p = view.place;
    let half = (ways as f64) * pitch / 2.;
    let depth = (separation / 2. - 0.6).max(1.3);
    let base = p.boxed((-half, half), (-depth, depth), (0.2, 1.));
    let mut top = p.boxed((-half, half), (-depth, depth), (1., 3.5));
    let mut found = made(
        format!("{ways}-way DIP switch"),
        vec![base],
        RED,
        pins(part),
    );
    let mut marks = Vec::new();
    for (i, name) in LEVERS.iter().take(ways).enumerate() {
        let u = (i as f64 - (ways as f64 - 1.) / 2.) * pitch;
        top.openings
            .push(p.rect((u - 0.3 * pitch, u + 0.3 * pitch), (-0.9, 0.9)));
        let lever = p.boxed(
            (u - 0.22 * pitch, u + 0.22 * pitch),
            (-0.35, 0.35),
            (1.1, 3.9),
        );
        marks.push(p.boxed(
            (u - 0.12 * pitch, u + 0.12 * pitch),
            (depth - 0.25, depth - 0.1),
            (3.5, 3.52),
        ));
        moving(
            &mut found,
            name,
            vec![lever],
            LIGHT,
            Motion::new(
                "slide",
                axis(p, 0., 1., 0.),
                point(p, u, 0., 3.5),
                Some(0.8),
            ),
        );
    }
    found.body.push(top);
    found = found.and("marks", marks, LIGHT);
    Some(typical(found.noting(
        "We omit the ON legend and ON direction because the file does not establish them.",
    )))
}

/// Typical upright toggle, supported only on a three-pin row or two matching rows.
fn toggle(part: &Part<'_>) -> Option<Standard> {
    if !part.is_wired() || !matches!(part.pads.len(), 3 | 6) {
        return None;
    }
    let (view, rows) = row_view(part, 3)?;
    let pitch = pitch(rows.first()?)?;
    if !(2.54..=5.08).contains(&pitch) {
        return None;
    }
    let separation = rows.first()?.first()?.y.abs() * 2.;
    if rows.len() == 2 && !(3.0..=6.).contains(&separation) {
        return None;
    }
    let p = view.place;
    let (w, d) = (pitch + 1., (separation / 2. + 0.7).max(2.5));
    let body = p.boxed((-w, w), (-d, d), (0.2, 6.));
    let mut shell = p.boxed((-w, w), (-d, d), (6., 6.5));
    shell.openings.push(p.post(0., 0., 1.3, (0., 1.)).outline);
    let mut bush = p.post(0., 0., 2., (6.5, 10.));
    bush.openings.push(p.post(0., 0., 1.3, (0., 1.)).outline);
    let lever = p.post(0., 0., 1.2, (6., 17.));
    let mut found = made("toggle switch".into(), vec![body], DARK, pins(part)).and(
        "shell",
        vec![shell, bush],
        METAL,
    );
    moving(
        &mut found,
        "lever",
        vec![lever],
        METAL,
        Motion::new("turn", axis(p, 0., 1., 0.), point(p, 0., 0., 6.), None),
    );
    Some(typical(found.noting("We omit the thread and internal contacts; the toggle angle and detent positions are unknown.")))
}

#[cfg(test)]
#[path = "switches_tests.rs"]
mod tests;
