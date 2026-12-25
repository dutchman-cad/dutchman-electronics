//! Tracks, vias, layers, and their nets, against the boards the exports come from.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{Board, CopperItem, InputFormat, LayerKind, Point, ReadOutcome};
use gencad::Gencad;
use kicad_pcb::KiCad;

const TRACKS: &str = include_str!("boards/k10-one-track-arc-via.cad");

fn read(text: &str) -> ReadOutcome {
    Gencad.read(text.as_bytes()).unwrap()
}

/// A copper layer's place, counted from the top. The last one is "bottom", because a GenCAD
/// file leaves out the layers that nothing uses.
fn place(board: &Board, layer: usize) -> String {
    let stack = board_model::copper_stack(&board.layers);
    match board_model::copper_number(&board.layers, layer) {
        Some(n) if n == stack.len() => "bottom".into(),
        Some(n) => n.to_string(),
        None => "none".into(),
    }
}

/// Every track, arc, and via, rounded to 0.001 mm and sorted. A track has no direction.
fn drawn(board: &Board) -> Vec<(String, Vec<i64>)> {
    let r = |v: f64| (v * 1000.0).round() as i64;
    let mut all: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => {
                let mut ends = [(r(from.x), r(from.y)), (r(to.x), r(to.y))];
                ends.sort_unstable();
                Some((
                    format!("track {} {net:?}", place(board, *layer)),
                    vec![ends[0].0, ends[0].1, ends[1].0, ends[1].1, r(*width)],
                ))
            }
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                net,
            } => Some((
                format!("arc {} {net:?}", place(board, *layer)),
                vec![
                    r(center.x),
                    r(center.y),
                    r(*radius),
                    r(start_deg.rem_euclid(360.0)),
                    r(end_deg.rem_euclid(360.0)),
                    r(*width),
                ],
            )),
            CopperItem::Via {
                net,
                at,
                diameter,
                drill,
                layers,
                ..
            } => {
                let span = layers.map(|(a, b)| (place(board, a), place(board, b)));
                Some((
                    format!("via {span:?} {net:?}"),
                    vec![r(at.x), r(at.y), r(*diameter), r(*drill)],
                ))
            }
            _ => None,
        })
        .collect();
    all.sort();
    all
}

/// The two lists agree, with a last digit of 0.001 mm that rounding may move. The board also has
/// `drawings`: lines drawn on its copper, which the export leaves out.
fn agree(name: &str, cad: &str, board: &str, drawings: usize) -> usize {
    let ours = drawn(&read(cad).board);
    let theirs = drawn(&KiCad.read(board.as_bytes()).unwrap().board);
    assert_eq!(ours.len() + drawings, theirs.len(), "{name}");
    let mut left = theirs;
    for (what, sizes) in &ours {
        let at = left.iter().position(|(other, others)| {
            what == other && sizes.iter().zip(others).all(|(a, b)| (a - b).abs() <= 1)
        });
        let Some(at) = at else {
            panic!("{name}: {what} {sizes:?} is not one of {left:?}");
        };
        left.swap_remove(at);
    }
    ours.len()
}

macro_rules! pair {
    ($name:literal, $drawings:literal) => {
        agree(
            $name,
            include_str!(concat!("boards/", $name, ".cad")),
            include_str!(concat!(
                "../../kicad-pcb/tests/boards/",
                $name,
                ".kicad_pcb"
            )),
            $drawings,
        )
    };
}

#[test]
fn tracks_arcs_and_vias_are_those_of_the_boards() {
    assert_eq!(pair!("k10-one-track-arc-via", 0), 4);
    assert_eq!(pair!("k10-copper-nets", 1), 4);
    assert_eq!(pair!("k10-buried-via", 0), 4);
    // The four edges of its copper trapezoid are the drawings.
    assert_eq!(pair!("k10-all-features", 4), 11);
}

#[test]
fn the_copper_layers_come_from_what_uses_them() {
    let board = read(include_str!("boards/k10-buried-via.cad")).board;
    let names: Vec<_> = board_model::copper_stack(&board.layers)
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["TOP", "INNER1", "INNER-1", "INNER-3", "INNER-5", "BOTTOM"]
    );
    assert!(board.unplaced_copper.is_empty());
    // Nothing uses the inner layers of this board of four, so the file does not name them.
    let board = read(include_str!("boards/k10-four-layer.cad")).board;
    assert_eq!(board_model::copper_stack(&board.layers).len(), 2);
}

#[test]
fn listed_layers_have_the_counts_of_the_read() {
    let bytes = include_bytes!("boards/k10-buried-via.cad");
    assert!(Gencad.lists_layers());
    let listed = Gencad.layers(bytes).unwrap();
    let board = Gencad.read(bytes).unwrap().board;
    let vias: Vec<usize> = listed.iter().map(|l| l.counts.vias).collect();
    // Through, blind; and buried; and blind, buried; buried; buried and micro; micro.
    assert_eq!(vias, [2, 3, 3, 2, 3, 2, 0]);
    assert_eq!(listed[6].counts.lines, 4);
    for (listed, layer) in listed.iter().zip(&board.layers) {
        assert_eq!(listed.name, layer.name);
        assert_eq!(Some(listed.counts), layer.counts);
    }
    assert_eq!(board.layers[6].kind, LayerKind::Outline);
}

#[test]
fn inner_layers_of_another_program_have_no_known_order() {
    let text = include_str!("boards/k10-buried-via.cad").replacen("KiCad 10.0.9", "Other", 1);
    let out = read(&text);
    assert_eq!(out.board.unplaced_copper, [1, 2, 3, 4]);
    let notes: Vec<_> = out.notes.iter().map(|n| n.message.as_str()).collect();
    assert!(notes
        .iter()
        .any(|n| n.starts_with("4 inner copper layer(s) in an unknown order")));
    assert!(notes
        .iter()
        .any(|n| n.starts_with("3 via(s) whose padstack does not say where they end")));
}

#[test]
fn copper_that_cannot_be_drawn_is_counted() {
    let more = "$ROUTES\nTRACK none\nLAYER TOP\nLINE 1 1 2 2\nTRACK TRACK500000\nLAYER FOIL\n\
                LINE 1 1 2 2\nVIA none 1 1 ALL 0.1 via9\nSPARK 1\n";
    let out = read(&TRACKS.replacen("$ROUTES\n", more, 1));
    assert_eq!(drawn(&out.board), drawn(&read(TRACKS).board));
    let has = |text: &str| out.notes.iter().any(|n| n.message.starts_with(text));
    assert!(has("1 piece(s) of tracks omitted"));
    assert!(has("1 piece(s) of tracks on a layer we do not know"));
    assert!(has("1 via(s) with no hole"));
    assert!(has("1 SPARK record(s) in $ROUTES omitted"));
}

#[test]
fn origin_moves_tracks_and_vias() {
    let moved = read(&TRACKS.replacen("ORIGIN 0 0", "ORIGIN 1 -2", 1)).board;
    let at = |board: &Board| -> Point {
        board
            .copper
            .iter()
            .find_map(|c| match c {
                CopperItem::Via { at, .. } => Some(*at),
                _ => None,
            })
            .unwrap()
    };
    let (a, b) = (at(&read(TRACKS).board), at(&moved));
    assert!((a.x - b.x - 25.4).abs() < 1e-9 && (a.y - b.y + 50.8).abs() < 1e-9);
}

#[test]
fn a_via_ring_set_off_from_its_hole_is_said() {
    let round = "CIRCLE 0 0 0.015748031496062992";
    assert!(TRACKS.contains(round));
    let out = read(&TRACKS.replacen(round, "CIRCLE 0.01 0 0.015748031496062992", 1));
    assert_eq!(drawn(&out.board), drawn(&read(TRACKS).board));
    assert!(out.notes.iter().any(|n| n
        .message
        .starts_with("1 via(s) with a pad set off from the hole")));
}
