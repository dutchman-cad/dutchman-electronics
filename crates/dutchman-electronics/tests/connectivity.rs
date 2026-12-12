//! Connectivity checks use existing, original CC0 boards and synthetic geometry.
#![cfg(any(feature = "kicad", feature = "eagle"))]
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
