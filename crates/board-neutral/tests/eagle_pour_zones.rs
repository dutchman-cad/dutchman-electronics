//! An Eagle pour arrives in a KiCad board as a zone with our fill saved in it. The board is our
//! CC0 `f06-polygon`, with the numbers of its README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
use dutchman_board_core::Budget;

#[test]
fn the_fusion_pour_is_a_kicad_zone_with_its_fill() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../eagle-brd/tests/boards/fusion/f06-polygon/f06-polygon.brd"
    ))
    .unwrap();
    let source = eagle_brd::Eagle.read(&bytes).unwrap().board;
    let doc = board_neutral::convert(&source, &[]).unwrap();
    let board = &doc.boards["board"];
    let zone = &board.zones["pour-0"];
    assert!(board.copper_regions.is_empty());
    assert_eq!(zone.priority, Some(0));
    assert!((zone.min_width.unwrap() - 0.2).abs() <= 0.001);
    assert!((zone.clearance.unwrap() - 0.5).abs() <= 0.001);
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let count = |start: &str| text.lines().filter(|l| l.starts_with(start)).count();
    assert_eq!(count("(zone "), 1, "{text}");
    assert_eq!(count("(filled_polygon "), 1, "{text}");
    assert_eq!(count("(gr_poly "), 0, "{text}");
    for token in [
        "(connect_pads yes (clearance 0.5",
        "(min_thickness 0.2",
        "(island_removal_mode 1)",
    ] {
        assert!(text.contains(token), "{token}: {text}");
    }
}
