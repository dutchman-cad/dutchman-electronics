//! Compare our CC0 fabrication exports with their original KiCad boards.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "odbpp",
    feature = "ipc2581"
))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Board, Contour, InputFormat, Point, ReadError, Segment};
use std::path::{Path, PathBuf};

fn fixtures(crate_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_name)
        .join("tests/boards")
}

fn kicad(name: &str) -> Board {
    kicad_pcb::KiCad
        .read(&std::fs::read(fixtures("kicad-pcb").join(format!("{name}.kicad_pcb"))).unwrap())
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
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }

    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn point_near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= 0.001
}

fn ends(s: &Segment) -> (Point, Point) {
    match *s {
        Segment::Line { from, to } => (from, to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => {
            let at = |deg: f64| Point {
                x: center.x + radius * deg.to_radians().cos(),
                y: center.y + radius * deg.to_radians().sin(),
            };
            (at(start_deg), at(end_deg))
        }
    }
}

fn same_segment(a: &Segment, b: &Segment) -> bool {
    match (a, b) {
        (Segment::Line { .. }, Segment::Line { .. }) => {}
        (
            Segment::Arc {
                center: ac,
                radius: ar,
                ..
            },
            Segment::Arc {
                center: bc,
                radius: br,
                ..
            },
        ) => {
            if !point_near(*ac, *bc) || !near(*ar, *br, 0.001) {
                return false;
            }
            let a_sweep = a.sweep_deg().unwrap().abs();
            let b_sweep = b.sweep_deg().unwrap().abs();
            // Compare arc lengths too: the same endpoints can bound the complementary arc.
            if !near(ar * a_sweep.to_radians(), br * b_sweep.to_radians(), 0.001) {
                return false;
            }
            let midpoint = |s: &Segment| {
                let Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } = *s
                else {
                    unreachable!();
                };
                let angle = (start_deg + s.sweep_deg().unwrap() / 2.0).to_radians();
                Point {
                    x: center.x + radius * angle.cos(),
                    y: center.y + radius * angle.sin(),
                }
            };
            // A full circle has no distinguished starting vertex.
            if near(a_sweep, 360.0, 1e-8) && near(b_sweep, 360.0, 1e-8) {
                return true;
            }
            if !point_near(midpoint(a), midpoint(b)) {
                return false;
            }
        }
        _ => return false,
    }
    let (af, at) = ends(a);
    let (bf, bt) = ends(b);
    (point_near(af, bf) && point_near(at, bt)) || (point_near(af, bt) && point_near(at, bf))
}

// Exact line integral, including the circular segment between an arc and its chord.
fn area(c: &Contour) -> f64 {
    c.segments
        .iter()
        .map(|s| {
            let (a, b) = ends(s);
            let chord = (a.x * b.y - b.x * a.y) / 2.0;
            match *s {
                Segment::Line { .. } => chord,
                Segment::Arc { radius, .. } => {
                    let sweep = s.sweep_deg().unwrap().to_radians();
                    chord + radius * radius * (sweep - sweep.sin()) / 2.0
                }
            }
        })
        .sum::<f64>()
        .abs()
}

/// A contour that is one full circle, however many arcs store it: its center and radius.
fn circle(c: &Contour) -> Option<(Point, f64)> {
    let mut sweep = 0.0;
    let mut found: Option<(Point, f64)> = None;
    for s in &c.segments {
        let Segment::Arc { center, radius, .. } = s else {
            return None;
        };
        if let Some((c0, r0)) = found {
            if !near(c0.x, center.x, 0.001)
                || !near(c0.y, center.y, 0.001)
                || !near(r0, *radius, 0.001)
            {
                return None;
            }
        }
        found = Some((*center, *radius));
        sweep += s.sweep_deg()?.abs();
    }
    found.filter(|_| near(sweep, 360.0, 0.001))
}

fn same_contour(a: &Contour, b: &Contour) -> bool {
    // A full circle may be saved as one arc or as several (two half arcs in Gerber).
    if let (Some((c0, r0)), Some((c1, r1))) = (circle(a), circle(b)) {
        return near(c0.x, c1.x, 0.001) && near(c0.y, c1.y, 0.001) && near(r0, r1, 0.001);
    }
    if a.segments.len() != b.segments.len() || !near(area(a), area(b), 0.01) {
        return false;
    }
    // Exports may change the first edge and winding. Consume matches so repeated edges
    // cannot conceal a missing vertex or segment.
    let mut remaining: Vec<_> = b.segments.iter().collect();
    for segment in &a.segments {
        let Some(index) = remaining
            .iter()
            .position(|other| same_segment(segment, other))
        else {
            return false;
        };
        remaining.swap_remove(index);
    }
    true
}

fn compare(reference: &Board, export: &Board, label: &str) {
    assert!(
        same_contour(&reference.outline.outer, &export.outline.outer),
        "{label}: outer contour differs: {:?} versus {:?}",
        reference.outline.outer,
        export.outline.outer
    );
    assert_eq!(
        reference.outline.cutouts.len(),
        export.outline.cutouts.len(),
        "{label}: cutouts"
    );
    let mut remaining: Vec<_> = export.outline.cutouts.iter().collect();
    for cutout in &reference.outline.cutouts {
        let index = remaining
            .iter()
            .position(|other| same_contour(cutout, other))
            .unwrap_or_else(|| {
                panic!("{label}: missing cutout {cutout:?}; remaining {remaining:?}")
            });
        remaining.swap_remove(index);
    }
    let net_area =
        |b: &Board| area(&b.outline.outer) - b.outline.cutouts.iter().map(area).sum::<f64>();
    assert!(
        near(net_area(reference), net_area(export), 0.01),
        "{label}: enclosed area"
    );
    // The k10-via-fill ODB++ attrlists write each of its four 0.035 mm copper layers as
    // `.layer_dielectric=0.03` (steps/pcb/layers/f.cu/attrlist), so the stack they describe
    // is 4 x 0.005 mm thinner than the KiCad board's 1.6 mm.
    let written = if label == "k10-via-fill: ODB++" {
        0.02
    } else {
        0.0
    };
    assert!(
        near(
            reference.thickness.unwrap() - written,
            export.thickness.unwrap(),
            0.001
        ),
        "{label}: thickness {:?} versus {:?}",
        reference.thickness,
        export.thickness
    );
}

#[test]
fn k10_odbpp_and_ipc2581_outlines_agree_with_kicad() {
    // Every committed ODB++ board also has an IPC-2581 export of the same source.
    let mut compared = 0;
    for entry in std::fs::read_dir(fixtures("odbpp")).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_dir() || !path.join(odbpp::INFO_PATH).is_file() {
            continue;
        }
        compared += 1;
        let name = path.file_name().unwrap().to_str().unwrap();
        let reference = kicad(name);
        let job = odbpp::read_job(
            &std::fs::read(path.join(odbpp::INFO_PATH)).unwrap(),
            &std::fs::read(path.join(odbpp::MATRIX_PATH)).unwrap(),
        )
        .unwrap();
        let export = job.read(&Folder(path.clone())).unwrap().board;
        compare(&reference, &export, &format!("{name}: ODB++"));
        let ipc = ipc2581::Ipc2581
            .read(&std::fs::read(fixtures("ipc2581").join(format!("{name}.xml"))).unwrap())
            .unwrap()
            .board;
        compare(&reference, &ipc, &format!("{name}: IPC-2581"));
    }
    assert!(compared >= 12, "expected the committed k10 export set");
}

#[test]
fn k10_gerber_outlines_agree_with_kicad() {
    for (source, folder, entry) in [
        (
            "k10-all-features",
            "kicad-all-features",
            "k10-all-features-job.gbrjob",
        ),
        (
            "k10-oval-drills",
            "kicad-oval-drills",
            "k10-oval-drills-job.gbrjob",
        ),
        ("k10-via-fill", "k10-via-fill", "k10-via-fill-job.gbrjob"),
    ] {
        let files: Vec<_> = std::fs::read_dir(fixtures("gerber").join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| gerber::SetFile {
                name: path.file_name().unwrap().to_str().unwrap().into(),
                bytes: std::fs::read(path).unwrap(),
            })
            .collect();
        let export = gerber::read_set(entry, &files).unwrap().board;
        compare(&kicad(source), &export, source);
    }
}

#[test]
fn comparison_rejects_complementary_arcs_and_repeated_edges() {
    let arc = |start_deg, end_deg, clockwise| Segment::Arc {
        center: Point { x: 0.0, y: 0.0 },
        radius: 2.0,
        start_deg,
        end_deg,
        clockwise,
    };
    assert!(same_segment(
        &arc(0.0, 180.0, false),
        &arc(180.0, 0.0, true)
    ));
    assert!(!same_segment(
        &arc(0.0, 180.0, false),
        &arc(0.0, 180.0, true)
    ));
    let a = Segment::Line {
        from: Point { x: 0.0, y: 0.0 },
        to: Point { x: 2.0, y: 0.0 },
    };
    let b = Segment::Line {
        from: Point { x: 2.0, y: 0.0 },
        to: Point { x: 0.0, y: 2.0 },
    };
    assert!(!same_contour(
        &Contour {
            segments: vec![a.clone(), b]
        },
        &Contour {
            segments: vec![a.clone(), a]
        }
    ));
    assert!(near(
        area(&Contour {
            segments: vec![arc(0.0, 0.0, false)]
        }),
        4.0 * std::f64::consts::PI,
        1e-10
    ));
}
