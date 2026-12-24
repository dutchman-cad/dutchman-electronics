//! BOM characteristics and the approved vendor list become the fields of their parts, in the
//! layout that KiCad 10.0.9 exported from our board `k10-all-features` with its `--bom-col-mfg`,
//! `--bom-col-mfg-pn`, `--bom-col-dist`, and `--bom-col-dist-pn` options.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{InputFormat, ReadOutcome};
use ipc2581::Ipc2581;

const BASE: &str = include_str!("boards/k10-one-resistor.xml");

/// The export of one resistor with these characteristics and these vendor entries.
fn read(characteristics: &str, entries: &str) -> ReadOutcome {
    let edited = BASE
        .replace(
            r#"<Textual definitionSource="KICAD" textualCharacteristicName="Value""#,
            &format!(
                r#"{characteristics}<Textual definitionSource="KICAD" textualCharacteristicName="Value""#
            ),
        )
        .replace(
            r#"<AvlItem OEMDesignNumber="test_R_0603_10k"/>"#,
            &format!(r#"<AvlItem OEMDesignNumber="test_R_0603_10k">{entries}</AvlItem>"#),
        )
        .replace(
            r#"<Person "#,
            r#"<Enterprise id="VENDOR_0" name="Maker A" code="NONE"/><Enterprise id="VENDOR_1" name="DistName" code="NONE"/><Person "#,
        );
    assert_ne!(edited, BASE);
    Ipc2581.read(edited.as_bytes()).unwrap()
}

fn characteristic(name: &str, value: &str) -> String {
    format!(
        r#"<Textual definitionSource="KICAD" textualCharacteristicName="{name}" textualCharacteristicValue="{value}"/>"#
    )
}

fn entry(number: &str, company: &str) -> String {
    format!(
        r#"<AvlVmpn qualified="false" chosen="false"><AvlMpn name="{number}"/><AvlVendor enterpriseRef="{company}"/></AvlVmpn>"#
    )
}

fn fields(read: &ReadOutcome) -> Vec<(&str, &str)> {
    read.board.components[0]
        .properties
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

#[test]
fn characteristics_and_vendor_entries_become_fields() {
    let characteristics = [
        characteristic("Empty", ""),
        characteristic("MPN", "RC0603-10K"),
        characteristic("Manufacturer", "Maker A"),
    ]
    .concat();
    let entries = [
        entry("RC0603-10K", "VENDOR_0"),
        entry("DIST-10K", "VENDOR_1"),
    ]
    .concat();
    let out = read(&characteristics, &entries);
    // The first entry says what the characteristics say already.
    assert_eq!(
        fields(&out),
        [
            ("AVL part number_2", "DIST-10K"),
            ("AVL vendor_2", "DistName"),
            ("Empty", ""),
            ("MPN", "RC0603-10K"),
            ("Manufacturer", "Maker A"),
        ]
    );
    assert_eq!(out.board.components[0].comment, "10k");
    assert!(
        !out.notes.iter().any(|n| n.message.contains("vendor list")),
        "{:?}",
        out.notes
    );
}

#[test]
fn a_vendor_entry_of_no_part_is_counted() {
    let out = read("", "");
    assert!(fields(&out).is_empty());
    let edited = BASE.replace(
        r#"<AvlItem OEMDesignNumber="test_R_0603_10k"/>"#,
        &format!(
            r#"<AvlItem OEMDesignNumber="other">{}</AvlItem>"#,
            entry("X", "VENDOR_0")
        ),
    );
    let out = Ipc2581.read(edited.as_bytes()).unwrap();
    assert!(out.board.components[0].properties.is_empty());
    assert!(
        out.notes.iter().any(|n| n
            .message
            .starts_with("1 approved vendor list entries omitted")),
        "{:?}",
        out.notes
    );
}
