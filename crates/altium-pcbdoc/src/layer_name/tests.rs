#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};

use board_model::{LayerKind, Severity, Side};

use super::normalized;
use crate::board::Properties;
use crate::components::{self, Components};
use crate::copper::{layer_list::Tally, CopperLayers};
use crate::{dimensions, layer_number, planes, texts};

fn record(fields: &str) -> Vec<u8> {
    let mut out = u32::try_from(fields.len()).unwrap().to_le_bytes().to_vec();
    out.extend_from_slice(fields.as_bytes());
    out
}

fn component(layer: &str) -> Vec<u8> {
    record(&format!(
        "|LAYER={layer}|X=100mil|Y=200mil|ROTATION=90|PATTERN=TEST\
         |NAMEON=TRUE|COMMENTON=FALSE"
    ))
}

fn designator(layer: u8) -> Vec<u8> {
    let mut body = vec![0; 240];
    body[0] = layer;
    body[25] = 1;
    body[components::DESIGNATOR_FLAG_AT] = 1;
    for (at, units) in [
        (13, 1_000_000_i32),
        (17, 2_000_000),
        (21, 500_000),
        (36, 50_000),
    ] {
        body[at..at + 4].copy_from_slice(&units.to_le_bytes());
    }
    let mut out = vec![components::TEXT_RECORD];
    out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
    out.extend(body);
    out.extend_from_slice(&3_u32.to_le_bytes());
    out.extend_from_slice(b"\x02J1");
    out
}

#[test]
fn case_and_spaces_share_one_key_without_guessing_punctuation() {
    for name in [
        "Top Overlay",
        "TOPOVERLAY",
        "topoverlay",
        " top overlay ",
        "tOp OvErLaY",
    ] {
        assert_eq!(normalized(name), "TOPOVERLAY", "{name}");
    }
    assert_eq!(normalized("\tBottom\tOverlay\r\n"), "BOTTOMOVERLAY");
    assert_eq!(normalized("Keep-Out Layer"), "KEEP-OUTLAYER");
    assert_eq!(normalized("Top_Overlay"), "TOP_OVERLAY");
    assert_eq!(normalized("Töp Overlay"), "TöPOVERLAY");
    assert_eq!(normalized(""), "");
}

#[test]
fn components_accept_copper_and_overlay_names_on_both_sides() {
    for (names, side) in [
        (
            &[
                "TOP",
                "top",
                "Top Layer",
                "toplayer",
                "TOPOVERLAY",
                "Top Overlay",
                "top overlay",
            ][..],
            Side::Top,
        ),
        (
            &[
                "BOTTOM",
                "bottom",
                "Bottom Layer",
                "bottomlayer",
                "BOTTOMOVERLAY",
                "Bottom Overlay",
                "bottom overlay",
            ][..],
            Side::Bottom,
        ),
    ] {
        for name in names {
            let mut notes = Vec::new();
            let found = components::read(&component(name), Some(&designator(33)), None, &mut notes)
                .unwrap();
            assert!(notes.is_empty(), "{name}: {notes:?}");
            assert_eq!(found.placements.len(), 1, "{name}");
            let placed = &found.placements[0];
            assert_eq!(placed.side, side, "{name}");
            assert_eq!(placed.designator, "J1");
            assert_eq!(placed.footprint, "TEST");
            assert!((placed.at.x - 2.54).abs() < 0.001);
            assert!((placed.at.y - 5.08).abs() < 0.001);
            assert_eq!(placed.rotation_deg, 90.0);
            assert_eq!(found.placement_of, [Some(0)]);
            assert_eq!(found.name_on, [true]);
            assert_eq!(found.comment_on, [false]);
        }
    }
}

#[test]
fn unknown_component_layers_keep_their_spelling_in_a_dropped_note() {
    for name in [
        "Top_Overlay",
        "Some New Layer",
        "MECHANICAL16",
        "",
        "PLANE1",
    ] {
        let mut notes = Vec::new();
        let found =
            components::read(&component(name), Some(&designator(33)), None, &mut notes).unwrap();
        assert!(found.placements.is_empty(), "{name}");
        assert_eq!(found.placement_of, [None]);
        assert!(
            notes.iter().any(|n| n.severity == Severity::Dropped
                && n.message.contains(&format!("LAYER={name} is not a side"))),
            "{notes:?}"
        );
    }
}

#[test]
fn an_overlay_component_does_not_move_its_mechanical_designator_to_silkscreen() {
    let text = designator(72);
    let mut notes = Vec::new();
    let components =
        components::read(&component("TOPOVERLAY"), Some(&text), None, &mut notes).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(components.placements[0].side, Side::Top);
    assert_eq!(texts::shown_layers(&text, &components).unwrap(), [72]);

    let board = Properties::parse(b"|LAYER33NAME=Top Overlay|LAYER72NAME=Mechanical 16");
    let mut layers = CopperLayers::new(&board);
    let found = texts::read(
        &text,
        &BTreeMap::new(),
        &components,
        &mut layers,
        &mut notes,
    )
    .unwrap();
    assert!(found.texts.is_empty());
    assert!(
        notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("Mechanical 16")),
        "{notes:?}"
    );

    notes.clear();
    layers.draw_mechanical();
    let found = texts::read(
        &text,
        &BTreeMap::new(),
        &components,
        &mut layers,
        &mut notes,
    )
    .unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(found.texts.len(), 1);
    let shown = &found.texts[0];
    assert_eq!(shown.content, "J1");
    assert_eq!(shown.component, Some(0));
    assert_eq!(layers.layers[shown.layer].kind, LayerKind::Other);
    assert_eq!(layers.layers[shown.layer].name, "Mechanical 16");
}

#[test]
fn numbered_layer_names_stay_in_the_measured_ranges() {
    for (name, number) in [
        ("PLANE1", 39),
        ("Plane 1", 39),
        ("plane16", 54),
        ("plane 16", 54),
    ] {
        assert_eq!(layer_number::of_plane(name), Some(number), "{name}");
    }
    for name in [
        "PLANE0", "plane 17", "PLANE255", "PLANE256", "PLANE-1", "PLANE", "PLANE_1",
    ] {
        assert_eq!(layer_number::of_plane(name), None, "{name}");
    }
    for (name, number) in [
        ("MECHANICAL1", 57),
        ("Mechanical 1", 57),
        ("mechanical16", 72),
        ("mechanical 16", 72),
    ] {
        assert_eq!(layer_number::of_mechanical(name), Some(number), "{name}");
    }
    for name in [
        "MECHANICAL0",
        "Mechanical 17",
        "MECHANICAL255",
        "MECHANICAL256",
        "MECHANICAL-1",
        "MECHANICAL",
        "MECHANICAL_1",
    ] {
        assert_eq!(layer_number::of_mechanical(name), None, "{name}");
    }
}

#[test]
fn mechanical_pairs_and_listing_sides_use_the_same_comparison() {
    let board = Properties::parse(
        b"|LAYER57NAME=top courtyard|LAYER57MECHKIND=CourtyardTop\
          |LAYER58NAME=BOTTOMCOURTYARD|LAYER58MECHKIND=CourtyardBottom\
          |LAYER59NAME=top assembly|LAYER59MECHENABLED=TRUE\
          |LAYER60NAME=BOTTOMASSEMBLY|LAYER60MECHENABLED=TRUE\
          |MECHPAIR0L1=Mechanical 1|MECHPAIR0L2=mechanical2",
    );
    let layers = CopperLayers::new(&board);
    assert_eq!(layers.mech(57).unwrap().pair, Some(58));
    assert_eq!(layers.mech(58).unwrap().pair, Some(57));
    let listing = layers.listing(&board, &Tally::default());
    let side = |name| listing.iter().find(|l| l.name == name).unwrap().side;
    assert_eq!(side("top assembly"), Some(Side::Top));
    assert_eq!(side("BOTTOMASSEMBLY"), Some(Side::Bottom));
}

fn dimension(layer: &str) -> Vec<u8> {
    let mut out = vec![1, 0];
    out.extend(record(&format!(
        "|LAYER={layer}|DIMENSIONKIND=1|USETTFONTS=FALSE|FONT=DEFAULT|TEXT1MIRROR=FALSE\
         |TEXTDIMENSIONUNIT=Millimeters|TEXTPRECISION=2\
         |REFERENCE0POINTX=0mil|REFERENCE0POINTY=0mil\
         |REFERENCE1POINTX=1000mil|REFERENCE1POINTY=0mil\
         |ANGLE=0|TEXT1X=100mil|TEXT1Y=200mil|TEXT1ANGLE=90|TEXTHEIGHT=60mil|TEXTLINEWIDTH=6mil"
    )));
    out
}

#[test]
fn dimensions_accept_spaced_names_and_report_unknown_spellings() {
    for name in [
        "MECHANICAL1",
        "Mechanical 1",
        "mechanical1",
        "mechanical 1",
        "Unknown Layer",
    ] {
        let mut layers = CopperLayers::new(&Properties::parse(b"|LAYER57NAME=Mechanical 1"));
        layers.draw_mechanical();
        let mut notes = Vec::new();
        let found = dimensions::read(
            &dimension(name),
            &BTreeMap::from([(0, "25.40".into())]),
            &BTreeSet::new(),
            &mut layers,
            &mut notes,
        );
        assert_eq!(found.len(), usize::from(name != "Unknown Layer"), "{name}");
        assert!(
            notes.iter().any(|n| n.message.contains(name)),
            "{name}: {notes:?}"
        );
        if let Some(text) = found.first() {
            assert!((text.at.x - 2.54).abs() < 0.001);
            assert!((text.at.y - 5.08).abs() < 0.001);
            assert_eq!(layers.layers[text.layer].name, "Mechanical 1");
        }
    }
}

#[test]
fn plane_counts_and_unknown_plane_notes_share_the_layer_parser() {
    let mut data = Vec::new();
    for name in ["PLANE1", "plane 1", "Plane16", "plane 17", "Unknown Plane"] {
        data.extend(record(&format!("|POLYGONTYPE=Split Plane|LAYER={name}")));
    }
    let layers = CopperLayers::new(&Properties::default());
    let counted = crate::count_objects(
        &crate::Counted {
            polygons: Some(&data),
            tracks: None,
            arcs: None,
            fills: None,
            regions: None,
            vias: None,
            pads: None,
            texts: None,
            bodies: None,
        },
        &Components::default(),
        &layers,
    )
    .unwrap();
    assert_eq!(counted.get(39).areas, 2);
    assert_eq!(counted.get(54).areas, 1);
    assert_eq!(counted.get(55).areas, 0);
    let mut notes = Vec::new();
    let rules = planes::rules(None, &mut Vec::new()).unwrap();
    let found = planes::read(&data, &layers, &[], &[], &[], &rules, &mut notes).unwrap();
    assert!(found.copper.is_empty());
    for name in ["plane 17", "Unknown Plane"] {
        assert!(
            notes.iter().any(|n| n.severity == Severity::Dropped
                && n.message.contains(&format!("unknown LAYER={name}"))),
            "{notes:?}"
        );
    }
}
