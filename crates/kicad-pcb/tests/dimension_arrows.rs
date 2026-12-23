//! Every stroke of KiCad 10.0.9's plot of our CC0 `k10-dimension-arrows`, except the lines to
//! texts and the text frames, which its README.txt names.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{Board, DimensionKind, Graphic, ReadOutcome, Severity};

const BOARD: &[u8] = include_bytes!("boards/k10-dimension-arrows.kicad_pcb");

const STROKES: [[f64; 4]; 67] = [
    [110.0, 169.5, 110.0, 165.4],
    [110.0, 166.0, 130.0, 166.0],
    [110.0, 166.0, 107.46, 166.0],
    [110.0, 166.0, 108.8735, 166.5864],
    [110.0, 166.0, 108.8735, 165.4136],
    [110.4, 139.7, 118.0, 134.0],
    [110.4, 139.7, 110.9494, 138.555],
    [110.4, 139.7, 111.6531, 139.4932],
    [110.0, 109.5, 110.0, 105.4],
    [110.0, 106.0, 130.0, 106.0],
    [110.0, 106.0, 111.1265, 105.4136],
    [110.0, 106.0, 111.1265, 106.5864],
    [130.0, 169.5, 130.0, 165.4],
    [130.0, 166.0, 132.54, 166.0],
    [130.0, 166.0, 131.1265, 165.4136],
    [130.0, 166.0, 131.1265, 166.5864],
    [140.4, 139.7, 148.0, 134.0],
    [140.4, 139.7, 140.9494, 138.555],
    [140.4, 139.7, 141.6531, 139.4932],
    [130.0, 109.5, 130.0, 105.4],
    [130.0, 106.0, 128.8735, 106.5864],
    [130.0, 106.0, 128.8735, 105.4136],
    [150.0, 110.0, 147.4956, 115.0088],
    [147.7639, 114.4721, 157.7639, 119.4721],
    [147.7639, 114.4721, 149.0338, 114.4514],
    [147.7639, 114.4721, 148.5093, 115.5004],
    [170.0, 170.5, 170.0, 169.5],
    [169.5, 170.0, 170.5, 170.0],
    [170.4, 139.7, 178.0, 134.0],
    [170.4, 139.7, 170.9494, 138.555],
    [170.4, 139.7, 171.6531, 139.4932],
    [160.0, 115.0, 157.4956, 120.0088],
    [157.7639, 119.4721, 156.4941, 119.4929],
    [157.7639, 119.4721, 157.0186, 118.4438],
    [180.5, 110.0, 188.6, 110.0],
    [199.6, 139.7, 192.0, 134.0],
    [199.6, 139.7, 198.3469, 139.4932],
    [199.6, 139.7, 199.0506, 138.555],
    [187.4, 116.0, 189.5, 116.0],
    [188.0, 110.0, 188.0, 116.0],
    [188.0, 110.0, 188.0, 107.46],
    [188.0, 110.0, 187.4136, 108.8735],
    [188.0, 110.0, 188.5864, 108.8735],
    [188.0, 116.0, 188.0, 118.54],
    [188.0, 116.0, 188.5864, 117.1265],
    [188.0, 116.0, 187.4136, 117.1265],
    [210.0, 109.5, 210.0, 105.4],
    [212.0, 109.5, 212.0, 105.4],
    [210.0, 106.0, 212.0, 106.0],
    [210.0, 106.0, 211.1265, 105.4136],
    [210.0, 106.0, 211.1265, 106.5864],
    [212.0, 106.0, 210.8735, 106.5864],
    [212.0, 106.0, 210.8735, 105.4136],
    [220.0, 138.73, 220.0, 141.27],
    [221.27, 140.0, 218.73, 140.0],
    [226.0, 136.0, 230.1603, 133.2265],
    [226.0, 136.0, 226.612, 134.8872],
    [226.0, 136.0, 227.2626, 135.8631],
    [230.0, 109.5, 230.0, 105.4],
    [230.0, 106.0, 231.1265, 105.4136],
    [230.0, 106.0, 231.1265, 106.5864],
    [247.0, 139.0, 253.0, 141.0],
    [251.0, 137.0, 249.0, 143.0],
    [250.0, 105.4, 250.0, 115.5],
    [250.0, 106.0, 248.8735, 106.5864],
    [250.0, 106.0, 248.8735, 105.4136],
    [230.0, 106.0, 250.0, 106.0],
];

fn design() -> ReadOutcome {
    kicad_pcb::read_for_design(BOARD, &Default::default()).unwrap()
}

/// The lines of one layer as page coordinates, each with its ends in order.
fn strokes(board: &Board, name: &str) -> Vec<[f64; 4]> {
    board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                layer, from, to, ..
            } if board.layers[*layer].name == name => Some(ordered([from.x, -from.y, to.x, -to.y])),
            _ => None,
        })
        .collect()
}

fn ordered([a, b, c, d]: [f64; 4]) -> [f64; 4] {
    if (a, b) <= (c, d) {
        [a, b, c, d]
    } else {
        [c, d, a, b]
    }
}

#[test]
fn the_strokes_are_those_kicad_plots() {
    let read = design();
    let mut left = strokes(&read.board, "Cmts.User");
    assert_eq!(left.len(), STROKES.len());
    for expected in STROKES {
        let expected = ordered(expected);
        let found = left
            .iter()
            .position(|s| s.iter().zip(expected).all(|(a, b)| (a - b).abs() <= 0.001));
        left.remove(found.unwrap_or_else(|| panic!("{expected:?} is not drawn")));
    }
}

#[test]
fn each_dimension_is_recorded_with_its_lines_and_text() {
    let board = design().board;
    assert_eq!(board.dimensions.len(), 13);
    let count = |kind| board.dimensions.iter().filter(|d| d.kind == kind).count();
    assert_eq!(count(DimensionKind::Aligned), 4);
    assert_eq!(count(DimensionKind::Orthogonal), 2);
    assert_eq!(count(DimensionKind::Leader), 4);
    assert_eq!(count(DimensionKind::Radial), 1);
    assert_eq!(count(DimensionKind::Center), 2);
    let drawn: usize = board.dimensions.iter().map(|d| d.graphics.len()).sum();
    assert_eq!(drawn, STROKES.len());
    assert_eq!(
        board.dimensions.iter().filter(|d| d.text.is_some()).count(),
        11
    );
}

#[test]
fn notes_count_the_dimensions() {
    let notes = design().notes;
    let said = |words: &str| notes.iter().find(|n| n.message.contains(words)).unwrap();
    let follow = said("do not follow the board");
    assert_eq!(follow.severity, Severity::Warning);
    assert!(follow.message.starts_with("13 "), "{}", follow.message);
    let pointing = said("without the line to their text");
    assert_eq!(pointing.severity, Severity::Dropped);
    assert!(pointing.message.starts_with("5 "), "{}", pointing.message);
}

#[test]
fn adhesive_layers_keep_their_line_and_text() {
    let board = design().board;
    for (name, y) in [("F.Adhes", 180.0), ("B.Adhes", 184.0)] {
        assert_eq!(strokes(&board, name), [[110.0, y, 130.0, y]]);
        let texts = board
            .texts
            .iter()
            .filter(|t| board.layers[t.layer].name == name && t.content == "glue");
        assert_eq!(texts.count(), 1);
    }
}
