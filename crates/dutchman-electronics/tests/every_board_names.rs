//! Nets, layers, parts, and footprints with any name at all keep it in both kinds of new file,
//! or a note names the object.
//!
//! The boards are made in code, one for each name, so that one name cannot hide another.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "easyeda",
    feature = "librepcb",
    feature = "gencad",
    feature = "fritzing"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Board, CopperItem, Graphic, Point, ReadOutcome};
use dutchman_board_core::Note;
use dutchman_electronics::convert::Target;
use every_board::{fail_with, write, New};
use serde_json::Value;
use std::collections::BTreeSet;

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/made_board.rs"]
mod made_board;
#[path = "support/note_paths.rs"]
mod note_paths;

use board_pieces::{layer_label, TOLERANCE};
use made_board::{board, drawn_layer, owned, pad, part, track};

const TARGETS: [Target; 2] = [Target::Kicad, Target::Tscircuit];

/// Names that a writer, a reader, or a path could trip over. The reserved words are words of the
/// files that our own test boards hold.
fn names() -> Vec<String> {
    let mut names: Vec<String> = [
        "",
        " ",
        "\"quoted\"",
        "one \" quote",
        "it's",
        "(round) [square] {curly} <pointed>",
        ")",
        "two  spaces",
        " space before",
        "space after ",
        "tab\tline\nreturn\rend",
        "back\\slash",
        "\\",
        "a/b",
        "/",
        "~1 and ~0",
        "Größe µΩ",
        "e\u{301} joined",
        "電源",
        "🔌 5V",
        "\u{202e}right to left",
        "net",
        "gr_line",
        "F.Cu",
        "Edge.Cuts",
        "pcb_trace",
        "source_net",
        "top",
        "null",
        "true",
        "0",
        "-0",
        "1e5",
        "__proto__",
        "${VALUE}",
        "${",
        "~{RST}",
        "library:name",
        "#comment",
        "a;b,c",
        "nul \0 inside",
    ]
    .map(String::from)
    .to_vec();
    names.push("N".repeat(1_000));
    names.push("é".repeat(1_000));
    names
}

/// Whether a note names the object: by its words, or by a path. An ID that starts with `/` is a
/// whole path of the source; any other is one part of a path of the document.
fn is_named(notes: &[Note], name: &str, ids: &[String]) -> bool {
    // The writers show a name as JSON or as Rust does.
    let shown = [Value::from(name).to_string(), format!("{name:?}")];
    let in_path = |path: &String| {
        // A path whose ID is not escaped still tells people which object it is about.
        let plain = |id: &String| {
            let own = format!("/{id}");
            path.ends_with(&own) || path.contains(&format!("{own}/"))
        };
        if ids.iter().any(|id| !id.starts_with('/') && plain(id)) {
            return true;
        }
        let parts = note_paths::parts(path);
        ids.iter().any(|id| match id.strip_prefix('/') {
            Some(_) => parts.starts_with(&note_paths::parts(id)),
            None => parts.contains(id),
        })
    };
    notes.iter().any(|note| {
        let by_name = if name.is_empty() {
            note.message.contains("no name")
        } else {
            shown.iter().any(|name| note.message.contains(name))
        };
        by_name || note.field_paths.iter().any(in_path)
    })
}

/// Converts one board for each name and target, and lists the names that are lost in silence.
/// `ids` are those that the object has in the paths of notes.
fn check(
    what: &str,
    make: impl Fn(&str) -> Board,
    ids: impl Fn(&str) -> Vec<String>,
    keeps: impl Fn(&New, &str) -> Result<(), String>,
) {
    let mut wrong = Vec::new();
    for name in names() {
        let read = ReadOutcome {
            board: make(&name),
            ..ReadOutcome::default()
        };
        // A long name says no more than its start.
        let short: String = name.chars().take(40).collect();
        for target in TARGETS {
            let new = match write(&read, false, target) {
                Ok(new) => new,
                Err(why) => {
                    let why: String = why.chars().take(200).collect();
                    wrong.push(format!(
                        "{target:?}, {short:?}: the board is refused: {why}"
                    ));
                    continue;
                }
            };
            if let Err(why) = keeps(&new, &name) {
                if !is_named(&new.notes, &name, &ids(&name)) {
                    let why: String = why.chars().take(200).collect();
                    wrong.push(format!(
                        "{target:?}, {short:?}: {why}, and no note names it"
                    ));
                }
            }
        }
    }
    fail_with(&wrong, what);
}

const AT: Point = Point { x: 10.0, y: 10.0 };

fn is_at(at: Point, place: Point) -> bool {
    (at.x - place.x).abs() <= TOLERANCE && (at.y - place.y).abs() <= TOLERANCE
}

/// One track on the net, and one on another net.
fn with_net(name: &str) -> Board {
    let mut board = board(20.0, 4);
    let to = Point { x: 15.0, y: 10.0 };
    board.copper.push(track(0, [AT, to], 0.25, name));
    let other = [Point { x: 10.0, y: 5.0 }, Point { x: 15.0, y: 5.0 }];
    board.copper.push(track(0, other, 0.25, "other"));
    board
}

/// The nets of the tracks that start or end at a point.
fn nets_at(board: &Board, at: Point) -> Vec<Option<&str>> {
    let tracks = board.copper.iter().filter(|item| match item {
        CopperItem::Track { from, to, .. } => is_at(*from, at) || is_at(*to, at),
        _ => false,
    });
    tracks.map(CopperItem::net).collect()
}

#[test]
fn nets_keep_their_names() {
    check(
        "names of nets",
        with_net,
        |name| vec![format!("net-{name}")],
        |new, name| match nets_at(&new.back.board, AT)[..] {
            [Some(net)] if net == name => Ok(()),
            ref nets => Err(format!("the track is on {nets:?}")),
        },
    );
}

/// Nets with names that look alike must not become one net.
#[test]
fn nets_with_names_alike_stay_apart() {
    let alike = [
        ["A", "a"],
        ["x", "x "],
        ["x", " x"],
        ["\u{e9}", "e\u{301}"],
        ["~1", "/"],
        ["~01", "~1"],
        ["a\nb", "a b"],
        ["a\\nb", "a\nb"],
        ["${A}", "$A"],
        ["~{A}", "A"],
        ["", "Net-1"],
        ["B", "B_2"],
        ["a\0", "a\u{fffd}"],
    ];
    let mut wrong = Vec::new();
    for [first, second] in alike {
        let mut board = with_net(first);
        let from = Point { x: 10.0, y: 15.0 };
        let to = Point { x: 15.0, y: 15.0 };
        board.copper.push(track(0, [from, to], 0.25, second));
        let read = ReadOutcome {
            board,
            ..ReadOutcome::default()
        };
        for target in TARGETS {
            let new = match write(&read, false, target) {
                Ok(new) => new,
                Err(why) => {
                    wrong.push(format!(
                        "{target:?}, {first:?} and {second:?}: refused: {why}"
                    ));
                    continue;
                }
            };
            let back = &new.back.board;
            let nets = [nets_at(back, AT), nets_at(back, from)];
            let apart = nets[0] != nets[1] && nets.iter().all(|net| matches!(net[..], [Some(_)]));
            // A name that cannot stay may go, when a note says so.
            let named = [first, second]
                .iter()
                .any(|name| is_named(&new.notes, name, &[format!("net-{name}")]));
            if !apart && !named {
                wrong.push(format!(
                    "{target:?}, {first:?} and {second:?}: they are {nets:?}"
                ));
            }
        }
    }
    fail_with(&wrong, "nets with names alike");
}

/// A part with one pad.
fn with_part(designator: &str, footprint: &str) -> Board {
    let mut board = with_net("N1");
    board.components.push(part(designator, footprint, AT));
    let own = owned(pad(0, AT, 1.0, None, "N1"), designator);
    board.copper.push(own);
    board
}

#[test]
fn parts_keep_their_designators() {
    check(
        "designators",
        |name| with_part(name, "R0603"),
        |_| vec!["component-0".into(), "/components/0".into()],
        |new, name| {
            let back = &new.back.board;
            let own: Vec<&str> = back
                .components
                .iter()
                .filter(|part| is_at(part.at, AT))
                .map(|part| part.designator.as_str())
                .collect();
            if own != [name] {
                return Err(format!("the part is {own:?}"));
            }
            let owners: Vec<Option<&str>> = back
                .copper
                .iter()
                .filter_map(|item| match item {
                    CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                        Some(owner.as_deref())
                    }
                    _ => None,
                })
                .collect();
            // A pad of a part without a name may be a pad without a named owner.
            if owners == [Some(name)] || (name.is_empty() && owners == [None]) {
                Ok(())
            } else {
                Err(format!("the pads belong to {owners:?}"))
            }
        },
    );
}

#[test]
fn footprints_keep_their_names() {
    check(
        "names of footprints",
        |name| with_part("R1", name),
        |_| {
            let ids = ["component-0", "footprint-0", "/components/0"];
            ids.map(String::from).to_vec()
        },
        |new, name| {
            let parts = &new.back.board.components;
            let own: Vec<&str> = parts.iter().map(|part| part.footprint.as_str()).collect();
            if own == [name] {
                Ok(())
            } else {
                Err(format!("the footprints are {own:?}"))
            }
        },
    );
}

/// The name that people see of each layer.
fn shown_names(board: &Board) -> BTreeSet<&str> {
    board
        .layers
        .iter()
        .map(|layer| {
            let name = board.shown_names.get(&layer.name);
            name.unwrap_or(&layer.name).as_str()
        })
        .collect()
}

fn keeps_layer(new: &New, name: &str) -> Result<(), String> {
    let names = shown_names(&new.back.board);
    // An empty name is no name, so there is nothing to keep.
    if name.is_empty() || names.contains(name) {
        Ok(())
    } else {
        Err(format!("the layers are {names:?}"))
    }
}

/// How paths name a layer by its row.
fn layer_ids(row: usize) -> Vec<String> {
    vec![format!("layer-{row}"), format!("/layers/{row}")]
}

#[test]
fn copper_layers_keep_their_names() {
    check(
        "names of copper layers",
        |name| {
            let mut board = with_net("N1");
            board.layers[1].name = name.into();
            let ends = [AT, Point { x: 10.0, y: 15.0 }];
            board.copper.push(track(1, ends, 0.25, "N1"));
            board
        },
        |_| layer_ids(1),
        |new, name| {
            // The copper of the layer must be there, whatever its name.
            let back = &new.back.board;
            let inner = back.copper.iter().any(|item| match item {
                CopperItem::Track { layer, .. } => layer_label(back, *layer) == "copper 2",
                _ => false,
            });
            if !inner {
                return Err("the track on the layer is gone".into());
            }
            keeps_layer(new, name)
        },
    );
}

#[test]
fn drawn_layers_keep_their_names() {
    check(
        "names of drawn layers",
        |name| {
            let mut board = with_net("N1");
            board.layers.push(drawn_layer(name));
            board.graphics.push(Graphic::Line {
                layer: board.layers.len() - 1,
                from: AT,
                to: Point { x: 10.0, y: 15.0 },
                width: 0.25,
                owner: None,
            });
            board
        },
        |_| layer_ids(4),
        keeps_layer,
    );
}

/// A pad of no part gets an added part with a number in its name. A real part may have that name
/// already.
#[test]
fn a_part_named_like_an_added_part_stays() {
    let mut wrong = Vec::new();
    // The first number, and the place of the loose pad: the tracks are copper 0 and 1, the part's
    // own pad is 2, and the loose pad is 3.
    for designator in ["loose-pad-1", "loose-pad-3"] {
        let mut board = with_part(designator, "R0603");
        let loose = Point { x: 5.0, y: 15.0 };
        board.copper.push(pad(0, loose, 1.0, None, "N2"));
        let read = ReadOutcome {
            board,
            ..ReadOutcome::default()
        };
        for target in TARGETS {
            let new = match write(&read, false, target) {
                Ok(new) => new,
                Err(why) => {
                    wrong.push(format!("{target:?}, {designator}: refused: {why}"));
                    continue;
                }
            };
            let back = &new.back.board;
            let parts = back.components.iter();
            let own = parts.filter(|part| part.footprint == "R0603").count();
            let pads = back.copper.iter();
            let pads = pads
                .filter(|item| {
                    matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. })
                })
                .count();
            if (own, pads) != (1, 2) {
                wrong.push(format!(
                    "{target:?}, {designator}: {own} of 1 part and {pads} of 2 pads are there"
                ));
            }
        }
    }
    fail_with(&wrong, "a part named like an added part");
}
