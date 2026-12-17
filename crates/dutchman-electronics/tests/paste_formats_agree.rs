//! Compare the solder paste openings of the IPC-2581 and ODB++ exports of our k10 boards, and
//! of the saved Gerber set, with KiCad's reading of the same board: per side, how many openings
//! there are, where each one is centered, and how large it is.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "ipc2581",
    feature = "odbpp"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{
    Board, Contour, CopperItem, Graphic, InputFormat, LayerKind, LayerMap, PadShape, ReadError,
    Segment, Side,
};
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

/// One opening: its center and its area.
#[derive(Clone, Copy, Debug)]
struct Opening {
    x: f64,
    y: f64,
    area: f64,
}

/// The center (middle of the bounding box) and the area of a closed contour of straight lines.
fn measure(contour: &Contour) -> Opening {
    let points: Vec<(f64, f64)> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            Segment::Arc { .. } => panic!("the paste openings of these boards are rectangles"),
        })
        .collect();
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    let mut twice = 0.0;
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        twice += p.0 * q.1 - q.0 * p.1;
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    Opening {
        x: (lo.0 + hi.0) / 2.0,
        y: (lo.1 + hi.1) / 2.0,
        area: twice.abs() / 2.0,
    }
}

/// The openings an export draws on its paste layers of one side.
fn drawn(board: &Board, side: Side) -> Vec<Opening> {
    let mut out: Vec<Opening> = board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area {
                layer,
                contour,
                holes,
                ..
            } if board.layers[*layer].kind == LayerKind::Paste
                && board.layers[*layer].side == Some(side) =>
            {
                assert!(holes.is_empty());
                Some(measure(contour))
            }
            _ => None,
        })
        .collect();
    sort(&mut out);
    out
}

/// KiCad's paste openings: its pads on the paste layers, which it reads when the layers are
/// mapped to paste. The boards set no paste margin, so an opening is the pad's own size.
fn kicad_openings(board: &Board, side: Side) -> Vec<Opening> {
    let mut out: Vec<Opening> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                ..
            } if board.layers[*layer].kind == LayerKind::Paste
                && board.layers[*layer].side == Some(side) =>
            {
                assert_eq!(*shape, PadShape::Rectangle);
                Some(Opening {
                    x: at.x,
                    y: at.y,
                    area: size_x * size_y,
                })
            }
            CopperItem::PolygonPad { layer, .. }
                if board.layers[*layer].kind == LayerKind::Paste =>
            {
                panic!("the paste pads of these boards are rectangles")
            }
            _ => None,
        })
        .collect();
    sort(&mut out);
    out
}

fn sort(openings: &mut [Opening]) {
    openings.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
}

fn compare(name: &str, format: &str, side: Side, expected: &[Opening], actual: &[Opening]) {
    assert_eq!(
        expected.len(),
        actual.len(),
        "{name} {format} {side:?}: number of paste openings\n{expected:?}\n{actual:?}"
    );
    for (e, a) in expected.iter().zip(actual) {
        assert!(
            (e.x - a.x).abs() <= 0.001 && (e.y - a.y).abs() <= 0.001,
            "{name} {format} {side:?}: center {a:?} should be {e:?}"
        );
        assert!(
            (e.area - a.area).abs() <= 0.01,
            "{name} {format} {side:?}: area {a:?} should be {e:?}"
        );
    }
}

fn read_kicad(name: &str) -> Board {
    let bytes =
        std::fs::read(fixtures().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb"))).unwrap();
    let mapping = LayerMap::parse("F.Paste=paste-top\nB.Paste=paste-bottom").unwrap();
    kicad_pcb::KiCad
        .read_mapped(&bytes, &mapping)
        .unwrap()
        .board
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
fn k10_paste_openings_agree_per_side() {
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
            let expected = kicad_openings(&kicad, side);
            seen += expected.len();
            compare(name, "IPC-2581", side, &expected, &drawn(&ipc, side));
            compare(name, "ODB++", side, &expected, &drawn(&odb, side));
        }
    }
    // k10-one-resistor 2, k10-one-bottom-resistor 2, k10-model-placements 8, 4 boards of them
    // on the bottom side included.
    assert_eq!(seen, 12);
}

#[test]
fn k10_via_fill_gerber_paste_files_have_no_openings() {
    // The saved Gerber set of this board is the only k10 Gerber set that has a KiCad file
    // beside it. The board has vias and no pads, so its two paste files hold a header and no
    // flash, and the Gerber reader (which leaves paste out with a note) draws none either.
    let name = "k10-via-fill";
    let kicad = read_kicad(name);
    let dir = fixtures().join("gerber/tests/boards/k10-via-fill");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let file_name: String = path.file_name().unwrap().to_str().unwrap().into();
        if file_name.contains("Paste") {
            let text = String::from_utf8_lossy(&bytes);
            assert!(
                !text.contains("D03*") && !text.contains("D01*"),
                "{file_name}"
            );
        }
        files.push(gerber::SetFile {
            name: file_name,
            bytes,
        });
    }
    let gerber = gerber::read_set("k10-via-fill-job.gbrjob", &files)
        .unwrap()
        .board;
    for side in [Side::Top, Side::Bottom] {
        let expected = kicad_openings(&kicad, side);
        compare(name, "Gerber", side, &expected, &drawn(&gerber, side));
        assert!(expected.is_empty());
    }
}
