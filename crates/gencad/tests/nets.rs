//! Nets of pads, and what the file leaves open about them. `tests/parts.rs` compares the net of
//! each pad with that of the board, and `tests/tracks.rs` that of each track and via.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod support;
use board_model::CopperItem;
use std::collections::BTreeSet;
use support::{pads, read, read_kicad, PAIRS};

const NETS: &str = include_str!("boards/k10-copper-nets.cad");

fn net_of(text: &str, number: &str) -> Option<String> {
    pads(&read(text).board)
        .into_iter()
        .find(|p| p.number == number)
        .unwrap()
        .net
}

#[test]
fn every_net_on_the_boards_copper_is_read() {
    for (name, cad, board) in PAIRS {
        let nets = |board: &board_model::Board| -> BTreeSet<String> {
            board
                .copper
                .iter()
                // The export has no areas.
                .filter(|c| !matches!(c, CopperItem::Region { .. }))
                .filter_map(|c| c.net().map(str::to_string))
                .collect()
        };
        let ours = read(cad).board;
        assert_eq!(nets(&ours), nets(&read_kicad(board).board), "{name}");
        assert!(ours.nets_stated, "{name}");
    }
}

#[test]
fn a_pad_on_no_net_has_none() {
    assert_eq!(net_of(NETS, "1").as_deref(), Some("SIG"));
    assert_eq!(net_of(NETS, "2"), None);
}

#[test]
fn a_pin_under_two_nets_has_neither() {
    let text = NETS.replacen(
        "SIGNAL \"GND\"\n",
        "SIGNAL \"GND\"\nNODE \"U1\" \"1\"\nNODE \"U1\" \"2\"\nNODE \"U9\" \"1\"\n",
        1,
    );
    let out = read(&text);
    assert_eq!(net_of(&text, "1"), None);
    assert_eq!(net_of(&text, "2").as_deref(), Some("GND"));
    assert!(!out.board.nets_stated);
    let has = |text: &str| out.notes.iter().any(|n| n.message.starts_with(text));
    assert!(has("1 pin(s) named under two nets"));
    assert!(has("1 pin(s) of nets that no pad of a part has omitted"));
}

/// Another program may leave out what is on no net, so its file does not say it.
#[test]
fn only_kicad_says_what_is_on_no_net() {
    let out = read(&NETS.replacen("KiCad 10.0.9", "Other", 1));
    assert!(!out.board.nets_stated);
    let tracks: BTreeSet<_> = out
        .board
        .copper
        .iter()
        .filter_map(CopperItem::net)
        .collect();
    assert!(tracks.contains("_noname_"));
}

#[test]
fn a_net_with_no_copper_is_said() {
    let out = read(&NETS.replacen("$ENDSIGNALS", "SIGNAL \"SPARE\"\n$ENDSIGNALS", 1));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "1 net(s) with no copper in the file omitted"));
}

/// The file gives a net to a part's name, so two parts of one name cannot be told apart.
#[test]
fn two_parts_with_one_name_leave_their_nets_in_doubt() {
    let twin = "COMPONENT \"U1\"\nPLACE 4 -4\nLAYER TOP\nROTATION 0\n\
                SHAPE \"test:TwoPads\" 0 0\n$ENDCOMPONENTS";
    let out = read(&NETS.replacen("$ENDCOMPONENTS", twin, 1));
    assert_eq!(out.board.components.len(), 2);
    assert!(!out.board.nets_stated);
    let doubt = |out: &board_model::ReadOutcome| {
        out.notes.iter().any(|n| {
            n.message
                .starts_with("1 part(s) with the name of another one")
        })
    };
    assert!(doubt(&out));
    assert!(!doubt(&read(NETS)));
}
