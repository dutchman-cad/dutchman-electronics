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
    assert!(recognize(&part("shrouded", &original), None).is_some());
    assert!(recognize(&part("shrouded", &original[..9]), None).is_none());
    for change in 0..5 {
        let mut pads = original.clone();
        match change {
            0 => pads[0].x += 0.2,
            1 => pads[0] = pads[1],
            2 => pads[0].through = true,
            3 => pads[0].x = f64::NAN,
            _ => pads[0].y -= 0.2,
        }
        assert!(recognize(&part("shrouded", &pads), None).is_none());
    }
    for name in [
        "swd",
        "ftsh-105-01-l-dv",
        "unshrouded_header",
        "idc_horizontal",
    ] {
        assert!(recognize(&part(name, &original), None).is_none());
    }
    assert!(from_names(&part("pinheader_horizontal", &original), "IDC", None).is_none());
}

#[test]
fn the_keying_slot_is_on_the_side_of_pad_one() {
    let original = pads();
    // The middle of the wall on each side: open where the slot is.
    let walls = |one: Option<StdPad>| {
        let found = recognize(&part("shrouded", &original), one).unwrap();
        [-2.2, 2.2].map(|y| {
            found
                .body
                .iter()
                .filter(|solid| solid.from == 1.0)
                .any(|solid| {
                    let corners: Vec<_> = solid
                        .outline
                        .segments
                        .iter()
                        .filter_map(|s| match s {
                            board_model::Segment::Line { from, .. } => Some(*from),
                            _ => None,
                        })
                        .collect();
                    corners.iter().any(|c| c.x < 0.0)
                        && corners.iter().any(|c| c.x > 0.0)
                        && corners.iter().any(|c| c.y < y)
                        && corners.iter().any(|c| c.y > y)
                })
        })
    };
    assert_eq!(walls(Some(original[0])), [false, true]);
    assert_eq!(walls(Some(original[1])), [true, false]);
    assert_eq!(walls(None), [true, false]);
}
