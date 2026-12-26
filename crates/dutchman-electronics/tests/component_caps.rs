#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(feature = "kicad")]

use dutchman_electronics::{
    board_model::{Board, InputFormat, Segment},
    kicad_pcb::KiCad,
    standard::{Recognizer, Standard},
};

// Our synthetic cans: 6.3 mm diameter, pads at +/-2.7 mm (SMD) or +/-1.25 mm (radial),
// and a 6.6 mm circular drawing. The name and numbered pads supply the polarity.
fn capacitor(name: &str, numbers: [&str; 2], through: bool, angle: i32, side: &str) -> Board {
    let (kind, layers, drill, gap) = if through {
        ("thru_hole", "\"*.Cu\"", "(drill 0.8)", 1.25)
    } else {
        ("smd", "\"F.Cu\"", "", 2.7)
    };
    let pads: String = numbers.into_iter().zip([-gap, gap]).map(|(number, x)| {
        format!("(pad \"{number}\" {kind} circle (at {x} 0) (size 1.6 1.6) {drill} (layers {layers}))")
    }).collect();
    let text = format!(
        "(kicad_pcb (version 20240108) (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (37 \"F.SilkS\" user) (44 \"Edge.Cuts\" user))
         (footprint \"{name}\" (layer \"{side}.Cu\") (at 10 20 {angle})
           (property \"Reference\" \"C1\" (at 0 0) (layer \"F.SilkS\"))
           (fp_circle (center 0 0) (end 3.3 0) (stroke (width 0.1) (type default)) (fill none) (layer \"F.SilkS\"))
           {pads})
         (gr_rect (start 0 0) (end 30 30) (layer \"Edge.Cuts\")))"
    );
    KiCad.read(text.as_bytes()).unwrap().board
}

fn recognized(board: &Board) -> Standard {
    Recognizer::new(board)
        .recognize(&board.components[0])
        .unwrap()
}

fn arc(segment: &Segment) -> (f64, f64, f64, bool) {
    match segment {
        Segment::Arc {
            radius,
            start_deg,
            end_deg,
            clockwise,
            ..
        } => Some((*radius, *start_deg, *end_deg, *clockwise)),
        _ => None,
    }
    .unwrap()
}

fn chord(
    segment: &Segment,
) -> (
    dutchman_electronics::board_model::Point,
    dutchman_electronics::board_model::Point,
) {
    match segment {
        Segment::Line { from, to } => Some((*from, *to)),
        _ => None,
    }
    .unwrap()
}

#[test]
fn surface_can_mark_is_a_thin_segment_on_the_minus_side() {
    for angle in [0, 90, 180, 270] {
        for side in ["F", "B"] {
            for numbers in [["1", "2"], ["2", "1"]] {
                let mut board = capacitor("CP_Elec_6.3x5.4", numbers, false, angle, side);
                let found = recognized(&board);
                let mark = found
                    .extras
                    .iter()
                    .find(|extra| extra.name == "minus mark")
                    .unwrap();
                assert_eq!(mark.look.color, "#1c1c1e");
                let solid = &mark.solids[0];
                assert!((solid.from - 5.4).abs() < 0.001);
                assert!((solid.to - solid.from - 0.01).abs() < 0.001);
                let (radius, start_deg, end_deg, _) = arc(&solid.outline.segments[0]);
                assert!((radius - 3.15).abs() < 0.001);
                assert!((end_deg - start_deg - 120.0).abs() < 0.001);
                let (from, to) = chord(&solid.outline.segments[1]);
                // Both ends of the chord are radius/2 toward the minus pad.
                let sign = if numbers[0] == "1" { 1.0 } else { -1.0 };
                assert!((from.x * sign - radius / 2.0).abs() < 0.001);
                assert!((to.x * sign - radius / 2.0).abs() < 0.001);
                board_step::solids(&mark.solids, "minus", "minus").unwrap();
                board.copper.reverse();
                let reordered = recognized(&board);
                assert_eq!(mark.solids, reordered.extras.last().unwrap().solids);
            }
        }
    }
}

#[test]
fn radial_minus_stripe_follows_the_curved_sleeve() {
    for angle in [0, 90, 180, 270] {
        for side in ["F", "B"] {
            for numbers in [["1", "2"], ["2", "1"]] {
                let found = recognized(&capacitor("CP_Radial_D6.3mm", numbers, true, angle, side));
                let mark = found.extras.last().unwrap();
                assert_eq!(mark.name, "minus mark");
                assert_eq!(mark.look.color, "#e8e4d8");
                let solid = &mark.solids[0];
                assert!((solid.from - 0.3).abs() < 0.001);
                assert!((solid.to - 10.9).abs() < 0.001);
                let (radius, start_deg, end_deg, _) = arc(&solid.outline.segments[0]);
                assert!((radius - 3.16).abs() < 0.001);
                assert!((end_deg - start_deg - 60.0).abs() < 0.001);
                let middle = (start_deg + end_deg) / 2.0;
                let sign = if numbers[0] == "1" { 1.0 } else { -1.0 };
                assert!(middle.to_radians().cos() * sign > 0.99);
                let (radius, _, _, clockwise) = arc(&solid.outline.segments[2]);
                assert!(clockwise);
                assert!((radius - 3.15).abs() < 0.001);
                board_step::solids(&mark.solids, "minus", "minus").unwrap();
            }
        }
    }
}

#[test]
fn unknown_or_ambiguous_polarity_keeps_the_original_can() {
    for (through, name) in [(false, "CP_Elec_6.3x5.4"), (true, "CP_Radial_D6.3mm")] {
        for numbers in [["", ""], ["A", "B"], ["1", "1"]] {
            let found = recognized(&capacitor(name, numbers, through, 0, "F"));
            assert_eq!(found.extras.len(), 1);
            assert_eq!(
                found.notes.len(),
                1,
                "the original height note is unchanged"
            );
        }
    }
    for (through, name) in [
        (false, "SMD_Can_6.3"),
        (false, "CP_Elec_6.3x5.4_nonpolarized"),
        (true, "E2.5-6.3"),
        (true, "CP_Radial_D6.3mm_bipolar"),
    ] {
        let found = recognized(&capacitor(name, ["1", "2"], through, 0, "F"));
        assert_eq!(
            found.extras.len(),
            1,
            "a number alone does not establish polarity"
        );
    }
}
