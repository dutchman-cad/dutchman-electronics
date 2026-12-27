//! Every pad of our boards of pad cases says the same from KiCad, IPC-2581, and ODB++: the same
//! place, shape, turn, hole, plating, part, and number, on each side of the board.
#![cfg(all(feature = "kicad", feature = "ipc2581", feature = "odbpp"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{
    Contour, CopperItem, Hole, InputFormat, PadShape, Point, ReadError, ReadOutcome, Segment, Side,
};
use geo::{Area, BooleanOps, BoundingRect, Coord, LineString, MultiPolygon, Polygon};
use odbpp::Tree as _;
use std::path::{Path, PathBuf};

/// Millimeters.
const TOLERANCE: f64 = 0.001;

struct Tree(PathBuf);
impl odbpp::Tree for Tree {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() <= most => Ok(Some(bytes)),
            Ok(bytes) => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read_kicad(name: &str) -> ReadOutcome {
    let path = fixtures().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb"));
    kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap()
}

fn read_ipc(name: &str) -> ReadOutcome {
    let path = fixtures().join(format!("ipc2581/tests/cases/{name}-c.xml"));
    ipc2581::Ipc2581
        .read(&std::fs::read(path).unwrap())
        .unwrap()
}

fn read_odb(name: &str) -> ReadOutcome {
    let tree = Tree(fixtures().join(format!("odbpp/tests/cases/{name}")));
    odbpp::read_job(
        &tree.file(odbpp::INFO_PATH, usize::MAX).unwrap().unwrap(),
        &tree.file(odbpp::MATRIX_PATH, usize::MAX).unwrap().unwrap(),
    )
    .unwrap()
    .read(&tree)
    .unwrap()
}

/// Part of a circle in chords of at most half a degree, without its last point. A sharp corner has
/// a radius of 0 and gives none.
fn arc(center: Coord, radius: f64, start_deg: f64, sweep_deg: f64, points: &mut Vec<Coord>) {
    if radius == 0.0 {
        return;
    }
    let steps = (sweep_deg.abs() / 0.5).ceil() as usize;
    for i in 0..steps {
        let angle = (start_deg + sweep_deg * i as f64 / steps as f64).to_radians();
        points.push(Coord {
            x: center.x + radius * angle.cos(),
            y: center.y + radius * angle.sin(),
        });
    }
}

fn area_of(points: Vec<Coord>) -> MultiPolygon {
    MultiPolygon::new(vec![Polygon::new(LineString::new(points), Vec::new())])
}

/// The area of a plain pad: a rectangle whose corners are rounded by some radius.
fn plain(shape: PadShape, [x, y]: [f64; 2], at: Point, turn_deg: f64) -> MultiPolygon {
    let radius = match shape {
        PadShape::Rectangle => 0.0,
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::RoundedRectangle { radius_ratio } => radius_ratio * x.min(y),
    };
    let (hx, hy) = (x / 2.0 - radius, y / 2.0 - radius);
    let mut points = Vec::new();
    for (i, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        let center = Coord {
            x: sx * hx,
            y: sy * hy,
        };
        let start = 90.0 * i as f64;
        arc(center, radius, start, 90.0, &mut points);
        points.push(Coord {
            x: center.x + radius * (start + 90.0).to_radians().cos(),
            y: center.y + radius * (start + 90.0).to_radians().sin(),
        });
    }
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    for p in &mut points {
        *p = Coord {
            x: at.x + p.x * cos - p.y * sin,
            y: at.y + p.x * sin + p.y * cos,
        };
    }
    area_of(points)
}

fn outlined(shapes: &[Contour]) -> MultiPolygon {
    let mut all = MultiPolygon::new(Vec::new());
    for contour in shapes {
        let mut points = Vec::new();
        for segment in &contour.segments {
            match *segment {
                Segment::Line { from, .. } => points.push(Coord {
                    x: from.x,
                    y: from.y,
                }),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let center = Coord {
                        x: center.x,
                        y: center.y,
                    };
                    let sweep = segment.sweep_deg().unwrap();
                    arc(center, radius, start_deg, sweep, &mut points);
                }
            }
        }
        all = all.union(&area_of(points));
    }
    all
}

#[derive(Debug)]
struct Pad {
    at: Point,
    area: MultiPolygon,
    hole: Option<Hole>,
    plated: bool,
    part: Option<String>,
    number: Option<String>,
}

/// The pads with copper on one side. KiCad's reading keeps a pad of all copper layers as one pad on
/// a layer that has no side.
fn pads(out: &ReadOutcome, side: Side) -> Vec<Pad> {
    let on = |layer: usize| out.board.layers[layer].side.is_none_or(|s| s == side);
    // An export gives a pad without a number none; KiCad gives it an empty one.
    let named = |number: &Option<String>| number.clone().filter(|n| !n.is_empty());
    out.board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                bottom,
                hole,
                plated,
                owner,
                number,
                ..
            } if on(*layer) => {
                assert!(bottom.is_none(), "no pad of these boards differs by side");
                Some(Pad {
                    at: *at,
                    area: plain(*shape, [*size_x, *size_y], *at, *rotation_deg),
                    hole: *hole,
                    plated: *plated,
                    part: owner.clone(),
                    number: named(number),
                })
            }
            CopperItem::PolygonPad {
                layer,
                at,
                shapes,
                bottom,
                hole,
                plated,
                owner,
                number,
                ..
            } if on(*layer) => {
                assert!(bottom.is_none(), "no pad of these boards differs by side");
                Some(Pad {
                    at: *at,
                    area: outlined(shapes),
                    hole: *hole,
                    plated: *plated,
                    part: owner.clone(),
                    number: named(number),
                })
            }
            _ => None,
        })
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn same_hole(a: Option<Hole>, b: Option<Hole>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Hole::Round { diameter: a }), Some(Hole::Round { diameter: b })) => near(a, b),
        (
            Some(Hole::Slot {
                width,
                length,
                rotation_deg,
            }),
            Some(Hole::Slot {
                width: w,
                length: l,
                rotation_deg: r,
            }),
        ) => {
            // A slot looks the same after half a turn.
            let turn = (rotation_deg - r).rem_euclid(180.0);
            near(width, w) && near(length, l) && turn.min(180.0 - turn) <= TOLERANCE
        }
        _ => false,
    }
}

/// What the rounding of two corners by 0.2 takes from a rectangle with two cut corners. Only KiCad's
/// file states it (`k10-pad-kinds`).
const ROUNDED: f64 = 2.0 * (1.0 - std::f64::consts::FRAC_PI_4) * 0.2 * 0.2;

/// Compares the pads of one side, and gives the number of those whose sharp corners KiCad rounds.
fn compare(label: &str, reference: &[Pad], actual: &[Pad]) -> usize {
    assert_eq!(actual.len(), reference.len(), "{label}");
    let mut rounded = 0;
    for want in reference {
        let found: Vec<_> = actual
            .iter()
            .filter(|p| near(p.at.x, want.at.x) && near(p.at.y, want.at.y))
            .collect();
        let [got] = found.as_slice() else {
            panic!("{label}: {} pads at {:?}", found.len(), want.at);
        };
        let place = format!("{label} {:?} at {:?}", want.number, want.at);
        assert_eq!(got.part, want.part, "{place}");
        assert_eq!(got.number, want.number, "{place}");
        assert!(same_hole(got.hole, want.hole), "{place}: {:?}", got.hole);
        assert_eq!(got.plated, want.plated, "{place}");
        // An edge that lies 0.001 off along the whole outline of a pad, 10 mm at most, gives 0.01.
        let off = got.area.xor(&want.area).unsigned_area();
        if off > 0.01 {
            // The exports draw these corners sharp, so their copper holds all of KiCad's.
            assert!((off - ROUNDED).abs() <= 0.002, "{place}: {off} mm² differ");
            let missing = want.area.difference(&got.area).unsigned_area();
            assert!(missing <= 0.002, "{place}: {missing} mm² are missing");
            rounded += 1;
            continue;
        }
        let (a, b) = (
            got.area.bounding_rect().unwrap(),
            want.area.bounding_rect().unwrap(),
        );
        assert!(
            near(a.min().x, b.min().x)
                && near(a.min().y, b.min().y)
                && near(a.max().x, b.max().x)
                && near(a.max().y, b.max().y),
            "{place}: {a:?} and {b:?}"
        );
    }
    rounded
}

/// The number at the start of the note about the corners of pads that an export does not describe.
fn unsaid_corners(out: &ReadOutcome) -> usize {
    let Some(note) = out.notes.iter().find(|n| {
        n.message
            .contains("have their other corners drawn sharp; the file does not say")
    }) else {
        return 0;
    };
    let mut words = note.message.split(' ');
    words.find_map(|word| word.parse().ok()).unwrap()
}

#[test]
fn each_pad_case_is_the_same_pad_in_all_three_formats() {
    // The pads in front and behind (README.txt of each board), and those with two rounded corners.
    for (name, front, back, rounded) in [
        ("k10-cut-corners", 14, 14, 0),
        ("k10-pad-kinds", 37, 41, 11),
        ("k10-pad-settings", 10, 10, 0),
    ] {
        let kicad = read_kicad(name);
        for (format, out) in [("IPC-2581", read_ipc(name)), ("ODB++", read_odb(name))] {
            let mut found = 0;
            for (side, count) in [(Side::Top, front), (Side::Bottom, back)] {
                let reference = pads(&kicad, side);
                assert_eq!(reference.len(), count, "{name} {side:?}");
                let label = format!("{name} {format} {side:?}");
                found += compare(&label, &reference, &pads(&out, side));
            }
            assert_eq!(found, rounded, "{name} {format}");
            if rounded > 0 {
                assert_eq!(unsaid_corners(&out), rounded, "{name} {format}");
            }
        }
    }
}
