//! Compare the STEP substrate written from our CC0 boards' KiCad files with the one written from
//! their ODB++, IPC-2581, and Gerber exports.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "odbpp",
    feature = "ipc2581"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{Board, CopperItem, InputFormat, ReadError};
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

/// What a STEP file says about its solids: the box of its vertices and the count of faces by
/// surface type.
#[derive(Debug)]
struct Summary {
    min: [f64; 3],
    max: [f64; 3],
    surfaces: std::collections::BTreeMap<String, usize>,
}

fn summary(text: &str) -> Summary {
    let mut points = std::collections::HashMap::new();
    let mut vertices = Vec::new();
    let mut surfaces = std::collections::BTreeMap::new();
    for line in text.lines() {
        let Some((id, body)) = line.split_once('=') else {
            continue;
        };
        let (id, body) = (id.trim(), body.trim());
        if body.starts_with("CARTESIAN_POINT(") {
            let inner = body.split_once(",(").unwrap().1.trim_end_matches(");");
            let inner = inner.trim_end_matches(')');
            let v: Vec<f64> = inner
                .split(',')
                .map(|n| n.trim().parse().unwrap())
                .collect();
            points.insert(id.to_string(), [v[0], v[1], v[2]]);
        } else if let Some(rest) = body.strip_prefix("VERTEX_POINT(") {
            let point = rest.split(',').nth(1).unwrap().split(')').next().unwrap();
            vertices.push(point.trim().to_string());
        } else if let Some(name) = body.split('(').next() {
            if name.ends_with("_SURFACE") || name == "PLANE" {
                *surfaces.entry(name.to_string()).or_insert(0) += 1;
            }
        }
    }
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    for v in vertices {
        let p = points[&v];
        for ((lo, hi), c) in min.iter_mut().zip(max.iter_mut()).zip(p) {
            *lo = lo.min(c);
            *hi = hi.max(c);
        }
    }
    Summary { min, max, surfaces }
}

fn step(board: &Board) -> Summary {
    let out = board_step::write(board, "board").unwrap();
    summary(&out.text)
}

fn compare(label: &str, reference: &Summary, exported: &Summary) {
    // The k10-via-fill ODB++ attrlists write each 0.035 mm copper layer as
    // `.layer_dielectric=0.03` (steps/pcb/layers/in1.cu/attrlist), so the substrate, which
    // holds the two inner copper layers, is 2 x 0.005 mm thinner in that export.
    let written = if label == "k10-via-fill ODB++" {
        0.01
    } else {
        0.0
    };
    let corners = |s: &Summary| s.min.into_iter().chain(s.max).collect::<Vec<f64>>();
    for (i, (a, b)) in corners(reference)
        .into_iter()
        .zip(corners(exported))
        .enumerate()
    {
        // Index 5 is the top of the box.
        let a = if i == 5 { a - written } else { a };
        assert!(
            (a - b).abs() <= 0.001,
            "{label}: box differs: {reference:?} against {exported:?}"
        );
    }
    assert_eq!(
        reference.surfaces, exported.surfaces,
        "{label}: faces by surface type"
    );
}

/// Drilled holes a through-hole board cuts: its through vias and its pads with a drill.
fn holes(board: &Board) -> usize {
    board
        .copper
        .iter()
        .filter(|item| match item {
            CopperItem::Via { layers, .. } => layers.is_none(),
            CopperItem::Pad { hole, .. } | CopperItem::PolygonPad { hole, .. } => hole.is_some(),
            _ => false,
        })
        .count()
}

fn cylinders(s: &Summary) -> usize {
    s.surfaces.get("CYLINDRICAL_SURFACE").copied().unwrap_or(0)
}

/// Every k10 board that exists as KiCad and as both ODB++ and IPC-2581. Both exports carry the
/// outline, the holes, and the thickness (overallThickness / the matrix stack), and neither
/// carries anything the substrate is made of that KiCad's file does not, so no difference is
/// expected.
const WITH_BOTH: [&str; 8] = [
    "k10-empty-outline",
    "k10-one-thru-hole-pads",
    "k10-one-track-arc-via",
    "k10-via-tenting-spans",
    "k10-via-fill",
    "k10-four-layer-stackup",
    "k10-outline-shapes",
    "k10-one-zone",
];

#[test]
fn k10_substrate_agrees_in_odbpp_and_ipc2581() {
    for name in WITH_BOTH {
        let reference = kicad(name);
        let expected = step(&reference);
        compare(&format!("{name} ODB++"), &expected, &step(&odb(name)));
        compare(&format!("{name} IPC-2581"), &expected, &step(&ipc(name)));
    }
}

#[test]
fn k10_hole_cylinders_are_two_halves_per_hole() {
    for name in ["k10-one-track-arc-via", "k10-one-thru-hole-pads"] {
        let reference = kicad(name);
        let count = holes(&reference);
        assert!(count > 0, "{name}");
        for (label, board) in [
            ("KiCad", reference),
            ("ODB++", odb(name)),
            ("IPC-2581", ipc(name)),
        ] {
            assert_eq!(cylinders(&step(&board)), 2 * count, "{name} {label}");
        }
    }
}

#[test]
fn k10_substrate_agrees_in_gerber() {
    // Gerber carries the outline (Edge_Cuts), the drill files, and the job file's thickness, so
    // it matches too. Only these two exports of k10 boards exist.
    for (set, name) in [
        ("k10-via-fill", "k10-via-fill"),
        ("kicad-all-features", "k10-all-features"),
    ] {
        compare(
            &format!("{set} Gerber"),
            &step(&kicad(name)),
            &step(&gerber(set, false)),
        );
    }
}
