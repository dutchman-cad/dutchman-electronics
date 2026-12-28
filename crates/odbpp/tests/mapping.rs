//! A layer mapping (`--layer`) on our own exports: the names are the matrix's, and the roles are
//! those that every other reader takes.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{CopperItem, Graphic, LayerKind, LayerMap, ReadError, ReadOutcome, Side};
use odbpp::{read_job, Job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::PathBuf;

struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn open(board: &str) -> (Folder, Job) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH)).unwrap(),
        &std::fs::read(root.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    (Folder(root), job)
}

fn mapped(board: &str, map: &str) -> Result<ReadOutcome, ReadError> {
    let (tree, job) = open(board);
    job.read_mapped(&tree, &LayerMap::parse(map).unwrap())
}

fn plain(board: &str) -> ReadOutcome {
    let (tree, job) = open(board);
    job.read(&tree).unwrap()
}

fn index(out: &ReadOutcome, name: &str) -> usize {
    out.board
        .layers
        .iter()
        .position(|l| l.name == name)
        .unwrap()
}

fn layer_of(graphic: &Graphic) -> usize {
    let (Graphic::Line { layer, .. }
    | Graphic::Arc { layer, .. }
    | Graphic::Path { layer, .. }
    | Graphic::Area { layer, .. }) = graphic;
    *layer
}

fn on(out: &ReadOutcome, name: &str) -> usize {
    let at = index(out, name);
    let graphics = &out.board.graphics;
    graphics.iter().filter(|g| layer_of(g) == at).count()
}

fn has_note(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn an_empty_mapping_and_the_same_roles_change_nothing() {
    for name in [
        "k10-one-track-arc-via",
        "k10-one-resistor",
        "k10-silkscreen",
    ] {
        let read = plain(name);
        assert_eq!(mapped(name, "").unwrap(), read);
        let same = mapped(
            name,
            "F.CU=copper-1\nB.CU=copper-2\nF.SILKSCREEN=silkscreen-top\n\
             B.SILKSCREEN=silkscreen-bottom\nF.MASK=mask-top\nB.MASK=mask-bottom",
        )
        .unwrap();
        assert_eq!(same.board, read.board, "{name}");
    }
}

/// `k10-one-track-arc-via` has a track and an arc on F.Cu, a track on B.Cu, and a through via.
#[test]
fn two_copper_layers_trade_places() {
    let read = plain("k10-one-track-arc-via");
    let swapped = mapped("k10-one-track-arc-via", "F.CU=copper-2\nB.CU=copper-1").unwrap();
    let (front, back) = (index(&read, "F.CU"), index(&read, "B.CU"));
    assert_eq!(swapped.board.copper, read.board.copper);
    assert_eq!(swapped.board.layers[front].side, Some(Side::Bottom));
    assert_eq!(swapped.board.layers[back].side, Some(Side::Top));
    assert_eq!(
        swapped.board.layers[front].position,
        read.board.layers[back].position
    );
    assert!(has_note(&swapped, "F.CU drawn as copper-2 (mapping)"));
    // Only layers trade places, so every net is still known.
    assert_eq!(swapped.board.nets_stated, read.board.nets_stated);

    // A design file keeps its layers and moves the copper: B.Cu's 0.4 mm track lies on F.Cu.
    let (tree, job) = open("k10-one-track-arc-via");
    let map = LayerMap::parse("F.CU=copper-2\nB.CU=copper-1").unwrap();
    let design = job.read_for_design(&tree, &map).unwrap();
    assert_eq!(design.board.layers[front], read.board.layers[front]);
    let widths = |wanted: usize| -> Vec<f64> {
        let copper = design.board.copper.iter();
        copper
            .filter_map(|item| match item {
                CopperItem::Track { layer, width, .. }
                | CopperItem::TrackArc { layer, width, .. }
                    if *layer == wanted =>
                {
                    Some(*width)
                }
                _ => None,
            })
            .collect()
    };
    assert_eq!(widths(front), [0.4]);
    assert_eq!(widths(back), [0.5, 0.3]);
}

#[test]
fn a_copper_layer_left_out_loses_its_tracks_and_says_so() {
    let out = mapped("k10-one-track-arc-via", "F.CU=none").unwrap();
    let front = index(&out, "F.CU");
    assert_eq!(out.board.layers[front].kind, LayerKind::Other);
    let kinds: Vec<bool> = out
        .board
        .copper
        .iter()
        .map(|item| matches!(item, CopperItem::Via { .. }))
        .collect();
    // B.Cu's track and the via, whose hole is still in the board.
    assert_eq!(kinds, [false, true]);
    assert!(has_note(
        &out,
        "2 mapped artwork objects omitted by layer role"
    ));
}

#[test]
fn copper_mask_and_paste_become_other_artwork() {
    let read = plain("k10-one-resistor");
    let openings = |out: &ReadOutcome, side| {
        let all = out.board.mask_openings.iter();
        all.filter(|o| o.side == side).count()
    };
    // The resistor's two pads, their two mask openings, and their two paste openings.
    assert_eq!(openings(&read, Side::Top), 2);
    assert_eq!(on(&read, "F.PASTE"), 2);
    let out = mapped(
        "k10-one-resistor",
        "F.CU=silkscreen-top\nF.MASK=silkscreen-bottom\nF.PASTE=mask-top",
    )
    .unwrap();
    assert_eq!(on(&out, "F.CU"), 2);
    assert_eq!(on(&out, "F.MASK"), 2);
    assert_eq!(on(&out, "F.PASTE"), 2);
    assert_eq!(openings(&out, Side::Top), 0);
    let kind = |name| {
        let layer = &out.board.layers[index(&out, name)];
        (layer.kind, layer.side)
    };
    assert_eq!(kind("F.CU"), (LayerKind::Silkscreen, Some(Side::Top)));
    assert_eq!(kind("F.MASK"), (LayerKind::Silkscreen, Some(Side::Bottom)));
    assert_eq!(kind("F.PASTE"), (LayerKind::SolderMask, Some(Side::Top)));
    assert!(out.board.copper.iter().all(|i| !matches!(
        i,
        CopperItem::Pad { layer, .. } if *layer == index(&out, "F.CU")
    )));
}

/// A documentation layer is only read when an entry names it: by its name, or by its purpose.
#[test]
fn a_documentation_layer_is_drawn_when_it_is_named() {
    let read = plain("k10-one-resistor");
    assert!(read.board.layers.iter().all(|l| l.name != "F.FAB"));
    assert!(has_note(&read, "documentation feature(s)"));
    for entry in ["F.FAB=silkscreen-top", "purpose:AssemblyTop=silkscreen-top"] {
        let out = mapped("k10-one-resistor", entry).unwrap();
        // The letters of the value, `10K`.
        assert_eq!(on(&out, "F.FAB"), 28, "{entry}");
        assert_eq!(
            out.board.layers[index(&out, "F.FAB")].kind,
            LayerKind::Silkscreen
        );
        assert!(!has_note(&out, "documentation feature(s)"), "{entry}");
    }
    let copper = mapped("k10-one-resistor", "F.FAB=copper-1").unwrap();
    assert!(!copper.board.nets_stated, "artwork has no net");
}

#[test]
fn wrong_names_and_roles_are_refused_with_the_reason() {
    let said = |map: &str| {
        mapped("k10-one-thru-hole-pads", map)
            .unwrap_err()
            .to_string()
    };
    let unknown = said("Top Layer=none");
    assert!(
        unknown.contains("layer mapping: no layer named Top Layer; available layers: COMP_+_TOP, "),
        "{unknown}"
    );
    assert!(unknown.contains("DRILL_PLATED_F.CU-B.CU"), "{unknown}");
    for (map, words) in [
        ("f.cu=none", "no layer named f.cu"),
        ("F.CU=copper-9", "no copper layer 9"),
        (
            "EDGE.CUTS=silkscreen-top",
            "EDGE.CUTS is the board edge and keeps its role",
        ),
        (
            "DRILL_PLATED_F.CU-B.CU=none",
            "holds the drilled holes and keeps its role",
        ),
        ("COMP_+_TOP=none", "holds the parts and keeps its role"),
        (
            "DIELECTRIC_1=none",
            "holds a sheet of the stack and keeps its role",
        ),
        ("F.CU=plated-holes", "unknown layer role plated-holes"),
    ] {
        let got = said(map);
        assert!(got.contains(words), "{map}: {got}");
    }
}

#[test]
fn the_listing_shows_the_roles_after_the_mapping() {
    let (_, job) = open("k10-one-resistor");
    let mut listed = job.layer_listing();
    let map = LayerMap::parse(
        "F.CU=copper-2\nB.CU=copper-1\nF.FAB=silkscreen-top\nF.MASK=none\nB.PASTE=paste-bottom",
    )
    .unwrap();
    job.map_listing(&mut listed, &map).unwrap();
    let role = |name: &str| {
        let row = listed.iter().find(|l| l.name == name).unwrap();
        (row.drawn_as.name(), row.side)
    };
    assert_eq!(role("F.CU"), ("copper-2".into(), Some(Side::Bottom)));
    assert_eq!(role("B.CU"), ("copper-1".into(), Some(Side::Top)));
    assert_eq!(role("F.FAB"), ("silkscreen-top".into(), Some(Side::Top)));
    assert_eq!(role("F.MASK"), ("left-out".into(), Some(Side::Top)));
    assert_eq!(role("B.PASTE"), ("paste-bottom".into(), Some(Side::Bottom)));
    assert_eq!(role("EDGE.CUTS"), ("outline".into(), None));
    let refused = job.map_listing(&mut listed, &LayerMap::parse("X=none").unwrap());
    assert!(refused
        .unwrap_err()
        .to_string()
        .contains("no layer named X"));
}
