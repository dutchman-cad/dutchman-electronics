//! The solder paste of pads and the cream artwork, on our CC0 Fusion test boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{
    CopperItem, Graphic, InputFormat, LayerKind, LayerMap, PadPaste, ReadOutcome, Segment,
    Severity, Side,
};
use eagle_brd::Eagle;

const BOARD: &str = include_str!("boards/fusion/f03-smd/f03-smd.brd");
const HOLES: &str = include_str!("boards/fusion/f04-tht/f04-tht.brd");

fn read(board: &str) -> ReadOutcome {
    Eagle.read(board.as_bytes()).unwrap()
}

/// The board with this cream frame, in place of its `mvCreamFrame` of zero and its bounds of
/// zero.
fn cream(ratio: &str, min: &str, max: &str) -> String {
    let mut board = BOARD.to_string();
    for (name, saved, value) in [
        ("mvCreamFrame", "0", ratio),
        ("mlMinCreamFrame", "0mil", min),
        ("mlMaxCreamFrame", "0mil", max),
    ] {
        let saved = format!("\"{name}\" value=\"{saved}\"");
        assert!(board.contains(&saved), "{saved}");
        board = board.replace(&saved, &format!("\"{name}\" value=\"{value}\""));
    }
    board
}

/// The board with a cream frame whose minimum is above its maximum, which we cannot use.
fn framed() -> String {
    cream("0", "3mil", "2mil")
}

/// Both pads of R1 are 0.02031875 x 0.02413125 mm, so the smaller side is 0.02031875 mm.
#[test]
fn a_cream_frame_shrinks_each_opening_by_the_smaller_side() {
    let near = |paste: PadPaste, own: bool, expected: f64| match paste {
        PadPaste::Own(e) => own && (e - expected).abs() < 1e-9,
        PadPaste::Rule(e) => !own && (e - expected).abs() < 1e-9,
        _ => false,
    };
    for (min, max, own, expected, assumed) in [
        // 0.1 x 0.02031875, between the bounds.
        ("0.001mm", "0.005mm", true, -0.002031875, false),
        // The maximum decides: the board's rule.
        ("0.001mm", "0.0015mm", false, -0.0015, false),
        // The minimum decides, which we assume.
        ("0.003mm", "0.005mm", true, -0.003, true),
    ] {
        let out = read(&cream("0.1", min, max));
        let pads = stated(&out);
        assert_eq!(pads.len(), 2);
        for (_, _, paste) in pads {
            assert!(near(paste, own, expected), "{min} {max}: {paste:?}");
        }
        assert!(drawn(&out).is_empty());
        assert_eq!(said(&out, Severity::Info, "smallest cream frame"), assumed);
        assert!(!said(&out, Severity::Dropped, "cream frame"));
    }
    let board = cream("0.1", "0.001mm", "0.005mm");
    let off = read(&board.replacen("<smd name=\"1\"", "<smd cream=\"no\" name=\"1\"", 1));
    assert_eq!(stated(&off)[0], pad("1", Side::Top, PadPaste::Off));
}

fn drawn(out: &ReadOutcome) -> Vec<(&board_model::Contour, Side)> {
    out.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. }
                if out.board.layers[*layer].kind == LayerKind::Paste =>
            {
                Some((contour, out.board.layers[*layer].side.unwrap()))
            }
            _ => None,
        })
        .collect()
}

/// The number, the face, and the paste of each pad whose paste the reader states.
fn stated(out: &ReadOutcome) -> Vec<(String, Side, PadPaste)> {
    out.board
        .pad_paste
        .iter()
        .map(|(at, paste)| {
            let CopperItem::Pad {
                number,
                layer,
                hole: None,
                ..
            } = &out.board.copper[*at]
            else {
                panic!("paste on something else than a pad without a hole");
            };
            let side = out.board.layers[*layer].side.unwrap();
            (number.clone().unwrap(), side, *paste)
        })
        .collect()
}

fn pad(number: &str, side: Side, paste: PadPaste) -> (String, Side, PadPaste) {
    (number.into(), side, paste)
}

fn said(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

/// f03 saves a cream frame with a minimum and a maximum of zero, and two SMD pads on R1.
#[test]
fn each_pad_has_its_own_paste_without_a_drawing() {
    let out = read(BOARD);
    assert_eq!(
        stated(&out),
        [
            pad("1", Side::Top, PadPaste::Rule(0.0)),
            pad("2", Side::Top, PadPaste::Rule(0.0)),
        ]
    );
    assert!(drawn(&out).is_empty());
    assert!(out.board.hole_paste.is_empty());
    assert!(!said(&out, Severity::Dropped, "cream frame"));

    let off = read(&BOARD.replacen("<smd name=\"1\"", "<smd cream=\"no\" name=\"1\"", 1));
    assert_eq!(
        stated(&off),
        [
            pad("1", Side::Top, PadPaste::Off),
            pad("2", Side::Top, PadPaste::Rule(0.0)),
        ]
    );
    assert!(drawn(&off).is_empty());
}

#[test]
fn a_mirrored_part_has_paste_on_the_bottom() {
    let out = read(&BOARD.replace("<element name=\"R1\"", "<element rot=\"MR90\" name=\"R1\""));
    assert_eq!(
        stated(&out),
        [
            pad("1", Side::Bottom, PadPaste::Rule(0.0)),
            pad("2", Side::Bottom, PadPaste::Rule(0.0)),
        ]
    );
}

/// The two saved SMD pads, read from the XML: local (-0.02095625, 0) and (0.02095625, 0), each
/// 0.02031875 x 0.02413125; R1 places pad 1 at (19.97904375, 20). With a frame that we cannot
/// use, the openings stay drawings of the pads' size.
#[test]
fn a_frame_that_cannot_be_used_keeps_the_openings_as_drawings() {
    let out = read(&framed());
    assert!(out.board.pad_paste.is_empty());
    assert!(said(&out, Severity::Dropped, "2 solder paste opening(s)"));
    let openings = drawn(&out);
    assert_eq!(openings.len(), 2);
    assert_eq!(openings[0].1, Side::Top);
    let points: Vec<_> = openings[0]
        .0
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some(*from),
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 4);
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    assert!((max_x - min_x - 0.02031875).abs() < 0.001);
    assert!((max_y - min_y - 0.02413125).abs() < 0.001);
    assert!(((max_x + min_x) / 2.0 - 19.97904375).abs() < 0.001);
    assert!(((max_y + min_y) / 2.0 - 20.0).abs() < 0.001);
}

#[test]
fn drawn_openings_of_rounded_pads_keep_their_arcs() {
    let board = framed()
        .replace("<smd ", "<smd roundness=\"50\" ")
        .replace("<element name=\"R1\"", "<element rot=\"MR90\" name=\"R1\"");
    let out = read(&board);
    let openings = drawn(&out);
    assert_eq!(openings.len(), 2);
    for (contour, side) in openings {
        assert_eq!(side, Side::Bottom);
        assert_eq!(contour.segments.len(), 8);
        let arcs = contour
            .segments
            .iter()
            .filter(|s| matches!(s, Segment::Arc { .. }))
            .count();
        assert_eq!(arcs, 4);
    }
}

/// f04 adds the two through-hole pads of J1. No test board of ours shows their paste.
#[test]
fn the_paste_of_a_pad_with_a_hole_is_unknown() {
    let out = read(HOLES);
    assert_eq!(out.board.pad_paste.len(), 2);
    assert_eq!(stated(&out).len(), 2);
    assert!(out.board.hole_paste.is_empty());
    assert!(said(&out, Severity::Info, "2 pad(s) with a hole"));
}

/// The bottom tracks of f03 come before its pads in the copper, so a map that makes them a
/// drawing moves the pads, and their paste moves with them. A map that moves the pads off
/// copper loses it.
#[test]
fn paste_follows_its_pad_through_a_layer_map() {
    let map = LayerMap::parse("Bottom=silkscreen-bottom").unwrap();
    let out = Eagle.read_mapped(BOARD.as_bytes(), &map).unwrap();
    assert!(out.board.copper.len() < read(BOARD).board.copper.len());
    assert_eq!(
        stated(&out),
        [
            pad("1", Side::Top, PadPaste::Rule(0.0)),
            pad("2", Side::Top, PadPaste::Rule(0.0)),
        ]
    );

    let map = LayerMap::parse("Top=silkscreen-top").unwrap();
    let out = Eagle.read_mapped(BOARD.as_bytes(), &map).unwrap();
    assert!(out.board.pad_paste.is_empty());
    assert!(said(
        &out,
        Severity::Dropped,
        "their solder paste was omitted"
    ));
}

#[test]
fn cream_artwork_keeps_its_face_and_stays_out_of_mask() {
    let board = BOARD.replace(
        "<plain>",
        r#"<plain><rectangle x1="1" y1="2" x2="3" y2="4" layer="31"/><polygon width="0" layer="32"><vertex x="5" y="6"/><vertex x="7" y="6"/><vertex x="7" y="8"/></polygon>"#,
    );
    let out = read(&board);
    let openings = drawn(&out);
    assert_eq!(openings.len(), 2);
    assert_eq!(
        openings.iter().filter(|(_, s)| *s == Side::Bottom).count(),
        1
    );
    assert_eq!(out.board.mask_openings.len(), 0);
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("rectangle on layer 31")
            || n.message.contains("polygon on layer 32")));
}
