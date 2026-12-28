//! Pads whose copper is not centered on their hole: `offset-pads` (#574) against Altium's own
//! Gerber X2 of both copper layers and its plated holes (tests/gerber/README.txt).
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use altium_pcbdoc::Altium;
use board_model::{Board, Contour, CopperItem, InputFormat, Point, Segment};
use std::path::{Path, PathBuf};

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// The places where a Gerber file flashes an aperture. Altium writes these files in millimeters
/// with five decimals, and a coordinate that stays is left out.
fn flashes(name: &str) -> Vec<Point> {
    let text = std::fs::read_to_string(tests().join("gerber").join(name)).unwrap();
    assert!(text.contains("%FSLAX45Y45*%") && text.contains("%MOMM*%"));
    let mut at = Point { x: 0.0, y: 0.0 };
    let mut found = Vec::new();
    for line in text.lines().filter(|l| l.starts_with(['X', 'Y', 'D'])) {
        let line = line.trim_end_matches('*');
        let (place, code) = line.split_once('D').unwrap_or((line, ""));
        let (x, y) = place.split_once('Y').unwrap_or((place, ""));
        if let Some(x) = x.strip_prefix('X') {
            at.x = x.parse::<f64>().unwrap() / 1e5;
        }
        if !y.is_empty() {
            at.y = y.parse::<f64>().unwrap() / 1e5;
        }
        if code == "03" {
            found.push(at);
        }
    }
    found
}

/// The center of a rectangle.
fn center(contour: &Contour) -> Point {
    let corners: Vec<Point> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            Segment::Arc { .. } => panic!("a rectangle has no arc"),
        })
        .collect();
    assert_eq!(corners.len(), 4);
    Point {
        x: corners.iter().map(|p| p.x).sum::<f64>() / 4.0,
        y: corners.iter().map(|p| p.y).sum::<f64>() / 4.0,
    }
}

/// A pad's name, the name of its layer (a pad with a hole has copper on both), the center of its
/// copper, and its hole's place.
type Pad = (String, String, Point, Option<Point>);

fn pads(board: &Board) -> Vec<Pad> {
    let named = |number: &Option<String>, layer: usize| {
        (number.clone().unwrap(), board.layers[layer].name.clone())
    };
    board
        .copper
        .iter()
        .map(|item| match item {
            CopperItem::Pad {
                number,
                layer,
                at,
                hole: None,
                ..
            } => {
                let (name, layer) = named(number, *layer);
                (name, layer, *at, None)
            }
            CopperItem::PolygonPad {
                number,
                layer,
                at,
                shapes,
                hole: Some(_),
                bottom: None,
                ..
            } => {
                let (name, layer) = named(number, *layer);
                (name, layer, center(&shapes[0]), Some(*at))
            }
            _ => panic!("{item:?}"),
        })
        .collect()
}

fn same_places(mut read: Vec<Point>, name: &str) {
    let mut drawn = flashes(name);
    assert_eq!(read.len(), drawn.len(), "{name}");
    let order = |a: &Point, b: &Point| (a.x.total_cmp(&b.x)).then(a.y.total_cmp(&b.y));
    read.sort_by(order);
    drawn.sort_by(order);
    for (r, d) in read.iter().zip(&drawn) {
        assert!(
            (r.x - d.x).abs() < 0.0001 && (r.y - d.y).abs() < 0.0001,
            "{name}: {r:?} is not {d:?}"
        );
    }
}

#[test]
fn the_copper_and_the_holes_lie_where_altium_draws_them() {
    let bytes = std::fs::read(tests().join("boards/offset-pads.PcbDoc")).unwrap();
    let out = Altium.read(&bytes).unwrap();
    let pads = pads(&out.board);
    let mut names: Vec<_> = pads.iter().map(|p| p.0.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["A", "B", "C", "D", "E", "F", "G"]);
    for (name, side) in [("F", "Top Layer"), ("G", "Bottom Layer")] {
        let pad = pads.iter().find(|p| p.0 == name).unwrap();
        assert_eq!(pad.1, side, "{name}");
    }
    for (side, file) in [
        ("Top Layer", "offset-pads_Copper_Signal_Top.gbr"),
        ("Bottom Layer", "offset-pads_Copper_Signal_Bot.gbr"),
    ] {
        let on_side = pads.iter().filter(|p| p.3.is_some() || p.1 == side);
        same_places(on_side.map(|p| p.2).collect(), file);
    }
    same_places(
        pads.iter().filter_map(|p| p.3).collect(),
        "offset-pads_PTH_Drill.gbr",
    );
    let said = |text: &str| out.notes.iter().any(|n| n.message.starts_with(text));
    assert!(said(
        "5 pad(s) have copper that is not centered on their hole"
    ));
    assert!(said(
        "2 pad(s) without a hole have copper that is not centered"
    ));
    assert!(!out.notes.iter().any(|n| n.message.contains("for certain")));
}
