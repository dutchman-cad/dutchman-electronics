//! What a board maker builds from in a KiCad stack-up stays through the neutral document: each
//! sheet, its colors and locks, the finish, and what the stack asks for. The numbers are those of
//! the README.txt of our board `k10-fab-stackup`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ReadOutcome, Stratum, StratumKind};
use dutchman_board_core::{Budget, Note};
use std::path::Path;

fn board(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    std::fs::read(root.join(format!("{name}.kicad_pcb"))).unwrap()
}

fn read(bytes: &[u8]) -> ReadOutcome {
    kicad_pcb::KiCad.read(bytes).unwrap()
}

/// The written KiCad board, with the notes of the conversion and of the writer.
fn rewrite(source: &ReadOutcome) -> (Vec<u8>, Vec<Note>) {
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let mut notes = doc.notes;
    notes.extend(written.notes);
    (written.bytes, notes)
}

/// The notes about the layer stack or the look of the board.
fn about_the_stack(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| {
            n.message.contains("stack")
                || n.field_paths
                    .iter()
                    .any(|p| p.contains("/stack") || p.contains("/appearance"))
        })
        .collect()
}

fn stack_of(bytes: &[u8]) -> &str {
    let text = std::str::from_utf8(bytes).unwrap();
    let (_, stack) = text.split_once("(setup (stackup\n").unwrap();
    stack.split_once("\n))\n").unwrap().0
}

type Sheet = (&'static str, f64, Option<&'static str>, Option<f64>, bool);

/// Name, thickness, color, dielectric constant, and lock, top to bottom.
const SHEETS: [Sheet; 10] = [
    ("F.Mask", 0.012, None, Some(3.8), false),
    ("F.Cu", 0.035, None, None, false),
    ("dielectric 1", 0.11, Some("FR4 natural"), Some(4.29), false),
    ("dielectric 1", 0.09, Some("Polyimide"), Some(3.91), true),
    ("In1.Cu", 0.0152, None, None, false),
    ("dielectric 2", 1.065, Some("#1A2B3CFF"), Some(3.66), true),
    ("In2.Cu", 0.0152, None, None, false),
    ("dielectric 3", 0.2, None, Some(4.29), false),
    ("B.Cu", 0.035, None, None, false),
    ("B.Mask", 0.012, None, Some(3.8), false),
];

fn check(out: &ReadOutcome) {
    let strata: &[Stratum] = &out.board.strata;
    assert_eq!(strata.len(), SHEETS.len());
    for (sheet, (name, thickness, color, constant, locked)) in strata.iter().zip(SHEETS) {
        assert_eq!(sheet.name, name);
        assert!((sheet.thickness - thickness).abs() < 1e-9, "{name}");
        assert_eq!(sheet.color.as_deref(), color, "{name}");
        assert_eq!(sheet.dielectric_constant, constant, "{name}");
        assert_eq!(sheet.locked, locked, "{name}");
    }
    let sum: f64 = strata.iter().map(|s| s.thickness).sum();
    assert!((sum - 1.5894).abs() < 1e-9);
    assert!((out.board.thickness.unwrap() - 1.5894).abs() < 1e-9);
    for copper in [&strata[1], &strata[8]] {
        assert_eq!(copper.kind, StratumKind::Copper);
        assert_eq!(copper.finish.as_deref(), Some("ENIG"));
    }
    let asked = &out.board.fabrication;
    assert!(asked.impedance_controlled && asked.edge_plating);
    assert!(asked.edge_connector && asked.bevelled_edge_connector);
    assert!(!asked.castellated_pads);
    assert_eq!(
        asked.silkscreen_material,
        [Some("Epoxy".into()), Some("Liquid Photo".into())]
    );
    let words = &out.board.appearance.color_words;
    assert_eq!(words.top_solder_mask.as_deref(), Some("Blue"));
    assert_eq!(words.bottom_solder_mask.as_deref(), Some("Red"));
    assert_eq!(words.top_silkscreen.as_deref(), Some("White"));
    assert_eq!(words.bottom_silkscreen.as_deref(), Some("Yellow"));
}

#[test]
fn a_full_stack_stays_the_same_from_kicad_to_kicad_twice() {
    let source = read(&board("k10-fab-stackup"));
    check(&source);
    let (first, notes) = rewrite(&source);
    assert!(about_the_stack(&notes).is_empty(), "{notes:?}");
    let back = read(&first);
    check(&back);
    // The new file's layer table is shorter, so a copper layer may have another index.
    let unnumbered = |out: &ReadOutcome| -> Vec<Stratum> {
        let mut strata = out.board.strata.clone();
        for sheet in &mut strata {
            sheet.layer = None;
        }
        strata
    };
    assert_eq!(unnumbered(&back), unnumbered(&source));
    let (second, notes) = rewrite(&back);
    assert!(about_the_stack(&notes).is_empty(), "{notes:?}");
    assert_eq!(stack_of(&first), stack_of(&second));
    for line in [
        "(color \"Polyimide\") (thickness 0.09 locked) (material \"1080\")",
        "(layer \"F.SilkS\" (type \"Top Silk Screen\") (color \"White\") (material \"Epoxy\"))",
        "(copper_finish \"ENIG\")",
        "(dielectric_constraints yes)",
        "(edge_connector bevelled)",
        "(edge_plating yes)",
    ] {
        assert!(stack_of(&first).contains(line), "{line}");
    }
}

#[test]
fn a_board_without_a_stack_gets_no_note_and_no_made_up_thickness() {
    let source = read(&board("four-layer"));
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let stackup = doc.boards["board"].stackup.as_ref().unwrap();
    assert!(stackup.strata.iter().all(|s| s.thickness.is_none()));
    let (bytes, notes) = rewrite(&source);
    assert!(!std::str::from_utf8(&bytes).unwrap().contains("(stackup"));
    assert!(
        !notes.iter().any(|n| n
            .field_paths
            .iter()
            .any(|p| p == "/stack" || p == "/appearance" || p.ends_with("/stackup"))),
        "{notes:?}"
    );
}

#[test]
fn a_lost_mask_thickness_is_named() {
    let mut source = read(&board("k10-fab-stackup"));
    source.board.strata.clear();
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let note = doc
        .notes
        .iter()
        .find(|n| n.field_paths.iter().any(|p| p == "/stack"))
        .unwrap();
    assert!(
        note.message
            .contains("the top solder mask (0.012 mm) and the bottom solder mask (0.012 mm)"),
        "{}",
        note.message
    );
}

#[test]
fn broken_and_huge_stacks_do_not_break_the_conversion() {
    let text = String::from_utf8(board("k10-fab-stackup")).unwrap();
    let long = "x".repeat(200_000);
    let sheets = "addsublayer (thickness 0.001) (color \"c\") ".repeat(5_000);
    for (from, to) in [
        ("(thickness 1.065 locked)", "(thickness locked)".to_string()),
        ("(thickness 1.065 locked)", "(thickness 1e999)".to_string()),
        ("(color \"Polyimide\")", "(color)".to_string()),
        ("(color \"Polyimide\")", format!("(color \"{long}\")")),
        ("(material \"Epoxy\")", format!("(material \"{long}\")")),
        (
            "(edge_connector bevelled)",
            "(edge_connector (x))".to_string(),
        ),
        ("(edge_plating yes)", "(edge_plating maybe)".to_string()),
        ("addsublayer", sheets),
    ] {
        assert!(text.contains(from), "{from}");
        let out = read(text.replace(from, &to).as_bytes());
        let doc = board_neutral::convert(&out.board, &out.notes).unwrap();
        // A refusal is an answer too.
        let _ = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false);
    }
}
