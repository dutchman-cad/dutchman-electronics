//! An Eagle pour arrives in a KiCad board as a zone with our fill saved in it. The board is our
//! CC0 `f06-polygon`, with the numbers of its README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::source_shorts::{check, Filled};
use board_model::{InputFormat, MarkedItem};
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
    let notes: Vec<_> = (doc.notes.iter())
        .filter(|n| n.message.contains("KiCad leaves out copper narrower"))
        .collect();
    let [note] = notes.as_slice() else {
        panic!("{notes:?}");
    };
    assert_eq!(note.field_paths, ["/boards/board/zones/pour-0"]);
    assert!(note.message.contains("net GND on Top"), "{}", note.message);
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let count = |start: &str| text.lines().filter(|l| l.starts_with(start)).count();
    assert_eq!(count("(zone "), 1, "{text}");
    assert_eq!(count("(filled_polygon "), 1, "{text}");
    assert_eq!(count("(gr_poly "), 0, "{text}");
    for token in [
        "(connect_pads (clearance 0.5",
        "(thermal_gap 0.254)",
        "(thermal_bridge_width 0.4)",
        "(min_thickness 0.2",
        "(island_removal_mode 1)",
    ] {
        assert!(text.contains(token), "{token}: {text}");
    }
}

/// A board written by hand, with one pour over all of it. It is no evidence of what Eagle does.
fn poured(extra_plain: &str, extra_signals: &str) -> Option<String> {
    let outline: String = [
        (0, 0, 20, 0),
        (20, 0, 20, 20),
        (20, 20, 0, 20),
        (0, 20, 0, 0),
    ]
    .iter()
    .map(|(x1, y1, x2, y2)| {
        format!(r#"<wire x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" width="0" layer="20"/>"#)
    })
    .collect();
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><plain>{outline}{extra_plain}</plain><designrules><param name="mdCopperDimension" value="0.5mm"/></designrules><signals><signal name="GND"><polygon width="0.2" layer="1" isolate="0.6"><vertex x="0" y="0"/><vertex x="20" y="0"/><vertex x="20" y="20"/><vertex x="0" y="20"/></polygon></signal>{extra_signals}</signals></board></drawing></eagle>"#
    );
    let source = eagle_brd::Eagle.read(xml.as_bytes()).unwrap().board;
    let doc = board_neutral::convert(&source, &[]).unwrap();
    let budget = Budget::default();
    let (board, project) =
        dutchman_board_format_kicad::encode_with_project(&doc, "b.kicad_pro", &budget, false)
            .unwrap();
    dutchman_board_format_kicad::encode_zone_rules(&doc, &board, &project, &budget)
        .unwrap()
        .map(|rules| String::from_utf8(rules.bytes).unwrap())
}

/// A track of SIG that ends on a via of GND, and a pour of GND. Written by hand.
#[test]
fn copper_of_the_source_is_found_in_the_document() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><signals><signal name="GND"><via x="30" y="5" drill="0.3" diameter="1" extent="1-16"/><polygon width="0.2" layer="1" isolate="0.6"><vertex x="0" y="0"/><vertex x="20" y="0"/><vertex x="20" y="20"/><vertex x="0" y="20"/></polygon></signal><signal name="SIG"><wire x1="30" y1="5" x2="40" y2="5" width="0.2" layer="1"/></signal></signals></board></drawing></eagle>"#;
    let source = eagle_brd::Eagle.read(xml.as_bytes()).unwrap().board;
    let doc = board_neutral::convert(&source, &[]).unwrap();
    let paths = board_neutral::CopperPaths::new(&source, &doc);
    let found = check(&source, Filled::Regions, false);
    let [short] = found.as_slice() else {
        panic!("{found:?}");
    };
    let mut named: Vec<String> = (short.copper.iter())
        .map(|&item| paths.of(item).unwrap())
        .collect();
    named.sort();
    let board = &doc.boards["board"];
    let route = board.routes.keys().next().unwrap();
    let via = board.vias.keys().next().unwrap();
    assert_eq!(
        named,
        [
            format!("/boards/board/routes/{route}"),
            format!("/boards/board/vias/{via}")
        ]
    );
    // The saved fill of a pour is in its zone.
    let fill = MarkedItem::Copper(source.pours[0].copper[0]);
    assert_eq!(paths.of(fill).unwrap(), "/boards/board/zones/pour-0");
    assert_eq!(paths.of(MarkedItem::Copper(source.copper.len())), None);
}

/// The distance that the rule of this constraint asks for.
fn asked(rules: &str, constraint: &str) -> f64 {
    let after = rules
        .split_once(&format!("(constraint {constraint} (min "))
        .unwrap()
        .1;
    after.split_once("mm").unwrap().0.parse().unwrap()
}

#[test]
fn a_refill_keeps_the_edge_and_hole_distances_of_the_saved_fill() {
    // Nothing is closer to the edge or to a hole than KiCad asks for by itself.
    assert_eq!(poured("", ""), None);
    // A track 0.15 mm from the edge lowers the project's distance for the whole board, and the
    // unplated hole has the pour's isolation around it.
    let rules = poured(
        r#"<hole x="10" y="10" drill="2"/>"#,
        r#"<signal name="SIG"><wire x1="3" y1="0.25" x2="6" y2="0.25" width="0.2" layer="1"/></signal>"#,
    )
    .unwrap();
    assert!(rules.starts_with("(version 1)\n"), "{rules}");
    let edge = asked(&rules, "edge_clearance");
    assert!((edge - 0.5).abs() <= 0.001, "{rules}");
    let hole = asked(&rules, "hole_clearance");
    assert!((0.599..=0.6).contains(&hole), "{rules}");
    assert!(rules.contains("(layer \"F.Cu\")"), "{rules}");
    assert!(
        rules.contains("B.Pad_Type == 'NPTH, mechanical'"),
        "{rules}"
    );
}

/// A pour of GND with a cutout in it. Written by hand.
#[test]
fn a_cutout_becomes_a_rule_area_that_keeps_out_poured_copper() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><signals><signal name="GND"><polygon width="0.2" layer="1" isolate="0.6" orphans="yes"><vertex x="0" y="0"/><vertex x="20" y="0"/><vertex x="20" y="20"/><vertex x="0" y="20"/></polygon></signal><signal name="CUT"><polygon width="0.2032" layer="1" pour="cutout"><vertex x="8" y="8"/><vertex x="12" y="8"/><vertex x="12" y="12"/><vertex x="8" y="12"/></polygon></signal></signals></board></drawing></eagle>"#;
    let source = eagle_brd::read_for_design(xml.as_bytes(), &Default::default())
        .unwrap()
        .board;
    assert_eq!(source.keepouts.len(), 1);
    let doc = board_neutral::convert(&source, &[]).unwrap();
    assert_eq!(doc.boards["board"].keepouts.len(), 1);
    let budget = Budget::default();
    let (board, _) =
        dutchman_board_format_kicad::encode_with_project(&doc, "b.kicad_pro", &budget, false)
            .unwrap();
    let text = String::from_utf8(board.bytes).unwrap();
    assert_eq!(text.matches("(copperpour not_allowed)").count(), 1);
    assert!(text.contains("(tracks allowed)"), "{text}");
}
