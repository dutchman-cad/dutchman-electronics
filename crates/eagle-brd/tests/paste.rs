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

/// The board with a cream frame of 2 mil, which no test board of ours saves.
fn framed() -> String {
    BOARD
        .replace(
            "\"mlMinCreamFrame\" value=\"0mil\"",
            "\"mlMinCreamFrame\" value=\"2mil\"",
        )
        .replace(
            "\"mlMaxCreamFrame\" value=\"0mil\"",
            "\"mlMaxCreamFrame\" value=\"2mil\"",
        )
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
/// 0.02031875 x 0.02413125; R1 places pad 1 at (19.97904375, 20). We do not know what a frame
/// other than zero does, so the openings stay drawings of the pads' size.
#[test]
fn a_frame_other_than_zero_keeps_the_openings_as_drawings() {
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
