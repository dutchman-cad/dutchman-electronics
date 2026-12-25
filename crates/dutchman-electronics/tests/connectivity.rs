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
#[cfg(feature = "kicad")]
fn nets_that_wait_for_their_zones_share_one_note() {
    // Twelve nets with two pads each and a zone around both, and one net with two pads alone.
    // The zones were never filled, except the last net's, which was filled and stayed empty.
    let mut text = String::from(
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\")\n\
         (general (thickness 1.6)) (paper \"A4\")\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         (gr_rect (start 0 0) (end 100 80) (stroke (width 0.05) (type default)) (fill no) \
         (layer \"Edge.Cuts\"))\n(net 0 \"\")\n",
    );
    for i in 1..=14 {
        text.push_str(&format!("(net {i} \"N{i:02}\")\n"));
    }
    for i in 1..=14 {
        let y = i * 5;
        for x in [10, 30] {
            text.push_str(&format!(
                "(via (at {x} {y}) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net {i}))\n"
            ));
        }
        let fill = match i {
            13 => continue,
            14 => "(fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))",
            _ => "(fill (thermal_gap 0.5) (thermal_bridge_width 0.5))",
        };
        text.push_str(&format!(
            "(zone (net {i}) (net_name \"N{i:02}\") (layer \"F.Cu\") (hatch edge 0.5) \
             (connect_pads (clearance 0.5)) (min_thickness 0.25) {fill} \
             (polygon (pts (xy 5 {}) (xy 35 {}) (xy 35 {}) (xy 5 {}))))\n",
            y - 2,
            y - 2,
            y + 2,
            y + 2
        ));
    }
    text.push(')');
    let board = kicad_pcb::KiCad.read(text.as_bytes()).unwrap().board;
    let (result, notes) = check(&board);
    assert_eq!(result.nets.get("N01"), Some(&2));
    let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "OPEN for want of a fill: 12 net(s) are in separate copper islands, and the file \
             holds no fill for their zones (N01, N02, N03, N04, N05, N06, N07, N08, N09, N10, \
             and 2 more). Fill the zones in your design program, save, and read the file again",
            "OPEN: net N13 has 2 copper islands",
            "OPEN: net N14 has 2 copper islands",
        ]
    );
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
