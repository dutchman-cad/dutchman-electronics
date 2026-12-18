//! Compare finished export openings with KiCad's saved pad and via mask rules.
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
use geo::{Area, Centroid, Coord, LineString, Polygon};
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

// Flatten at no more than 0.25 degrees per chord. At these fixture sizes the
// chord area error is well below 0.01 mm2; the center uses the area centroid.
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

#[derive(Debug)]
struct Opening {
    center: Point,
    area: f64,
}

fn exported(board: &Board, side: Side) -> Vec<Opening> {
    board
        .mask_openings
        .iter()
        .filter(|o| o.side == side)
        .map(|o| {
            let polygon = Polygon::new(ring(&o.contour), o.holes.iter().map(ring).collect());
            let center = polygon.centroid().unwrap();
            Opening {
                center: Point {
                    x: center.x(),
                    y: center.y(),
                },
                area: polygon.unsigned_area(),
            }
        })
        .collect()
}

fn reference(board: &Board, side: Side) -> Vec<Opening> {
    let index = usize::from(side == Side::Bottom);
    let mut out = exported(board, side);
    for item in &board.copper {
        let (center, area) = match item {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                bottom,
                tented,
                mask_expansion,
                ..
            } => {
                let layer = &board.layers[*layer];
                if tented[index] == Some(true) || (layer.side.is_some() && layer.side != Some(side))
                {
                    continue;
                }
                let (shape, x, y) = if side == Side::Bottom {
                    bottom.unwrap_or((*shape, *size_x, *size_y))
                } else {
                    (*shape, *size_x, *size_y)
                };
                let margin = mask_expansion[index]
                    .or(board.solder_mask_expansion)
                    .unwrap();
                let (x, y) = (x + 2.0 * margin, y + 2.0 * margin);
                let radius = match shape {
                    PadShape::Round => x / 2.0,
                    PadShape::Rectangle => 0.0,
                    PadShape::Oval => x.min(y) / 2.0,
                    PadShape::RoundedRectangle { radius_ratio } => {
                        (size_x.min(*size_y) * radius_ratio + margin)
                            .max(0.0)
                            .min(x.min(y) / 2.0)
                    }
                };
                (*at, x * y - (4.0 - std::f64::consts::PI) * radius * radius)
            }
            CopperItem::Via {
                at,
                diameter,
                layers,
                tented,
                mask_expansion,
                ..
            } => {
                let reaches = layers.is_none_or(|(a, b)| {
                    [a, b].iter().any(|i| board.layers[*i].side == Some(side))
                });
                if !reaches || tented[index] != Some(false) {
                    continue;
                }
                let margin = mask_expansion[index]
                    .or(board.solder_mask_expansion)
                    .unwrap();
                (
                    *at,
                    std::f64::consts::PI * (diameter / 2.0 + margin).powi(2),
                )
            }
            CopperItem::PolygonPad { .. } => panic!("add polygon mask reference for this fixture"),
            _ => continue,
        };
        out.push(Opening { center, area });
    }
    out
}

fn compare(name: &str, format: &str, side: Side, reference: &[Opening], mut actual: Vec<Opening>) {
    assert_eq!(
        actual.len(),
        reference.len(),
        "{name} {format} {side:?}: {actual:?}"
    );
    // Match by distance rather than file order or rounded coordinates. Removing each
    // match ensures duplicate openings cannot hide a missing opening.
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
        assert!(
            distance <= 0.001,
            "{name} {format} {side:?}: {got:?} vs {expected:?}"
        );
        assert!(
            (got.area - expected.area).abs() <= 0.01,
            "{name} {format} {side:?}: {got:?} vs {expected:?}"
        );
    }
}

#[test]
fn k10_mask_openings_agree_per_side() {
    // Each export folder's README.txt identifies the corresponding original CC0 board.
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
        let bytes =
            std::fs::read(fixtures().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb")))
                .unwrap();
        let kicad = kicad_pcb::KiCad.read(&bytes).unwrap().board;
        let bytes =
            std::fs::read(fixtures().join(format!("ipc2581/tests/boards/{name}.xml"))).unwrap();
        let ipc = ipc2581::Ipc2581.read(&bytes).unwrap().board;
        let tree = Tree(fixtures().join(format!("odbpp/tests/boards/{name}")));
        let odb = odbpp::read_job(
            &tree.file("misc/info", usize::MAX).unwrap().unwrap(),
            &tree.file("matrix/matrix", usize::MAX).unwrap().unwrap(),
        )
        .unwrap()
        .read(&tree)
        .unwrap()
        .board;
        for side in [Side::Top, Side::Bottom] {
            let expected = reference(&kicad, side);
            compare(name, "IPC-2581", side, &expected, exported(&ipc, side));
            compare(name, "ODB++", side, &expected, exported(&odb, side));
        }
    }
}

#[test]
fn k10_via_fill_gerber_mask_agrees() {
    let name = "k10-via-fill";
    let bytes =
        std::fs::read(fixtures().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb"))).unwrap();
    let kicad = kicad_pcb::KiCad.read(&bytes).unwrap().board;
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
    for (side, count) in [(Side::Top, 5), (Side::Bottom, 4)] {
        let expected = reference(&kicad, side);
        // The saved Gerber mask flashes and ODB++ mask features contain five top
        // circles and four bottom circles of diameter 0.600000 mm. The blind
        // via at (120,-120) reaches only the top (fixture README.txt, V5).
        assert_eq!(expected.len(), count);
        compare(name, "Gerber", side, &expected, exported(&gerber, side));
    }
}
