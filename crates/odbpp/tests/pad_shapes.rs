//! Pads that are no plain shape: corners cut, custom and trapezoid pads, and pads whose hole is not
//! in the middle of their copper. The expected numbers are the source boards' (the README files next
//! to them) and the corners of KiCad's own Gerber files (`kicad-pcb/tests/gerber`).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Board, Contour, CopperItem, Hole, ReadError, ReadOutcome, Segment, Side};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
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

fn read(name: &str) -> ReadOutcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cases")
        .join(name);
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH)).unwrap(),
        &std::fs::read(root.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    job.read(&Folder(root)).unwrap()
}

type Corners = Vec<(f64, f64)>;

fn corners(contour: &Contour) -> Corners {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            Segment::Arc { center, .. } => (center.x, center.y),
        })
        .collect()
}

fn holds(points: &Corners, (x, y): (f64, f64)) -> bool {
    points.iter().any(|p| (p.0 - x).hypot(p.1 - y) < 0.0011)
}

/// The same corners, in any order.
fn same(a: &Corners, b: &Corners) -> bool {
    a.iter().all(|p| holds(b, *p)) && b.iter().all(|p| holds(a, *p))
}

/// The one shape of the pad `number` of the part `part` with its place and hole.
fn outlined(board: &Board, part: &str, pad: &str) -> (Corners, (f64, f64), Option<Hole>) {
    let mut found = board.copper.iter().filter_map(|c| match c {
        CopperItem::PolygonPad {
            number: Some(number),
            owner: Some(owner),
            at,
            shapes,
            hole,
            ..
        } if owner == part && number == pad => Some((corners(&shapes[0]), (at.x, at.y), *hole)),
        _ => None,
    });
    found.next().unwrap()
}

#[test]
fn cut_corners_are_the_ones_the_source_cuts() {
    let out = read("k10-pad-corners");
    // Top left, top right, bottom right, bottom left.
    let signs = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    for (part, side, y) in [("U1", Side::Top, -110.0), ("U2", Side::Bottom, -128.0)] {
        for (pad, at, turn, cut) in [
            ("1", (109.0, y), 0.0, [true, false, false, false]),
            ("2", (117.0, y), 0.0, [false, true, false, false]),
            ("3", (125.0, y), 0.0, [false, false, true, false]),
            ("4", (133.0, y), 0.0, [false, false, false, true]),
            ("5", (141.0, y), 0.0, [true, true, false, true]),
            ("6", (109.0, y - 6.0), 30.0, [true, false, false, false]),
            ("7", (117.0, y - 6.0), 30.0, [false, true, false, false]),
        ] {
            let (sin, cos) = f64::to_radians(turn).sin_cos();
            let place = |x: f64, y: f64| (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos);
            let mut wanted = Corners::new();
            for ((sx, sy), cut) in signs.iter().zip(cut) {
                if cut {
                    wanted.push(place(sx * 1.0, sy * 1.0));
                    wanted.push(place(sx * 1.5, sy * 0.5));
                } else {
                    wanted.push(place(sx * 1.5, sy * 1.0));
                }
            }
            let (got, center, hole) = outlined(&out.board, part, pad);
            assert!(same(&got, &wanted), "{part} {pad}: {got:?}, not {wanted:?}");
            assert_eq!(got.len(), wanted.len(), "{part} {pad}");
            assert!((center.0 - at.0).hypot(center.1 - at.1) < 0.001);
            assert!(hole.is_none());
        }
        // The plain pads of the part are turned 30 degrees counter-clockwise on both sides.
        let turns: Vec<f64> = (out.board.copper.iter())
            .filter_map(|c| match c {
                CopperItem::Pad {
                    owner: Some(owner),
                    rotation_deg,
                    ..
                } if owner == part => Some(*rotation_deg),
                _ => None,
            })
            .collect();
        assert_eq!(turns, [30.0; 3], "{part}");
        // The mask and paste openings of every pad are there.
        let openings = out.board.mask_openings.iter().filter(|o| o.side == side);
        assert_eq!(openings.count(), 10, "{part}");
    }
    let areas = (out.board.graphics.iter())
        .filter(|g| matches!(g, board_model::Graphic::Area { .. }))
        .count();
    assert_eq!(areas, 20);
    for note in &out.notes {
        assert!(
            !note.message.contains("not understood") && !note.message.contains("turned by"),
            "{}",
            note.message
        );
    }
}

/// The pads of `k10-pad-shapes-turned` have the corners of KiCad's Gerber files. The file does not
/// say that KiCad also rounds the other corners of the pads with cut ones, so of those only the
/// straight sides' ends at the cuts are compared.
#[test]
fn custom_and_trapezoid_pads_are_pads_of_their_part() {
    let out = read("k10-pad-shapes-turned");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/gerber");
    let mut seen = 0;
    for side in ["F_Cu", "B_Cu"] {
        let file = folder.join(format!("pad-shapes-turned-{side}.corners.txt"));
        for line in std::fs::read_to_string(file).unwrap().lines() {
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            let [name, center, points] = fields.as_slice() else {
                continue;
            };
            let numbers = |text: &str, by: char| -> (f64, f64) {
                let (x, y) = text.split_once(by).unwrap();
                (x.parse().unwrap(), y.parse().unwrap())
            };
            let (part, pad) = name.split_once(' ').unwrap();
            let wanted: Corners = points.split_whitespace().map(|p| numbers(p, ',')).collect();
            let (got, at, hole) = outlined(&out.board, part, pad);
            let center = numbers(center, ' ');
            assert!(
                (at.0 - center.0).hypot(at.1 - center.1) < 0.001,
                "{name}: {at:?}"
            );
            assert!(hole.is_none(), "{name}");
            if ["U1 4", "U2 3", "U3 3"].contains(name) {
                assert_eq!(got.len(), 6, "{name}");
                let both = got.iter().filter(|p| holds(&wanted, **p)).count();
                assert_eq!(both, 4, "{name}: {got:?}");
            } else {
                assert!(same(&got, &wanted), "{name}: {got:?}, not {wanted:?}");
            }
            seen += 1;
        }
    }
    assert_eq!(seen, 12);
    assert!(!(out.board.copper.iter()).any(|c| matches!(c, CopperItem::Region { .. })));
}

/// The two ends of a slot: the middles of its end circles.
fn slot_ends(at: (f64, f64), hole: Hole) -> Option<Corners> {
    let Hole::Slot {
        width,
        length,
        rotation_deg,
    } = hole
    else {
        return None;
    };
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let half = (length - width) / 2.0;
    Some(vec![
        (at.0 + half * cos, at.1 + half * sin),
        (at.0 - half * cos, at.1 - half * sin),
    ])
}

/// `k10-oval-drills`: the slots of a flipped part, and pads whose copper is set off from the hole.
#[test]
fn slots_and_set_off_pads_are_where_the_source_has_them() {
    let out = read("k10-oval-drills");
    // KiCad's own numbers of each slot, from the board's README (X and Y down from its corner).
    let down = |points: [(f64, f64); 2]| -> Corners {
        points
            .iter()
            .map(|(x, y)| (100.0 + x, -100.0 - y))
            .collect()
    };
    for (part, pad, ends) in [
        ("U2", "1", [(28.9837, 24.3), (27.9445, 23.7)]),
        ("U2", "2", [(21.2359, 20.5196), (21.8359, 19.4804)]),
    ] {
        let mut layers = 0;
        for item in &out.board.copper {
            let CopperItem::Pad {
                number: Some(number),
                owner: Some(owner),
                at,
                rotation_deg,
                hole: Some(hole),
                plated: true,
                ..
            } = item
            else {
                continue;
            };
            if owner == part && number == pad {
                let got = slot_ends((at.x, at.y), hole.turned(*rotation_deg)).unwrap();
                assert!(same(&got, &down(ends)), "{part} {pad}: {got:?}");
                layers += 1;
            }
        }
        assert_eq!(layers, 2, "{part} {pad}");
    }
    for (part, pad, ends, outline) in [
        (
            "U1",
            "4",
            [(33.6, 10.0), (34.4, 10.0)],
            [
                (132.9, -109.0),
                (135.9, -109.0),
                (135.9, -111.0),
                (132.9, -111.0),
            ],
        ),
        (
            "U1",
            "6",
            [(10.0, 18.4), (10.0, 17.6)],
            [
                (109.0, -116.1),
                (111.0, -116.1),
                (111.0, -119.1),
                (109.0, -119.1),
            ],
        ),
        (
            "U2",
            "3",
            [(22.8464, 26.5301), (22.1536, 26.1301)],
            [
                (122.9526, -127.7462),
                (120.3546, -126.2462),
                (121.3546, -124.5141),
                (123.9526, -126.0141),
            ],
        ),
    ] {
        let (got, at, hole) = outlined(&out.board, part, pad);
        assert!(same(&got, &outline.to_vec()), "{part} {pad}: {got:?}");
        let slot = slot_ends(at, hole.unwrap()).unwrap();
        assert!(same(&slot, &down(ends)), "{part} {pad}: {slot:?}");
    }
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("drill record") || n.message.contains("no copper pad")));
}
