//! Our CC0 Fusion boards written as Circuit JSON and read back: every pad, track, via, hole,
//! and net, in both directions, within 0.001 mm. The fixed numbers are those of each board's
//! README.txt (`crates/eagle-brd/tests/boards/fusion`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "eagle", feature = "tscircuit"))]
use board_model::{
    Board, Contour, CopperItem, Hole, InputFormat, LayerKind, PadShape, Point, Segment, Side,
};
use dutchman_board_core::Budget;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One board as read from Eagle, as read back from Circuit JSON, and the file itself.
struct Trip {
    source: Board,
    back: Board,
    json: Vec<serde_json::Value>,
}

fn trip(name: &str) -> Trip {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eagle-brd/tests/boards/fusion")
        .join(name)
        .join(format!("{name}.brd"));
    let read = eagle_brd::Eagle
        .read(&std::fs::read(path).unwrap())
        .unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let written =
        dutchman_board_format_tscircuit::encode(&document, &Budget::default(), false).unwrap();
    Trip {
        back: tscircuit_json::CircuitJson
            .read(&written.bytes)
            .unwrap()
            .board,
        json: serde_json::from_slice(&written.bytes).unwrap(),
        source: read.board,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn close(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// The name Circuit JSON gives each copper layer of the stack, by the layer's index. The layer
/// that stands for all copper has no place in the stack, and gets `*`.
fn layer_names(board: &Board) -> BTreeMap<usize, String> {
    let mut stack: Vec<(f64, usize)> = board
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == LayerKind::Copper)
        .filter_map(|(i, l)| Some((l.position?.depth, i)))
        .collect();
    stack.sort_by(|a, b| a.0.total_cmp(&b.0));
    let last = stack.len().saturating_sub(1);
    let mut names: BTreeMap<usize, String> = stack
        .iter()
        .enumerate()
        .map(|(place, (_, i))| {
            let name = match place {
                0 => "top".to_string(),
                p if p == last => "bottom".to_string(),
                p => format!("inner{p}"),
            };
            (*i, name)
        })
        .collect();
    for (i, l) in board.layers.iter().enumerate() {
        if l.kind == LayerKind::Copper && l.position.is_none() && l.side.is_none() {
            names.insert(i, "*".to_string());
        }
    }
    names
}

/// The copper of a pad as points and a corner radius. A circle is its center and radius.
struct Pad {
    layer: String,
    at: Point,
    corners: Vec<Point>,
    radius: f64,
    hole: Option<f64>,
    number: Option<String>,
    net: Option<String>,
    owner: Option<String>,
    tented: [Option<bool>; 2],
}

fn pads(board: &Board) -> Vec<Pad> {
    let names = layer_names(board);
    let mut found = Vec::new();
    for item in &board.copper {
        match item {
            CopperItem::Pad {
                plated,
                hole,
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                number,
                net,
                owner,
                tented,
                ..
            } => {
                // An unplated hole is compared with the holes.
                if hole.is_some() && !plated {
                    continue;
                }
                let short = size_x.min(*size_y);
                let radius = match shape {
                    PadShape::Round | PadShape::Oval => short / 2.0,
                    PadShape::Rectangle => 0.0,
                    PadShape::RoundedRectangle { radius_ratio } => radius_ratio * short,
                };
                let circle = near(*size_x, *size_y) && near(radius, short / 2.0);
                let (sin, cos) = rotation_deg.to_radians().sin_cos();
                let corners = if circle {
                    vec![*at]
                } else {
                    [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
                        .iter()
                        .map(|(u, v)| {
                            let (x, y) = (u * size_x / 2.0, v * size_y / 2.0);
                            Point {
                                x: at.x + x * cos - y * sin,
                                y: at.y + x * sin + y * cos,
                            }
                        })
                        .collect()
                };
                found.push(Pad {
                    layer: names[layer].clone(),
                    at: *at,
                    corners,
                    radius,
                    hole: round(*hole),
                    number: number.clone(),
                    net: net.clone(),
                    owner: owner.clone(),
                    tented: *tented,
                });
            }
            CopperItem::PolygonPad {
                layer,
                at,
                shapes,
                hole,
                number,
                net,
                owner,
                tented,
                ..
            } => found.push(Pad {
                layer: names[layer].clone(),
                at: *at,
                corners: shapes.iter().flat_map(starts).collect(),
                radius: 0.0,
                hole: round(*hole),
                number: number.clone(),
                net: net.clone(),
                owner: owner.clone(),
                tented: *tented,
            }),
            _ => {}
        }
    }
    found
}

/// The pad number and the layer of each inner ring of a component's drilled pads. Every ring
/// must be one full circle of this radius about its pad.
fn inner_rings(board: &Board, component: &str, wanted: f64) -> Vec<(String, String)> {
    let names = layer_names(board);
    let mut rings = Vec::new();
    for item in &board.copper {
        let CopperItem::Pad {
            at,
            inner,
            owner,
            number,
            hole: Some(_),
            ..
        } = item
        else {
            continue;
        };
        if owner.as_deref() != Some(component) {
            continue;
        }
        for (layer, contours) in inner {
            assert!(
                matches!(contours.as_slice(), [Contour { segments }] if matches!(
                    segments.as_slice(),
                    [Segment::Arc { center, radius, start_deg, end_deg, .. }]
                        if close(*center, *at)
                            && near(*radius, wanted)
                            && near((end_deg - start_deg).abs(), 360.0)
                )),
                "{contours:?}"
            );
            rings.push((number.clone().unwrap_or_default(), names[layer].clone()));
        }
    }
    rings.sort();
    rings
}

fn round(hole: Option<Hole>) -> Option<f64> {
    match hole {
        Some(Hole::Round { diameter }) => Some(diameter),
        Some(other) => panic!("{other:?}"),
        None => None,
    }
}

/// Where each segment of a contour starts.
fn starts(contour: &Contour) -> Vec<Point> {
    contour
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, .. } => from,
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => on_circle(center, radius, start_deg),
        })
        .collect()
}

fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

fn same_points(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len()
        && a.iter().all(|p| b.iter().any(|q| close(*p, *q)))
        && b.iter().all(|q| a.iter().any(|p| close(*p, *q)))
}

/// Pairs every item of one list with its own item of the other, with none left on either side.
fn paired<T>(what: &str, source: &[T], back: &[T], same: impl Fn(&T, &T) -> bool) {
    assert_eq!(source.len(), back.len(), "{what}: count");
    let mut used = BTreeSet::new();
    for (i, item) in source.iter().enumerate() {
        let found = (0..back.len()).find(|j| !used.contains(j) && same(item, &back[*j]));
        let Some(j) = found else {
            panic!("{what}: nothing read back for source item {i}");
        };
        used.insert(j);
    }
}

/// The source's pads are compared by their outer copper. A pad whose inner ring is larger than
/// that comes back with a surface pad on each inner layer; those are compared apart.
fn compare_pads(trip: &Trip) {
    let outer: Vec<Pad> = pads(&trip.back)
        .into_iter()
        .filter(|p| !p.layer.starts_with("inner"))
        .collect();
    paired("pads", &pads(&trip.source), &outer, |a, b| {
        a.layer == b.layer
            && close(a.at, b.at)
            && same_points(&a.corners, &b.corners)
            && near(a.radius, b.radius)
            && a.hole.is_some() == b.hole.is_some()
            && a.hole.zip(b.hole).is_none_or(|(x, y)| near(x, y))
            && a.number == b.number
            && a.net == b.net
            && a.owner == b.owner
            // Circuit JSON says nothing of tenting for a plated hole, and the writer notes it.
            && (a.hole.is_some() || a.tented == b.tented)
    });
}

/// A source track: a line, or an arc counterclockwise from `start` for `sweep` degrees.
struct Carrier {
    layer: String,
    width: f64,
    net: Option<String>,
    path: Path2,
}

enum Path2 {
    Line(Point, Point),
    Arc(Point, f64, f64, f64),
}

impl Path2 {
    fn holds(&self, p: Point) -> bool {
        match *self {
            Path2::Line(a, b) => {
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy);
                let t = t.clamp(0.0, 1.0);
                close(p, at(a.x + t * dx, a.y + t * dy))
            }
            Path2::Arc(center, radius, start, sweep) => {
                let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
                let along = (angle - start).rem_euclid(360.0);
                near((p.x - center.x).hypot(p.y - center.y), radius)
                    && (along <= sweep + 0.01 || close(p, on_circle(center, radius, start)))
            }
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Path2::Line(a, b) => (a.x - b.x).hypot(a.y - b.y),
            Path2::Arc(_, radius, _, sweep) => radius * sweep.to_radians(),
        }
    }
}

fn tracks(board: &Board) -> Vec<Carrier> {
    let names = layer_names(board);
    board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => Some(Carrier {
                layer: names[layer].clone(),
                width: *width,
                net: net.clone(),
                path: Path2::Line(*from, *to),
            }),
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                net,
            } => Some(Carrier {
                layer: names[layer].clone(),
                width: *width,
                net: net.clone(),
                path: Path2::Arc(
                    *center,
                    *radius,
                    *start_deg,
                    (end_deg - start_deg).rem_euclid(360.0),
                ),
            }),
            _ => None,
        })
        .collect()
}

/// Every chord read back lies on one source track, and the chords of each source track are as
/// long as it is.
fn compare_tracks(trip: &Trip) {
    let source = tracks(&trip.source);
    let mut covered = vec![0.0; source.len()];
    for chord in tracks(&trip.back) {
        let Path2::Line(a, b) = chord.path else {
            panic!("an arc was read back");
        };
        let middle = at((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let found = source.iter().position(|s| {
            s.layer == chord.layer
                && near(s.width, chord.width)
                && s.net == chord.net
                && [a, middle, b].iter().all(|p| s.path.holds(*p))
        });
        let i = found.expect("a track read back that the source does not have");
        covered[i] += chord.path.length();
    }
    for (s, length) in source.iter().zip(covered) {
        assert!(
            near(s.path.length(), length),
            "{} {length}",
            s.path.length()
        );
    }
}

type Via = (
    Point,
    f64,
    f64,
    Option<String>,
    String,
    String,
    [Option<bool>; 2],
);

fn vias(board: &Board) -> Vec<Via> {
    let names = layer_names(board);
    let ends = |span: &Option<(usize, usize)>| match span {
        Some((first, last)) => (names[first].clone(), names[last].clone()),
        None => ("top".to_string(), "bottom".to_string()),
    };
    board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via {
                at,
                diameter,
                drill,
                net,
                layers,
                tented,
                ..
            } => {
                let (first, last) = ends(layers);
                Some((*at, *diameter, *drill, net.clone(), first, last, *tented))
            }
            _ => None,
        })
        .collect()
}

fn compare_vias(trip: &Trip) {
    paired("vias", &vias(&trip.source), &vias(&trip.back), |a, b| {
        close(a.0, b.0)
            && near(a.1, b.1)
            && near(a.2, b.2)
            && (&a.3, &a.4, &a.5) == (&b.3, &b.4, &b.5)
            && a.6 == b.6
    });
}

/// The center and diameter of a contour that is one circle.
fn circle(contour: &Contour) -> Option<(Point, f64)> {
    let mut found = None;
    for s in &contour.segments {
        let Segment::Arc { center, radius, .. } = *s else {
            return None;
        };
        if found.is_some_and(|(c, d)| !close(c, center) || !near(d, 2.0 * radius)) {
            return None;
        }
        found = Some((center, 2.0 * radius));
    }
    found
}

/// Circular cutouts and unplated holes. Circuit JSON's reader takes a hole as a cutout.
fn holes(board: &Board) -> Vec<(Point, f64)> {
    let cutouts = board.outline.cutouts.iter().map(|c| circle(c).unwrap());
    let drilled = board.copper.iter().filter_map(|item| match item {
        CopperItem::Pad {
            at,
            hole: Some(Hole::Round { diameter }),
            plated: false,
            ..
        } => Some((*at, *diameter)),
        _ => None,
    });
    cutouts.chain(drilled).collect()
}

fn compare_holes(trip: &Trip) {
    paired("holes", &holes(&trip.source), &holes(&trip.back), |a, b| {
        close(a.0, b.0) && near(a.1, b.1)
    });
}

fn nets(board: &Board) -> BTreeSet<String> {
    board
        .copper
        .iter()
        .filter_map(|item| item.net().map(str::to_string))
        .collect()
}

/// The box around the filled copper of each layer and net.
fn areas(board: &Board) -> BTreeMap<(String, Option<String>), [f64; 4]> {
    let names = layer_names(board);
    let mut found = BTreeMap::new();
    for item in &board.copper {
        let CopperItem::Region {
            layer,
            contour,
            net,
            ..
        } = item
        else {
            continue;
        };
        let bounds = found.entry((names[layer].clone(), net.clone())).or_insert([
            f64::MAX,
            f64::MAX,
            f64::MIN,
            f64::MIN,
        ]);
        for segment in &contour.segments {
            let points: Vec<Point> = match *segment {
                Segment::Line { from, to } => vec![from, to],
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let sweep = segment.sweep_deg().unwrap();
                    (0..=360)
                        .map(|i| {
                            on_circle(center, radius, start_deg + sweep * f64::from(i) / 360.0)
                        })
                        .collect()
                }
            };
            for p in points {
                *bounds = [
                    bounds[0].min(p.x),
                    bounds[1].min(p.y),
                    bounds[2].max(p.x),
                    bounds[3].max(p.y),
                ];
            }
        }
    }
    found
}

fn compare_areas(trip: &Trip) {
    let (source, back) = (areas(&trip.source), areas(&trip.back));
    assert_eq!(
        source.keys().collect::<Vec<_>>(),
        back.keys().collect::<Vec<_>>()
    );
    for (key, bounds) in &source {
        for (a, b) in bounds.iter().zip(back[key]) {
            assert!(near(*a, b), "{key:?}: {bounds:?} {:?}", back[key]);
        }
    }
}

type Part = (String, Point, f64, Side, String, String);

fn parts(board: &Board) -> Vec<Part> {
    board
        .components
        .iter()
        .map(|c| {
            (
                c.designator.clone(),
                c.at,
                c.rotation_deg,
                c.side,
                c.comment.clone(),
                c.footprint.clone(),
            )
        })
        .collect()
}

fn compare_parts(trip: &Trip) {
    paired("parts", &parts(&trip.source), &parts(&trip.back), |a, b| {
        let turn = (a.2 - b.2).rem_euclid(360.0);
        a.0 == b.0
            && close(a.1, b.1)
            && near(turn.min(360.0 - turn), 0.0)
            && (a.3, &a.4, &a.5) == (b.3, &b.4, &b.5)
    });
}

/// Every silkscreen text with letters is a text of the file, at its anchor and on its side.
fn compare_texts(trip: &Trip) {
    let source: Vec<(String, Point, &str)> = trip
        .source
        .texts
        .iter()
        .filter(|t| !t.content.trim().is_empty())
        .filter_map(|t| {
            let layer = &trip.source.layers[t.layer];
            let side = if layer.side? == Side::Top {
                "top"
            } else {
                "bottom"
            };
            (layer.kind == LayerKind::Silkscreen).then(|| (t.content.clone(), t.at, side))
        })
        .collect();
    let written: Vec<(String, Point, &str)> = trip
        .json
        .iter()
        .filter(|e| e["type"] == "pcb_silkscreen_text")
        .map(|e| {
            let p = &e["anchor_position"];
            (
                e["text"].as_str().unwrap().to_string(),
                at(p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()),
                e["layer"].as_str().unwrap(),
            )
        })
        .collect();
    paired("texts", &source, &written, |a, b| {
        a.0 == b.0 && close(a.1, b.1) && a.2 == b.2
    });
}

fn compare(name: &str) -> Trip {
    let trip = trip(name);
    compare_pads(&trip);
    compare_tracks(&trip);
    compare_vias(&trip);
    compare_holes(&trip);
    compare_areas(&trip);
    compare_parts(&trip);
    compare_texts(&trip);
    assert_eq!(nets(&trip.source), nets(&trip.back), "{name}");
    trip
}

fn names<const N: usize>(names: [&str; N]) -> BTreeSet<String> {
    names.map(str::to_string).into()
}

/// The 3 mm circular cut-out that every board has.
fn has_cutout(board: &Board) -> bool {
    holes(board)
        .iter()
        .any(|(c, d)| close(*c, at(44.0, 8.0)) && near(*d, 3.0))
}

/// The track length on a layer, as read back.
fn length_on(board: &Board, layer: &str) -> f64 {
    tracks(board)
        .iter()
        .filter(|t| t.layer == layer)
        .map(|t| t.path.length())
        .sum()
}

/// The numbers the boards with tracks share: lengths per layer, widths, and the through via.
fn shared_numbers(board: &Board) {
    assert!(has_cutout(board));
    assert!(near(length_on(board, "top"), 18.283185));
    assert!(near(length_on(board, "bottom"), 12.0));
    assert!(tracks(board).iter().any(|t| near(t.width, 0.4)));
    assert!(tracks(board)
        .iter()
        .all(|t| near(t.width, 0.25) || near(t.width, 0.4)));
    assert!(vias(board).iter().any(|v| close(v.0, at(24.0, 12.0))
        && near(v.1, 0.6)
        && near(v.2, 0.3)
        && v.3.as_deref() == Some("SIG")
        && (v.4.as_str(), v.5.as_str()) == ("top", "bottom")));
}

/// The one unplated 2 mm hole and the two plated drills. The boards' READMEs give 0.9 mm for the
/// drills, but the scripts made the parts 40 times too small, and the files say 0.022859375 mm.
fn drilled(board: &Board) {
    assert_eq!(
        holes(board).iter().filter(|(_, d)| near(*d, 2.0)).count(),
        1
    );
    let plated: Vec<f64> = pads(board).iter().filter_map(|p| p.hole).collect();
    assert_eq!(plated.len(), 2);
    assert!(plated.iter().all(|d| near(*d, 0.022859375)));
}

/// The six resistors and headers of boards f05 to f09.
fn placed(board: &Board) {
    // A bottom part's turn in the model is 180 degrees less the README's.
    for (name, x, y, turn, side, value) in [
        ("R1", 20.0, 20.0, 0.0, Side::Top, "10k"),
        ("J1", 8.0, 22.0, 0.0, Side::Top, "HDR2"),
        ("R2", 30.0, 6.0, 90.0, Side::Top, "1k"),
        ("R3", 36.0, 6.0, 270.0, Side::Top, "2k2"),
        ("R4", 12.0, 16.0, 90.0, Side::Bottom, "4k7"),
        ("R5", 16.0, 16.0, 270.0, Side::Bottom, "100k"),
    ] {
        assert!(
            board.components.iter().any(|c| c.designator == name
                && close(c.at, at(x, y))
                && near(c.rotation_deg.rem_euclid(360.0), turn)
                && c.side == side
                && c.comment == value),
            "{name}: {:?}",
            board.components
        );
    }
}

#[test]
fn tracks_arc_and_via() {
    let trip = compare("f02-track-via");
    shared_numbers(&trip.back);
    assert_eq!(nets(&trip.back), names(["SIG"]));
    assert_eq!(vias(&trip.back).len(), 1);
}

#[test]
fn through_hole_pads_and_holes() {
    let trip = compare("f04-tht");
    shared_numbers(&trip.back);
    drilled(&trip.back);
    assert_eq!(trip.back.components.len(), 2);
}

#[test]
fn turned_parts_on_both_sides() {
    let trip = compare("f05-bottom-rotated");
    shared_numbers(&trip.back);
    drilled(&trip.back);
    placed(&trip.back);
}

#[test]
fn a_polygon_pour() {
    let trip = compare("f06-polygon");
    shared_numbers(&trip.back);
    drilled(&trip.back);
    placed(&trip.back);
    let areas = areas(&trip.back);
    let bounds = areas[&("top".to_string(), Some("GND".to_string()))];
    for (a, b) in bounds.iter().zip([28.0, 16.0, 40.0, 26.0]) {
        assert!(near(*a, b), "{bounds:?}");
    }
}

#[test]
fn a_blind_via_on_four_layers() {
    let trip = compare("f09-blind-buried");
    shared_numbers(&trip.back);
    drilled(&trip.back);
    placed(&trip.back);
    assert_eq!(nets(&trip.back), names(["B1", "GND", "SIG"]));
    assert_eq!(vias(&trip.back).len(), 2);
    // J1's two pads on the two inner layers. The file saves a 0.022859375 mm drill and 10 to
    // 20 mil inner rings, so each is 0.022859375 + 2 x 0.254 = 0.530859375 mm across. They are
    // part of J1's pads, not pads of their own.
    assert!(!pads(&trip.back)
        .iter()
        .any(|p| p.layer.starts_with("inner")));
    assert_eq!(
        inner_rings(&trip.back, "J1", 0.2654296875),
        [("1", 1), ("1", 2), ("2", 1), ("2", 2)].map(|(n, l)| (n.to_string(), format!("inner{l}")))
    );
    assert!(vias(&trip.back).iter().any(|v| close(v.0, at(45.0, 14.0))
        && near(v.1, 0.45)
        && near(v.2, 0.2)
        && v.3.as_deref() == Some("B1")
        && (v.4.as_str(), v.5.as_str()) == ("top", "inner1")));
}

#[test]
fn via_rings() {
    let trip = compare("f13-via-rings");
    let found = vias(&trip.back);
    assert_eq!(found.len(), 6);
    // The outer rings of the README's CAM table. B's ring is smaller than its hole, so we draw
    // the via as wide as the hole.
    for (x, drill, ring) in [
        (6.0, 0.2, 0.254),
        (12.0, 0.508, 0.508),
        (18.0, 0.3, 0.7064),
        (24.0, 0.3, 0.4),
        (30.0, 0.3, 0.6),
        (36.0, 0.3, 0.8),
    ] {
        assert!(
            found
                .iter()
                .any(|v| close(v.0, at(x, 15.0)) && near(v.1, ring) && near(v.2, drill)),
            "{x}: {found:?}"
        );
    }
}

/// The f02 board with copper that is in no signal: on the board, and in a part that is turned and
/// on the bottom. The element shapes are those of our boards.
#[test]
fn copper_outside_signals_reaches_the_file() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eagle-brd/tests/boards/fusion/f02-track-via/f02-track-via.brd");
    let plain = concat!(
        r#"<wire x1="2" y1="16" x2="6" y2="16" width="0.3" layer="1"/>"#,
        r#"<rectangle x1="2" y1="18" x2="6" y2="20" layer="1"/>"#,
        r#"<circle x="12" y="20" radius="1" width="0.2" layer="16"/>"#,
        r#"<polygon width="0.2" layer="1"><vertex x="14" y="18"/><vertex x="18" y="18"/>"#,
        r#"<vertex x="14" y="22"/></polygon>"#,
        r#"<polygon width="0" layer="1" pour="cutout"><vertex x="30" y="2"/>"#,
        r#"<vertex x="32" y="2"/><vertex x="30" y="4"/></polygon>"#,
    );
    let library = concat!(
        r#"<library name="L"><packages><package name="P">"#,
        r#"<wire x1="1" y1="2" x2="3" y2="2" width="0.2" layer="1"/>"#,
        r#"<rectangle x1="1" y1="4" x2="2" y2="5" layer="1"/>"#,
        r#"<circle x="6" y="0" radius="0.5" width="0" layer="1"/>"#,
        r#"</package></packages></library>"#,
    );
    let element =
        r#"<element name="U1" library="L" package="P" value="v" x="30" y="20" rot="MR90"/>"#;
    let xml = std::fs::read_to_string(path)
        .unwrap()
        .replacen("<plain>", &format!("<plain>{plain}"), 1)
        .replacen("<libraries>", &format!("<libraries>{library}"), 1)
        .replacen("<elements>", &format!("<elements>{element}"), 1);
    let read = eagle_brd::Eagle.read(xml.as_bytes()).unwrap();
    assert!(read
        .notes
        .iter()
        .any(|n| n.message.contains("cut out a pour omitted")));
    let document = board_neutral::convert_read(&read).unwrap();
    let written =
        dutchman_board_format_tscircuit::encode(&document, &Budget::default(), false).unwrap();
    let json: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
    let drawn = |kind: &str| {
        let key = format!("{kind}_id");
        json.iter()
            .filter(|e| e["type"] == kind)
            .filter(|e| e[&key].as_str().unwrap().contains("/graphics/"))
            .collect::<Vec<_>>()
    };
    // The box of the points of one element: left, bottom, right, top.
    let extent = |points: &serde_json::Value| {
        let mut found = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in points.as_array().unwrap() {
            let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
            found = [
                found[0].min(x),
                found[1].min(y),
                found[2].max(x),
                found[3].max(y),
            ];
        }
        found
    };
    let boxed = |found: [f64; 4], wanted: [f64; 4]| (0..4).all(|i| near(found[i], wanted[i]));

    let traces = drawn("pcb_trace");
    assert_eq!(traces.len(), 4, "{traces:?}");
    for (layer, wanted) in [
        ("top", [2.0, 16.0, 6.0, 16.0]),
        ("top", [14.0, 18.0, 18.0, 22.0]),
        ("bottom", [11.0, 19.0, 13.0, 21.0]),
        // R90 then mirrored X: (1, 2) goes to (32, 21), and (3, 2) to (32, 23).
        ("bottom", [32.0, 21.0, 32.0, 23.0]),
    ] {
        let found = traces
            .iter()
            .filter(|e| e["route"][0]["layer"] == layer && boxed(extent(&e["route"]), wanted));
        assert_eq!(found.count(), 1, "{wanted:?}: {traces:?}");
    }
    let pours = drawn("pcb_copper_pour");
    assert_eq!(pours.len(), 4, "{pours:?}");
    for (layer, wanted) in [
        ("top", [2.0, 18.0, 6.0, 20.0]),
        ("top", [14.0, 18.0, 18.0, 22.0]),
        ("bottom", [34.0, 21.0, 35.0, 22.0]),
        // The filled circle of the part, at (30, 26).
        ("bottom", [29.5, 25.5, 30.5, 26.5]),
    ] {
        let found = pours.iter().filter(|e| {
            let points = if e["shape"] == "polygon" {
                &e["points"]
            } else {
                &e["brep_shape"]["outer_ring"]["vertices"]
            };
            e["layer"] == layer && boxed(extent(points), wanted)
        });
        assert_eq!(found.count(), 1, "{wanted:?}: {pours:?}");
    }
}
