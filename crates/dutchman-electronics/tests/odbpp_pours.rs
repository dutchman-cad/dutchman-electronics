//! Compare saved copper surfaces in our original CC0 exports with their source filled zones.
#![cfg(all(feature = "odbpp", feature = "kicad"))]

use board_model::{Board, CopperItem, InputFormat, LayerKind, ReadError, Side};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Folder(PathBuf);

impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(ReadError::Invalid(error.to_string())),
        }
    }

    fn head(&self, path: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

#[derive(Debug, Default)]
struct Fill {
    area: f64,
    islands: usize,
}

/// A copper layer's place in the stack, the same in every format: readers number their
/// layers differently (KiCad's F.Cu is not layer 0), so we compare by face, then by inner order.
fn copper_place(board: &Board, layer: usize) -> String {
    let Some(this) = board.layers.get(layer) else {
        return format!("missing layer {layer}");
    };
    match this.side {
        Some(Side::Top) => "top".into(),
        Some(Side::Bottom) => "bottom".into(),
        None => {
            let inner = board
                .layers
                .iter()
                .take(layer)
                .filter(|l| {
                    l.side.is_none() && matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                })
                .count();
            format!("inner {}", inner + 1)
        }
    }
}

// Keep layers separate as well as nets: moving a pour between layers must fail too.
fn fills(board: &Board) -> BTreeMap<(String, Option<String>), Fill> {
    let mut fills = BTreeMap::new();
    for item in &board.copper {
        if let CopperItem::Region {
            layer,
            contour,
            holes,
            net,
        } = item
        {
            let fill: &mut Fill = fills
                .entry((copper_place(board, *layer), net.clone()))
                .or_default();
            fill.area += odbpp::signed_area(contour).abs()
                - holes
                    .iter()
                    .map(|h| odbpp::signed_area(h).abs())
                    .sum::<f64>();
            fill.islands += 1;
        }
    }
    fills
}

#[test]
fn every_shared_k10_export_matches_its_source_filled_zones() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut compared = 0;
    let mut surfaces = 0;
    for entry in std::fs::read_dir(root.join("odbpp/tests/boards"))? {
        let path = entry?.path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("board name")?;
        if !name.starts_with("k10-") {
            continue;
        }
        let source = root
            .join("kicad-pcb/tests/boards")
            .join(format!("{name}.kicad_pcb"));
        if !source.is_file() {
            continue;
        }
        let job = odbpp::read_job(
            &std::fs::read(path.join(odbpp::INFO_PATH))?,
            &std::fs::read(path.join(odbpp::MATRIX_PATH))?,
        )?;
        let exported = job.read(&Folder(path.clone()))?;
        let original = kicad_pcb::KiCad.read(&std::fs::read(source)?)?;
        let actual = fills(&exported.board);
        let expected = fills(&original.board);
        assert_eq!(
            actual.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "{name}"
        );
        for (key, expected) in &expected {
            let actual = actual.get(key).ok_or("missing fill")?;
            assert_eq!(actual.islands, expected.islands, "{name} {key:?}");
            // Hole counts are not compared: the export draws a clearance as a cut-in from the
            // outline (k10-one-zone's f.cu `OS 105.0 -114.911304`), where KiCad saves a hole.
            // The area below still checks that the same copper is cleared.
            // Areas come from saved OS coordinates and filled_polygon points, not design bounds.
            // The via-fill export rounds to 0.01 mm; compare within the requested 0.01 mm².
            assert!(
                (actual.area - expected.area).abs() <= 0.01,
                "{name} {key:?}: {actual:?} != {expected:?}"
            );
            surfaces += actual.islands;
        }
        compared += 1;
    }
    // These counts come from the shared fixture directories and their S records.
    assert_eq!(compared, 12);
    assert_eq!(surfaces, 5);
    Ok(())
}
