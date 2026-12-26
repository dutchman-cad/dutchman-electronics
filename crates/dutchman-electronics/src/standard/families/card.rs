//! Push-type microSD sockets share the open metal shell and plastic insert.
use super::{control, Part, Standard};

pub(super) fn named(part: &Part<'_>) -> bool {
    let key = part.key();
    (key.contains("push")
        && (key.contains("microsd") || key.contains("tfcard") || key.contains("sdmicro")))
        || part.word(&["104031", "104060", "dm3at", "dm3d", "dm3cs", "dm3bt"])
}

pub(super) fn socket(part: &Part<'_>) -> Option<Standard> {
    if !(8..=20).contains(&part.pads.len()) || !part.is_flat() {
        return None;
    }
    // Eight signal lands lie across the socket. Shield and switch lands can be larger.
    let row = part.pads.iter().any(|a| {
        [true, false].into_iter().any(|along_x| {
            let mut xs: Vec<_> = part
                .pads
                .iter()
                .filter_map(|p| {
                    let (x, offset, w) = if along_x {
                        (p.x, p.y - a.y, p.w)
                    } else {
                        (p.y, p.x - a.x, p.h)
                    };
                    (offset.abs() <= 0.35 && (0.2..=1.0).contains(&w)).then_some(x)
                })
                .collect();
            xs.sort_by(f64::total_cmp);
            xs.windows(8).any(|group| {
                group
                    .windows(2)
                    .all(|pair| matches!(pair,[a,b] if (0.8..=1.5).contains(&(b-a))))
            })
        })
    });
    if !row {
        return None;
    }
    let (x, y, u, v) = part.copper()?;
    if (u - x).max(v - y) > 23.0 || (u - x).min(v - y) < 4.0 {
        return None;
    }
    Some(
        control::socket(&part.with_name("microsd"))?
            .noting("We show the typical microSD shell without the internal ejector."),
    )
}
