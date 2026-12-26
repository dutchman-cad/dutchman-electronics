#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use crate::standard::StdPad;

fn pads() -> Vec<StdPad> {
    (-2..=2)
        .flat_map(|i| {
            [-1.95, 1.95].map(|y| StdPad {
                x: f64::from(i) * 1.27,
                y,
                w: 0.74,
                h: 2.4,
                through: false,
                drill: 0.0,
            })
        })
        .collect()
}

fn part<'a>(name: &str, pads: &'a [StdPad]) -> Part<'a> {
    Part {
        letters: "J".into(),
        footprint: name.into(),
        led: false,
        pads,
        drawn: None,
    }
}

#[test]
fn a_shroud_needs_the_complete_surface_mount_grid() {
    let original = pads();
    assert!(recognize(&part("shrouded", &original)).is_some());
    assert!(recognize(&part("shrouded", &original[..9])).is_none());
    for change in 0..5 {
        let mut pads = original.clone();
        match change {
            0 => pads[0].x += 0.2,
            1 => pads[0] = pads[1],
            2 => pads[0].through = true,
            3 => pads[0].x = f64::NAN,
            _ => pads[0].y -= 0.2,
        }
        assert!(recognize(&part("shrouded", &pads)).is_none());
    }
    for name in [
        "swd",
        "ftsh-105-01-l-dv",
        "unshrouded_header",
        "idc_horizontal",
    ] {
        assert!(recognize(&part(name, &original)).is_none());
    }
    assert!(from_names(&part("pinheader_horizontal", &original), "IDC").is_none());
}
