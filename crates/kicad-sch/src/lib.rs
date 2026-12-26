//! KiCad `.kicad_sch` reader: reads a schematic with the sheets below it, and works out its parts
//! and nets.
//!
//! A schematic is not a board, so this crate has its own small model ([`Schematic`],
//! [`SheetFile`]) and does not fill in the board model. [`read_file`] reads one file;
//! [`read_schematic`] and [`read_path`] read a whole schematic.
//!
//! Sources (see LEGAL.md): KiCad's published format pages, and schematics of our own that we gave
//! to KiCad 10.0.9, run as a program, to see the netlist it writes. Never KiCad's source code.
//! What is read, the rules for nets and their names, and what is not read are listed in
//! docs/support/kicad-schematic.md.

mod bus;
mod design;
mod file;
mod folder;
mod model;
mod nets;
mod parts;
mod place;
mod vars;

pub use design::{sheet_path, Project, MAX_SHEETS, MAX_SHEET_DEPTH};
pub use file::{read_file, starts_like_a_schematic, NEWEST_VERSION, OLDEST_VERSION};
pub use folder::read_path;
pub use model::*;

use board_model::{Note, ReadError, Severity};

/// Reads a schematic: `bytes` is the first file, called `name`, and `open` gives the bytes of a
/// sheet file by its path from the first file's folder (with `/` between its parts, and never
/// leading out of that folder). A sheet `open` has no file for is left out with a note.
pub fn read_schematic(
    name: &str,
    bytes: &[u8],
    project: Option<&Project>,
    open: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Schematic, ReadError> {
    let mut notes = Vec::new();
    let mut tally = vars::Tally::default();
    let mut design = design::Design::load(name, bytes, project, open, &mut notes, &mut tally)?;
    let parts = parts::parts(&design, &mut notes, &mut tally);
    let nets = nets::nets(&design, &mut notes, &mut tally)?;
    if tally.unknown > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{} text variables are not known and stay as they are written",
                tally.unknown
            ),
        });
    }
    if tally.cut > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{} text variables name each other without end or make a text too long; they stay \
                 as they are written",
                tally.cut
            ),
        });
    }
    // The notes of each file, with the file's name when there are several.
    let several = design.files.len() > 1;
    for (path, file) in &design.files {
        for note in &file.notes {
            notes.push(Note {
                severity: note.severity,
                message: if several {
                    format!("{path}: {}", note.message)
                } else {
                    note.message.clone()
                },
            });
        }
    }
    Ok(Schematic {
        sheets: design.sheets.iter().map(|s| s.sheet.clone()).collect(),
        files: std::mem::take(&mut design.files).into_iter().collect(),
        parts,
        nets,
        notes,
    })
}
