//! 3D models embedded in a board or in one of its footprints:
//! `(embedded_files (file (name "box.step") (type model) (data |..|)))`, linked from a footprint
//! as `(model "kicad-embed://box.step" ...)`.
//!
//! KiCad 10.0.9 saved this on `tests/boards/k10-embedded-models`: the board's list holds each
//! file's name, type `model`, data, and checksum, and a footprint's list names a file with no
//! data. The data is zstd, then base64 between two `|` characters, as an embedded font's is, so
//! we unpack it with the same bounded code ([`crate::fonts::unpack`]). The checksum is 32
//! hexadecimal digits of a kind we have not worked out, so it is not checked; a note says so.
//! `docs/kicad-models.md` has what KiCad does with it. The data is untrusted: at most
//! [`MAX_FILES`] files per list and [`MAX_TOTAL`] unpacked bytes for the whole board, shared by
//! the board's list and every footprint's list. A file that cannot be read gets a note and is
//! left out; the footprint's link then stays an unresolved link.

use board_model::{Note, Severity};

use crate::sexpr::Node;

/// The link prefix KiCad uses for a model held in the board or footprint.
pub const PREFIX: &str = "kicad-embed://";
/// The most `file` entries looked at in one list.
const MAX_FILES: usize = 64;
/// The most bytes all embedded models together may unpack to, in one board.
pub const MAX_TOTAL: usize = 256 << 20;

/// One model file read from an `embedded_files` list.
#[derive(Clone)]
pub struct File {
    /// The file's name in the list, e.g. "box.step"; links name it after [`PREFIX`].
    pub name: String,
    pub data: Vec<u8>,
}

/// Reads the model files of `node`'s `embedded_files` list (`node` is the board or a footprint).
/// `budget` is what is left of [`MAX_TOTAL`]; each file takes what it unpacked, or the most it
/// could have cost when it fails. An entry without data whose name is in `held` (the board's
/// files, for a footprint) only names that file, so it gets no note.
pub fn read(node: &Node, held: &[File], budget: &mut usize, notes: &mut Vec<Note>) -> Vec<File> {
    let mut out = Vec::new();
    let Some(files) = node.child("embedded_files") else {
        return out;
    };
    for (i, file) in files.children("file").enumerate() {
        if file.child("type").and_then(|t| t.str_at(0)) != Some("model") {
            continue;
        }
        if i >= MAX_FILES {
            notes.push(note(
                Severity::Dropped,
                format!("embedded file(s) past the first {MAX_FILES} of a list were omitted"),
            ));
            break;
        }
        let name = file.child("name").and_then(|n| n.str_at(0)).unwrap_or("?");
        let Some(data) = file.child("data").and_then(|d| d.str_at(0)) else {
            if held.iter().any(|f| f.name == name) {
                continue;
            }
            notes.push(note(
                Severity::Warning,
                format!("the embedded 3D model {name} has no data"),
            ));
            continue;
        };
        match crate::fonts::unpack(data, *budget) {
            Ok(bytes) => {
                *budget = budget.saturating_sub(bytes.len());
                notes.push(match file.child("checksum") {
                    Some(_) => note(
                        Severity::Info,
                        "embedded 3D model checksum(s) were not checked".into(),
                    ),
                    None => note(
                        Severity::Warning,
                        "embedded 3D model(s) with no checksum, which KiCad 10 reports as an error"
                            .into(),
                    ),
                });
                out.push(File {
                    name: name.to_string(),
                    data: bytes,
                });
            }
            Err((why, spent)) => {
                *budget = budget.saturating_sub(spent);
                notes.push(note(
                    Severity::Warning,
                    format!("the embedded 3D model {name} could not be unpacked ({why})"),
                ));
            }
        }
    }
    out
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}
