//! KiCad to KiCad keeps the fabrication, courtyard, and user layers: each drawing and text stays
//! on the layer of its name. The board is `fab-layers` of the KiCad reader's test boards; the
//! numbers are those of its README.txt.
#![allow(clippy::unwrap_used)]
#![cfg(feature = "kicad")]
use board_model::{Board, Contour, Graphic, InputFormat, ReadOutcome, Segment};
use kicad_pcb::Variables;
use std::collections::BTreeMap;

const SOURCE: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/fab-layers.kicad_pcb");

/// The drawings and texts that each layer has, by the layer's name.
const COUNTS: [(&str, usize, usize); 13] = [
    ("B.CrtYd", 7, 1),
    ("B.Fab", 7, 3),
    ("B.SilkS", 0, 1),
    ("Cmts.User", 4, 1),
    ("Dwgs.User", 6, 3),
    ("Eco1.User", 2, 1),
    ("Eco2.User", 5, 1),
    ("F.CrtYd", 7, 1),
    ("F.Fab", 7, 3),
    ("F.SilkS", 0, 1),
    ("Margin", 1, 1),
    ("User.1", 2, 1),
    ("User.3", 1, 2),
];

fn design(bytes: &[u8]) -> ReadOutcome {
    kicad_pcb::read_for_design(bytes, &Variables::default()).unwrap()
}

fn again(read: &ReadOutcome) -> (String, ReadOutcome) {
    let document = board_neutral::convert_read(read).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let back = design(text.as_bytes());
    (text, back)
}

fn layer_of(graphic: &Graphic) -> usize {
    match graphic {
        Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. } => *layer,
    }
}

fn counts(board: &Board) -> Vec<(&str, usize, usize)> {
    let mut found: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for graphic in &board.graphics {
        let name = board.layers.get(layer_of(graphic)).unwrap().name.as_str();
        found.entry(name).or_default().0 += 1;
    }
    for text in &board.texts {
        let name = board.layers.get(text.layer).unwrap().name.as_str();
        found.entry(name).or_default().1 += 1;
    }
    found.into_iter().map(|(n, (g, t))| (n, g, t)).collect()
}

/// The points that place a contour, in an order that does not matter.
fn corners(contour: &Contour) -> String {
    let mut found: Vec<String> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => format!("{:.3} {:.3}", from.x, from.y),
            Segment::Arc { center, radius, .. } => {
                format!("{:.3} {:.3} {radius:.3}", center.x, center.y)
            }
        })
        .collect();
    found.sort();
    found.join(", ")
}

/// Each drawing and text with its layer, place, and look, in an order that does not matter.
fn items(board: &Board) -> Vec<String> {
    let name = |layer: usize| board.layers.get(layer).unwrap().name.clone();
    let mut found: Vec<String> = board
        .graphics
        .iter()
        .enumerate()
        .map(|(i, graphic)| {
            let shape = match graphic {
                Graphic::Line {
                    from, to, width, ..
                } => {
                    let mut ends = [(from.x, from.y), (to.x, to.y)];
                    ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                    format!("line {ends:.3?} {width:.3}")
                }
                Graphic::Arc {
                    center,
                    radius,
                    width,
                    ..
                } => format!("arc {:.3} {:.3} {radius:.3} {width:.3}", center.x, center.y),
                Graphic::Path { contour, width, .. } => {
                    format!("path {} {width:.3}", corners(contour))
                }
                Graphic::Area { contour, .. } => format!("area {}", corners(contour)),
            };
            let style = board.appearance.line_styles.get(&i);
            format!("{} {shape} {style:?}", name(layer_of(graphic)))
        })
        .collect();
    found.extend(board.texts.iter().map(|t| {
        format!(
            "{} {:?} at {:.3} {:.3}, {:.3} by {:.3}, turned {:.3}, mirrored {}, {:?}",
            name(t.layer),
            t.content,
            t.at.x,
            t.at.y,
            t.height,
            t.cell_width(),
            t.rotation_deg.rem_euclid(360.0),
            t.mirrored,
            t.anchor,
        )
    }));
    found.sort();
    found
}

#[test]
fn every_layer_of_notes_survives_two_trips() {
    let source = design(SOURCE);
    assert_eq!(counts(&source.board), COUNTS);
    let (first_text, first) = again(&source);
    let (_, second) = again(&first);
    // Our KiCad writer writes a circle's stroke as two half circles, which are one circle here.
    let once = |board: &Board| {
        let mut found = items(board);
        found.dedup();
        found
    };
    assert_eq!(once(&source.board), once(&first.board));
    // One more drawing for each of the three circles with a stroke.
    let halves = COUNTS.map(|(name, drawings, texts)| {
        let circle = matches!(name, "B.Fab" | "Cmts.User" | "F.Fab");
        (name, drawings + usize::from(circle), texts)
    });
    assert_eq!(counts(&first.board), halves);
    assert_eq!(items(&first.board), items(&second.board));
    // The names that the layers show stay.
    for entry in [
        "(35 \"F.Fab\" user \"Top assembly\")",
        "(43 \"User.3\" user \"Build notes\")",
        "(39 \"User.1\" user)",
        "(17 \"Dwgs.User\" user \"User.Drawings\")",
        "(27 \"Margin\" user)",
    ] {
        assert_eq!(first_text.matches(entry).count(), 1, "{entry}");
    }
}

#[test]
fn a_read_for_the_board_itself_leaves_them_out() {
    let plain = kicad_pcb::KiCad.read(SOURCE).unwrap().board;
    let step = kicad_pcb::read_for_step(SOURCE, &Variables::default())
        .unwrap()
        .board;
    for board in [plain, step] {
        assert!(board.graphics.is_empty());
        assert_eq!(counts(&board), [("B.SilkS", 0, 1), ("F.SilkS", 0, 1)]);
        assert!(board.shown_names.is_empty());
    }
}
