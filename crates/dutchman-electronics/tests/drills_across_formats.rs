//! Compare physical drills in our CC0 boards and their manufacturing exports.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "odbpp",
    feature = "ipc2581"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{Board, CopperItem, Hole, InputFormat, LayerKind, Point, ReadError};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn kicad(name: &str) -> Board {
    kicad_pcb::KiCad
        .read(
            &std::fs::read(root().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb")))
                .unwrap(),
        )
        .unwrap()
        .board
}

struct Folder(PathBuf);
impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => panic!("{path}: {e}"),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn odb(name: &str) -> Board {
    let folder = Folder(root().join(format!("odbpp/tests/boards/{name}")));
    odbpp::read_job(
        &std::fs::read(folder.0.join(odbpp::INFO_PATH)).unwrap(),
        &std::fs::read(folder.0.join(odbpp::MATRIX_PATH)).unwrap(),
    )
    .unwrap()
    .read(&folder)
    .unwrap()
    .board
}

fn ipc(name: &str) -> Board {
    ipc2581::Ipc2581
        .read(&std::fs::read(root().join(format!("ipc2581/tests/boards/{name}.xml"))).unwrap())
        .unwrap()
        .board
}

fn gerber(set: &str, route: bool) -> Board {
    let folder = root().join(format!("gerber/tests/boards/{set}"));
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if route && name.ends_with(".drl") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        if gerber::is_set_file(&bytes) {
            files.push(gerber::SetFile { name, bytes });
        }
    }
    if route {
        for entry in std::fs::read_dir(folder.join("route")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "drl") {
                files.push(gerber::SetFile {
                    name: path.file_name().unwrap().to_str().unwrap().into(),
                    bytes: std::fs::read(path).unwrap(),
                });
            }
        }
    }
    let entry = files
        .iter()
        .find(|f| f.name.ends_with(".gbrjob"))
        .unwrap()
        .name
        .clone();
    gerber::read_set(&entry, &files).unwrap().board
}

#[derive(Debug)]
struct Drill {
    at: Point,
    width: f64,
    ends: Option<(Point, Point)>,
    plated: bool,
    span: (usize, usize),
}

fn drills(board: &Board) -> Vec<Drill> {
    // Layer indexes differ between readers: compare physical copper order instead.
    let copper: Vec<usize> = board
        .layers
        .iter()
        .enumerate()
        // A layer standing for all copper at once (KiCad's `*.Cu`) has neither a face nor a
        // place in the stack; it is not one of the board's copper layers.
        .filter(|(_, l)| {
            matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                && (l.side.is_some() || l.position.is_some())
        })
        .map(|(i, _)| i)
        .collect();
    let through = (0, copper.len() - 1);
    board
        .copper
        .iter()
        .filter_map(|item| {
            let (at, hole, plated, span) = match item {
                CopperItem::Via {
                    at, drill, layers, ..
                } => (
                    *at,
                    Hole::Round { diameter: *drill },
                    true,
                    layers
                        .map(|(a, b)| {
                            (
                                copper.iter().position(|i| *i == a).unwrap(),
                                copper.iter().position(|i| *i == b).unwrap(),
                            )
                        })
                        .unwrap_or(through),
                ),
                CopperItem::Pad {
                    at,
                    hole: Some(hole),
                    plated,
                    rotation_deg,
                    ..
                } => (*at, hole.turned(*rotation_deg), *plated, through),
                CopperItem::PolygonPad {
                    at,
                    hole: Some(hole),
                    plated,
                    ..
                } => (*at, *hole, *plated, through),
                _ => return None,
            };
            let ends = match hole {
                Hole::Slot {
                    width,
                    length,
                    rotation_deg,
                } => {
                    let half = (length - width) / 2.0;
                    let (s, c) = rotation_deg.to_radians().sin_cos();
                    Some((
                        Point {
                            x: at.x - half * c,
                            y: at.y - half * s,
                        },
                        Point {
                            x: at.x + half * c,
                            y: at.y + half * s,
                        },
                    ))
                }
                Hole::Round { .. } => None,
                Hole::Square { .. } => panic!("unexpected square drill"),
            };
            Some(Drill {
                at,
                width: hole.width(),
                ends,
                plated,
                span,
            })
        })
        // A reader may give a through-hole pad one item per copper layer, each with the
        // same hole (KiCad does); a drill is counted once.
        .fold(Vec::new(), |mut drills: Vec<Drill>, drill| {
            if !drills.iter().any(|d| agrees(d, &drill)) {
                drills.push(drill);
            }
            drills
        })
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= 0.001
}

fn agrees(a: &Drill, b: &Drill) -> bool {
    a.plated == b.plated
        && a.span == b.span
        && near(a.at, b.at)
        && (a.width - b.width).abs() <= 0.001
        && match (a.ends, b.ends) {
            (None, None) => true,
            (Some((a, b)), Some((c, d))) => {
                (near(a, c) && near(b, d)) || (near(a, d) && near(b, c))
            }
            _ => false,
        }
}

fn compare(label: &str, reference: &Board, exported: &Board) {
    let expected = drills(reference);
    let mut actual = drills(exported);
    for plated in [true, false] {
        assert_eq!(
            expected.iter().filter(|d| d.plated == plated).count(),
            actual.iter().filter(|d| d.plated == plated).count(),
            "{label}: plated={plated}"
        );
    }
    for drill in expected {
        let index = actual
            .iter()
            .position(|d| agrees(&drill, d))
            .unwrap_or_else(|| panic!("{label}: missing {drill:?}; remaining {actual:?}"));
        actual.remove(index);
    }
    assert!(actual.is_empty(), "{label}: extra drills {actual:?}");
}

#[test]
fn k10_round_drills_and_spans_agree() {
    for name in [
        "k10-empty-outline",
        "k10-one-thru-hole-pads",
        "k10-one-track-arc-via",
        "k10-via-tenting-spans",
        "k10-via-fill",
    ] {
        let reference = kicad(name);
        compare(&format!("{name} ODB++"), &reference, &odb(name));
        compare(&format!("{name} IPC-2581"), &reference, &ipc(name));
    }
    compare(
        "via fill Gerber",
        &kicad("k10-via-fill"),
        &gerber("k10-via-fill", false),
    );
    compare(
        "all features Gerber",
        &kicad("k10-all-features"),
        &gerber("kicad-all-features", false),
    );
}

#[test]
fn k10_slot_ends_agree_in_both_excellon_encodings() {
    // Only Gerber/Excellon has an existing export of k10-oval-drills. Both G85 and
    // routed slots round end coordinates to three decimals (the export README).
    let reference = kicad("k10-oval-drills");
    assert_eq!(
        drills(&reference)
            .iter()
            .filter(|d| d.ends.is_some())
            .count(),
        9
    );
    for route in [false, true] {
        compare(
            &format!("oval drills route={route}"),
            &reference,
            &gerber("kicad-oval-drills", route),
        );
    }
}
