//! Eagle dimensions become KiCad dimensions. Our CC0 Fusion board `f03-smd` with two added.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![cfg(all(feature = "eagle", feature = "kicad"))]
use board_model::{Dimension, Graphic, InputFormat, Point, ReadOutcome};

const BOARD: &str = include_str!("../../eagle-brd/tests/boards/fusion/f03-smd/f03-smd.brd");
const ADDED: &str = r#"<plain><dimension x1="2" y1="10" x2="22" y2="10" x3="12" y3="14" textsize="1" textratio="15" layer="47" width="0.1"/><dimension x1="5" y1="2" x2="5" y2="14.7" x3="2" y3="8.35" textsize="1.5" textratio="10" layer="21" width="0.2" unit="inch"/>"#;

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001
}

fn lines(read: &ReadOutcome, d: &Dimension) -> Vec<(Point, Point)> {
    d.graphics
        .iter()
        .map(|i| match &read.board.graphics[*i] {
            Graphic::Line { from, to, .. } => (*from, *to),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn eagle_dimensions_are_kicad_dimensions_with_the_same_number() {
    let xml = BOARD.replace("<plain>", ADDED);
    let first = eagle_brd::Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(first.board.dimensions.len(), 2, "{:?}", first.notes);
    let document = board_neutral::convert_read(&first).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.matches("(dimension (type aligned)").count(), 2);
    for words in [
        r#"(units 3) (units_format 0) (precision 4) (suppress_zeroes yes)"#,
        r#"(units 0) (units_format 0) (precision 4) (suppress_zeroes yes)"#,
    ] {
        assert_eq!(text.matches(words).count(), 1, "{words}");
    }

    let back =
        kicad_pcb::read_for_design(text.as_bytes(), &kicad_pcb::Variables::default()).unwrap();
    assert_eq!(back.board.dimensions.len(), 2, "{:?}", back.notes);
    for (d, number, length) in [
        (&first.board.dimensions[0], "20", 20.0),
        (&first.board.dimensions[1], "0.5", 12.7),
    ] {
        let same = back
            .board
            .dimensions
            .iter()
            .find(|b| near(b.from, d.from) && near(b.to, d.to))
            .unwrap();
        let measured = (same.to.x - same.from.x).hypot(same.to.y - same.from.y);
        assert!((measured - length).abs() < 0.001);
        assert!((same.height - d.height).abs() < 0.001);
        assert!((same.line_width - d.line_width).abs() < 0.001);
        assert_eq!(same.format, d.format);
        assert_eq!(back.board.texts[same.text.unwrap()].content, number);
        // The lines we draw are those that KiCad draws for the same dimension.
        let (ours, theirs) = (lines(&first, d), lines(&back, same));
        assert_eq!(ours.len(), theirs.len());
        for (a, b) in &ours {
            assert!(
                theirs.iter().any(|(p, q)| near(*a, *p) && near(*b, *q)),
                "{a:?} {b:?} is not in {theirs:?}"
            );
        }
    }
    // The KiCad board has dimensions, so the note that they are only drawings is not true of it.
    let note = document
        .notes
        .iter()
        .find(|n| n.message.contains("do not follow the board"))
        .unwrap();
    assert!(dutchman_board_format_kicad::keeps_shared_setting(
        &document, note
    ));
}
