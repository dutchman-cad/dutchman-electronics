//! Slot geometry and substrate solids from the paired CC0 KiCad and drill exports.
#![cfg(all(feature = "kicad", feature = "gerber"))]
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use board_model::{Board, CopperItem, Hole, InputFormat, Point};
use std::path::Path;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn same(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

fn slots(board: &Board) -> Vec<(Point, Point, f64, bool)> {
    board
        .copper
        .iter()
        .filter_map(|item| {
            let (at, hole, turn, plated) = match item {
                CopperItem::Pad {
                    at,
                    hole: Some(hole),
                    rotation_deg,
                    plated,
                    ..
                } => (*at, *hole, *rotation_deg, *plated),
                CopperItem::PolygonPad {
                    at,
                    hole: Some(hole),
                    plated,
                    ..
                } => (*at, *hole, 0.0, *plated),
                _ => return None,
            };
            let Hole::Slot {
                width,
                length,
                rotation_deg,
            } = hole
            else {
                panic!("expected a slot, got {hole:?}");
            };
            let (s, c) = (turn + rotation_deg).to_radians().sin_cos();
            let half = (length - width) / 2.0;
            Some((
                Point {
                    x: at.x - half * c,
                    y: at.y - half * s,
                },
                Point {
                    x: at.x + half * c,
                    y: at.y + half * s,
                },
                width,
                plated,
            ))
        })
        .collect()
}

fn bounds(text: &str) -> ([f64; 3], [f64; 3]) {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for line in text.lines() {
        let Some((_, coordinates)) = line.split_once("CARTESIAN_POINT('',(") else {
            continue;
        };
        let coordinates = coordinates.split(')').next().unwrap();
        let values: Vec<f64> = coordinates.split(',').map(|v| v.parse().unwrap()).collect();
        assert_eq!(values.len(), 3);
        for axis in 0..3 {
            low[axis] = low[axis].min(values[axis]);
            high[axis] = high[axis].max(values[axis]);
        }
    }
    assert!(low.iter().all(|v| v.is_finite()));
    (low, high)
}

#[test]
fn oval_slots_and_step_solids_agree_for_g85_and_routing() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let bytes =
        std::fs::read(root.join("kicad-pcb/tests/boards/k10-oval-drills.kicad_pcb")).unwrap();
    let kicad = kicad_pcb::KiCad.read(&bytes).unwrap().board;
    // End centers, widths, and plating from k10-oval-drills.README.txt,
    // converted from page coordinates to the model's Y-up coordinates.
    let expected = [
        ((109.4, -110.0), (110.6, -110.0), 0.8, true),
        ((118.0, -109.4), (118.0, -110.6), 0.8, true),
        ((125.4804, -110.3), (126.5196, -109.7), 0.8, true),
        ((133.6, -110.0), (134.4, -110.0), 0.8, true),
        ((140.3, -110.0), (141.7, -110.0), 1.0, false),
        ((110.0, -118.4), (110.0, -117.6), 0.8, true),
        ((128.9837, -124.3), (127.9445, -123.7), 0.8, true),
        ((121.2359, -120.5196), (121.8359, -119.4804), 0.8, true),
        ((122.8464, -126.5301), (122.1536, -126.1301), 0.8, true),
    ];
    let folder = root.join("gerber/tests/boards/kicad-oval-drills");
    let reference = board_step::write(&kicad, "slots").unwrap();
    for routed in [false, true] {
        let files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e != "txt"))
            .map(|path| {
                let name = path.file_name().unwrap().to_str().unwrap().to_string();
                let source = if routed && name.ends_with(".drl") {
                    folder.join("route").join(&name)
                } else {
                    path
                };
                gerber::SetFile {
                    name,
                    bytes: std::fs::read(source).unwrap(),
                }
            })
            .collect();
        let gerber = gerber::read_set("k10-oval-drills-job.gbrjob", &files)
            .unwrap()
            .board;
        for board in [&kicad, &gerber] {
            let found = slots(board);
            assert_eq!(found.len(), expected.len());
            for &((ax, ay), (bx, by), width, plated) in &expected {
                let a = Point { x: ax, y: ay };
                let b = Point { x: bx, y: by };
                let matches = found
                    .iter()
                    .filter(|&&(p, q, w, pl)| {
                        near(w, width)
                            && pl == plated
                            && ((same(p, a) && same(q, b)) || (same(p, b) && same(q, a)))
                    })
                    .count();
                assert_eq!(
                    matches, 1,
                    "missing or duplicated slot {a:?} {b:?}, routed={routed}"
                );
            }
        }
        let solid = board_step::write(&gerber, "slots").unwrap();
        for step in [&reference, &solid] {
            assert_eq!(step.holes.len(), expected.len());
            assert_eq!(step.plated_holes_cut(), 8);
            // Rectangle walls and caps, plus two planes and two cylinders per slot.
            assert_eq!(step.text.matches("PLANE(").count(), 24);
            assert_eq!(step.text.matches("CYLINDRICAL_SURFACE(").count(), 18);
            assert_eq!(step.stats.faces, 42);
            assert_eq!(step.stats.openings, 9);
        }
        let (a, b) = bounds(&reference.text);
        let (c, d) = bounds(&solid.text);
        for axis in 0..3 {
            assert!(near(a[axis], c[axis]) && near(b[axis], d[axis]));
        }
    }
}
