//! Net expectations come from tests/boards/README.txt and the nested boards' README.txt.
//! Fills, solid regions, and saved polygon pours all become neutral Region items.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat};
use std::collections::{BTreeMap, BTreeSet};

fn kind(item: &CopperItem) -> &'static str {
    match item {
        CopperItem::Pad { .. } | CopperItem::PolygonPad { .. } => "pad",
        CopperItem::Track { .. } => "track",
        CopperItem::TrackArc { .. } => "arc",
        CopperItem::Via { .. } => "via",
        CopperItem::Region { .. } => "region",
    }
}

fn check(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let out = Altium.read(&std::fs::read(path)?)?;
    let mut actual = BTreeMap::<&str, BTreeSet<Option<&str>>>::new();
    for item in &out.board.copper {
        actual.entry(kind(item)).or_default().insert(item.net());
    }
    // README.txt, teardrops: two pads, two vias, four tracks, and seven regions.
    // Check multiplicity as well as the net set so losing an item fails.
    if name == "teardrops.PcbDoc" {
        for (kind_name, count) in [("pad", 2), ("via", 2), ("track", 4), ("region", 7)] {
            assert_eq!(
                out.board
                    .copper
                    .iter()
                    .filter(|i| kind(i) == kind_name)
                    .count(),
                count,
                "{name}: {kind_name} count"
            );
        }
    }
    // README.txt: all boards outside these named-net examples are made from
    // the empty outline or the resistor with no nets. Include every item kind,
    // so an unexpected net on an arc, fill, or pad fails as well.
    let expected: &[(&str, &[Option<&str>])] = match name {
        "one-net.PcbDoc" => &[("track", &[Some("GND")])],
        "teardrops.PcbDoc" => &[
            ("pad", &[Some("SIG")]),
            ("via", &[Some("SIG")]),
            ("track", &[Some("SIG")]),
            ("region", &[Some("SIG")]),
        ],
        // The tracks of the hatched and outline-only pours take the net of their polygon.
        "pour-modes.PcbDoc" => &[("region", &[Some("GND")]), ("track", &[Some("GND")])],
        "pour-clearances-a.PcbDoc" | "pour-clearances-b.PcbDoc" | "pour-clearances-c.PcbDoc" => &[
            ("pad", &[Some("GND"), Some("HV")]),
            (
                "track",
                &[Some("GND"), Some("HV"), Some("PWR"), Some("SIG")],
            ),
            ("region", &[Some("GND"), Some("HV")]),
        ],
        "pour-settings.PcbDoc" => &[
            ("pad", &[Some("GND")]),
            ("via", &[Some("GND")]),
            ("track", &[Some("GND"), Some("SIG")]),
            ("region", &[Some("GND")]),
        ],
        "small-board.PcbDoc" => &[
            ("pad", &[None, Some("GND"), Some("SIG"), Some("N2")]),
            ("track", &[Some("GND"), Some("SIG"), Some("N2")]),
            ("via", &[Some("GND"), Some("SIG")]),
            ("region", &[Some("GND")]),
        ],
        "four-layer-planes.PcbDoc" | "plane-polygon-connect.PcbDoc" => &[
            ("pad", &[Some("GND")]),
            ("via", &[None, Some("GND"), Some("VCC")]),
            ("region", &[None, Some("GND"), Some("VCC")]),
        ],
        // The dense-board net list documents pins, but does not list the net
        // of each of its 162 track segments or 40 vias. Check those against
        // that list without inventing counts or ordering.
        "dense-board.PcbDoc" | "all-features.PcbDoc" => {
            check_dense(&out.board.copper, name == "all-features.PcbDoc");
            return Ok(());
        }
        // variants-project/README.txt, step 5: R1 and R2 have four SMD pads.
        "variants-project/variants-board.PcbDoc" => {
            &[("pad", &[Some("IN"), Some("NetR1_2"), Some("OUT")])]
        }
        _ => {
            for (kind, nets) in actual {
                assert_eq!(nets, BTreeSet::from([None]), "{name}: {kind}");
            }
            return Ok(());
        }
    };
    let expected: BTreeMap<_, _> = expected
        .iter()
        .map(|(kind, nets)| (*kind, nets.iter().copied().collect()))
        .collect();
    assert_eq!(actual, expected, "{name}: nets by copper item kind");
    Ok(())
}

fn check_dense(items: &[CopperItem], all_features: bool) {
    // README.txt, dense-board, "Nets (pins as designator.pad)". Every pin
    // is there once, on its net.
    let pins = [
        (
            "+3V3",
            "U3.2 C2.1 U1.1 U1.7 U1.20 U1.28 R1.1 R2.1 R5.1 U2.8 C3.1 C4.1 C5.1 C11.1 C12.1 C13.1 C14.1 R4.2 R11.1 C6.1",
        ),
        ("AIN1", "U1.17 R8.2 C9.1"),
        ("AIN2", "U1.18 R7.2 C10.1 R12.1"),
        ("AIN3", "U1.19 R6.2 C8.1"),
        (
            "GND",
            "J1.4 J2.4 U3.1 Q1.2 C1.2 C2.2 C3.2 C4.2 C5.2 C6.2 C7.2 C8.2 C9.2 C10.2 C11.2 C12.2 C13.2 C14.2 C15.2 R10.2 U1.2 U1.8 U1.21 U1.29 U2.1 U2.2 U2.3 U2.4 R12.2",
        ),
        ("IN1", "J2.3 R8.1"),
        ("IN2", "J2.2 R7.1"),
        ("IN3", "J2.1 R6.1"),
        ("LED_A", "D1.2 R4.1"),
        ("LED_CTRL", "U1.9 R3.1"),
        ("LED_K", "Q1.3 D1.1"),
        ("NRST", "U1.30 R5.2 C7.1"),
        ("Q1_B", "R3.2 Q1.1"),
        ("SCL", "J1.3 U1.4 U2.6 R2.2"),
        ("SDA", "J1.2 U1.3 U2.5 R1.2"),
        ("VIN", "J1.1 U3.3 C1.1 R9.1"),
        ("VSENSE", "U1.6 R9.2 R10.1 C15.1"),
        ("WP", "U2.7 R11.2"),
    ];
    let mut expected = BTreeMap::new();
    for (net, pads) in pins {
        for pin in pads.split_whitespace() {
            let (owner, number) = pin.split_once('.').expect("documented pin");
            *expected.entry((owner, number, net)).or_insert(0usize) += 1;
        }
    }
    let mut actual = BTreeMap::new();
    for item in items {
        let net = item.net();
        match item {
            CopperItem::Pad {
                owner: Some(owner), ..
            }
            | CopperItem::PolygonPad {
                owner: Some(owner), ..
            } => {
                if let Some(net) = net {
                    let number = item.pad_number().expect("a pad number");
                    *actual
                        .entry((owner.as_str(), number, net))
                        .or_insert(0usize) += 1;
                }
            }
            CopperItem::Region { .. } => {
                // all-features adds two named planes, two TD13 teardrops,
                // and free fills/regions (steps 5, 13, and 14).
                assert!(
                    net == Some("GND")
                        || (all_features && matches!(net, None | Some("+3V3" | "TD13")))
                );
            }
            CopperItem::TrackArc { .. } => assert!(all_features && net.is_none()),
            CopperItem::Pad { .. } | CopperItem::PolygonPad { .. } => {
                // Dense mounting pads are unconnected. Steps 13 and 15 add
                // free pads, including DIR (GND) and TDP (TD13).
                assert!(net.is_none() || (all_features && matches!(net, Some("GND" | "TD13"))));
            }
            CopperItem::Track { .. } | CopperItem::Via { .. } => {
                assert!(
                    net.is_some_and(|n| pins.iter().any(|(name, _)| *name == n))
                        || (all_features && matches!(net, None | Some("TD13")))
                );
            }
        }
    }
    assert_eq!(actual, expected, "component pads by owner, number, and net");
}

macro_rules! board_tests {
    ($($test:ident => $path:literal,)*) => {
        $(#[test]
        fn $test() -> Result<(), Box<dyn std::error::Error>> {
            check($path)
        })*
    };
}

board_tests! {
    all_features => "all-features.PcbDoc",
    arc_region => "arc-region.PcbDoc",
    body_arc_outline => "body-arc-outline.PcbDoc",
    body_cylinder_bottom_tilt_turn => "body-cylinder-bottom-tilt-turn.PcbDoc",
    body_cylinder_rotx => "body-cylinder-rotx.PcbDoc",
    body_cylinder_roty => "body-cylinder-roty.PcbDoc",
    body_cylinder_tilt_45 => "body-cylinder-tilt-45.PcbDoc",
    body_cylinder_tilt_turn => "body-cylinder-tilt-turn.PcbDoc",
    body_cylinder => "body-cylinder.PcbDoc",
    body_led_lying => "body-led-lying.PcbDoc",
    body_sphere => "body-sphere.PcbDoc",
    body_two_extruded => "body-two-extruded.PcbDoc",
    dense_board => "dense-board.PcbDoc",
    empty_outline => "empty-outline.PcbDoc",
    empty_texts => "empty-texts.PcbDoc",
    flex => "flex.PcbDoc",
    four_layer_planes => "four-layer-planes.PcbDoc",
    four_layer => "four-layer.PcbDoc",
    keepouts => "keepouts.PcbDoc",
    linked_model_one_linked_step_resistor => "linked-model/one-linked-step-resistor.PcbDoc",
    mask_expansion_0_05 => "mask-expansion-0-05.PcbDoc",
    mask_expansion_0_15 => "mask-expansion-0-15.PcbDoc",
    mask_expansion_0_2 => "mask-expansion-0-2.PcbDoc",
    mask_expansion_0 => "mask-expansion-0.PcbDoc",
    mask_opacity_100 => "mask-opacity-100.PcbDoc",
    mech_layer_kinds => "mech-layer-kinds.PcbDoc",
    mechanical_layers => "mechanical-layers.PcbDoc",
    mechanical_pair_bottom_resistor => "mechanical-pair-bottom-resistor.PcbDoc",
    mechanical_pair_resistor => "mechanical-pair-resistor.PcbDoc",
    offset_pads => "offset-pads.PcbDoc",
    one_arc => "one-arc.PcbDoc",
    one_blue_mask_resistor => "one-blue-mask-resistor.PcbDoc",
    one_bottom_extruded_resistor => "one-bottom-extruded-resistor.PcbDoc",
    one_bottom_overlay_line => "one-bottom-overlay-line.PcbDoc",
    one_bottom_resistor => "one-bottom-resistor.PcbDoc",
    one_bottom_rotated_extruded_resistor => "one-bottom-rotated-extruded-resistor.PcbDoc",
    one_bottom_rotated_turned_step_resistor => "one-bottom-rotated-turned-step-resistor.PcbDoc",
    one_bottom_step_resistor => "one-bottom-step-resistor.PcbDoc",
    one_bottom_text => "one-bottom-text.PcbDoc",
    one_bottom_tilted_step_resistor => "one-bottom-tilted-step-resistor.PcbDoc",
    one_bottom_track => "one-bottom-track.PcbDoc",
    one_bottom_turned_step_resistor => "one-bottom-turned-step-resistor.PcbDoc",
    one_bottom_y_tilted_step_resistor => "one-bottom-y-tilted-step-resistor.PcbDoc",
    one_colored_body_resistor => "one-colored-body-resistor.PcbDoc",
    one_dejavu_bold_text => "one-dejavu-bold-text.PcbDoc",
    one_dejavu_italic_text => "one-dejavu-italic-text.PcbDoc",
    one_dejavu_text => "one-dejavu-text.PcbDoc",
    one_enig_resistor => "one-enig-resistor.PcbDoc",
    one_fill => "one-fill.PcbDoc",
    one_hasl_resistor => "one-hasl-resistor.PcbDoc",
    one_net => "one-net.PcbDoc",
    one_offset_extruded_resistor => "one-offset-extruded-resistor.PcbDoc",
    one_offset_step_resistor => "one-offset-step-resistor.PcbDoc",
    one_oval_pad => "one-oval-pad.PcbDoc",
    one_overlay_arc => "one-overlay-arc.PcbDoc",
    one_overlay_line => "one-overlay-line.PcbDoc",
    one_plated_pad => "one-plated-pad.PcbDoc",
    one_pour => "one-pour.PcbDoc",
    one_region => "one-region.PcbDoc",
    one_resistor_silkscreen => "one-resistor-silkscreen.PcbDoc",
    one_resistor => "one-resistor.PcbDoc",
    one_rotated_fill => "one-rotated-fill.PcbDoc",
    one_rotated_pad => "one-rotated-pad.PcbDoc",
    one_rotated_resistor => "one-rotated-resistor.PcbDoc",
    one_rotated_step_resistor => "one-rotated-step-resistor.PcbDoc",
    one_rotated_text => "one-rotated-text.PcbDoc",
    one_step_header => "one-step-header.PcbDoc",
    one_step_resistor => "one-step-resistor.PcbDoc",
    one_text => "one-text.PcbDoc",
    one_tilted_step_resistor => "one-tilted-step-resistor.PcbDoc",
    one_track => "one-track.PcbDoc",
    one_ttf_text => "one-ttf-text.PcbDoc",
    one_turned_step_resistor => "one-turned-step-resistor.PcbDoc",
    one_turned_tilted_step_resistor => "one-turned-tilted-step-resistor.PcbDoc",
    one_turned_y_tilted_step_resistor => "one-turned-y-tilted-step-resistor.PcbDoc",
    one_via => "one-via.PcbDoc",
    one_y_tilted_step_resistor => "one-y-tilted-step-resistor.PcbDoc",
    one_yellow_silkscreen_resistor => "one-yellow-silkscreen-resistor.PcbDoc",
    origin_moved => "origin-moved.PcbDoc",
    outline_with_arcs => "outline-with-arcs.PcbDoc",
    outline_with_hole => "outline-with-hole.PcbDoc",
    outline_with_notch => "outline-with-notch.PcbDoc",
    overlapping_holes => "overlapping-holes.PcbDoc",
    overlay_region_fill => "overlay-region-fill.PcbDoc",
    pad_hole_shapes => "pad-hole-shapes.PcbDoc",
    pad_mask_overrides => "pad-mask-overrides.PcbDoc",
    pad_shapes_custom => "pad-shapes-custom.PcbDoc",
    pad_shapes => "pad-shapes.PcbDoc",
    pad_stack_tmb => "pad-stack-tmb.PcbDoc",
    param_project_param_board_2 => "param-project/param-board-2.PcbDoc",
    param_project_param_board => "param-project/param-board.PcbDoc",
    paste => "paste.PcbDoc",
    plane_polygon_connect => "plane-polygon-connect.PcbDoc",
    pour_modes => "pour-modes.PcbDoc",
    pour_clearances_a => "pour-clearances-a.PcbDoc",
    pour_clearances_b => "pour-clearances-b.PcbDoc",
    pour_clearances_c => "pour-clearances-c.PcbDoc",
    pour_settings => "pour-settings.PcbDoc",
    quoted_component_strings => "quoted-component-strings.PcbDoc",
    quoted_strings => "quoted-strings.PcbDoc",
    rigid_flex => "rigid-flex.PcbDoc",
    shared_step_model => "shared-step-model.PcbDoc",
    small_board => "small-board.PcbDoc",
    solder_mask_region => "solder-mask-region.PcbDoc",
    special_strings => "special-strings.PcbDoc",
    stroke_fonts => "stroke-fonts.PcbDoc",
    teardrops => "teardrops.PcbDoc",
    text_frames_2 => "text-frames-2.PcbDoc",
    text_frames_3 => "text-frames-3.PcbDoc",
    text_frames => "text-frames.PcbDoc",
    text_kinds => "text-kinds.PcbDoc",
    two_step_models => "two-step-models.PcbDoc",
    variants_project_variants_board => "variants-project/variants-board.PcbDoc",
    vias_blind_buried => "vias-blind-buried.PcbDoc",
    vias_sizes => "vias-sizes.PcbDoc",
    vias_tented_rule => "vias-tented-rule.PcbDoc",
    vias_tenting => "vias-tenting.PcbDoc",
}
