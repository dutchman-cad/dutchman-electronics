#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, LayerKind, LayerMap, LayerPurpose, ReadError, Side};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::PathBuf;

struct Folder(PathBuf);
impl Tree for Folder {
    fn file(&self, name: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(name)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }

    fn head(&self, name: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(name, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

fn geometry(items: &[Graphic]) -> Vec<Graphic> {
    items
        .iter()
        .cloned()
        .map(|mut item| {
            let (Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }) = &mut item;
            *layer = 0;
            item
        })
        .collect()
}

#[test]
fn courtyard_destinations_keep_document_geometry_and_listing_sides() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/boards/k10-silkscreen");
    let mut job = read_job(
        &std::fs::read(root.join(INFO_PATH)).unwrap(),
        &std::fs::read(root.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    let tree = Folder(root);
    let expected = job.read(&tree).unwrap();
    assert!(!expected.board.graphics.is_empty());
    // Only the matrix role changes; all feature geometry still comes from the CC0 export.
    job.matrix
        .layers
        .iter_mut()
        .find(|l| l.name == "F.SILKSCREEN")
        .unwrap()
        .kind = "DOCUMENT".into();
    for (role, side) in [
        ("courtyard", None),
        ("courtyard-top", Some(Side::Top)),
        ("courtyard-bottom", Some(Side::Bottom)),
    ] {
        let map = LayerMap::parse(&format!("F.SILKSCREEN={role}")).unwrap();
        for design in [false, true] {
            let out = if design {
                job.read_for_design(&tree, &map)
            } else {
                job.read_mapped(&tree, &map)
            }
            .unwrap();
            // A design keeps its own layers: the artwork moves to its courtyard of that side.
            let layer = out
                .board
                .layers
                .iter()
                .position(|l| {
                    if design {
                        l.purpose == Some(LayerPurpose::Courtyard) && l.side == side
                    } else {
                        l.name == "F.SILKSCREEN"
                    }
                })
                .unwrap();
            assert_eq!(out.board.layers[layer].kind, LayerKind::Other);
            assert_eq!(
                out.board.layers[layer].purpose,
                Some(LayerPurpose::Courtyard)
            );
            assert_eq!(out.board.layers[layer].side, side);
            assert_eq!(
                geometry(&out.board.graphics),
                geometry(&expected.board.graphics)
            );
            assert!(out.board.graphics.iter().all(|g| match g {
                Graphic::Line { layer: at, .. }
                | Graphic::Arc { layer: at, .. }
                | Graphic::Path { layer: at, .. }
                | Graphic::Area { layer: at, .. } => *at == layer,
            }));
            assert_eq!(out.board.outline, expected.board.outline);
            assert_eq!(out.board.copper, expected.board.copper);
        }
        let mut listing = job.layer_listing();
        job.map_listing(&mut listing, &map).unwrap();
        let row = listing.iter().find(|l| l.name == "F.SILKSCREEN").unwrap();
        assert_eq!(row.purpose, Some(LayerPurpose::Courtyard));
        assert_eq!(row.role_source.as_deref(), Some("mapping"));
        assert_eq!(row.side, side);
    }
    let map = LayerMap::parse("F.SILKSCREEN=courtyard-top\nF.SILKSCREEN=none").unwrap();
    assert!(job
        .read_mapped(&tree, &map)
        .unwrap()
        .board
        .graphics
        .is_empty());
}
