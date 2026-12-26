#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use super::super::{check, footprint};
use super::*;
use board_model::{Contour, Segment};
use geo::{Area, BooleanOps, Coord, LineString, Polygon};

fn pad(x: f64, y: f64, drill: f64) -> StdPad {
    StdPad {
        x,
        y,
        w: drill + 0.8,
        h: drill + 0.8,
        through: drill > 0.,
        drill,
    }
}
fn part<'a>(name: &str, pads: &'a [StdPad]) -> Part<'a> {
    Part {
        letters: "SW".into(),
        footprint: name.to_ascii_lowercase(),
        led: false,
        pads,
        drawn: None,
    }
}
fn grid(ways: u32, pitch: f64, separation: f64, drill: f64) -> Vec<StdPad> {
    let rows: &[f64] = if separation == 0. {
        &[0.]
    } else {
        &[-0.5, 0.5]
    };
    rows.iter()
        .flat_map(|y| (0..ways).map(move |i| pad(f64::from(i) * pitch, *y * separation, drill)))
        .collect()
}
fn encoder(push: bool) -> Vec<StdPad> {
    let mut pads = vec![pad(-6., 0., 1.8), pad(6., 0., 1.8)];
    pads.extend([-2.5, 0., 2.5].map(|x| pad(x, -7.5, 0.9)));
    if push {
        pads.extend([-2.5, 2.5].map(|x| pad(x, 7., 0.9)));
    }
    pads
}
fn found(name: &str, pads: &[StdPad]) -> Standard {
    let found = recognize(&part(name, pads)).unwrap();
    check(&found);
    separated(&found);
    found
}

// Intersect sampled cross sections only where their extrusion intervals overlap.
// All these solids are upright; exact STEP writing above independently checks closed profiles.
fn ring(contour: &Contour) -> LineString<f64> {
    let mut points = Vec::new();
    for seg in &contour.segments {
        match seg {
            Segment::Line { from, .. } => points.push(Coord {
                x: from.x,
                y: from.y,
            }),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let sweep = if *clockwise {
                    start_deg - end_deg
                } else {
                    end_deg - start_deg
                };
                let sweep = if sweep.abs() >= 360. {
                    360.
                } else {
                    sweep.rem_euclid(360.)
                };
                for i in 0..180 {
                    let angle = (start_deg
                        + if *clockwise { -1. } else { 1. } * sweep * f64::from(i) / 180.)
                        .to_radians();
                    let (s, c) = angle.sin_cos();
                    points.push(Coord {
                        x: center.x + radius * c,
                        y: center.y + radius * s,
                    });
                }
            }
        }
    }
    points.push(points[0]);
    LineString(points)
}
fn separated(found: &Standard) {
    let all: Vec<_> = found
        .body
        .iter()
        .chain(&found.leads)
        .chain(found.extras.iter().flat_map(|e| &e.solids))
        .collect();
    for (i, a) in all.iter().enumerate() {
        for b in all.iter().skip(i + 1) {
            assert_eq!(a.axis, board_step::Axis::Z);
            if a.to.min(b.to) - a.from.max(b.from) <= 1e-8 {
                continue;
            }
            let polygon =
                |s: &Solid| Polygon::new(ring(&s.outline), s.openings.iter().map(ring).collect());
            assert!(
                polygon(a).intersection(&polygon(b)).unsigned_area() < 1e-7,
                "overlapping pieces: {}",
                found.package
            );
        }
    }
}

#[test]
fn encoder_has_a_twelve_mm_case_bush_tabs_and_slotted_six_mm_shaft() {
    for push in [false, true] {
        let got = found("Rotary_Encoder_Vertical", &encoder(push));
        assert_eq!(footprint(&got.body), (-6., -6., 6., 6.));
        assert_eq!(got.height(), 14.);
        assert_eq!(got.leads.len(), if push { 7 } else { 5 });
        assert_eq!(got.body_look, DARK);
        let shaft = got.extras.iter().find(|e| e.name == "shaft").unwrap();
        assert_eq!(shaft.look, METAL);
        assert_eq!(shaft.solids.len(), 3);
        assert_eq!(footprint(&shaft.solids), (-3., -3., 3., 3.));
        assert_eq!(shaft.motion.unwrap().travel, None);
        assert!(got
            .extras
            .iter()
            .any(|e| e.name == "shell" && e.solids.len() == 7));
    }
}

#[test]
fn slide_supports_flat_and_drilled_rows_with_a_separate_lever() {
    for drill in [0., 0.8] {
        for separation in [0., 3.] {
            let got = found("SW_Slide", &grid(3, 2.5, separation, drill));
            assert_eq!(got.height(), 5.);
            let lever = got.extras.iter().find(|e| e.name == "lever").unwrap();
            let motion = lever.motion.unwrap();
            assert_eq!(motion.kind, "slide");
            assert_eq!(motion.axis, [1., 0., 0.]);
            assert_eq!(motion.travel, Some(2.));
            assert_eq!(got.extras[0].look, METAL);
            assert_eq!(got.body_look, DARK);
        }
    }
}

#[test]
fn dip_has_one_numbered_white_slider_per_way_at_both_pitches() {
    for pitch in [1.27, 2.54] {
        for ways in 2..=12 {
            let got = found(
                "SW_DIP",
                &grid(ways, pitch, if pitch < 2. { 5.08 } else { 7.62 }, 0.6),
            );
            let levers: Vec<_> = got.extras.iter().filter(|e| e.motion.is_some()).collect();
            assert_eq!(levers.len(), ways as usize);
            for (i, lever) in levers.iter().enumerate() {
                assert_eq!(lever.name, LEVERS[i]);
                assert_eq!(lever.look, LIGHT);
                assert_eq!(lever.motion.unwrap().axis, [0., 1., 0.]);
            }
            assert_eq!(got.body_look, RED);
            assert_eq!(got.height(), 3.9);
            let b = footprint(&got.body);
            assert!((b.2 - b.0 - f64::from(ways) * pitch).abs() < 1e-6);
            assert!(got.notes.iter().any(|n| n.contains("ON legend")));
        }
    }
}

#[test]
fn toggle_needs_drilled_contacts_and_a_toggle_name() {
    for separation in [0., 4.] {
        let got = found("SW_Toggle", &grid(3, 4.7, separation, 1.));
        let lever = got.extras.iter().find(|e| e.name == "lever").unwrap();
        assert_eq!(got.height(), 17.);
        assert_eq!(lever.motion.unwrap().kind, "turn");
        assert_eq!(lever.motion.unwrap().axis, [0., 1., 0.]);
        assert!(recognize(&part("SW_Toggle", &grid(3, 4.7, separation, 0.))).is_none());
    }
}

#[test]
fn names_and_pad_patterns_must_both_agree() {
    for (name, pads) in [
        ("Regulator_SOT23-5", grid(5, 0.95, 0., 0.)),
        ("DIP-8", grid(4, 2.54, 7.62, 0.8)),
        ("PinHeader_1x03", grid(3, 2.54, 0., 0.8)),
        ("Slide_Potentiometer", grid(3, 2.54, 0., 0.8)),
        ("SW_Slide_Potentiometer", grid(3, 2.54, 0., 0.8)),
        ("SW_DIP", grid(4, 2., 7.62, 0.8)),
        ("SW_DIP", grid(13, 2.54, 7.62, 0.8)),
        ("SW_DIP", grid(1, 2.54, 7.62, 0.8)),
        ("Rotary_Encoder_Horizontal", encoder(true)),
        ("Rotary_Encoder_Vertical", grid(5, 2.5, 0., 0.8)),
    ] {
        assert!(recognize(&part(name, &pads)).is_none(), "{name}");
    }
    for name in ["SW_Slide", "SW_Toggle", "SW_DIP", "Rotary_Encoder_Vertical"] {
        assert!(recognize(&part(name, &[])).is_none());
        let mut pads = grid(3, 2.54, 0., 0.8);
        pads[1].y = 0.5;
        assert!(recognize(&part(name, &pads)).is_none());
    }
    let mut pads = encoder(true);
    pads[2].x += 0.4;
    assert!(recognize(&part("Rotary_Encoder_Vertical", &pads)).is_none());
    pads[2].x = f64::NAN;
    assert!(recognize(&part("Rotary_Encoder_Vertical", &pads)).is_none());
}

#[test]
fn a_quarter_turn_moves_the_body_lever_and_motion_together() {
    for (name, pads) in [
        ("SW_Slide", grid(3, 2.54, 0., 0.8)),
        ("SW_DIP", grid(4, 2.54, 7.62, 0.8)),
        ("SW_Toggle", grid(3, 4.7, 0., 1.)),
        ("Rotary_Encoder_Vertical", encoder(true)),
    ] {
        let base = found(name, &pads);
        let turned: Vec<_> = pads
            .iter()
            .map(|p| StdPad {
                x: 10. - p.y,
                y: 20. + p.x,
                w: p.h,
                h: p.w,
                ..*p
            })
            .collect();
        let got = found(name, &turned);
        for (a, b) in base.extras.iter().zip(&got.extras) {
            assert_eq!(a.name, b.name);
            if let (Some(a), Some(b)) = (a.motion, b.motion) {
                let [x, y, z] = a.through;
                let near = |got: [f64; 3], want: [f64; 3]| {
                    let close = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9);
                    assert!(close, "{got:?} is not {want:?}");
                };
                near(b.through, [10. - y, 20. + x, z]);
                near(b.axis, [-a.axis[1], a.axis[0], a.axis[2]]);
            }
        }
    }
}
