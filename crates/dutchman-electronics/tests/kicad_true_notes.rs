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

use dutchman_board_core::{Note, Severity};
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
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        module_map: None,
        heatsink_map: None,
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

/// The pads that state no net are named for the check of the written board, and are no loss. A
/// track that states none is one.
#[test]
fn pads_without_a_net_are_named_and_not_lost() {
    let of = |text: &str, name: &str| -> Vec<Note> {
        let mut found = notes(text, name);
        found.retain(|n| {
            n.message
                .starts_with("The original does not say which net this ")
        });
        found
    };
    let pads_alone = of(BOARD, "pads");
    let [pads] = pads_alone.as_slice() else {
        panic!("{pads_alone:?}");
    };
    assert_eq!((pads.severity, pads.count), (Severity::Info, 2), "{pads:?}");
    assert_eq!(pads.field_paths.len(), 2);
    let is_pad = |path: &String| path.contains("/pads/") && path.ends_with("/net");
    assert!(pads.field_paths.iter().all(is_pad), "{pads:?}");

    let track = r#"(segment (start 1 20) (end 5 20) (width 0.2) (layer "F.Cu"))"#;
    let with_track = BOARD.replacen("(gr_rect ", &format!("{track}\n(gr_rect "), 1);
    assert_ne!(with_track, BOARD);
    let both = of(&with_track, "track");
    let [copper, pads] = both.as_slice() else {
        panic!("{both:?}");
    };
    assert_eq!((copper.severity, copper.count), (Severity::Dropped, 1));
    assert!(copper.field_paths[0].contains("/routes/"), "{copper:?}");
    assert_eq!((pads.severity, pads.count), (Severity::Info, 2));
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

#[test]
fn a_short_of_the_source_names_its_track_via_and_pad() {
    // A via of B and a pad of C on a track of A; the last track of A touches neither.
    let text = r#"(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
  (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(net 0 "") (net 1 "A") (net 2 "B") (net 3 "C")
(footprint "t:one" (layer "F.Cu") (at 20 10)
  (property "Reference" "R1" (at 0 -3) (layer "F.SilkS"))
  (pad "1" smd rect (at 0 0) (size 2 1) (layers "F.Cu" "F.Mask") (net 3 "C")))
(segment (start 5 10) (end 20 10) (width 0.2) (layer "F.Cu") (net 1))
(segment (start 5 20) (end 20 20) (width 0.2) (layer "F.Cu") (net 1))
(via (at 10 10) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 2))
(gr_rect (start 0 0) (end 30 30) (stroke (width 0.1) (type default)) (fill no)
  (layer "Edge.Cuts")))
"#;
    let found = notes(text, "short");
    let paths = |start: &str| -> Vec<String> {
        let mut of = found.iter().filter(|n| n.message.starts_with(start));
        let note = of.next().unwrap_or_else(|| panic!("{start}: {found:?}"));
        assert!(of.next().is_none(), "{start}: {found:?}");
        assert!(note.message.contains(" on F.Cu at ("), "{}", note.message);
        note.field_paths.clone()
    };
    let with_via = paths("Nets A and B touch");
    let [route, via] = with_via.as_slice() else {
        panic!("{with_via:?}");
    };
    assert!(route.starts_with("/boards/board/routes/"), "{route}");
    assert!(via.starts_with("/boards/board/vias/"), "{via}");
    let with_pad = paths("Nets A and C touch");
    let [pad, same_route] = with_pad.as_slice() else {
        panic!("{with_pad:?}");
    };
    assert!(
        pad.starts_with("/boards/board/components/component-0/pads/"),
        "{pad}"
    );
    assert_eq!(same_route, route);
}
