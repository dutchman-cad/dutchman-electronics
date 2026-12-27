#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use crate::standard::StdPad;

#[test]
fn family_led_bodies_and_terminations_use_the_typical_height() {
    for (size, pitch, body_height, lead_height) in [
        ("0402", 1.0, 0.58, 0.6),
        ("0603", 1.6, 0.7, 0.7),
        ("0805", 2.1, 0.75, 0.75),
        ("1206", 3.2, 0.7, 0.7),
        ("1210", 3.2, 0.58, 0.6),
    ] {
        for turned in [false, true] {
            let pads = [-pitch / 2.0, pitch / 2.0].map(|at| StdPad {
                x: if turned { 0.0 } else { at },
                y: if turned { at } else { 0.0 },
                w: 0.3,
                h: 0.3,
                through: false,
                drill: 0.0,
            });
            let part = Part {
                letters: "D".into(),
                footprint: format!("chipled_{size}"),
                led: true,
                pads: &pads,
                drawn: None,
            };
            let found = chip(&part).unwrap();
            assert_eq!(found.package, format!("{size} chip LED"));
            assert!((found.height() - body_height).abs() < 0.001);
            for body in &found.body {
                assert!((body.to - body_height).abs() < 0.001);
                assert_eq!(body.from, 0.02);
            }
            for lead in &found.leads {
                assert!((lead.to - lead_height).abs() < 0.001);
                assert_eq!(lead.from, 0.0);
            }
        }
    }
}
