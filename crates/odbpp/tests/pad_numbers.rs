//! Pin names of copper pads against the numbers in the source boards' README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{CopperItem, ReadError};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::{Path, PathBuf};

struct Folder(PathBuf);
impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

#[test]
fn pads_keep_their_pin_names_on_every_layer() {
    for (name, expected) in [
        (
            "k10-one-resistor",
            [(124.2, Some("1")), (125.8, Some("2"))].as_slice(),
        ),
        (
            "k10-one-thru-hole-pads",
            [(120.0, Some("1")), (125.0, Some("2")), (130.0, None)].as_slice(),
        ),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards")
            .join(name);
        let job = read_job(
            &std::fs::read(root.join(INFO_PATH)).unwrap(),
            &std::fs::read(root.join(MATRIX_PATH)).unwrap(),
        )
        .unwrap();
        let out = job.read(&Folder(root)).unwrap();
        for (x, number) in expected {
            let pads: Vec<_> = out
                .board
                .copper
                .iter()
                .filter(|c| {
                    matches!(c, CopperItem::Pad { at, .. }
                        if (at.x - x).abs() <= 0.001 && (at.y + 115.0).abs() <= 0.001)
                })
                .collect();
            assert!(!pads.is_empty(), "{name}: no pad at {x}");
            for pad in pads {
                assert_eq!(pad.pad_number(), *number, "{name}: {x}");
            }
        }
    }
}
