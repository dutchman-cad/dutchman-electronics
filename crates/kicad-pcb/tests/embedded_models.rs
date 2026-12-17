//! 3D models held inside a board or one of its footprints (`kicad-embed://name` links), on boards
//! written by hand from KiCad's published file-format documentation.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::indexing_slicing
)]

use board_model::{InputFormat, ModelSource, Severity};
use kicad_pcb::KiCad;

fn base64_of(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=c.len() {
            out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
        }
        out.extend(std::iter::repeat_n('=', 2 - (c.len() - 1)));
    }
    out
}

/// A zstd frame holding `data` in stored (uncompressed) blocks, as base64 between two `|`.
fn packed(data: &[u8]) -> String {
    let mut f = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x58];
    let blocks: Vec<&[u8]> = data.chunks(100_000).collect();
    for (i, b) in blocks.iter().enumerate() {
        let last = u32::from(i + 1 == blocks.len());
        let header = ((b.len() as u32) << 3) | last;
        f.extend_from_slice(&header.to_le_bytes()[..3]);
        f.extend_from_slice(b);
    }
    format!("|{}|", base64_of(&f))
}

fn file_entry(name: &str, kind: &str, data: &[u8]) -> String {
    format!(
        "(file (name \"{name}\") (type {kind}) (data {}))",
        packed(data)
    )
}

fn footprint(reference: &str, x: f64, link: &str, embedded: &str) -> String {
    format!(
        "(footprint \"test:R\" (layer \"F.Cu\") (at {x} 10)\n\
           (property \"Reference\" \"{reference}\" (at 0 0 0) (layer \"F.SilkS\"))\n\
           {embedded}\n\
           (model \"{link}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))\n"
    )
}

fn board(top: &str, footprints: &[String]) -> String {
    format!(
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\")\n\
         (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         (gr_rect (start 0 0) (end 40 20) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n\
         {}\n{top})",
        footprints.concat()
    )
}

const BOX_A: &[u8] = b"ISO-10303-21;\nDATA;\n#1=BOX_A;\nENDSEC;\nEND-ISO10303-21;\n";
const BOX_B: &[u8] = b"ISO-10303-21;\nDATA;\n#1=BOX_B;\nENDSEC;\nEND-ISO10303-21;\n";

fn embedded_id(source: &ModelSource) -> &str {
    match source {
        ModelSource::Embedded { id } => id,
        other => panic!("not embedded: {other:?}"),
    }
}

#[test]
fn a_board_level_embedded_model_is_read_once_and_shared() {
    let top = format!(
        "(embedded_files {})",
        file_entry("box.step", "model", BOX_A)
    );
    let text = board(
        &top,
        &[
            footprint("R1", 10.0, "kicad-embed://box.step", ""),
            footprint("R2", 20.0, "kicad-embed://box.step", ""),
        ],
    );
    let o = KiCad.read(text.as_bytes()).unwrap();
    assert_eq!(o.models.len(), 1);
    assert_eq!(o.models[0].name, "box.step");
    assert_eq!(o.models[0].step, BOX_A);
    let ids: Vec<&str> = o
        .board
        .components
        .iter()
        .map(|c| embedded_id(&c.models[0].source))
        .collect();
    assert_eq!(ids, [o.models[0].id.as_str(); 2]);
    assert!(!o
        .notes
        .iter()
        .any(|n| n.message.contains("not stored in it")));
}

#[test]
fn a_footprint_own_embedded_model_wins_over_the_board_one_of_the_same_name() {
    let top = format!(
        "(embedded_files {})",
        file_entry("box.step", "model", BOX_A)
    );
    let local = format!(
        "(embedded_files {})",
        file_entry("box.step", "model", BOX_B)
    );
    let text = board(
        &top,
        &[
            footprint("R1", 10.0, "kicad-embed://box.step", &local),
            footprint("R2", 20.0, "kicad-embed://box.step", ""),
        ],
    );
    let o = KiCad.read(text.as_bytes()).unwrap();
    assert_eq!(o.models.len(), 2);
    let body = |designator: &str| {
        let c = o
            .board
            .components
            .iter()
            .find(|c| c.designator == designator)
            .unwrap();
        let id = embedded_id(&c.models[0].source);
        o.models.iter().find(|m| m.id == id).unwrap().step.clone()
    };
    assert_eq!(body("R1"), BOX_B);
    assert_eq!(body("R2"), BOX_A);
}

#[test]
fn a_missing_embedded_model_stays_a_link_with_a_warning() {
    let text = board("", &[footprint("R1", 10.0, "kicad-embed://gone.step", "")]);
    let o = KiCad.read(text.as_bytes()).unwrap();
    assert!(o.models.is_empty());
    assert!(matches!(
        o.board.components[0].models[0].source,
        ModelSource::External { .. }
    ));
    assert!(o.notes.iter().any(|n| n.severity == Severity::Warning
        && n.message.contains("gone.step")
        && n.message.contains("not in the board")));
}

#[test]
fn damaged_embedded_model_data_is_a_warning_not_a_failure() {
    let top = "(embedded_files (file (name \"box.step\") (type model) (data |AAAA!AAA|)))";
    let text = board(top, &[footprint("R1", 10.0, "kicad-embed://box.step", "")]);
    let o = KiCad.read(text.as_bytes()).unwrap();
    assert!(o.models.is_empty());
    assert!(o.notes.iter().any(|n| n
        .message
        .contains("embedded 3D model box.step could not be unpacked")));
}

#[test]
fn embedded_files_that_are_neither_fonts_nor_models_are_counted() {
    let top = format!(
        "(embedded_files {} {})",
        file_entry("box.step", "model", BOX_A),
        file_entry("notes.txt", "other", b"hello")
    );
    let text = board(&top, &[footprint("R1", 10.0, "kicad-embed://box.step", "")]);
    let o = KiCad.read(text.as_bytes()).unwrap();
    assert!(o.notes.iter().any(|n| n
        .message
        .starts_with("1 embedded file(s) that are neither fonts nor 3D models")));
}
