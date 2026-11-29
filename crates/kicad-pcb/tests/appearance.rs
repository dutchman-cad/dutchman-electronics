//! Hand-written stack-ups using the observations from our own boards in docs/kicad-colors.md.
#![allow(clippy::unwrap_used)]
use board_model::{Color, InputFormat, ReadOutcome, Severity};
use kicad_pcb::KiCad;

fn read(stackup: &str) -> ReadOutcome {
    KiCad
        .read(format!("(kicad_pcb (version 20241229) (setup (stackup {stackup})))").as_bytes())
        .unwrap()
}
fn rgb(c: Option<Color>) -> [u8; 3] {
    let c = c.unwrap();
    [c.r, c.g, c.b]
}

#[test]
fn named_mask_colors_on_each_side_match_the_observed_exports() {
    for (name, expected) in [
        ("Green", [0x47, 0x6f, 0x5e]),
        ("rEd", [0xc6, 0x45, 0x49]),
        ("Blue", [0x12, 0x77, 0xbd]),
        ("Black", [0x34; 3]),
        ("White", [0xe3; 3]),
        ("Purple", [0x59, 0x12, 0x71]),
        ("Yellow", [0xcd, 0xcd, 0]),
    ] {
        let o = read(&format!(
            r#"(layer "F.Mask" (type "Top Solder Mask") (color "{name}") (thickness 0.01)) (layer "B.Mask" (color "{name}"))"#
        ));
        assert_eq!(rgb(o.board.appearance.top_solder_mask), expected, "{name}");
        assert_eq!(
            rgb(o.board.appearance.bottom_solder_mask),
            expected,
            "{name}"
        );
        assert!(!o.notes.iter().any(|n| n.message.contains("Unknown")));
    }
}

#[test]
fn named_silk_colors_on_each_side_match_the_observed_exports() {
    for (name, expected) in [
        ("White", [0xfb; 3]),
        ("BLACK", [0x3b; 3]),
        ("Yellow", [0xe2, 0xe3, 0]),
        ("Red", [0xdb, 0x4d, 0x51]),
        ("Green", [0x4f, 0x7c, 0x69]),
        ("Blue", [0x16, 0x84, 0xd1]),
    ] {
        let o = read(&format!(
            r#"(layer "F.SilkS" (color "{name}")) (layer "B.SilkS" (color "{name}"))"#
        ));
        assert_eq!(rgb(o.board.appearance.top_silkscreen), expected);
        assert_eq!(rgb(o.board.appearance.bottom_silkscreen), expected);
    }
}

#[test]
fn defaults_unknown_and_custom_colors_keep_the_sides_independent() {
    let defaults = read("").board.appearance;
    assert_eq!(rgb(defaults.top_solder_mask), [0x50, 0x7c, 0x69]);
    assert_eq!(rgb(defaults.bottom_solder_mask), [0x50, 0x7c, 0x69]);
    assert_eq!(rgb(defaults.top_silkscreen), [255; 3]);
    assert_eq!(rgb(defaults.bottom_silkscreen), [255; 3]);
    let o = read(
        r##"(layer "F.Mask" (color "Bogus")) (layer "B.Mask" (color "#33CC9980"))
        (layer "F.SilkS" (color "#FF8800")) (layer "B.SilkS" (color "Unknown ink"))"##,
    );
    assert_eq!(rgb(o.board.appearance.top_solder_mask), [0x50, 0x7c, 0x69]);
    assert_eq!(
        rgb(o.board.appearance.bottom_solder_mask),
        [0x6f, 0xd1, 0xb8]
    );
    assert_eq!(
        o.board.appearance.bottom_solder_mask.unwrap().opacity,
        Some(128.0 / 255.0)
    );
    assert_eq!(rgb(o.board.appearance.top_silkscreen), [0xff, 0xc1, 0]);
    assert_eq!(rgb(o.board.appearance.bottom_silkscreen), [255; 3]);
    for name in ["Bogus", "Unknown ink"] {
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Info && n.message.contains(name)));
    }
    for bad in ["#12", "#GGCC9980", "#é00000"] {
        let o = read(&format!(r#"(layer "F.Mask" (color "{bad}"))"#));
        assert_eq!(rgb(o.board.appearance.top_solder_mask), [0x50, 0x7c, 0x69]);
        assert!(o.notes.iter().any(|n| n.message.contains(bad)));
    }
}

#[test]
fn finishes_use_the_existing_gold_silver_and_copper_processes() {
    for (names, process) in [
        (
            &["ENIG", "ENEPIG", "Immersion gold", "Hard gold"][..],
            "ENIG",
        ),
        (
            &[
                "HAL SnPb",
                "HAL lead-free",
                "Immersion tin",
                "Immersion silver",
                "Immersion nickel",
            ][..],
            "HASL",
        ),
        (&["OSP", "HT_OSP", "None"][..], "OSP"),
    ] {
        for name in names {
            let o = read(&format!(r#"(copper_finish "{name}")"#));
            let a = o.board.appearance;
            assert_eq!(a.top_finish, a.bottom_finish);
            let f = a.top_finish.unwrap();
            assert_eq!(f.process, process);
            assert_eq!(f.material, *name);
            assert!(!o.notes.iter().any(|n| n.message.contains("Unknown")));
        }
    }
    for name in ["User defined", "Mystery"] {
        let o = read(&format!(r#"(copper_finish "{name}")"#));
        assert_eq!(o.board.appearance.top_finish.unwrap().process, "ENIG");
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Info && n.message.contains(name)));
    }
    assert!(read("").board.appearance.top_finish.is_none());
}

#[test]
fn custom_colors_follow_the_observed_kicad_conversion() {
    // (set in file, mask written, silk written), from the sweep in docs/kicad-colors.md.
    for (set, mask, silk) in [
        ("#000000", [0, 0, 0], [0, 0, 0]),
        ("#101010", [0x3f; 3], [0x47; 3]),
        ("#808080", [0xaa; 3], [0xbc; 3]),
        ("#CCCCCC", [0xd1; 3], [0xe7; 3]),
        ("#FFFFFF", [0xe7; 3], [0xff; 3]),
        ("#FF8800", [0xe7, 0xaf, 0], [0xff, 0xc1, 0]),
        ("#123456", [0x43, 0x70, 0x8e], [0x4b, 0x7d, 0x9d]),
        ("#33CC99", [0x6f, 0xd1, 0xb8], [0x7c, 0xe7, 0xcb]),
    ] {
        let o = read(&format!(
            r#"(layer "F.Mask" (color "{set}")) (layer "F.SilkS" (color "{set}"))"#
        ));
        assert_eq!(rgb(o.board.appearance.top_solder_mask), mask, "mask {set}");
        assert_eq!(rgb(o.board.appearance.top_silkscreen), silk, "silk {set}");
    }
}
