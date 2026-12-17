//! Compare every outer-layer pad that the IPC-2581 and ODB++ exports give with KiCad's reading
//! of the same board.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "ipc2581",
    feature = "odbpp"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{
    Board, Contour, CopperItem, InputFormat, PadShape, Point, ReadError, Segment, Side,
};
use geo::{Area, BooleanOps, BoundingRect, Coord, LineString, MultiPolygon, Polygon};
use odbpp::Tree as _;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

struct Tree(PathBuf);
impl odbpp::Tree for Tree {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() <= most => Ok(Some(bytes)),
            Ok(_) => panic!("fixture exceeds reader limit"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => panic!("{e}"),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Round,
    Rect,
    RoundedRect,
    Oval,
}

#[derive(Clone, Debug)]
enum Form {
    Plain {
        kind: Kind,
        size_x: f64,
        size_y: f64,
        radius: f64,
        rotation_deg: f64,
    },
    /// Custom copper: bounding box (min x, min y, max x, max y) and area.
    Custom { bbox: [f64; 4], area: f64 },
}

#[derive(Clone, Debug)]
struct Entry {
    center: Point,
    form: Form,
}

fn plain(shape: PadShape, x: f64, y: f64, rotation_deg: f64) -> Form {
    let (kind, radius) = match shape {
        PadShape::Round => (Kind::Round, x / 2.0),
        PadShape::Rectangle => (Kind::Rect, 0.0),
        PadShape::Oval => (Kind::Oval, x.min(y) / 2.0),
        PadShape::RoundedRectangle { radius_ratio } => (Kind::RoundedRect, radius_ratio * x.min(y)),
    };
    if kind == Kind::Round {
        // A circle has no turn and one size.
        return Form::Plain {
            kind,
            size_x: x,
            size_y: x,
            radius,
            rotation_deg: 0.0,
        };
    }
    // The same pad can be written as w by h turned r, or as h by w turned r + 90: put the
    // longer side along x.
    let (size_x, size_y, rotation_deg) = if x < y {
        (y, x, rotation_deg + 90.0)
    } else {
        (x, y, rotation_deg)
    };
    Form::Plain {
        kind,
        size_x,
        size_y,
        radius,
        rotation_deg,
    }
}

// Flatten at no more than 0.25 degrees per chord; at these sizes the chord error in area is
// far below 0.01 mm2.
fn ring(contour: &Contour) -> LineString {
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
                end_deg,
                clockwise,
            } => {
                let mut sweep = if clockwise {
                    -(start_deg - end_deg).rem_euclid(360.0)
                } else {
                    (end_deg - start_deg).rem_euclid(360.0)
                };
                if sweep == 0.0 {
                    sweep = if clockwise { -360.0 } else { 360.0 };
                }
                let steps = (sweep.abs() / 0.25).ceil() as usize;
                for i in 0..steps {
                    let angle = (start_deg + sweep * i as f64 / steps as f64).to_radians();
                    points.push(Coord {
                        x: center.x + radius * angle.cos(),
                        y: center.y + radius * angle.sin(),
                    });
                }
            }
        }
    }
    let mut ring = LineString::new(points);
    ring.close();
    ring
}

fn custom(shapes: &[Contour], at: Point) -> Entry {
    let mut union = MultiPolygon::new(Vec::new());
    for contour in shapes {
        let part = MultiPolygon::new(vec![Polygon::new(ring(contour), Vec::new())]);
        union = union.union(&part);
    }
    let rect = union.bounding_rect().unwrap();
    Entry {
        center: at,
        form: Form::Custom {
            bbox: [rect.min().x, rect.min().y, rect.max().x, rect.max().y],
            area: union.unsigned_area(),
        },
    }
}

/// A plain pad as the bounding box and area its outline has, to compare against a polygon.
fn as_custom(form: &Form, at: Point) -> ([f64; 4], f64) {
    match form {
        Form::Custom { bbox, area } => (*bbox, *area),
        Form::Plain {
            size_x,
            size_y,
            radius,
            rotation_deg,
            ..
        } => {
            let (sin, cos) = rotation_deg.to_radians().sin_cos();
            // Corner circles are turned with the pad; the box of a rounded rectangle is the
            // box of its inner rectangle grown by the radius.
            let (hx, hy) = (size_x / 2.0 - radius, size_y / 2.0 - radius);
            let ex = (hx * cos).abs() + (hy * sin).abs() + radius;
            let ey = (hx * sin).abs() + (hy * cos).abs() + radius;
            (
                [at.x - ex, at.y - ey, at.x + ex, at.y + ey],
                size_x * size_y - (4.0 - std::f64::consts::PI) * radius * radius,
            )
        }
    }
}

/// Every outer-layer pad on one side, one entry per pad on that side. Inner copper layers are
/// not compared. A pad with no copper (a hole as large as the pad, as an unplated mounting
/// hole is) is left out of both readings: the exports leave it out of their copper layers and
/// give only its hole, which the drill tests cover.
fn side_pads(board: &Board, side: Side) -> Vec<Entry> {
    let mut out = Vec::new();
    for item in &board.copper {
        match item {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                bottom,
                rotation_deg,
                hole,
                plated,
                ..
            } => {
                let l = &board.layers[*layer];
                // KiCad keeps a pad on all copper layers as one pad on a layer with no side.
                if l.side.is_some_and(|s| s != side) {
                    continue;
                }
                if let Some(h) = hole {
                    if !plated && h.width() >= size_x.min(*size_y) - 0.001 {
                        continue;
                    }
                }
                let (shape, x, y) = match (side, bottom) {
                    (Side::Bottom, Some(b)) if l.side.is_none() => *b,
                    _ => (*shape, *size_x, *size_y),
                };
                out.push(Entry {
                    center: *at,
                    form: plain(shape, x, y, *rotation_deg),
                });
            }
            CopperItem::PolygonPad {
                layer,
                at,
                shapes,
                bottom,
                hole,
                plated,
                ..
            } => {
                let l = &board.layers[*layer];
                if l.side.is_some_and(|s| s != side) {
                    continue;
                }
                if hole.is_some() && !plated {
                    continue;
                }
                let shapes = match (side, bottom) {
                    (Side::Bottom, Some(b)) if l.side.is_none() => b,
                    _ => shapes,
                };
                out.push(custom(shapes, *at));
            }
            _ => {}
        }
    }
    out
}

fn turn_equal(a: f64, b: f64, period: f64) -> bool {
    let d = (a - b).rem_euclid(period);
    d <= 0.001 || period - d <= 0.001
}

fn compare(name: &str, format: &str, side: Side, reference: &[Entry], mut actual: Vec<Entry>) {
    assert_eq!(
        actual.len(),
        reference.len(),
        "{name} {format} {side:?}: {actual:?}"
    );
    // Match by distance rather than file order; removing each match keeps a duplicate pad
    // from hiding a missing one.
    for expected in reference {
        let (index, distance) = actual
            .iter()
            .enumerate()
            .map(|(i, o)| {
                (
                    i,
                    (o.center.x - expected.center.x).hypot(o.center.y - expected.center.y),
                )
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let got = actual.remove(index);
        let context = format!("{name} {format} {side:?}: {got:?} vs {expected:?}");
        assert!(distance <= 0.001, "{context}");
        match (&expected.form, &got.form) {
            (
                Form::Plain {
                    kind: ka,
                    size_x: xa,
                    size_y: ya,
                    radius: ra,
                    rotation_deg: da,
                },
                Form::Plain {
                    kind: kb,
                    size_x: xb,
                    size_y: yb,
                    radius: rb,
                    rotation_deg: db,
                },
            ) => {
                assert_eq!(ka, kb, "{context}");
                assert!(
                    (xa - xb).abs() <= 0.001 && (ya - yb).abs() <= 0.001,
                    "{context}"
                );
                assert!((ra - rb).abs() <= 0.001, "{context}");
                // A square looks the same every quarter turn, any other pad every half turn.
                let period = if (xa - ya).abs() <= 0.001 {
                    90.0
                } else {
                    180.0
                };
                assert!(
                    *ka == Kind::Round || turn_equal(*da, *db, period),
                    "{context}"
                );
            }
            (a, b) => {
                // The export drew one of the pads as a polygon or region, so compare the
                // bounding box at 0.001 mm and the area at 0.01 mm2.
                let (box_a, area_a) = as_custom(a, expected.center);
                let (box_b, area_b) = as_custom(b, got.center);
                for (a, b) in box_a.iter().zip(&box_b) {
                    assert!((a - b).abs() <= 0.001, "{context}");
                }
                assert!((area_a - area_b).abs() <= 0.01, "{context}");
            }
        }
    }
}

fn read_kicad(name: &str) -> Board {
    let bytes =
        std::fs::read(fixtures().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb"))).unwrap();
    kicad_pcb::KiCad.read(&bytes).unwrap().board
}

fn read_ipc(name: &str) -> Board {
    let bytes = std::fs::read(fixtures().join(format!("ipc2581/tests/boards/{name}.xml"))).unwrap();
    ipc2581::Ipc2581.read(&bytes).unwrap().board
}

fn read_odb(name: &str) -> Board {
    let tree = Tree(fixtures().join(format!("odbpp/tests/boards/{name}")));
    odbpp::read_job(
        &tree.file("misc/info", usize::MAX).unwrap().unwrap(),
        &tree.file("matrix/matrix", usize::MAX).unwrap().unwrap(),
    )
    .unwrap()
    .read(&tree)
    .unwrap()
    .board
}

#[test]
fn k10_pads_agree_per_side() {
    // Each export folder's README.txt identifies the corresponding original CC0 board.
    let mut seen = 0;
    for name in [
        "k10-empty-outline",
        "k10-four-layer-stackup",
        "k10-model-placements",
        "k10-one-bottom-resistor",
        "k10-one-resistor",
        "k10-one-thru-hole-pads",
        "k10-one-track-arc-via",
        "k10-one-zone",
        "k10-outline-shapes",
        "k10-silkscreen",
        "k10-via-fill",
        "k10-via-tenting-spans",
    ] {
        let kicad = read_kicad(name);
        let ipc = read_ipc(name);
        let odb = read_odb(name);
        for side in [Side::Top, Side::Bottom] {
            let expected = side_pads(&kicad, side);
            seen += expected.len();
            compare(name, "IPC-2581", side, &expected, side_pads(&ipc, side));
            compare(name, "ODB++", side, &expected, side_pads(&odb, side));
        }
    }
    assert!(seen > 0);
}

#[test]
fn k10_via_fill_gerber_has_the_same_pads() {
    // The saved Gerber set of this board is the only k10 Gerber set that has a KiCad file
    // beside it. The board has vias and no pads, so no Gerber flash is a pad.
    let name = "k10-via-fill";
    let kicad = read_kicad(name);
    let dir = fixtures().join("gerber/tests/boards/k10-via-fill");
    let files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| gerber::SetFile {
            name: p.file_name().unwrap().to_str().unwrap().into(),
            bytes: std::fs::read(p).unwrap(),
        })
        .collect();
    let gerber = gerber::read_set("k10-via-fill-job.gbrjob", &files)
        .unwrap()
        .board;
    for side in [Side::Top, Side::Bottom] {
        let expected = side_pads(&kicad, side);
        assert!(expected.is_empty());
        compare(name, "Gerber", side, &expected, side_pads(&gerber, side));
    }
}
