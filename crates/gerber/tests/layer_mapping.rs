//! The layer listing and layer mapping of the Gerber reader, on the fab outputs of our own test
//! boards (tests/boards).

#![allow(clippy::panic)]

use std::path::Path;

use board_model::{
    CopperItem, DrawnAs, Graphic, LayerKind, LayerListing, LayerMap, ReadError, ReadOutcome,
    Severity, Side,
};
use gerber::{read_set, read_set_mapped, set_layers, set_layers_mapped, SetFile};

const KICAD: &str = "kicad-all-features";
const JOB: &str = "k10-all-features-job.gbrjob";
const F_CU: &str = "k10-all-features-F_Cu.gtl";
const IN1: &str = "k10-all-features-In1_Cu.g1";
const IN2: &str = "k10-all-features-In2_Cu.g2";
const B_CU: &str = "k10-all-features-B_Cu.gbl";
const F_SILK: &str = "k10-all-features-F_Silkscreen.gto";
const B_SILK: &str = "k10-all-features-B_Silkscreen.gbo";
const F_MASK: &str = "k10-all-features-F_Mask.gts";
const B_MASK: &str = "k10-all-features-B_Mask.gbs";
const F_PASTE: &str = "k10-all-features-F_Paste.gtp";
const B_PASTE: &str = "k10-all-features-B_Paste.gbp";
const EDGE: &str = "k10-all-features-Edge_Cuts.gm1";
const TOP_POS: &str = "k10-all-features-top-pos.gbr";
const BOTTOM_POS: &str = "k10-all-features-bottom-pos.gbr";

fn folder(name: &str) -> Vec<SetFile> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let mut files: Vec<SetFile> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| SetFile {
            name: e.file_name().to_string_lossy().into_owned(),
            bytes: std::fs::read(e.path()).unwrap_or_default(),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn map(text: &str) -> LayerMap {
    LayerMap::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn base() -> ReadOutcome {
    read_set(JOB, &folder(KICAD)).unwrap_or_else(|e| panic!("{e}"))
}

fn mapped(text: &str) -> ReadOutcome {
    read_set_mapped(JOB, &folder(KICAD), &map(text)).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn mapped_error(text: &str) -> String {
    match read_set_mapped(JOB, &folder(KICAD), &map(text)) {
        Err(ReadError::Invalid(message)) => message,
        Err(other) => panic!("{text}: {other}"),
        Ok(_) => panic!("{text}: read"),
    }
}

fn listing<'a>(all: &'a [LayerListing], name: &str) -> &'a LayerListing {
    all.iter()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("{name} is not listed"))
}

fn layer_of(out: &ReadOutcome, name: &str) -> Option<usize> {
    out.board.layers.iter().position(|l| l.name == name)
}

fn areas_on(out: &ReadOutcome, name: &str) -> usize {
    let Some(index) = layer_of(out, name) else {
        return 0;
    };
    out.board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Area { layer, .. } if *layer == index))
        .count()
}

fn regions_on(out: &ReadOutcome, index: usize) -> usize {
    out.board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Region { layer, .. } if *layer == index))
        .count()
}

fn openings(out: &ReadOutcome, side: Side) -> usize {
    out.board
        .mask_openings
        .iter()
        .filter(|m| m.side == side)
        .count()
}

fn has_note(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

#[test]
fn the_listing_names_every_file_with_its_role_side_and_counts() {
    let all = set_layers(&folder(KICAD)).unwrap_or_else(|e| panic!("{e}"));
    let expected = [
        (F_CU, DrawnAs::Copper(Some(1)), Some(Side::Top)),
        (IN1, DrawnAs::Copper(Some(2)), None),
        (IN2, DrawnAs::Copper(Some(3)), None),
        (B_CU, DrawnAs::Copper(Some(4)), Some(Side::Bottom)),
        (
            F_SILK,
            DrawnAs::Silkscreen(Some(Side::Top)),
            Some(Side::Top),
        ),
        (
            B_SILK,
            DrawnAs::Silkscreen(Some(Side::Bottom)),
            Some(Side::Bottom),
        ),
        (F_MASK, DrawnAs::Mask(Side::Top), Some(Side::Top)),
        (B_MASK, DrawnAs::Mask(Side::Bottom), Some(Side::Bottom)),
        (EDGE, DrawnAs::Outline, None),
        (F_PASTE, DrawnAs::LeftOut, Some(Side::Top)),
        (B_PASTE, DrawnAs::LeftOut, Some(Side::Bottom)),
        (TOP_POS, DrawnAs::LeftOut, Some(Side::Top)),
        (BOTTOM_POS, DrawnAs::LeftOut, Some(Side::Bottom)),
    ];
    for (name, drawn_as, side) in expected {
        let l = listing(&all, name);
        assert_eq!(l.drawn_as, drawn_as, "{name}");
        assert_eq!(l.side, side, "{name}");
        assert_eq!(l.role_source.as_deref(), Some("attribute"), "{name}");
    }
    // The job file lists no layer, and the order is the order of the files.
    assert!(all.iter().all(|l| l.name != JOB));
    let names: Vec<&str> = all.iter().map(|l| l.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted);
    assert!(listing(&all, EDGE).counts.total() > 0);
    assert!(listing(&all, F_CU).counts.pads > 0);
    assert!(listing(&all, F_SILK).counts.total() > listing(&all, B_SILK).counts.total());
}

#[test]
fn without_attributes_the_listing_says_the_role_came_from_the_name() {
    let all = set_layers(&folder("kicad-all-features-plain")).unwrap_or_else(|e| panic!("{e}"));
    for (name, drawn_as) in [
        ("k10-all-features-F_Cu.gtl", DrawnAs::Copper(Some(1))),
        ("k10-all-features-In1_Cu.g1", DrawnAs::Copper(Some(2))),
        ("k10-all-features-In2_Cu.g2", DrawnAs::Copper(Some(3))),
        ("k10-all-features-B_Cu.gbl", DrawnAs::Copper(Some(4))),
        ("k10-all-features-Edge_Cuts.gm1", DrawnAs::Outline),
        ("k10-all-features-F_Mask.gts", DrawnAs::Mask(Side::Top)),
    ] {
        let l = listing(&all, name);
        assert_eq!(l.drawn_as, drawn_as, "{name}");
        assert_eq!(l.role_source.as_deref(), Some("file name"), "{name}");
    }
    // A file whose name says nothing has no role and no source.
    for name in [
        "k10-all-features-F_Courtyard.gbr",
        "k10-all-features-User_1.gbr",
    ] {
        let l = listing(&all, name);
        assert_eq!(l.drawn_as, DrawnAs::LeftOut, "{name}");
        assert_eq!(l.side, None, "{name}");
        assert_eq!(l.role_source, None, "{name}");
    }
}

fn agrees(set: &str, entry: &str) {
    let files = folder(set);
    let all = set_layers(&files).unwrap_or_else(|e| panic!("{e}"));
    let out = read_set(entry, &files).unwrap_or_else(|e| panic!("{e}"));
    let mut seen = 0;
    for l in &all {
        let layer = layer_of(&out, &l.name);
        match l.drawn_as {
            DrawnAs::Copper(Some(n)) => {
                let index = n.checked_sub(1).unwrap_or(usize::MAX);
                let read = out
                    .board
                    .layers
                    .get(index)
                    .unwrap_or_else(|| panic!("{}: no copper layer {n}", l.name));
                assert!(
                    matches!(read.kind, LayerKind::Copper | LayerKind::Plane),
                    "{}",
                    l.name
                );
                assert_eq!(read.side, l.side, "{}", l.name);
                seen += 1;
            }
            DrawnAs::Silkscreen(_) | DrawnAs::Mask(_) => {
                let read = layer
                    .and_then(|i| out.board.layers.get(i))
                    .unwrap_or_else(|| panic!("{} is not a layer of the read", l.name));
                assert!(
                    matches!(read.kind, LayerKind::Silkscreen | LayerKind::SolderMask),
                    "{}",
                    l.name
                );
                assert_eq!(read.side, l.side, "{}", l.name);
                seen += 1;
            }
            DrawnAs::Outline => {
                let read = layer
                    .and_then(|i| out.board.layers.get(i))
                    .unwrap_or_else(|| panic!("{} is not a layer of the read", l.name));
                assert_eq!(read.kind, LayerKind::Outline, "{}", l.name);
                seen += 1;
            }
            DrawnAs::LeftOut if l.kind.is_none() => {
                assert!(layer.is_none(), "{} is left out but read", l.name);
            }
            _ => {}
        }
    }
    assert!(seen >= 8, "{set}: only {seen} listed layers matched");
}

#[test]
fn the_listing_and_the_read_agree() {
    agrees(KICAD, JOB);
    agrees("kicad-all-features-plain", "k10-all-features-F_Cu.gtl");
    agrees("altium-all-features", "all-features_Profile.gbr");
}

#[test]
fn an_empty_mapping_changes_nothing_and_notes_nothing() {
    let files = folder(KICAD);
    let plain = read_set(JOB, &files).unwrap_or_else(|e| panic!("{e}"));
    let empty =
        read_set_mapped(JOB, &files, &LayerMap::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(plain.board, empty.board);
    assert_eq!(plain.notes, empty.notes);
    assert_eq!(
        set_layers(&files).unwrap_or_else(|e| panic!("{e}")),
        set_layers_mapped(&files, &LayerMap::default()).unwrap_or_else(|e| panic!("{e}"))
    );
}

#[test]
fn silkscreen_moves_to_the_other_face_with_its_geometry() {
    let plain = base();
    let top = areas_on(&plain, F_SILK);
    assert!(top > 0);
    let out = mapped(&format!(
        "{F_SILK}=silkscreen-bottom\n{B_SILK}=silkscreen-top"
    ));
    for (name, side, areas) in [
        (F_SILK, Side::Bottom, top),
        (B_SILK, Side::Top, areas_on(&plain, B_SILK)),
    ] {
        let index = layer_of(&out, name).unwrap_or_else(|| panic!("{name} is not a layer"));
        assert_eq!(out.board.layers[index].kind, LayerKind::Silkscreen);
        assert_eq!(out.board.layers[index].side, Some(side), "{name}");
        assert_eq!(areas_on(&out, name), areas, "{name}");
    }
    assert!(has_note(
        &out,
        Severity::Info,
        &format!("{F_SILK} drawn as silkscreen-bottom (mapping)")
    ));
}

#[test]
fn a_dropped_layer_leaves_its_geometry_out_and_a_note() {
    let out = mapped(&format!("{B_SILK}=none"));
    assert_eq!(layer_of(&out, B_SILK), None);
    assert_eq!(areas_on(&out, B_SILK), 0);
    assert!(areas_on(&out, F_SILK) > 0);
    assert!(has_note(
        &out,
        Severity::Info,
        &format!("{B_SILK} drawn as none (mapping)")
    ));
    assert!(has_note(&out, Severity::Info, "not read (other"));

    let out = mapped(&format!("{EDGE}=none"));
    assert_eq!(layer_of(&out, EDGE), None);
    assert!(has_note(&out, Severity::Warning, "has no profile"));

    let out = mapped(&format!("{IN2}=none"));
    assert!(has_note(
        &out,
        Severity::Warning,
        "no file for copper layer(s) L3"
    ));
    // The stack keeps its four layers, the dropped one empty.
    assert_eq!(regions_on(&out, 2), 0);
    assert_eq!(out.board.layers[2].name, "In2.Cu");
}

#[test]
fn mask_openings_move_to_the_other_face() {
    let plain = base();
    let (top, bottom) = (openings(&plain, Side::Top), openings(&plain, Side::Bottom));
    assert!(top > 0 && bottom > 0);
    let out = mapped(&format!("{F_MASK}=mask-bottom\n{B_MASK}=none"));
    assert_eq!(openings(&out, Side::Top), 0);
    assert_eq!(openings(&out, Side::Bottom), top);
    let out = mapped(&format!("{F_MASK}=mask-bottom\n{B_MASK}=mask-top"));
    assert_eq!(openings(&out, Side::Top), bottom);
    assert_eq!(openings(&out, Side::Bottom), top);
}

#[test]
fn copper_layers_swap_places_in_the_stack() {
    let plain = base();
    let (one, two) = (regions_on(&plain, 1), regions_on(&plain, 2));
    assert!(one + two > 0);
    let out = mapped(&format!("{IN1}=copper-3\n{IN2}=copper-2"));
    assert_eq!(regions_on(&out, 1), two);
    assert_eq!(regions_on(&out, 2), one);
    assert_eq!(out.board.layers.len(), plain.board.layers.len());
}

#[test]
fn artwork_of_another_kind_can_be_drawn_as_silkscreen_or_the_outline() {
    let out = mapped(&format!("{F_SILK}=none\n{F_PASTE}=silkscreen-top"));
    let index = layer_of(&out, F_PASTE).unwrap_or_else(|| panic!("no layer for the paste file"));
    assert_eq!(out.board.layers[index].kind, LayerKind::Silkscreen);
    assert_eq!(out.board.layers[index].side, Some(Side::Top));
    assert!(areas_on(&out, F_PASTE) > 0);

    let out = mapped(&format!("{EDGE}=silkscreen-bottom\n{B_SILK}=none"));
    assert!(areas_on(&out, EDGE) > 0);
    assert!(has_note(&out, Severity::Warning, "has no profile"));
}

#[test]
fn two_files_in_one_role_are_refused() {
    assert!(mapped_error(&format!("{B_SILK}=silkscreen-top")).contains("top legend"));
    assert!(mapped_error(&format!("{F_CU}=copper-2")).contains("copper layer L2"));
}

#[test]
fn the_last_entry_for_a_file_wins() {
    let plain = base();
    let out = mapped(&format!("{B_SILK}=none\n{B_SILK}=silkscreen-bottom"));
    assert_eq!(areas_on(&out, B_SILK), areas_on(&plain, B_SILK));
    // One note, for the entry that was applied.
    let notes: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.message.contains("(mapping)"))
        .collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].message.contains("silkscreen-bottom"));

    let out = mapped(&format!("{B_SILK}=silkscreen-bottom\n{B_SILK}=none"));
    assert_eq!(layer_of(&out, B_SILK), None);
}

#[test]
fn unknown_files_and_unusable_roles_are_errors() {
    let files = folder(KICAD);
    assert!(LayerMap::parse("x=no-such-role").is_err());
    assert!(mapped_error("typo.gbr=silkscreen-top").contains("unknown layer typo.gbr"));
    // A role the reader cannot give a file: a copper layer past the stack's start, a hole role
    // for artwork, an artwork role for a drill.
    let bad = LayerMap(vec![(F_SILK.into(), "copper-0".into())]);
    assert!(read_set_mapped(JOB, &files, &bad).is_err());
    assert!(mapped_error(&format!("{F_SILK}=copper-x")).contains("unsupported Gerber role"));
    assert!(mapped_error(&format!("{F_SILK}=plated-holes")).contains("not a drill file"));
    assert!(mapped_error("k10-all-features-PTH.drl=silkscreen-top").contains("drill file"));
    assert!(mapped_error(&format!("{JOB}=none")).contains("not an artwork layer"));
}

#[test]
fn a_purpose_matches_no_gerber_file_and_is_a_note() {
    let out = mapped("purpose:Courtyard=silkscreen-top");
    assert!(has_note(
        &out,
        Severity::Info,
        "no layer on this board matches purpose:Courtyard"
    ));
    assert_eq!(out.board, base().board);
}

#[test]
fn drills_take_their_plating_from_the_mapping() {
    let files = folder("kicad-all-features-plain");
    let drill = "k10-all-features.drl";
    let plain = set_layers(&files).unwrap_or_else(|e| panic!("{e}"));
    assert!(plain.iter().all(|l| l.name != drill));
    for (role, drawn_as) in [
        ("plated-holes", DrawnAs::PlatedHoles),
        ("unplated-holes", DrawnAs::UnplatedHoles),
        ("none", DrawnAs::LeftOut),
    ] {
        let all = set_layers_mapped(&files, &map(&format!("{drill}={role}")))
            .unwrap_or_else(|e| panic!("{e}"));
        let l = listing(&all, drill);
        assert_eq!(l.drawn_as, drawn_as, "{role}");
        assert_eq!(l.kind.as_deref(), Some("drill"));
        assert!(l.counts.pads > 0);
    }
    let entry = "k10-all-features-F_Cu.gtl";
    let holes = |role: &str| {
        read_set_mapped(entry, &files, &map(&format!("{drill}={role}")))
            .unwrap_or_else(|e| panic!("{role}: {e}"))
    };
    let plated = holes("plated-holes");
    let none = holes("none");
    assert!(plated.board.copper.len() > none.board.copper.len());
    assert!(has_note(&none, Severity::Info, "drawn as none (mapping)"));
}

#[test]
fn courtyard_mapping_keeps_artwork() {
    let original = base();
    for role in ["courtyard", "courtyard-top", "courtyard-bottom"] {
        let out = mapped(&format!("{F_SILK}={role}"));
        let layer = out
            .board
            .layers
            .iter()
            .find(|l| l.name == F_SILK)
            .unwrap_or_else(|| panic!("no mapped layer"));
        assert_eq!(layer.purpose, Some(board_model::LayerPurpose::Courtyard));
        assert_eq!(layer.kind, LayerKind::Other);
        assert_eq!(out.board.graphics, original.board.graphics);
        assert!(!out.board.graphics.is_empty());
    }
}
