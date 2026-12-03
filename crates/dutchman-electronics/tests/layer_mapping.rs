#![cfg(feature = "altium")]
use board_model::LayerMap;
use dutchman_electronics::package::{build_selected, Selection};
use std::path::Path;

#[test]
fn mapped_altium_artwork_reaches_manifest_roles() {
    let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/mechanical-layers.PcbDoc");
    for (role, kind) in [
        ("silkscreen-top", "silkscreen"),
        ("copper-1", "copper"),
        ("paste-top", "paste"),
    ] {
        let mapping = LayerMap::parse(&format!(
            "Mechanical 1={role}\nMechanical 2=none\nMechanical 13=none"
        ))
        .unwrap();
        let package = build_selected(
            Path::new("art.PcbDoc"),
            bytes,
            &[],
            &[],
            &Selection {
                layer_map: Some(&mapping),
                ..Selection::default()
            },
        )
        .unwrap();
        let overlays = package.manifest["overlays"].as_array().unwrap();
        assert!(
            overlays.iter().any(|o| o["kind"] == kind
                && o["side"] == "top"
                && !o["areas"].as_array().unwrap().is_empty()),
            "{role}: {overlays:?}"
        );
        assert!(package.manifest["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["message"]
                .as_str()
                .unwrap_or_default()
                .contains("(mapping)")));
        assert!(package.files.iter().all(|(name, _)| name != "plating.step"));
    }
}

#[test]
fn an_empty_mapping_preserves_the_package_bytes() {
    let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/mechanical-layers.PcbDoc");
    let empty = LayerMap::default();
    let build = |selection: &Selection<'_>| {
        build_selected(Path::new("art.PcbDoc"), bytes, &[], &[], selection).unwrap()
    };
    assert_eq!(
        build(&Selection::default()),
        build(&Selection {
            layer_map: Some(&empty),
            ..Selection::default()
        })
    );
}

#[test]
fn mapped_mask_artwork_opens_the_requested_face() {
    let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/mechanical-layers.PcbDoc");
    for (role, side) in [("mask-top", "top"), ("mask-bottom", "bottom")] {
        let mapping = LayerMap::parse(&format!(
            "Mechanical 1={role}\nMechanical 2=none\nMechanical 13=none"
        ))
        .unwrap();
        let package = build_selected(
            Path::new("art.PcbDoc"),
            bytes,
            &[],
            &[],
            &Selection {
                layer_map: Some(&mapping),
                ..Selection::default()
            },
        )
        .unwrap();
        assert!(package.manifest["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["kind"] == "mask" && o["side"] == side)
            .any(|o| o["areas"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| !a["holes"].as_array().unwrap().is_empty())));
    }
}
