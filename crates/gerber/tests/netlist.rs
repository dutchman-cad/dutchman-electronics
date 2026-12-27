#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! A set whose Gerber files state no net, with its test netlist (IPC-D-356) beside it, has the
//! nets of the KiCad board both were exported from. `fab-set/README.txt` gives the numbers.
#![allow(clippy::panic)]

use board_model::{Board, CopperItem, InputFormat, ReadOutcome, Severity, Side};
use gerber::{read_set, read_set_for_design, SetFile};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const ENTRY: &str = "k10-fab-set-F_Cu.gtl";
const NETLIST: &str = "k10-fab-set.d356";
const LONG: &str = "/Power stage/SUPPLY_24V_FILTERED";

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn file(path: &Path) -> SetFile {
    SetFile {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        bytes: std::fs::read(path).unwrap(),
    }
}

/// The files of a folder that end in none of `without`.
fn folder(name: &str, without: &[&str]) -> Vec<SetFile> {
    let mut files: Vec<SetFile> = std::fs::read_dir(tests().join(name))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| file(&p))
        .filter(|f| !without.iter().any(|w| f.name.ends_with(w)))
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

/// The set without attributes with its netlist, and without its placement file.
fn plain() -> Vec<SetFile> {
    folder("fab-set/plain", &[".pos"])
}

fn read(files: &[SetFile]) -> ReadOutcome {
    read_set(ENTRY, files).unwrap()
}

/// The set with the netlist's text changed.
fn changed(change: impl Fn(String) -> String) -> ReadOutcome {
    let mut files = plain();
    let list = files.iter_mut().find(|f| f.name == NETLIST).unwrap();
    list.bytes = change(String::from_utf8(list.bytes.clone()).unwrap()).into_bytes();
    read(&files)
}

fn kicad(path: &Path) -> Board {
    kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap()
        .board
}

fn has(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

/// Each pad and via: its place in 0.01 mm, its part and number, and its net.
type Terminal = ((i64, i64), Option<String>, Option<String>);

fn terminals(board: &Board) -> BTreeSet<Terminal> {
    let place =
        |p: &board_model::Point| ((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64);
    board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { at, net, .. } => Some((place(at), None, net.clone())),
            CopperItem::Pad {
                at,
                net,
                owner,
                number,
                hole,
                plated,
                ..
            }
            | CopperItem::PolygonPad {
                at,
                net,
                owner,
                number,
                hole,
                plated,
                ..
            } if hole.is_none() || *plated => {
                let pin = owner
                    .as_ref()
                    .map(|o| format!("{o}.{}", number.as_deref().unwrap_or("?")));
                Some((place(at), pin, net.clone()))
            }
            _ => None,
        })
        .map(|(at, pin, net)| (at, pin, net.map(|n| n.replace(' ', "?"))))
        .collect()
}

#[test]
fn the_nets_and_pads_are_those_of_the_kicad_board() {
    let out = read(&plain());
    let board = kicad(&tests().join("fab-set/k10-fab-set.kicad_pcb"));
    let expected = terminals(&board);
    // 9 surface pads, 4 plated holes with pads, and a via.
    assert_eq!(expected.len(), 14);
    assert_eq!(terminals(&out.board), expected);
    // The netlist measures from the board's drill and place origin, at (100, -130).
    assert!(
        has(&out, Severity::Info, "were moved by (100.000, -130.000) mm"),
        "{:#?}",
        out.notes
    );
    assert!(has(
        &out,
        Severity::Info,
        "the net names are those of the test netlist k10-fab-set.d356 (IPC-D-356): 4 name(s) on \
         10 connected copper area(s); 2 more area(s) are in no net"
    ));
    assert!(has(
        &out,
        Severity::Info,
        "1 net name(s) of k10-fab-set.d356 hold a question mark"
    ));
    assert!(!has(&out, Severity::Warning, "k10-fab-set.d356"));
    assert!(!out.notes.iter().any(|n| n.message.contains("Net-1")));
    // The tracks are in their nets too: one of SIG, three of VCC.
    let tracks = |name: &str| {
        out.board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { net, .. } if net.as_deref() == Some(name)))
            .count()
    };
    assert_eq!((tracks("SIG"), tracks("VCC")), (1, 3));
}

#[test]
fn the_parts_come_from_the_netlist_when_nothing_better_does() {
    let out = read(&plain());
    let side = |name: &str| {
        let part = out.board.components.iter().find(|p| p.designator == name);
        part.map(|p| p.side)
    };
    assert_eq!(out.board.components.len(), 6);
    for top in ["R1", "C1", "J1", "J2"] {
        assert_eq!(side(top), Some(Side::Top), "{top}");
    }
    for bottom in ["R2", "D1"] {
        assert_eq!(side(bottom), Some(Side::Bottom), "{bottom}");
    }
    assert!(has(&out, Severity::Info, "13 pad(s) are pads of 6 part(s)"));
    // With the .P attributes of the full set, the netlist gives none.
    let mut files = folder("fab-set/full", &["-pos.gbr"]);
    files.push(file(&tests().join("fab-set/plain").join(NETLIST)));
    let out = read_set("k10-fab-set-job.gbrjob", &files).unwrap();
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("part(s) because the test netlist")));
}

#[test]
fn the_nets_of_the_all_features_board() {
    let mut files = folder("boards/kicad-all-features-plain", &[".txt"]);
    files.push(file(
        &tests().join("fab-set/netlists/k10-all-features.d356"),
    ));
    let out = read_set("k10-all-features-F_Cu.gtl", &files).unwrap();
    // Five through vias and three blind and buried ones, all of SIG; J1 is GND.
    let nets: Vec<Option<&str>> = out
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Via { .. }))
        .map(CopperItem::net)
        .collect();
    assert_eq!(nets, [Some("SIG"); 8]);
    let j1 = out.board.copper.iter().find_map(|c| match c {
        CopperItem::PolygonPad { at, net, .. }
            if (at.x - 115.0).abs() < 0.01 && (at.y + 128.0).abs() < 0.01 =>
        {
            Some(net.as_deref())
        }
        _ => None,
    });
    assert_eq!(j1, Some(Some("GND")));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("were moved by")));
}

#[test]
fn stated_nets_win_and_a_disagreement_is_a_note() {
    let full = |change: &dyn Fn(String) -> String| {
        let mut files = folder("fab-set/full", &["-pos.gbr"]);
        let mut list = file(&tests().join("fab-set/plain").join(NETLIST));
        list.bytes = change(String::from_utf8(list.bytes).unwrap()).into_bytes();
        files.push(list);
        read_set("k10-fab-set-job.gbrjob", &files).unwrap()
    };
    let out = full(&|t| t);
    assert!(!has(&out, Severity::Warning, NETLIST), "{:#?}", out.notes);
    let long = |b: &Board| b.copper.iter().filter(|c| c.net() == Some(LONG)).count();
    assert_eq!(long(&out.board), 2);
    // R1.1, C1.1, and J1.1 are listed in another net than the Gerber files state.
    let out = full(&|t| t.replace("VCC", "+5V"));
    assert!(has(
        &out,
        Severity::Warning,
        "k10-fab-set.d356: 3 test point(s) name another net than the Gerber files state there"
    ));
    assert!(out.board.copper.iter().all(|c| c.net() != Some("+5V")));
    // A set that states its nets takes the names of the areas that have none.
    let mut files = folder("fab-set/full", &["-pos.gbr"]);
    for f in &mut files {
        let text = String::from_utf8_lossy(&f.bytes).replace("%TO.N,GND*%\n", "%TO.N,*%\n");
        if f.name.ends_with("_Cu.gtl") || f.name.ends_with("_Cu.gbl") {
            f.bytes = text.into_bytes();
        }
    }
    files.push(file(&tests().join("fab-set/plain").join(NETLIST)));
    let out = read_set("k10-fab-set-job.gbrjob", &files).unwrap();
    assert!(
        has(
            &out,
            Severity::Info,
            "gave the names of 4 more connected copper area(s)"
        ),
        "{:#?}",
        out.notes
    );
}

#[test]
fn two_names_on_one_area_do_not_split_it() {
    // R1.1 and J1.1 are joined by tracks.
    let out = changed(|t| {
        t.lines()
            .map(|l| {
                if l.contains("R1    -1") {
                    l.replace("VCC", "VDD")
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    });
    let note = out
        .notes
        .iter()
        .find(|n| n.message.contains("several net names to one connected"))
        .unwrap();
    assert_eq!(note.severity, Severity::Warning);
    // Lines 20 and 22 of the file; of two names with one point each the first by name is taken.
    assert!(
        note.message.ends_with("VCC (line 22), VDD (line 20)"),
        "{}",
        note.message
    );
    let at_r1 = terminals(&out.board)
        .into_iter()
        .find(|t| t.1.as_deref() == Some("R1.1"));
    assert_eq!(at_r1.unwrap().2.as_deref(), Some("VCC"));
}

#[test]
fn a_point_off_the_copper_and_a_pad_without_a_point_are_counted() {
    let out = changed(|t| t.replace("X+004252Y+007874", "X+004252Y+009000"));
    assert!(
        has(
            &out,
            Severity::Warning,
            "1 test point(s) that lie on no copper of the set were omitted (line 18)"
        ),
        "{:#?}",
        out.notes
    );
    assert!(has(
        &out,
        Severity::Info,
        "1 pad(s) or via(s) of the set have no test point"
    ));
    // A part that lost a pin gets none of its pads.
    assert!(has(
        &out,
        Severity::Info,
        "which pads are theirs was omitted: R1"
    ));
    // The area keeps its name from the via.
    assert!(!has(&out, Severity::Warning, "made-up names"));
    let out = changed(|t| {
        t.lines()
            .filter(|l| !l.contains("D1    -K"))
            .collect::<Vec<_>>()
            .join("\n")
    });
    assert!(has(
        &out,
        Severity::Warning,
        "1 net(s) with no test point in"
    ));
}

#[test]
fn a_netlist_of_another_board_and_two_netlists_are_left_out() {
    let mut files = plain();
    files.retain(|f| f.name != NETLIST);
    let without = read(&files);
    assert!(has(&without, Severity::Info, "named Net-1 and on"));
    let mut other = file(&tests().join("fab-set/netlists/k10-all-features.d356"));
    other.name = "other.d356".into();
    files.push(other.clone());
    let out = read(&files);
    assert!(has(
        &out,
        Severity::Warning,
        "other.d356 was omitted: most of the drilled"
    ));
    assert_eq!(out.board.copper, without.board.copper);
    // The one that fits is read, whatever lies beside it; a copy of it changes nothing.
    let mut files = plain();
    files.push(other);
    let mut copy = files.iter().find(|f| f.name == NETLIST).unwrap().clone();
    copy.name = "z-copy.d356".into();
    files.push(copy);
    let out = read(&files);
    assert_eq!(out.board, read(&plain()).board);
    assert!(has(
        &out,
        Severity::Info,
        "copies of a test netlist that was read: z-copy.d356"
    ));
    // Two that differ and both fit: neither is used.
    let mut files = plain();
    let mut second = files.iter().find(|f| f.name == NETLIST).unwrap().clone();
    second.name = "older.d356".into();
    second.bytes = String::from_utf8(second.bytes)
        .unwrap()
        .replace("GND", "0V ")
        .into_bytes();
    files.push(second);
    let out = read(&files);
    assert!(has(
        &out,
        Severity::Warning,
        "are different test netlists that fit the set"
    ));
    assert_eq!(out.board.copper, without.board.copper);
}

#[test]
fn a_damaged_netlist_costs_only_its_damaged_lines() {
    let out = changed(|t| t.replace("P  UNITS CUST 0", "P  UNITS CUST 1"));
    assert!(has(
        &out,
        Severity::Warning,
        "k10-fab-set.d356 was omitted: it states the units"
    ));
    let out = changed(|t| format!("{}\n327???\n378X\n", t.replace("999", "")));
    assert!(has(&out, Severity::Warning, "may be cut off"));
    assert!(has(
        &out,
        Severity::Warning,
        "not laid out as a test netlist's were omitted"
    ));
    assert!(has(
        &out,
        Severity::Warning,
        "of a kind that is not read were omitted"
    ));
    assert_eq!(terminals(&out.board).len(), 14);
}

#[test]
fn a_cut_designator_with_one_pin_in_two_places_is_no_part() {
    // KiCad cuts both CONN_1A and CONN_1B to CONN_1.
    let out = changed(|t| {
        t.replace("R1    -", "CONN_1-")
            .replace("C1    -", "CONN_1-")
    });
    assert!(
        has(&out, Severity::Warning, "one pin in two places"),
        "{:#?}",
        out.notes
    );
    assert!(out
        .board
        .components
        .iter()
        .all(|p| p.designator != "CONN_1"));
    assert_eq!(out.board.components.len(), 4);
}

#[test]
fn the_netlist_names_a_design_read_too() {
    let out = read_set_for_design(ENTRY, &plain()).unwrap();
    assert!(out.board.copper.iter().any(|c| c.net() == Some("GND")));
}

#[test]
fn a_netlist_without_holes_from_another_origin_names_nothing() {
    // Only the surface pads: no hole is left that shows where the origin lies.
    let out = changed(|t| {
        t.lines()
            .filter(|l| !(l.starts_with("317") || l.starts_with("367")))
            .collect::<Vec<_>>()
            .join("\n")
    });
    assert!(
        has(
            &out,
            Severity::Warning,
            "k10-fab-set.d356 was omitted: most points of this test netlist lie on no copper"
        ),
        "{:#?}",
        out.notes
    );
    assert!(has(&out, Severity::Info, "named Net-1 and on"));
    let mut files = plain();
    files.retain(|f| f.name != NETLIST);
    assert_eq!(out.board, read(&files).board);
}
