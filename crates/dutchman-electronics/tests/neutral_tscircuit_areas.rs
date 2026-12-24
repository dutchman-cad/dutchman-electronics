//! Pours, inner layers, and holes written as Circuit JSON and read back with the same position,
//! area, layer, and net, within 0.001 mm. The document and its numbers are in
//! `board-format/crates/dutchman-board-format-tscircuit/tests/support/areas_board.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "tscircuit")]
use board_model::{Board, Contour, CopperItem, InputFormat, Segment};
use dutchman_board_core::Budget;
use std::f64::consts::PI;

#[path = "../../../board-format/crates/dutchman-board-format-tscircuit/tests/support/areas_board.rs"]
mod areas_board;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn read_back(document: &dutchman_board_model::Document) -> Board {
    let written =
        dutchman_board_format_tscircuit::encode(document, &Budget::default(), false).unwrap();
    let read = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    // The reader names every element it cannot use.
    for kind in ["pcb_copper_pour", "pcb_hole", "pcb_via", "pcb_trace"] {
        assert!(
            !read.notes.iter().any(|n| n.message.contains(kind)),
            "{kind}: {:?}",
            read.notes
        );
    }
    read.board
}

fn board() -> Board {
    read_back(&areas_board::document(areas_board::value()))
}

/// The start of a segment, its end, and the exact area between its chord and its arc.
fn ends(s: &Segment) -> ((f64, f64), (f64, f64), f64) {
    match s {
        Segment::Line { from, to } => ((from.x, from.y), (to.x, to.y), 0.0),
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => {
            let sweep = s.sweep_deg().unwrap().to_radians();
            let at = |a: f64| (center.x + radius * a.cos(), center.y + radius * a.sin());
            let start = start_deg.to_radians();
            let beyond = radius * radius / 2.0 * (sweep - sweep.sin());
            (at(start), at(start + sweep), beyond)
        }
    }
}

/// The exact area of a contour. Its edges must meet within 0.001 mm.
fn area(contour: &Contour) -> f64 {
    let edges: Vec<_> = contour.segments.iter().map(ends).collect();
    for (a, b) in edges.iter().zip(edges.iter().cycle().skip(1)) {
        assert!(near(a.1 .0, b.0 .0) && near(a.1 .1, b.0 .1), "{contour:?}");
    }
    edges
        .iter()
        .map(|(a, b, beyond)| (a.0 * b.1 - b.0 * a.1) / 2.0 + beyond)
        .sum::<f64>()
        .abs()
}

fn points(contour: &Contour) -> Vec<(f64, f64)> {
    contour
        .segments
        .iter()
        .flat_map(|s| match s {
            Segment::Line { from, .. } => vec![(from.x, from.y)],
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => (0..360)
                .map(|i| {
                    let part = f64::from(i) / 360.0 * s.sweep_deg().unwrap();
                    let (sin, cos) = (start_deg + part).to_radians().sin_cos();
                    (center.x + radius * cos, center.y + radius * sin)
                })
                .collect(),
        })
        .collect()
}

/// The box round a contour: least x and y, then greatest x and y.
fn bounds(contour: &Contour) -> [f64; 4] {
    points(contour).into_iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)],
    )
}

fn same_box(contour: &Contour, expected: [f64; 4]) -> bool {
    bounds(contour)
        .iter()
        .zip(expected)
        .all(|(a, b)| near(*a, b))
}

#[test]
fn pours_keep_place_area_layer_and_net() {
    let board = board();
    let expected = [
        // Regions.
        (
            "top",
            Some("GND"),
            [-25.0, 0.0, -15.0, 6.0],
            44.0 + 3.0 * PI,
        ),
        ("inner1", Some("SIG"), [-11.0, 0.0, -5.0, 6.0], 9.0 * PI),
        ("inner4", Some("GND"), [-2.0, 3.0, 2.0, 5.0], 2.0 * PI),
        ("bottom", None, [6.0, 1.0, 10.0, 5.0], 3.0 * PI),
        // The zone's current fill: 60 - 4 on inner3 and 32 on the bottom.
        ("inner3", Some("GND"), [-25.0, -12.0, -15.0, -6.0], 56.0),
        ("bottom", Some("GND"), [-24.0, -11.0, -16.0, -7.0], 32.0),
    ];
    let pours: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region {
                layer,
                contour,
                holes,
                net,
            } => Some((
                board.layers[*layer].name.as_str(),
                net.as_deref(),
                contour,
                area(contour) - holes.iter().map(area).sum::<f64>(),
            )),
            _ => None,
        })
        .collect();
    // Neither the stale fill, nor the zone without one, nor the Bézier edge comes back.
    assert_eq!(pours.len(), expected.len());
    for (layer, net, place, copper) in expected {
        assert!(
            pours.iter().any(|(l, n, contour, a)| *l == layer
                && *n == net
                && same_box(contour, place)
                && near(*a, copper)),
            "{layer} {net:?} {place:?} {copper}: {pours:?}"
        );
    }
}

#[test]
fn holes_in_pours_keep_their_place() {
    let board = board();
    let holes: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { holes, .. } => Some(holes),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(holes.len(), 2);
    assert!(holes
        .iter()
        .any(|h| same_box(h, [-21.0, 2.0, -19.0, 4.0]) && near(area(h), PI)));
    assert!(holes
        .iter()
        .any(|h| same_box(h, [-21.0, -10.0, -19.0, -8.0]) && near(area(h), 4.0)));
}

#[test]
fn six_layers_keep_traces_vias_and_pads() {
    let board = board();
    let copper: Vec<&str> = board
        .layers
        .iter()
        .filter(|l| l.kind == board_model::LayerKind::Copper && l.position.is_some())
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(
        copper,
        ["top", "inner1", "inner2", "inner3", "inner4", "bottom"]
    );
    let name = |layer: usize| board.layers[layer].name.as_str();
    let count =
        |same: &dyn Fn(&CopperItem) -> bool| board.copper.iter().filter(|c| same(c)).count();
    assert_eq!(
        count(
            &|c| matches!(c, CopperItem::Track { layer, from, to, width, net }
            if name(*layer) == "inner2" && net.as_deref() == Some("SIG") && near(*width, 0.25)
                && near(from.x, -20.0) && near(to.x, 20.0)
                && near(from.y, -18.0) && near(to.y, -18.0))
        ),
        1
    );
    assert_eq!(
        count(
            &|c| matches!(c, CopperItem::Via { at, diameter, drill, net, layers: None, .. }
            if near(at.x, 0.0) && near(at.y, 18.0) && near(*diameter, 0.8) && near(*drill, 0.4)
                && net.as_deref() == Some("GND"))
        ),
        1
    );
    assert_eq!(
        count(
            &|c| matches!(c, CopperItem::Pad { at, size_x, net, hole: Some(_), .. }
            if near(at.x, -24.0) && near(at.y, 16.0) && near(*size_x, 2.0)
                && net.as_deref() == Some("GND"))
        ),
        1
    );
    assert_eq!(
        count(
            &|c| matches!(c, CopperItem::Pad { layer, at, size_x, size_y, net, hole: None, .. }
            if name(*layer) == "inner1" && near(at.x, -22.0) && near(at.y, 16.0)
                && near(*size_x, 1.0) && near(*size_y, 0.5) && net.as_deref() == Some("SIG"))
        ),
        1
    );
}

#[test]
fn four_layers_name_two_inner_layers() {
    let mut value = areas_board::value();
    let board = &mut value["boards"]["b"];
    for id in ["x", "w"] {
        board["layers"].as_object_mut().unwrap().remove(id);
        board["vias"]["v"]["padstack"]["layers"]
            .as_object_mut()
            .unwrap()
            .remove(id);
        board["footprints"]["fp"]["pads"]["all"]["padstack"]["layers"]
            .as_object_mut()
            .unwrap()
            .remove(id);
    }
    board["stackup"]["strata"]
        .as_array_mut()
        .unwrap()
        .retain(|s| s["layer"] != "x" && s["layer"] != "w");
    board["copper_regions"]["half"]["layer"] = "y".into();
    board["zones"].as_object_mut().unwrap().remove("filled");
    let read = read_back(&areas_board::document(value));
    let mut layers: Vec<&str> = read
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { layer, .. } => Some(read.layers[*layer].name.as_str()),
            _ => None,
        })
        .collect();
    layers.sort_unstable();
    assert_eq!(layers, ["bottom", "inner1", "inner2", "top"]);
}

#[test]
fn unplated_holes_keep_place_shape_and_turn() {
    let board = board();
    let slot = 2.0 + PI / 4.0;
    let expected = [
        ((24.0, 16.0), PI),
        ((24.0, 10.0), slot),
        ((24.0, 4.0), slot),
        ((24.0, -2.0), 2.25),
        ((24.0, -8.0), 2.0),
        ((24.0, -13.0), PI * 0.5625),
        // The bare slot of the component's footprint.
        ((-20.0, 16.0), slot),
    ];
    let holes = &board.outline.cutouts;
    assert_eq!(holes.len(), expected.len());
    let at = |place: (f64, f64)| {
        holes
            .iter()
            .find(|h| {
                let b = bounds(h);
                near((b[0] + b[2]) / 2.0, place.0) && near((b[1] + b[3]) / 2.0, place.1)
            })
            .unwrap_or_else(|| panic!("no hole at {place:?}"))
    };
    for (place, size) in expected {
        assert!(near(area(at(place)), size), "{place:?}");
    }
    assert!(same_box(at((24.0, 10.0)), [22.5, 9.5, 25.5, 10.5]));
    assert!(same_box(at((24.0, -8.0)), [23.0, -8.5, 25.0, -7.5]));
    // The tip of a 3 mm slot turned 30 degrees.
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    for (x, y) in [(24.0, 4.0), (-20.0, 16.0)] {
        assert!(points(at((x, y)))
            .iter()
            .any(|p| near(p.0, x + 1.5 * cos) && near(p.1, y + 1.5 * sin)));
    }
}
