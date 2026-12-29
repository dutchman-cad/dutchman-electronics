#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, LayerKind, LayerMap, LayerPurpose, Side};
use gerber::{
    read_set, read_set_for_design, read_set_for_design_mapped, read_set_mapped, set_layers_mapped,
    SetFile,
};
use std::path::Path;

const JOB: &str = "k10-all-features-job.gbrjob";
const INK: &str = "k10-all-features-F_Silkscreen.gto";

fn files() -> Vec<SetFile> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/kicad-all-features");
    std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|path| SetFile {
            name: path.file_name().unwrap().to_str().unwrap().into(),
            bytes: std::fs::read(path).unwrap(),
        })
        .collect()
}

fn geometry(items: &[Graphic], on: usize) -> Vec<Graphic> {
    items
        .iter()
        .cloned()
        .filter_map(|mut item| {
            let (Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }) = &mut item;
            if *layer != on {
                return None;
            }
            *layer = 0;
            Some(item)
        })
        .collect()
}

#[test]
fn courtyard_destinations_keep_artwork_without_creating_a_legend_file() {
    let files = files();
    for design in [false, true] {
        let expected = if design {
            read_set_for_design(JOB, &files)
        } else {
            read_set(JOB, &files)
        }
        .unwrap();
        let source = expected
            .board
            .layers
            .iter()
            .position(|l| l.name == INK)
            .unwrap();
        let geometry = geometry(&expected.board.graphics, source);
        assert!(!geometry.is_empty());
        for (role, side) in [
            ("courtyard", None),
            ("courtyard-top", Some(Side::Top)),
            ("courtyard-bottom", Some(Side::Bottom)),
        ] {
            let map = LayerMap::parse(&format!("{INK}={role}")).unwrap();
            let out = if design {
                read_set_for_design_mapped(JOB, &files, &map)
            } else {
                read_set_mapped(JOB, &files, &map)
            }
            .unwrap();
            let target = out
                .board
                .layers
                .iter()
                .position(|l| {
                    l.purpose == Some(LayerPurpose::Courtyard) && l.side == side && l.name == role
                })
                .unwrap();
            assert_eq!(out.board.layers[target].kind, LayerKind::Other);
            assert_eq!(self::geometry(&out.board.graphics, target), geometry);
            assert_eq!(out.board.copper, expected.board.copper);
            assert_eq!(out.board.outline, expected.board.outline);
            assert_eq!(out.board.components, expected.board.components);
            let listing = set_layers_mapped(&files, &map).unwrap();
            let row = listing.iter().find(|l| l.name == INK).unwrap();
            assert_eq!(row.purpose, Some(LayerPurpose::Courtyard));
            assert_eq!(row.side, side);
        }
    }
}

#[test]
fn courtyard_destinations_require_artwork_and_respect_last_override() {
    let files = files();
    let map = LayerMap::parse(&format!("{INK}=courtyard-top\n{INK}=none")).unwrap();
    assert_eq!(
        read_set_mapped(JOB, &files, &map).unwrap(),
        read_set_mapped(
            JOB,
            &files,
            &LayerMap::parse(&format!("{INK}=none")).unwrap()
        )
        .unwrap()
    );
    let map = LayerMap::parse(&format!("{JOB}=courtyard-top")).unwrap();
    assert!(read_set_mapped(JOB, &files, &map).is_err());
}
