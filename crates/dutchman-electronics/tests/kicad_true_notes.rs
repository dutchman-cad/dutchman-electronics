//! A KiCad board that goes to KiCad again gets no note that something is lost when it is all
//! there.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]

use dutchman_board_core::Note;
use dutchman_electronics::convert::{self, Request, Target};

/// A board of an older version with KiCad's layers of notes, empty ones among them, the board's
/// own margins, and a pad on no net.
const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
  (13 "F.Paste" user) (15 "B.Paste" user) (17 "Dwgs.User" user) (19 "Cmts.User" user)
  (21 "Eco1.User" user) (23 "Eco2.User" user) (27 "Margin" user) (5 "F.SilkS" user)
  (25 "Edge.Cuts" user))
(setup (pad_to_mask_clearance 0.05) (pad_to_paste_clearance -0.02))
(footprint "t:one" (layer "F.Cu") (at 10 10)
  (property "Reference" "R1" (at 0 -3) (layer "F.SilkS") (hide yes))
  (pad "1" smd rect (at 0 0) (size 2 1) (layers "F.Cu" "F.Mask" "F.Paste"))
  (pad "2" thru_hole circle (at 4 0) (size 2 2) (drill 1) (layers "F.Cu" "B.Cu")))
(gr_rect (start 0 0) (end 30 30) (stroke (width 0.1) (type default)) (fill no)
  (layer "Edge.Cuts")))
"#;

fn notes(text: &str, name: &str) -> Vec<Note> {
    let folder = std::env::temp_dir().join(format!("de-true-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).unwrap();
    let input = folder.join("in.kicad_pcb");
    std::fs::write(&input, text).unwrap();
    let request = Request {
        input,
        target: Target::Kicad,
        out: folder.join("out.kicad_pcb"),
        notes: false,
        strict: false,
        force: false,
        board: None,
        project: None,
        entry: None,
    };
    let mut seen = Vec::new();
    let outcome = convert::run_seen(&request, &mut |made| seen = made.notes.to_vec());
    outcome.written.unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    seen
}

#[test]
fn a_kicad_board_gets_no_note_of_what_it_keeps() {
    let found = notes(BOARD, "kept");
    for untrue in [
        "its purpose (",
        "shared setting",
        "The board's solder",
        "layer table does not get",
        "has no net",
        "IDs of the project",
        "one more layer of a drilled pad",
    ] {
        assert!(
            found.iter().all(|n| !n.message.contains(untrue)),
            "{untrue}: {found:?}"
        );
    }
}

/// A pad whose net the board does not list does lose it, and a note says so.
#[test]
fn a_net_that_cannot_be_found_is_still_noted() {
    let text = BOARD.replace(r#""F.Paste"))"#, r#""F.Paste") (net 7))"#);
    assert_ne!(text, BOARD);
    let found = notes(&text, "lost");
    assert!(
        found.iter().any(|n| n.message.contains("net number(s)")),
        "{found:?}"
    );
}
