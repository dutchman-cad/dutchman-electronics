//! The settings of zones and pads, with the numbers of `k10-zone-settings.README.txt`, and what
//! becomes of a zone whose settings we cannot use.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{
    Board, CopperItem, InputFormat, PadConnection, PadZone, Point, Pour, PourIslands, PourSettings,
    PourThermal, ReadOutcome, Segment,
};
use kicad_pcb::KiCad;

const TEXT: &str = include_str!("boards/k10-zone-settings.kicad_pcb");

fn read(text: &str) -> ReadOutcome {
    KiCad.read(text.as_bytes()).unwrap()
}

fn pour<'a>(board: &'a Board, name: &str) -> (&'a Pour, &'a PourSettings) {
    board
        .pours
        .iter()
        .enumerate()
        .map(|(i, p)| (p, &board.zone_settings.pours[&i]))
        .find(|(_, s)| s.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no zone {name}"))
}

fn layers(board: &Board, pour: &Pour) -> Vec<String> {
    pour.layers
        .iter()
        .map(|&l| board.layers[l].name.clone())
        .collect()
}

/// The first and the last corner of an outline of four lines, as page numbers of the model.
fn rectangle(segments: &[Segment]) -> Vec<Point> {
    segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("{other:?}"),
        })
        .collect()
}

fn near(got: Point, x: f64, y: f64) -> bool {
    (got.x - (100.0 + x)).abs() < 0.001 && (got.y + 100.0 + y).abs() < 0.001
}

#[test]
fn every_zone_keeps_its_settings() {
    let board = read(TEXT).board;
    assert_eq!(board.pours.len(), 6, "all but the through-hole zone");

    let (p, s) = pour(&board, "plane");
    assert_eq!(layers(&board, p), ["F.Cu"]);
    assert_eq!(p.net.as_deref(), Some("GND"));
    assert_eq!((p.priority, s.locked), (Some(3), true));
    assert_eq!((p.clearance, p.min_width), (Some(0.3), Some(0.2)));
    assert_eq!(p.thermal, Some(PourThermal::Solid));
    assert_eq!((s.thermal_gap, s.spoke_width), (Some(0.4), Some(0.35)));
    assert_eq!(p.islands, Some(PourIslands::RemoveSmaller(5.0)));
    assert_eq!(s.own["kicad.smoothing"], "fillet");
    assert_eq!(s.own["kicad.radius"], "1");
    assert_eq!(s.own["kicad.hatch_display"], "edge 0.5");
    let corners = rectangle(&p.outline.segments);
    assert!(near(corners[0], 5.0, 5.0) && near(corners[2], 25.0, 35.0));
    assert!(!p.copper.is_empty());
    for &i in &p.copper {
        assert!(matches!(&board.copper[i], CopperItem::Region { net, .. } if *net == p.net));
    }

    let (p, s) = pour(&board, "open");
    assert_eq!(layers(&board, p), ["B.Cu"]);
    assert_eq!(p.thermal, Some(PourThermal::Isolated));
    assert_eq!(p.islands, Some(PourIslands::Keep));
    assert_eq!(s.own["kicad.smoothing"], "chamfer");
    assert_eq!(s.own["kicad.radius"], "0.5");

    let (p, s) = pour(&board, "holed");
    assert_eq!(
        p.thermal,
        Some(PourThermal::Spokes {
            gap: 0.5,
            spoke_width: 0.5
        })
    );
    assert_eq!(s.holes.len(), 1);
    let hole = rectangle(&s.holes[0].segments);
    assert!(near(hole[0], 40.0, 25.0) && near(hole[2], 45.0, 30.0));

    let (p, _) = pour(&board, "unfilled");
    assert!(p.copper.is_empty());

    let (p, _) = pour(&board, "both");
    assert_eq!(layers(&board, p), ["F.Cu", "B.Cu"]);

    let (i, teardrop) = board
        .zone_settings
        .pours
        .iter()
        .find(|(_, s)| s.own.contains_key("kicad.teardrop"))
        .unwrap();
    assert_eq!(teardrop.own["kicad.teardrop"], "padvia");
    assert_eq!(board.pours[*i].priority, Some(30_000));
}

#[test]
fn what_is_left_as_copper_or_unfilled_is_said() {
    let out = read(TEXT);
    let says = |words: &str| {
        out.board
            .pour_notes
            .iter()
            .any(|n| n.message.starts_with('1') && n.message.contains(words))
    };
    assert!(
        says("relieve only pads with a hole"),
        "{:?}",
        out.board.pour_notes
    );
    assert!(says("saved without a fill"), "{:?}", out.board.pour_notes);
}

/// The zone settings of the pad `number` of the part `part`.
fn pad(board: &Board, part: &str, number: &str) -> PadZone {
    let i = board
        .copper
        .iter()
        .position(|item| match item {
            CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                owner.as_deref() == Some(part) && item.pad_number() == Some(number)
            }
            _ => false,
        })
        .unwrap();
    board
        .zone_settings
        .pads
        .get(&i)
        .copied()
        .unwrap_or_default()
}

#[test]
fn pads_keep_their_own_settings_and_their_footprints() {
    let board = read(TEXT).board;
    for (number, connection) in [
        ("1", PadConnection::Relief),
        ("2", PadConnection::Solid),
        ("3", PadConnection::Isolated),
        ("4", PadConnection::ReliefThroughHoles),
    ] {
        assert_eq!(pad(&board, "U1", number).connection, Some(connection));
    }
    assert_eq!(
        pad(&board, "U1", "5"),
        PadZone {
            clearance: Some(0.6),
            connection: None,
            thermal_gap: Some(0.3),
            spoke_width: Some(0.45),
            spoke_angle: Some(30.0),
        }
    );
    assert_eq!(pad(&board, "U1", "6"), PadZone::default());
    // U2 states 0.4 and thermal relief for its pads; pad 2 states its own.
    let one = pad(&board, "U2", "1");
    assert_eq!(
        (one.clearance, one.connection),
        (Some(0.4), Some(PadConnection::Relief))
    );
    let two = pad(&board, "U2", "2");
    assert_eq!(
        (two.clearance, two.connection),
        (Some(0.5), Some(PadConnection::Isolated))
    );
}

/// The board with `from` replaced once, which must leave `plane` as fixed copper with a note.
fn left_as_copper(from: &str, to: &str) {
    let (before, plane) = TEXT.split_at(TEXT.find("(name \"plane\")").unwrap());
    assert!(plane.contains(from), "{from}");
    let out = read(&format!("{before}{}", plane.replacen(from, to, 1)));
    let kept = out
        .board
        .zone_settings
        .pours
        .values()
        .any(|s| s.name.as_deref() == Some("plane"));
    assert!(!kept, "{to}");
    assert_eq!(out.board.pours.len(), 5, "{to}");
    assert_eq!(
        out.board.copper.len(),
        read(TEXT).board.copper.len(),
        "{to}"
    );
}

#[test]
fn a_zone_with_a_value_or_a_token_we_cannot_use_stays_copper() {
    left_as_copper("(priority 3)", "(priority 99999999999)");
    left_as_copper("(priority 3)", "(priority -1)");
    left_as_copper("(priority 3)", "(priority 1.5)");
    left_as_copper("(min_thickness 0.2)", "(min_thickness nan)");
    left_as_copper("(radius 1)", "(radius inf)");
    left_as_copper("(island_area_min 5)", "(island_area_min -5)");
    left_as_copper("(priority 3)", "(priority 3) (future_setting yes)");
}

#[test]
fn many_outlines_that_are_no_holes_stay_copper() {
    // Twenty thousand polygons beside one another: more than we take as holes.
    let more = "(polygon (pts (xy 0 0) (xy 1 0) (xy 1 1)))".repeat(20_000);
    left_as_copper("(priority 3)", &format!("(priority 3) {more}"));
}
