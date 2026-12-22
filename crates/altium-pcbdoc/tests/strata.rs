//! The sheets of the layer stack (`Board::strata`) against the stacks in tests/boards/README.txt.
//! The board without a thickness is made here, by renaming one key of a test board.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{InputFormat, ReadOutcome, Stratum, StratumKind};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use StratumKind::{Copper, Dielectric, SolderMask};

fn boards() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards")
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(boards().join(format!("{name}.PcbDoc"))).unwrap()
}

fn read(name: &str) -> ReadOutcome {
    Altium.read(&file(name)).unwrap()
}

/// `name` with every `from` in `/Board6/Data` replaced by the equally long `to`.
fn renamed(name: &str, from: &str, to: &str) -> ReadOutcome {
    assert_eq!(from.len(), to.len());
    let mut container = cfb::CompoundFile::open(Cursor::new(file(name))).unwrap();
    let mut data = Vec::new();
    container
        .open_stream("/Board6/Data")
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    let found: Vec<usize> = data
        .windows(from.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == from.as_bytes())
        .map(|(at, _)| at)
        .collect();
    assert!(!found.is_empty(), "{from}");
    for at in found {
        data[at..at + to.len()].copy_from_slice(to.as_bytes());
    }
    container
        .create_stream("/Board6/Data")
        .unwrap()
        .write_all(&data)
        .unwrap();
    container.flush().unwrap();
    Altium.read(&container.into_inner().into_inner()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn total(strata: &[Stratum]) -> f64 {
    strata.iter().map(|s| s.thickness).sum()
}

/// Compares the sheets of a board with the kinds, names, and thicknesses of README.txt.
fn check(name: &str, wanted: &[(StratumKind, &str, f64)], sum: f64) -> Vec<Stratum> {
    let board = read(name).board;
    assert_eq!(board.strata.len(), wanted.len(), "{name}");
    for (sheet, (kind, called, thickness)) in board.strata.iter().zip(wanted) {
        assert_eq!(
            (sheet.kind, sheet.name.as_str()),
            (*kind, *called),
            "{name}"
        );
        assert!(near(sheet.thickness, *thickness), "{name}: {sheet:?}");
        // A copper sheet names its layer, and no other sheet names one.
        let layer = sheet.layer.map(|i| board.layers[i].name.as_str());
        assert_eq!(layer, (*kind == Copper).then_some(*called), "{name}");
    }
    assert!(near(total(&board.strata), sum), "{name}");
    board.strata
}

#[test]
fn two_layers() {
    let strata = check(
        "one-track",
        &[
            (SolderMask, "Top Solder", 0.010),
            (Copper, "Top Layer", 0.035),
            (Dielectric, "Dielectric 1", 1.510),
            (Copper, "Bottom Layer", 0.035),
            (SolderMask, "Bottom Solder", 0.010),
        ],
        1.6,
    );
    // README.txt: FR-4, Dk 4.8. Copper has neither.
    assert_eq!(strata[2].material.as_deref(), Some("FR-4"));
    assert!(near(strata[2].dielectric_constant.unwrap(), 4.8));
    assert_eq!(strata[1].material, None);
    assert_eq!(strata[1].dielectric_constant, None);
}

#[test]
fn four_layers_with_and_without_planes() {
    for name in ["four-layer", "four-layer-planes"] {
        check(
            name,
            &[
                (SolderMask, "Top Solder", 0.010),
                (Copper, "Top Layer", 0.035),
                (Dielectric, "Dielectric 2", 0.071),
                (Copper, "Layer 1", 0.035),
                (Dielectric, "Dielectric 1", 1.510),
                (Copper, "Layer 2", 0.035),
                (Dielectric, "Dielectric 3", 0.071),
                (Copper, "Bottom Layer", 0.035),
                (SolderMask, "Bottom Solder", 0.010),
            ],
            1.812,
        );
    }
}

#[test]
fn a_rigid_flex_board_gives_the_stack_it_is_read_with() {
    // Dielectric 2 is only in the Flex stack; the board is read with Board Layer Stack.
    for (name, core, sum) in [("rigid-flex", 1.510, 1.6), ("flex", 0.100, 0.19)] {
        check(
            name,
            &[
                (SolderMask, "Top Solder", 0.010),
                (Copper, "Top Layer", 0.035),
                (Dielectric, "Dielectric 1", core),
                (Copper, "Bottom Layer", 0.035),
                (SolderMask, "Bottom Solder", 0.010),
            ],
            sum,
        );
    }
}

fn visit(folder: &Path, seen: &mut usize) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit(&path, seen);
        } else if path.extension().is_some_and(|e| e == "PcbDoc") {
            let board = Altium.read(&std::fs::read(&path).unwrap()).unwrap().board;
            let label = path.display();
            assert!(!board.strata.is_empty(), "{label}");
            let thickness = board.thickness.unwrap();
            assert!(near(total(&board.strata), thickness), "{label}");
            // Every copper layer lies where the sheets above it end.
            let mut depth = 0.0;
            for sheet in &board.strata {
                if let Some(layer) = sheet.layer {
                    let position = board.layers[layer].position.unwrap();
                    assert!(near(position.depth, depth), "{label}: {sheet:?}");
                    assert!(near(position.thickness, sheet.thickness), "{label}");
                }
                depth += sheet.thickness;
            }
            *seen += 1;
        }
    }
}

#[test]
fn the_sheets_of_every_board_fill_its_thickness() {
    let mut seen = 0;
    visit(&boards(), &mut seen);
    assert!(seen > 100, "{seen}");
}

#[test]
fn a_missing_thickness_leaves_no_sheets_and_a_note() {
    let whole = read("one-track");
    let part = renamed(
        "one-track",
        "V9_STACK_LAYER4_DIELHEIGHT",
        "V9_STACK_LAYER4_DIELHEIGHX",
    );
    assert!(part.board.strata.is_empty());
    let new: Vec<_> = part
        .notes
        .iter()
        .filter(|n| !whole.notes.contains(n))
        .map(|n| n.message.as_str())
        .collect();
    assert_eq!(
        new,
        ["the material sheets of the layer stack were omitted: \"Dielectric 1\" has no thickness"]
    );
}
