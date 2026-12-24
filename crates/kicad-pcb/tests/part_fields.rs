//! A footprint's fields besides `Reference` and `Value` become the part's data fields.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{InputFormat, Placement, ReadOutcome};
use kicad_pcb::KiCad;

/// Our KiCad 7 board with these properties put into its footprint.
fn old(properties: &str) -> ReadOutcome {
    let board = include_str!("boards/older-k7-footprint.kicad_pcb");
    let edited = board.replacen(
        "(fp_text reference",
        &format!("{properties}\n (fp_text reference"),
        1,
    );
    assert_ne!(edited, board);
    KiCad.read(edited.as_bytes()).unwrap()
}

fn fields(part: &Placement) -> Vec<(&str, &str)> {
    part.properties
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

/// KiCad 10.0.9 saved this board's shown and hidden fields as below; see `k10-all-features`.
#[test]
fn a_shown_field_is_a_field_and_one_text() {
    let out = KiCad
        .read(include_bytes!("boards/k10-all-features.kicad_pcb"))
        .unwrap();
    for (designator, number) in [("R1", "RC0603-10K"), ("R2", "RC0603-1K")] {
        let part = out
            .board
            .components
            .iter()
            .find(|p| p.designator == designator)
            .unwrap();
        assert_eq!(
            fields(part),
            [("Datasheet", ""), ("Description", ""), ("MPN", number)]
        );
        let drawn = out.board.texts.iter().filter(|t| t.content == number);
        assert_eq!(drawn.count(), 1, "{designator}");
    }
    assert!(out.notes.iter().any(|n| n
        .message
        .contains("shown footprint field(s) besides Reference and Value")));
}

/// The plain form of KiCad 6 and 7, and what KiCad 10.0.9 made of each name when it saved it.
#[test]
fn an_older_file_s_words_about_the_sheet_and_symbol_are_no_fields() {
    let properties = [
        "Sheetfile",
        "Sheetname",
        "Sheet file",
        "Sheet name",
        "ki_keywords",
        "ki_fp_filters",
        "ki_locked",
        "ki_description",
        "Footprint",
        "MPN",
        "mpn",
        "footprint",
    ]
    .map(|name| format!(r#"(property "{name}" "v-{name}")"#))
    .join(" ");
    let out = old(&format!(r#"{properties} (property "Empty" "")"#));
    assert_eq!(
        fields(&out.board.components[0]),
        [
            ("Description", "v-ki_description"),
            ("Empty", ""),
            ("MPN", "v-MPN"),
            ("footprint", "v-footprint"),
            ("mpn", "v-mpn"),
        ]
    );
    assert!(out.board.texts.iter().all(|t| !t.content.starts_with("v-")));
}

#[test]
fn our_writer_s_marks_are_no_fields() {
    let out = old(
        r#"(property "source_kind" "simple_resistor" (at 0 0 0) (layer "F.Fab") (hide yes)) (property "holds" "pads_of_no_part")"#,
    );
    let part = &out.board.components[0];
    assert!(part.properties.is_empty(), "{:?}", part.properties);
    assert_eq!(part.source_kind, "simple_resistor");
}

/// KiCad keeps one field of a name; we keep both.
#[test]
fn a_repeated_name_takes_a_number() {
    let out = old(r#"(property "MPN" "a") (property "MPN" "b")"#);
    assert_eq!(
        fields(&out.board.components[0]),
        [("MPN", "a"), ("MPN_2", "b")]
    );
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.starts_with("1 part field(s) numbered")));
}
