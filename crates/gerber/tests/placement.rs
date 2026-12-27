#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! A set without component layers, with a placement file (`.pos` or `.csv`) beside it, has the
//! parts of the KiCad board both were exported from. `fab-set/README.txt` gives the numbers.
#![allow(clippy::panic)]

use board_model::{Board, CopperItem, InputFormat, Placement, ReadOutcome, Severity, Side};
use gerber::{read_set, SetFile};
use std::path::{Path, PathBuf};

const ENTRY: &str = "k10-fab-set-F_Cu.gtl";
const POS: &str = "k10-fab-set.pos";

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fab-set")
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
        .map(|e| file(&e.unwrap().path()))
        .filter(|f| !without.iter().any(|w| f.name.ends_with(w)))
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn placement(name: &str) -> SetFile {
    file(&tests().join("placements").join(name))
}

/// A CSV of ours with the line that states its unit.
fn stated(name: &str, unit: &str) -> SetFile {
    let mut file = placement(name);
    let mut bytes = format!("## Unit = {unit}\n").into_bytes();
    bytes.append(&mut file.bytes);
    file.bytes = bytes;
    file
}

/// The set without attributes with one placement file, with its netlist or without.
fn with(file: SetFile, netlist: bool) -> ReadOutcome {
    let without: &[&str] = if netlist {
        &[".pos"]
    } else {
        &[".pos", ".d356"]
    };
    let mut files = folder("plain", without);
    files.push(file);
    read_set(ENTRY, &files).unwrap()
}

fn has(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

fn part<'a>(board: &'a Board, name: &str) -> &'a Placement {
    let mut found = board.components.iter().filter(|p| p.designator == name);
    let one = found.next().unwrap_or_else(|| panic!("no {name}"));
    assert!(found.next().is_none(), "{name} twice");
    one
}

/// Checks the six parts against the KiCad board; `spaces` when the file keeps them.
fn is_the_board(out: &ReadOutcome, spaces: bool) {
    let source = kicad_pcb::KiCad
        .read(&std::fs::read(tests().join("k10-fab-set.kicad_pcb")).unwrap())
        .unwrap()
        .board;
    assert_eq!(out.board.components.len(), 6, "{:#?}", out.notes);
    for name in ["R1", "R2", "C1", "D1", "J1", "J2"] {
        let (mine, theirs) = (part(&out.board, name), part(&source, name));
        // A file in inches rounds to 0.0001 inch.
        assert!((mine.at.x - theirs.at.x).abs() < 0.0013, "{name}");
        assert!((mine.at.y - theirs.at.y).abs() < 0.0013, "{name}");
        let turn = (mine.rotation_deg - theirs.rotation_deg).rem_euclid(360.0);
        assert!(!(0.001..=359.999).contains(&turn), "{name}: {turn}");
        assert_eq!(mine.side, theirs.side, "{name}");
    }
    let c1 = part(&out.board, "C1");
    let expected = if spaces {
        ("100n, X7R", "C 0603")
    } else {
        ("100n,_X7R", "C_0603")
    };
    assert_eq!((c1.comment.as_str(), c1.footprint.as_str()), expected);
    let d1 = part(&out.board, "D1");
    assert_eq!((d1.comment.as_str(), d1.footprint.as_str()), ("", "SOT"));
    assert_eq!(part(&out.board, "R2").side, Side::Bottom);
}

#[test]
fn the_parts_are_those_of_the_kicad_board() {
    for netlist in [false, true] {
        let pos = file(&tests().join("plain").join(POS));
        is_the_board(&with(pos, netlist), false);
        is_the_board(&with(placement("k10-fab-set-in.pos"), netlist), false);
        let mm = stated("k10-fab-set-mm.csv", "mm");
        is_the_board(&with(mm, netlist), true);
        let inches = stated("k10-fab-set-in.csv", "inches");
        is_the_board(&with(inches, netlist), true);
    }
    let out = with(file(&tests().join("plain").join(POS)), true);
    assert!(has(
        &out,
        Severity::Info,
        "placed 6 part(s) from the placement file k10-fab-set.pos"
    ));
    assert!(!has(&out, Severity::Warning, POS), "{:#?}", out.notes);
    // The netlist says whose the pads are.
    let of_d1 = out
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::PolygonPad { owner: Some(o), .. } if o == "D1"));
    assert_eq!(of_d1.count(), 3);
}

#[test]
fn a_csv_without_a_unit_is_left_out() {
    let out = with(placement("k10-fab-set-mm.csv"), false);
    assert!(out.board.components.is_empty());
    assert!(
        out.notes.iter().any(|n| {
            n.message.contains("k10-fab-set-mm.csv")
                && n.message.contains("does not state the unit")
        }),
        "{:#?}",
        out.notes
    );
}

#[test]
fn a_negated_bottom_is_turned_back() {
    let out = with(placement("k10-fab-set-neg.pos"), false);
    is_the_board(&out, false);
    assert!(has(
        &out,
        Severity::Info,
        "has the X of its bottom parts negated"
    ));
    is_the_board(&with(stated("k10-fab-set-neg.csv", "mm"), false), true);
}

#[test]
fn another_origin_needs_the_netlist() {
    let out = with(placement("k10-fab-set-origin.pos"), true);
    is_the_board(&out, false);
    assert!(
        has(
            &out,
            Severity::Info,
            "its parts were moved by (100.000, -130.000) mm"
        ),
        "{:#?}",
        out.notes
    );
    let out = with(placement("k10-fab-set-origin.pos"), false);
    assert!(out.board.components.is_empty());
    assert!(has(
        &out,
        Severity::Warning,
        "k10-fab-set-origin.pos was omitted: too many of its 6 part(s)"
    ));
}

#[test]
fn the_component_layers_win() {
    let full = |change: &dyn Fn(String) -> String| {
        let mut files = folder("full", &[]);
        let mut pos = file(&tests().join("plain").join(POS));
        pos.bytes = change(String::from_utf8(pos.bytes).unwrap()).into_bytes();
        files.push(pos);
        read_set("k10-fab-set-job.gbrjob", &files).unwrap()
    };
    let out = full(&|t| t);
    is_the_board(&out, true);
    assert!(!has(&out, Severity::Warning, POS), "{:#?}", out.notes);
    // R1 lies 1 mm off and is a 22k; the part T9 is in no component layer.
    let out = full(&|t| {
        t.replace(
            "R1        10k        R_0603             110.0000",
            "T9        x          y                  112.0000  -112.0000    0.0000  top\n\
             R1        22k        R_0603             111.0000",
        )
    });
    let r1 = part(&out.board, "R1");
    assert!((r1.at.x - 110.0).abs() < 0.001);
    assert_eq!(r1.comment, "10k");
    assert_eq!(part(&out.board, "T9").footprint, "y");
    for what in ["place", "value"] {
        assert!(
            has(
                &out,
                Severity::Warning,
                &format!("has another {what} than the component layers for 1 part(s); its {what} was omitted: R1")
            ),
            "{:#?}",
            out.notes
        );
    }
    assert!(!has(&out, Severity::Warning, "another turn"));
}

#[test]
fn a_designator_given_twice_places_both() {
    let mut pos = file(&tests().join("plain").join(POS));
    pos.bytes = String::from_utf8(pos.bytes)
        .unwrap()
        .replace("J2 ", "J1 ")
        .into_bytes();
    let out = with(pos, false);
    let twice = out.board.components.iter().filter(|p| p.designator == "J1");
    assert_eq!(twice.count(), 2);
    assert!(has(
        &out,
        Severity::Warning,
        "more than one line for a designator; each is a part of its own, and their pads cannot be \
         told apart: J1 (2 lines)"
    ));
}

#[test]
fn a_file_of_another_board_is_left_out() {
    let mut pos = file(&tests().join("plain").join(POS));
    // The same parts, 300 mm to the right.
    pos.bytes = String::from_utf8(pos.bytes)
        .unwrap()
        .replace("  1", "  4")
        .into_bytes();
    let out = with(pos, false);
    assert!(out.board.components.is_empty());
    assert!(has(&out, Severity::Warning, "k10-fab-set.pos was omitted"));
}

#[test]
fn a_name_the_netlist_cut_is_whole_again() {
    let long = |f: &mut SetFile, from: &str, to: &str| {
        f.bytes = String::from_utf8(f.bytes.clone())
            .unwrap()
            .replace(from, to)
            .into_bytes();
    };
    let mut files = folder("plain", &[]);
    for f in &mut files {
        if f.name.ends_with(".d356") {
            long(f, "R1    -", "R1_LON-");
        } else if f.name.ends_with(".pos") {
            long(f, "R1        10k", "R1_LONGER 10k");
        }
    }
    let out = read_set(ENTRY, &files).unwrap();
    assert_eq!(out.board.components.len(), 6, "{:#?}", out.notes);
    assert_eq!(part(&out.board, "R1_LONGER").comment, "10k");
    let pads =
        out.board.copper.iter().filter(
            |c| matches!(c, CopperItem::PolygonPad { owner: Some(o), .. } if o == "R1_LONGER"),
        );
    assert_eq!(pads.count(), 2);
}
