//! Keepouts in the document and in KiCad: what the source states goes in, and the rest is a note.
//! The numbers are those of the README.txt files of the boards used.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{
    Board, Contour, InputFormat, Keepout, Layer, LayerKind, Outline, Point, Segment, Side,
};
use board_neutral::{convert, convert_read};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::{validate, Document, ObjectClass};

fn square(at: f64, size: f64) -> Contour {
    let p = |x, y| Point { x, y };
    let corners = [
        p(at, at),
        p(at + size, at),
        p(at + size, at + size),
        p(at, at + size),
    ];
    Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: corners[i],
                to: corners[(i + 1) % 4],
            })
            .collect(),
    }
}

fn keepout(settings: [Option<bool>; 5], layers: Vec<usize>) -> Keepout {
    let [tracks, vias, pads, pours, parts] = settings;
    Keepout {
        contour: square(2.0, 3.0),
        holes: vec![square(3.0, 1.0)],
        layers,
        tracks,
        vias,
        pads,
        pours,
        parts,
        owner: None,
        name: None,
    }
}

fn converted(keepout: Keepout) -> Document {
    let board = Board {
        name: "keepout".into(),
        layers: vec![Layer {
            name: "Top".into(),
            kind: LayerKind::Copper,
            side: Some(Side::Top),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        }],
        outline: Outline {
            outer: square(0.0, 10.0),
            cutouts: Vec::new(),
        },
        keepouts: vec![keepout],
        ..Board::default()
    };
    let doc = convert(&board, &[]).unwrap();
    assert!(validate(&doc, &Budget::default()).unwrap().is_empty());
    doc
}

fn notes_at<'a>(doc: &'a Document, path: &str) -> Vec<&'a Note> {
    doc.notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == path))
        .collect()
}

const YES: Option<bool> = Some(true);
const NO: Option<bool> = Some(false);

#[test]
fn a_stated_keepout_goes_in_without_a_note() {
    let doc = converted(keepout([YES, NO, YES, NO, NO], vec![0]));
    let k = &doc.boards["board"].keepouts["keepout-0"];
    assert_eq!(
        k.affects.iter().copied().collect::<Vec<_>>(),
        [ObjectClass::Track, ObjectClass::Pad]
    );
    assert_eq!(k.layers.iter().collect::<Vec<_>>(), ["layer-0"]);
    assert_eq!(k.regions.len(), 1);
    assert_eq!(k.regions[0].holes.len(), 1);
    assert!(notes_at(&doc, "/boards/board/keepouts/keepout-0").is_empty());
}

#[test]
fn an_owner_that_the_board_does_not_have_is_named() {
    let mut own = keepout([YES; 5], vec![0]);
    own.owner = Some("U9".into());
    let doc = converted(own);
    assert_eq!(doc.boards["board"].keepouts["keepout-0"].owner, None);
    let [note] = notes_at(&doc, "/keepouts/0/owner")[..] else {
        panic!("{:?}", doc.notes);
    };
    assert!(note.message.contains("\"U9\""), "{note:?}");
}

#[test]
fn a_setting_that_is_not_stated_is_named() {
    let doc = converted(keepout([YES, None, NO, None, None], vec![0]));
    assert_eq!(doc.boards["board"].keepouts["keepout-0"].affects.len(), 1);
    let [note] = notes_at(&doc, "/boards/board/keepouts/keepout-0")[..] else {
        panic!("{:?}", doc.notes);
    };
    assert!(
        note.message.contains("vias, poured copper, or parts"),
        "{note:?}"
    );
}

#[test]
fn a_keepout_that_the_document_cannot_say_is_left_out() {
    for (settings, layers, why) in [
        ([None; 5], vec![0], "does not state whether it keeps out"),
        ([NO; 5], vec![0], "it keeps nothing out"),
        ([YES; 5], Vec::new(), "does not state its layers"),
        ([YES; 5], vec![usize::MAX], "does not state its layers"),
    ] {
        let doc = converted(keepout(settings, layers));
        assert!(doc.boards["board"].keepouts.is_empty(), "{why}");
        let [note] = notes_at(&doc, "/keepouts/0")[..] else {
            panic!("{:?}", doc.notes);
        };
        assert!(note.message.contains(why), "{note:?}");
    }
}

#[test]
fn an_outline_that_is_not_valid_leaves_out_that_keepout_only() {
    let mut bad = keepout([YES; 5], vec![0]);
    bad.contour = Contour::default();
    let doc = converted(bad);
    assert!(doc.boards["board"].keepouts.is_empty());
    assert!(!notes_at(&doc, "/boards/board/keepouts/keepout-0").is_empty());
}

#[test]
fn altium_keepouts_state_nothing_to_keep_out_and_each_has_a_note() {
    let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/keepouts.PcbDoc");
    let read = altium_pcbdoc::Altium.read_with_mechanical(bytes).unwrap();
    let doc = convert_read(&read).unwrap();
    assert!(doc.boards["board"].keepouts.is_empty());
    for i in 0..7 {
        assert_eq!(notes_at(&doc, &format!("/keepouts/{i}")).len(), 1, "{i}");
    }
}

#[test]
fn kicad_rule_areas_come_back_from_kicad_as_they_were() {
    let footprint: &[u8] =
        include_bytes!("../../kicad-pcb/tests/boards/k10-footprint-zone.kicad_pcb");
    let sweep: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-feature-sweep.kicad_pcb");
    for bytes in [footprint, sweep] {
        let source = kicad_pcb::KiCad.read(bytes).unwrap();
        let doc = convert_read(&source).unwrap();
        let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let back = kicad_pcb::KiCad.read(&written.bytes).unwrap();
        let [want] = source.board.keepouts.as_slice() else {
            panic!("{:?}", source.board.keepouts);
        };
        let [got] = back.board.keepouts.as_slice() else {
            panic!("{:?}", back.board.keepouts);
        };
        assert_eq!(
            [got.tracks, got.vias, got.pads, got.pours, got.parts],
            [want.tracks, want.vias, want.pads, want.pours, want.parts]
        );
        let names = |board: &Board, k: &Keepout| {
            k.layers
                .iter()
                .map(|&l| board.layers[l].name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&back.board, got), names(&source.board, want));
        assert_eq!(got.owner, want.owner);
        // The writer may move the whole board, so we compare with the outline's first corner.
        let corners = |board: &Board, k: &Keepout| {
            let start = |s: &Segment| match *s {
                Segment::Line { from, .. } => from,
                Segment::Arc { .. } => panic!("a line"),
            };
            let zero = board
                .outline
                .outer
                .segments
                .iter()
                .map(start)
                .fold((f64::MAX, f64::MAX), |a, p| (a.0.min(p.x), a.1.min(p.y)));
            k.contour
                .segments
                .iter()
                .map(start)
                .map(|p| (p.x - zero.0, p.y - zero.1))
                .collect::<Vec<_>>()
        };
        let (want, got) = (corners(&source.board, want), corners(&back.board, got));
        assert_eq!(got.len(), want.len());
        for w in &want {
            assert!(
                got.iter()
                    .any(|g| (g.0 - w.0).abs() <= 0.001 && (g.1 - w.1).abs() <= 0.001),
                "{w:?} is not in {got:?}"
            );
        }
    }
}

#[test]
fn a_keepout_that_crosses_itself_keeps_both_lobes() {
    let p = |x, y| Point { x, y };
    let corners = [p(2.0, 2.0), p(6.0, 6.0), p(6.0, 2.0), p(2.0, 6.0)];
    let mut eight = keepout([Some(true); 5], vec![0]);
    eight.holes = Vec::new();
    eight.contour = Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: corners[i],
                to: corners[(i + 1) % 4],
            })
            .collect(),
    };
    let doc = converted(eight);
    let own = &doc.boards["board"].keepouts["keepout-0"];
    assert_eq!(own.regions.len(), 2);
    let said = notes_at(&doc, "/boards/board/keepouts/keepout-0/regions/0");
    assert!(
        said.iter()
            .any(|n| n.message.contains("region.self_intersecting")),
        "{:?}",
        doc.notes
    );
}
