//! Footprint texts turned past a quarter turn are drawn readable, against our own KiCad 10 board
//! k10-text-upright. Every number is in the board's README.txt (page coordinates; model
//! x = 100 + X, model y = -(100 + Y)).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{HorizontalAnchor, InputFormat, ReadOutcome, VerticalAnchor};
use kicad_pcb::KiCad;

fn board(name: &str) -> ReadOutcome {
    let path = format!(
        "{}/tests/boards/{name}.kicad_pcb",
        env!("CARGO_MANIFEST_DIR")
    );
    KiCad.read(&std::fs::read(path).unwrap()).unwrap()
}

fn text_at<'a>(o: &'a ReadOutcome, layer: &str, x: f64, y: f64) -> &'a board_model::Text {
    let found: Vec<_> = o
        .board
        .texts
        .iter()
        .filter(|t| {
            o.board.layers[t.layer].name == layer
                && (t.at.x - (100.0 + x)).abs() < 0.001
                && (t.at.y + (100.0 + y)).abs() < 0.001
        })
        .collect();
    assert_eq!(found.len(), 1, "{layer} ({x}, {y})");
    found[0]
}

/// The same angle, whole turns apart.
fn same_angle(a: f64, b: f64) -> bool {
    let d = (a - b).rem_euclid(360.0);
    d < 0.001 || d > 360.0 - 0.001
}

#[test]
fn footprint_texts_past_a_quarter_turn_are_turned_readable() {
    let o = board("k10-text-upright");
    assert_eq!(o.board.texts.len(), 25);
    // (stored angle, angle KiCad draws a footprint text at), one column each at x = 5 .. 45.
    let columns = [
        (90.0, 90.0),
        (91.0, -89.0),
        (150.0, -30.0),
        (270.0, 90.0),
        (271.0, 271.0),
    ];
    for (i, (stored, footprint)) in columns.into_iter().enumerate() {
        let x = 5.0 + 10.0 * i as f64;
        // (row y, layer, mirrored, footprint text?)
        for (y, layer, mirrored, in_footprint) in [
            (3.5, "F.SilkS", false, false),
            (9.0, "B.SilkS", true, false),
            (15.0, "F.SilkS", false, true),
            (21.0, "B.SilkS", true, true),
            (26.5, "F.SilkS", false, true),
        ] {
            let t = text_at(&o, layer, x, y);
            let want = if in_footprint { footprint } else { stored };
            assert!(
                same_angle(t.rotation_deg, want),
                "({x}, {y}): {} != {want}",
                t.rotation_deg
            );
            assert_eq!(t.content, "L1");
            assert_eq!(t.mirrored, mirrored, "({x}, {y})");
            assert!((t.height - 1.27).abs() < 0.001);
            // The justification stays as stored: centered both ways.
            assert_eq!(
                (t.anchor.horizontal, t.anchor.vertical),
                (HorizontalAnchor::Center, VerticalAnchor::Center),
                "({x}, {y})"
            );
        }
    }
}

#[test]
fn a_flipped_reference_at_150_is_drawn_at_minus_30() {
    // k10-copper-shapes's U2: flipped to the bottom at (38,22), its Reference on B.SilkS at 150.
    let o = board("k10-copper-shapes");
    let t = text_at(&o, "B.SilkS", 38.0, 22.0);
    assert_eq!(t.content, "U2");
    assert!(t.mirrored);
    assert!(same_angle(t.rotation_deg, -30.0), "{}", t.rotation_deg);
}

#[test]
fn an_unlocked_footprint_text_keeps_its_angle() {
    // `(unlocked yes)` follows the place of a text, as in the openly licensed board
    // tests/open-hardware/savitar-v2. KiCad 10.0.9 then draws the text at the angle it stores.
    let bytes = |unlocked: &str| {
        format!(
            "(kicad_pcb (version 20260206) (generator \"test\")
              (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user)
                (25 \"Edge.Cuts\" user))
              (footprint \"test\" (layer \"F.Cu\") (at 20 10 180)
                (property \"Reference\" \"R1\" (at 2 1 180) {unlocked} (layer \"F.SilkS\")
                  (effects (font (size 1 1) (thickness 0.15)) (justify left bottom)))
                (fp_text user \"A\" (at 4 1 200) {unlocked} (layer \"F.SilkS\")
                  (effects (font (size 1 1) (thickness 0.15))))))"
        )
    };
    for (unlocked, angles) in [
        ("", [0.0, 20.0]),
        ("(unlocked no)", [0.0, 20.0]),
        ("(unlocked yes)", [180.0, 200.0]),
    ] {
        let o = KiCad.read(bytes(unlocked).as_bytes()).unwrap();
        for (content, x, want) in [("R1", 18.0, angles[0]), ("A", 16.0, angles[1])] {
            let t = o.board.texts.iter().find(|t| t.content == content).unwrap();
            assert!((t.at.x - x).abs() < 0.001 && (t.at.y + 9.0).abs() < 0.001);
            assert!(
                same_angle(t.rotation_deg, want),
                "{unlocked}: {}",
                t.rotation_deg
            );
        }
    }
}
