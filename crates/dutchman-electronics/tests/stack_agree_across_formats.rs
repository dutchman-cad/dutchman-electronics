//! We compare physical stacks from our CC0 boards and their fabrication exports.
#![cfg(all(
    feature = "kicad",
    feature = "odbpp",
    feature = "ipc2581",
    feature = "gerber"
))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Board, InputFormat, Layer, LayerKind, ReadError};
use odbpp::Tree as _;
use std::path::{Path, PathBuf};

struct Folder(PathBuf);
impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        let path = self.0.join(path);
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = std::fs::read(path).unwrap();
        if bytes.len() > most {
            return Err(ReadError::TooLarge { bytes: bytes.len() });
        }
        Ok(Some(bytes))
    }

    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn copper(board: &Board) -> Vec<&Layer> {
    board
        .layers
        .iter()
        // A layer standing for all copper at once (KiCad's `*.Cu`, or a reader's layer for
        // through-board items) has neither a face nor a place in the stack.
        .filter(|l| {
            matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                && l.name != "*.Cu"
                && (l.side.is_some() || l.position.is_some())
        })
        .collect()
}

fn near(actual: f64, expected: f64, context: &str) {
    assert!(
        (actual - expected).abs() <= 0.001,
        "{context}: {actual} != {expected}"
    );
}

fn compare(reference: &Board, actual: &Board, context: &str, rounded: bool, gerber: bool) {
    let a = copper(actual);
    let r = copper(reference);
    let names = |l: &[&Layer]| l.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
    assert_eq!(
        a.len(),
        r.len(),
        "{context}: copper count {:?} versus {:?}",
        names(&a),
        names(&r)
    );
    for (i, (a, r)) in a.iter().zip(&r).enumerate() {
        assert_eq!(a.side, r.side, "{context}: copper side {i}");
        // Gerber outer layers use file names; inner names still identify their order.
        if !gerber || a.side.is_none() {
            assert_eq!(
                a.name.to_ascii_lowercase(),
                r.name.to_ascii_lowercase(),
                "{context}: copper order {i}"
            );
        }
        let at = a.position.unwrap().thickness;
        let rt = r.position.unwrap().thickness;
        // The k10-via-fill ODB++ attrlists write every 0.035 mm copper as 0.03 mm.
        near(at, rt - if rounded { 0.005 } else { 0.0 }, context);
    }
    // The neutral model represents dielectrics as gaps between consecutive copper bands.
    for (a, r) in a.windows(2).zip(r.windows(2)) {
        let gap = |pair: &[&Layer]| {
            let top = pair[0].position.unwrap();
            pair[1].position.unwrap().depth - top.depth - top.thickness
        };
        near(gap(a), gap(r), context);
    }
    let astack = actual.stack.as_ref().unwrap();
    let rstack = reference.stack.as_ref().unwrap();
    for (a, r) in astack.mask.iter().zip(rstack.mask) {
        near(*a, r, context);
    }
    // Four rounded copper layers remove 0.020 mm from this export's total.
    let loss = if rounded { 0.005 * r.len() as f64 } else { 0.0 };
    near(
        actual.thickness.unwrap(),
        reference.thickness.unwrap() - loss,
        context,
    );
    // Only inner copper belongs to the substrate body.
    let body_loss = if rounded {
        0.005 * r.len().saturating_sub(2) as f64
    } else {
        0.0
    };
    near(astack.body_top, rstack.body_top - body_loss, context);
}

#[test]
fn k10_stacks_agree_across_formats() {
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
        let reference = kicad_pcb::KiCad
            .read(
                &std::fs::read(root().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb")))
                    .unwrap(),
            )
            .unwrap()
            .board;
        let ipc = ipc2581::Ipc2581
            .read(&std::fs::read(root().join(format!("ipc2581/tests/boards/{name}.xml"))).unwrap())
            .unwrap()
            .board;
        compare(&reference, &ipc, &format!("{name} IPC-2581"), false, false);
        let folder = Folder(root().join(format!("odbpp/tests/boards/{name}")));
        let job = odbpp::read_job(
            &folder.file("misc/info", usize::MAX).unwrap().unwrap(),
            &folder.file("matrix/matrix", usize::MAX).unwrap().unwrap(),
        )
        .unwrap();
        let odb = job.read(&folder).unwrap().board;
        compare(
            &reference,
            &odb,
            &format!("{name} ODB++"),
            name == "k10-via-fill",
            false,
        );
        // This is the k10 board with a committed Gerber job export alongside both other exports.
        if name == "k10-via-fill" {
            let files: Vec<_> = std::fs::read_dir(root().join("gerber/tests/boards/k10-via-fill"))
                .unwrap()
                .map(|e| {
                    let e = e.unwrap();
                    gerber::SetFile {
                        name: e.file_name().to_string_lossy().into_owned(),
                        bytes: std::fs::read(e.path()).unwrap(),
                    }
                })
                .collect();
            let gerber = gerber::read_set("k10-via-fill-job.gbrjob", &files)
                .unwrap()
                .board;
            compare(&reference, &gerber, "k10-via-fill Gerber", false, true);
        }
    }
}
