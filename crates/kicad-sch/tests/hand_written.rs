//! Small schematics in the text of the tests: what is dropped gets a note, and a hostile file
//! gives an error or a note, never a crash.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;

use board_model::ReadError;
use kicad_sch::{read_file, read_schematic, starts_like_a_schematic, Schematic};

const RESISTOR: &str = r#"(symbol "t:R" (property "Reference" "R") (property "Value" "R")
  (symbol "R_1_1"
    (pin passive line (at 0 2.54 270) (length 1) (name "") (number "1"))
    (pin passive line (at 0 -2.54 90) (length 1) (name "") (number "2"))))"#;

fn file(body: &str) -> String {
    format!(
        "(kicad_sch (version 20260306) (generator \"test\") (uuid \"root\") \
         (lib_symbols {RESISTOR}) {body})"
    )
}

/// A resistor whose first pin is at (x, 0).
fn resistor(reference: &str, x: i32) -> String {
    format!(
        "(symbol (lib_id \"t:R\") (at {x} 2.54 0) (unit 1) (uuid \"{reference}\") \
         (property \"Reference\" \"{reference}\") (property \"Value\" \"1k\"))"
    )
}

fn sheet(name: &str, file: &str) -> String {
    format!(
        "(sheet (at 50 50) (size 10 10) (uuid \"{name}\") (property \"Sheetname\" \"{name}\") \
         (property \"Sheetfile\" \"{file}\") (pin \"IN\" input (at 0 0 0)))"
    )
}

fn read(first: &str, others: &[(&str, &str)]) -> Result<Schematic, ReadError> {
    let others: BTreeMap<&str, &str> = others.iter().copied().collect();
    read_schematic("first.kicad_sch", first.as_bytes(), None, &mut |name| {
        others
            .get(name)
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| "no such file".to_string())
    })
}

fn has_note(schematic: &Schematic, words: &str) -> bool {
    schematic.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn a_file_is_known_by_its_first_token() {
    assert!(starts_like_a_schematic(b"\n(kicad_sch (version 1)"));
    assert!(starts_like_a_schematic(b"\xEF\xBB\xBF(kicad_sch\n"));
    assert!(!starts_like_a_schematic(b"(kicad_schx"));
    assert!(!starts_like_a_schematic(b"(kicad_pcb"));
    assert!(!starts_like_a_schematic(b""));
}

#[test]
fn other_files_and_versions_are_refused() {
    let refused = |text: &str| read_file(text.as_bytes()).unwrap_err();
    assert!(matches!(
        refused("(kicad_pcb (version 20260306))"),
        ReadError::Invalid(_)
    ));
    assert!(matches!(refused("(kicad_sch)"), ReadError::Invalid(_)));
    assert!(matches!(
        refused("(kicad_sch (version new))"),
        ReadError::Invalid(_)
    ));
    assert!(matches!(
        refused("(kicad_sch (version 20260307))"),
        ReadError::NotYet(_)
    ));
    assert!(matches!(
        refused("(kicad_sch (version 20200101))"),
        ReadError::NotYet(_)
    ));
    assert!(matches!(
        refused("(kicad_sch (version 20260306)"),
        ReadError::Invalid(_)
    ));
    let deep = format!("(kicad_sch (version 20260306) {}", "(".repeat(100_000));
    assert!(matches!(refused(&deep), ReadError::Invalid(_)));
}

#[test]
fn a_wire_joins_two_parts() {
    let body = [
        resistor("R1", 0),
        resistor("R2", 10),
        "(wire (pts (xy 0 0) (xy 10 0)))".to_string(),
    ]
    .join("\n");
    let schematic = read(&file(&body), &[]).unwrap();
    let names: Vec<&str> = schematic.nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Net-(R1-Pad1)",
            "unconnected-(R1-Pad2)",
            "unconnected-(R2-Pad2)"
        ]
    );
    assert_eq!(schematic.parts.len(), 2);
}

#[test]
fn what_is_not_read_is_counted() {
    let body = "(image (at 0 0)) (image (at 1 1)) (rule_area (polyline)) (polyline (pts)) \
                (wire (pts (xy 0 0) (xy 1 1) (xy 2 2))) (wire (pts (xy 0 0) (xy 1e300 0))) \
                (symbol (lib_id \"t:R\") (at 0 0 45)) (junction) stray";
    let schematic = read(&file(body), &[]).unwrap();
    for words in [
        "2 x image",
        "1 x `rule_area` item",
        "1 x drawn shape",
        "2 x wire without two readable ends",
        "1 x placed symbol that is not turned",
        "1 x junction",
        "1 x loose words",
        "1 positions or sizes",
    ] {
        assert!(
            has_note(&schematic, words),
            "{words}: {:?}",
            schematic.notes
        );
    }
    assert!(schematic
        .notes
        .iter()
        .any(|n| n.message.contains("omitted")));
}

#[test]
fn a_sheet_that_holds_itself_ends() {
    let first = file(&sheet("Again", "first.kicad_sch"));
    let schematic = read(&first, &[("first.kicad_sch", &first)]).unwrap();
    assert_eq!(schematic.sheets.len(), 1);
    assert!(has_note(&schematic, "one of the sheets above it"));

    let a = file(&sheet("B", "b.kicad_sch"));
    let b = file(&sheet("A", "a.kicad_sch"));
    let first = file(&sheet("A", "a.kicad_sch"));
    let schematic = read(&first, &[("a.kicad_sch", &a), ("b.kicad_sch", &b)]).unwrap();
    assert_eq!(schematic.sheets.len(), 3);
    assert!(has_note(&schematic, "one of the sheets above it"));
}

#[test]
fn sheets_that_double_at_every_step_are_refused() {
    let names: Vec<String> = (0..20).map(|i| format!("s{i}.kicad_sch")).collect();
    let files: Vec<String> = (0..20)
        .map(|i| {
            let below = format!("s{}.kicad_sch", i + 1);
            file(&(sheet("A", &below) + &sheet("B", &below)))
        })
        .collect();
    let all: Vec<(&str, &str)> = names
        .iter()
        .zip(&files)
        .map(|(n, f)| (n.as_str(), f.as_str()))
        .collect();
    assert!(matches!(read(&files[0], &all), Err(ReadError::Invalid(_))));
}

#[test]
fn a_sheet_outside_the_folder_is_not_opened() {
    for outside in ["../x.kicad_sch", "/x.kicad_sch", "C:\\\\x.kicad_sch"] {
        let first = file(&sheet("Out", outside));
        let schematic = read_schematic("first.kicad_sch", first.as_bytes(), None, &mut |name| {
            panic!("opened {name}")
        })
        .unwrap();
        assert!(has_note(&schematic, "not inside the schematic's folder"));
        assert!(has_note(&schematic, "omitted"));
    }
}

#[test]
fn a_missing_sheet_and_an_open_sheet_pin_are_noted() {
    let schematic = read(&file(&sheet("Gone", "gone.kicad_sch")), &[]).unwrap();
    assert!(has_note(&schematic, "could not be read (no such file)"));
    let below = file(&resistor("R1", 0));
    let schematic = read(
        &file(&sheet("Sub", "sub.kicad_sch")),
        &[("sub.kicad_sch", &below)],
    );
    assert!(has_note(
        &schematic.unwrap(),
        "1 sheet pins have no hierarchical label"
    ));
}

#[test]
fn references_without_an_instance_are_noted() {
    let schematic = read(&file(&resistor("R7", 0)), &[]).unwrap();
    assert_eq!(schematic.parts[0].reference, "R7");
    assert!(has_note(
        &schematic,
        "1 symbols do not say what they are called"
    ));
}

/// KiCad 10.0.9 reads such a file but gives the symbol no pins; the format page says it takes
/// the units of the symbol it extends.
#[test]
fn an_extended_symbol_has_the_pins_of_the_other() {
    let text = file(&resistor("R1", 0)).replace(
        "(lib_symbols",
        "(lib_symbols (symbol \"t:D\" (extends \"R\") (property \"Value\" \"D\"))",
    );
    let text = text.replace("(lib_id \"t:R\")", "(lib_id \"t:D\")");
    let schematic = read(&text, &[]).unwrap();
    assert_eq!(schematic.nets.len(), 2);
    assert_eq!(schematic.parts[0].symbol, "D");
    assert!(has_note(&schematic, "extend another one"));
    // A symbol that extends itself has no pins, and its part is left out.
    let circle = text.replace("(extends \"R\")", "(extends \"D\")");
    let schematic = read(&circle, &[]).unwrap();
    assert!(schematic.nets.is_empty());
    assert!(has_note(&schematic, "no library symbol"));
}

/// A junction on a bus under its label: the label is still on the bus with the other one, so the
/// first net of `X[0..1]` is the first one of the global `D[0..1]`.
#[test]
fn a_label_on_a_junction_of_a_bus_names_the_bus() {
    let body = [
        resistor("R1", 0),
        "(label \"X0\" (at 0 0 0))".to_string(),
        "(bus (pts (xy 20 0) (xy 40 0)))".to_string(),
        "(junction (at 30 0))".to_string(),
        "(global_label \"D[0..1]\" (shape input) (at 30 0 0))".to_string(),
        "(label \"X[0..1]\" (at 35 0 0))".to_string(),
    ]
    .join("\n");
    let schematic = read(&file(&body), &[]).unwrap();
    assert!(schematic.nets.iter().any(|n| n.name == "D0"));
}

/// A reference in a variable's name leads to one other symbol, not through thousands.
#[test]
fn a_long_chain_of_references_ends() {
    let chain = format!("${{{}VALUE}}", "R1:".repeat(100_000));
    let text = file(&resistor("R1", 0)).replace("1k", &chain);
    let schematic = read(&text, &[]).unwrap();
    assert_eq!(schematic.parts[0].value, chain);
    assert!(has_note(&schematic, "text variables are not known"));
}

#[test]
fn a_file_cut_or_changed_anywhere_does_not_crash() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/schematics/old-header/old-header.kicad_sch"
    );
    let whole = std::fs::read(path).unwrap();
    for end in (0..whole.len()).step_by(7) {
        let _ = read_file(&whole[..end]);
        for byte in [b'(', b')', b'"', b'9', b'-', 0xFF] {
            let mut changed = whole.clone();
            changed[end] = byte;
            let _ = read_schematic("x", &changed, None, &mut |_| Err("none".into()));
        }
    }
}
