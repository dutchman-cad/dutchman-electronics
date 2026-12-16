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
