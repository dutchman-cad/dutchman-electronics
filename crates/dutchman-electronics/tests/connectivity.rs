//! Connectivity checks use existing, original CC0 boards and synthetic geometry.
#![cfg(any(feature = "altium", feature = "kicad", feature = "eagle"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{connectivity::check, InputFormat};

#[test]
#[cfg(feature = "kicad")]
fn kicad_thermal_relief_and_clearance_have_no_opens_or_shorts() {
    // README: GND's plated pad touches the pour through four thermal spokes;
    // SIG's via has a 0.5 mm clearance from that pour.
    let board = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../kicad-pcb/tests/boards/zone-thermal.kicad_pcb"
        ))
        .unwrap()
        .board;
    let (result, notes) = check(&board);
    assert!(result.complete, "{notes:?}");
    assert_eq!(result.nets.get("GND"), Some(&1));
    assert_eq!(result.nets.get("SIG"), Some(&1));
    assert!(result.shorts.is_empty(), "{notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
#[cfg(feature = "eagle")]
fn fusion_tracks_arc_and_through_via_are_one_island() {
    // f02 README: three SIG tracks, including an arc, and a through via.
    let board = eagle_brd::Eagle
        .read(include_bytes!(
            "../../eagle-brd/tests/boards/fusion/f02-track-via/f02-track-via.brd"
        ))
        .unwrap()
        .board;
    let (result, notes) = check(&board);
    assert!(result.complete, "{notes:?}");
    assert_eq!(result.nets.get("SIG"), Some(&1));
    assert!(result.shorts.is_empty(), "{notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
#[cfg(feature = "altium")]
fn altium_plane_clearances_do_not_short_implied_lands() {
    // README: GND pads have 1.6 mm lands and 0.8 mm holes. The other
    // plane clears the holes, rather than stating 1.6 mm lands there.
    let board = altium_pcbdoc::Altium
        .read(include_bytes!(
            "../../altium-pcbdoc/tests/boards/plane-polygon-connect.PcbDoc"
        ))
        .unwrap()
        .board;
    let (result, notes) = check(&board);
    assert!(result.complete, "{notes:?}");
    assert!(result.shorts.is_empty(), "{notes:?}");
    // README: the rules connect pad N to neither the GND plane nor the GND pour, so it is an
    // island of its own. Everything else on GND is one island.
    assert_eq!(result.nets.get("GND"), Some(&2));
    assert_eq!(result.nets.get("VCC"), Some(&1));
    let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
    assert_eq!(messages, ["OPEN: net GND has 2 copper islands"]);
}

#[test]
#[cfg(feature = "altium")]
fn dense_altium_pours_are_checked() {
    // README: 112 pads, 162 track segments, 40 vias, and two filled GND pours.
    // all-features retains them and adds pads, vias, and two planes.
    for bytes in [
        include_bytes!("../../altium-pcbdoc/tests/boards/dense-board.PcbDoc").as_slice(),
        include_bytes!("../../altium-pcbdoc/tests/boards/all-features.PcbDoc").as_slice(),
    ] {
        let board = altium_pcbdoc::Altium.read(bytes).unwrap().board;
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert!(result.nets.contains_key("GND"));
        assert!(result.shorts.is_empty(), "{notes:?}");
    }
}

/// Temporary: which GND copper stays apart from the GND pours, as read and grown by 1 µm.
#[test]
#[ignore]
#[cfg(feature = "altium")]
fn print_gnd_islands_of_dense_boards() {
    use board_model::CopperItem;
    let gnd = |c: &CopperItem| match c {
        CopperItem::Track { net, .. }
        | CopperItem::TrackArc { net, .. }
        | CopperItem::Via { net, .. }
        | CopperItem::Pad { net, .. }
        | CopperItem::PolygonPad { net, .. }
        | CopperItem::Region { net, .. } => net.as_deref() == Some("GND"),
        _ => false,
    };
    let grow = |c: &CopperItem| {
        let mut c = c.clone();
        match &mut c {
            CopperItem::Track { width, .. } | CopperItem::TrackArc { width, .. } => *width += 0.002,
            CopperItem::Via { diameter, .. } => *diameter += 0.002,
            CopperItem::Pad { size_x, size_y, .. } => {
                *size_x += 0.002;
                *size_y += 0.002;
            }
            _ => {}
        }
        c
    };
    for (name, bytes) in [
        (
            "dense-board",
            include_bytes!("../../altium-pcbdoc/tests/boards/dense-board.PcbDoc").as_slice(),
        ),
        (
            "all-features",
            include_bytes!("../../altium-pcbdoc/tests/boards/all-features.PcbDoc").as_slice(),
        ),
    ] {
        let board = altium_pcbdoc::Altium.read(bytes).unwrap().board;
        println!(
            "{name}: GND isolated {:?}",
            check(&board).0.isolated.get("GND")
        );
        let mut only = board.clone();
        only.copper.retain(|c| gnd(c));
        println!(
            "{name}: GND items {}, islands as read {:?}, GND alone {:?}",
            only.copper.len(),
            check(&board).0.nets.get("GND"),
            check(&only).0.nets.get("GND")
        );
        let mut grown = only.clone();
        grown.copper = only.copper.iter().map(grow).collect();
        println!(
            "{name}: GND alone, grown 1 um: {:?}",
            check(&grown).0.nets.get("GND")
        );
        for c in &only.copper {
            if let CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } = c
            {
                println!(
                    "  region layer {layer} segments {} holes {}",
                    contour.segments.len(),
                    holes.len()
                );
            }
        }
        let regions: Vec<_> = only
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { .. }))
            .cloned()
            .collect();
        let mut apart = 0;
        for c in only
            .copper
            .iter()
            .filter(|c| !matches!(c, CopperItem::Region { .. }))
        {
            let mut one = only.clone();
            one.copper = regions.clone();
            one.copper.push(c.clone());
            let n = check(&one).0.nets.get("GND").copied();
            let mut g = one.clone();
            g.copper = regions.clone();
            g.copper.push(grow(c));
            let m = check(&g).0.nets.get("GND").copied();
            if n != Some(1) && apart < 40 {
                apart += 1;
                println!("  apart {n:?}, grown {m:?}: {c:?}");
            }
        }
    }
}
