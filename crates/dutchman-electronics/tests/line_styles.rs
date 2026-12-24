//! KiCad to KiCad keeps each line pattern, and a second trip gives the same result. The board is
//! `line-styles` of the KiCad reader's test boards.
#![allow(clippy::unwrap_used)]
#![cfg(feature = "kicad")]
use board_model::{Board, InputFormat, ReadOutcome};

fn again(read: &ReadOutcome) -> (String, ReadOutcome) {
    let document = board_neutral::convert_read(read).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let back = kicad_pcb::KiCad.read(text.as_bytes()).unwrap();
    (text, back)
}

/// Each line that is not solid, as its place and pattern, in an order that does not matter.
fn patterns(board: &Board) -> Vec<String> {
    let mut found: Vec<String> = board
        .appearance
        .line_styles
        .iter()
        .map(|(i, style)| {
            let graphic = board.graphics.get(*i).unwrap();
            let bounds = match graphic {
                board_model::Graphic::Line { from, to, .. } => {
                    let mut ends = [(from.x, from.y), (to.x, to.y)];
                    ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                    format!("line {ends:.3?}")
                }
                board_model::Graphic::Arc { center, radius, .. } => {
                    format!("arc {:.3} {:.3} {radius:.3}", center.x, center.y)
                }
                board_model::Graphic::Path { contour, .. } => {
                    format!("path of {}", contour.segments.len())
                }
                board_model::Graphic::Area { .. } => "area".to_string(),
            };
            format!("{style:?} {bounds}")
        })
        .collect();
    found.sort();
    found
}

#[test]
fn each_pattern_survives_two_trips() {
    let source = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../kicad-pcb/tests/boards/line-styles.kicad_pcb"
        ))
        .unwrap();
    let (first_text, first) = again(&source);
    let (second_text, second) = again(&first);
    // The counts of the README.txt: 9, 2, 2, and 2 lines.
    for (word, count) in [
        ("dash", 9),
        ("dot", 2),
        ("dash_dot", 2),
        ("dash_dot_dot", 2),
    ] {
        let stated = format!("(type {word}))");
        assert_eq!(first_text.matches(&stated).count(), count, "{word}");
        assert_eq!(second_text.matches(&stated).count(), count, "{word}");
    }
    assert_eq!(patterns(&source.board).len(), 15);
    assert_eq!(patterns(&source.board), patterns(&first.board));
    assert_eq!(patterns(&first.board), patterns(&second.board));
}
