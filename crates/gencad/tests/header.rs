//! The header, the sections, and files that are damaged or not GenCAD at all.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Detection, InputFormat, ReadError};
use gencad::Gencad;

const RESISTOR: &str = include_str!("boards/k10-one-resistor.cad");

fn error(text: &str) -> String {
    Gencad.read(text.as_bytes()).unwrap_err().to_string()
}

#[test]
fn the_header_names_the_board() {
    let out = Gencad.read(RESISTOR.as_bytes()).unwrap();
    assert_eq!(out.board.name, "k10-one-resistor");
}

#[test]
fn the_first_lines_tell_the_format_and_the_name_does_not() {
    assert_eq!(
        Gencad.detect(RESISTOR.as_bytes(), Some("txt")),
        Detection::Yes
    );
    assert_eq!(Gencad.detect(RESISTOR.as_bytes(), None), Detection::Yes);
    let bom = format!("\u{feff}\r\n{RESISTOR}");
    assert_eq!(Gencad.detect(bom.as_bytes(), None), Detection::Yes);
    for other in [
        "",
        "hello",
        "$HEADER\n$ENDHEADER\nGENCAD 1.4\n",
        "GENCAD 1.4\n",
        "; a drawing\n$HEADER\nGENCAD 1.4\n",
    ] {
        assert_eq!(
            Gencad.detect(other.as_bytes(), Some("cad")),
            Detection::No,
            "{other:?}"
        );
    }
}

#[test]
fn versions_and_units_that_we_have_not_seen_are_refused() {
    let version = RESISTOR.replacen("GENCAD 1.4", "GENCAD 1.3", 1);
    assert!(matches!(
        Gencad.read(version.as_bytes()),
        Err(ReadError::NotYet(_))
    ));
    for unit in ["UNITS THOU", "UNITS MM", "UNITS INCH 1000"] {
        let other = RESISTOR.replacen("UNITS INCH", unit, 1);
        assert!(
            matches!(Gencad.read(other.as_bytes()), Err(ReadError::NotYet(_))),
            "{unit}"
        );
    }
    let none = RESISTOR.replacen("UNITS INCH\n", "", 1);
    assert!(error(&none).contains("no UNITS line"));
    let bare = RESISTOR.replacen("GENCAD 1.4\n", "", 1);
    assert!(error(&bare).contains("no GENCAD line"));
}

#[test]
fn a_file_cut_at_any_line_is_an_error_or_a_whole_number_of_sections() {
    let lines: Vec<&str> = RESISTOR.lines().collect();
    for end in 0..lines.len() {
        let cut = lines[..end].join("\n");
        let inside = lines[..end]
            .iter()
            .rev()
            .find(|l| l.starts_with('$'))
            .is_some_and(|l| !l.starts_with("$END"));
        if inside {
            assert!(error(&cut).contains("ends inside the section"), "{end}");
        } else {
            // Nothing is asked of such a file but that it does not crash the reader.
            let _ = Gencad.read(cut.as_bytes());
        }
    }
}

#[test]
fn bytes_changed_anywhere_never_crash_the_reader() {
    let bytes = RESISTOR.as_bytes();
    for at in (0..bytes.len()).step_by(7) {
        for new in [b'9', b'-', b'"', b'$', b'\n', 0xff] {
            let mut changed = bytes.to_vec();
            changed[at] = new;
            let _ = Gencad.read(&changed);
        }
    }
}

#[test]
fn unknown_sections_and_records_are_counted() {
    let more = RESISTOR
        .replacen("$ARTWORKS\n", "$ARTWORKS\nARTWORK a\nARTWORK b\n", 1)
        .replacen("REVISION \" \"\n", "REVISION \" \"\nATTRIBUTE a b\n", 1)
        + "$MECH\nHOLE 1 2 3\n$ENDMECH\n";
    let out = Gencad.read(more.as_bytes()).unwrap();
    let notes: Vec<&str> = out.notes.iter().map(|n| n.message.as_str()).collect();
    for expected in [
        "2 ARTWORK record(s) in $ARTWORKS omitted",
        "1 ATTRIBUTE record(s) in $HEADER omitted",
        "1 HOLE record(s) in $MECH omitted",
    ] {
        assert!(
            notes.iter().any(|n| n.starts_with(expected)),
            "{expected}: {notes:?}"
        );
    }
}

#[test]
fn a_file_past_the_size_limit_is_refused_before_it_is_read() {
    let big = vec![b' '; 64 * 1024 * 1024 + 1];
    assert!(matches!(Gencad.read(&big), Err(ReadError::TooLarge { .. })));
}

/// The board has the revision C1 in its title block.
#[test]
fn a_revision_is_said_and_an_empty_one_is_not() {
    let said = |text: &str| {
        let out = Gencad.read(text.as_bytes()).unwrap();
        out.notes.iter().any(|n| {
            n.message
                .starts_with("1 REVISION record(s) in $HEADER omitted")
        })
    };
    assert!(said(include_str!("boards/k10-all-features.cad")));
    assert!(!said(RESISTOR));
}

/// Lines that need a line before them, in a section that starts without it.
#[test]
fn records_that_belong_to_nothing_are_counted() {
    let lost = RESISTOR
        .replacen("$PADS\n", "$PADS\nCIRCLE 0 0 1\n", 1)
        .replacen("$PADSTACKS\n", "$PADSTACKS\nPAD P1 TOP 0 0\n", 1)
        .replacen("$SHAPES\n", "$SHAPES\nPIN \"9\" PAD1 0 0 TOP 0 0\n", 1)
        .replacen("$COMPONENTS\n", "$COMPONENTS\nROTATION 90\n", 1)
        .replacen("$DEVICES\n", "$DEVICES\nPART \"22k\"\n", 1)
        .replacen("$SIGNALS\n", "$SIGNALS\nNODE \"R1\" \"1\"\n", 1);
    let out = Gencad.read(lost.as_bytes()).unwrap();
    for expected in [
        "1 CIRCLE record(s) in $PADS omitted",
        "1 PAD record(s) in $PADSTACKS omitted",
        "1 PIN record(s) in $SHAPES omitted",
        "1 ROTATION record(s) in $COMPONENTS omitted",
        "1 PART record(s) in $DEVICES omitted",
        "1 NODE record(s) in $SIGNALS omitted",
    ] {
        assert!(
            out.notes.iter().any(|n| n.message.starts_with(expected)),
            "{expected}: {:?}",
            out.notes
        );
    }
    let plain = Gencad.read(RESISTOR.as_bytes()).unwrap();
    assert_eq!(out.board, plain.board);
}
