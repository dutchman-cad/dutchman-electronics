//! We compare each part's value and fitted flag in our CC0 exports with the KiCad reading, and
//! check that the part data the board model has no place for is counted in a note.
#![cfg(all(
    feature = "kicad",
    feature = "odbpp",
    feature = "ipc2581",
    feature = "gerber"
))]

use board_model::{Board, InputFormat, Note, ReadError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn fixtures(crate_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_name)
        .join("tests/boards")
}

struct Folder(PathBuf);

impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }

    fn head(&self, path: &str, most: usize) -> std::result::Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

fn kicad(name: &str) -> Result<(Board, Vec<Note>)> {
    let out = kicad_pcb::KiCad.read(&std::fs::read(
        fixtures("kicad-pcb").join(format!("{name}.kicad_pcb")),
    )?)?;
    Ok((out.board, out.notes))
}

fn fields(board: &Board) -> BTreeMap<&str, (&str, bool)> {
    board
        .components
        .iter()
        .map(|p| (p.designator.as_str(), (p.comment.as_str(), p.fitted)))
        .collect()
}

fn has_note(notes: &[Note], needle: &str) -> bool {
    notes.iter().any(|n| n.message.contains(needle))
}

#[test]
fn odbpp_and_ipc2581_fields_agree_with_kicad() -> Result<()> {
    for name in [
        "k10-one-resistor",
        "k10-one-bottom-resistor",
        "k10-one-thru-hole-pads",
        "k10-model-placements",
        "k10-silkscreen",
    ] {
        let (reference, _) = kicad(name)?;
        let reference = fields(&reference);
        assert!(!reference.is_empty(), "{name}: no parts");
        let folder = Folder(fixtures("odbpp").join(name));
        let job = odbpp::read_job(
            &std::fs::read(folder.0.join(odbpp::INFO_PATH))?,
            &std::fs::read(folder.0.join(odbpp::MATRIX_PATH))?,
        )?;
        let odb = job.read(&folder)?;
        assert_eq!(fields(&odb.board), reference, "ODB++ {name}");
        let ipc = ipc2581::Ipc2581.read(&std::fs::read(
            fixtures("ipc2581").join(format!("{name}.xml")),
        )?)?;
        assert_eq!(fields(&ipc.board), reference, "IPC-2581 {name}");
    }
    Ok(())
}

#[test]
fn gerber_x3_values_agree_with_kicad() -> Result<()> {
    let (reference, notes) = kicad("k10-all-features")?;
    let mut files = Vec::new();
    for entry in std::fs::read_dir(fixtures("gerber").join("kicad-all-features"))? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            let bytes = std::fs::read(entry.path())?;
            if gerber::is_set_file(&bytes) {
                files.push(gerber::SetFile {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    bytes,
                });
            }
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let export = gerber::read_set("k10-all-features-job.gbrjob", &files)?;
    let reference = fields(&reference);
    let export_fields = fields(&export.board);
    for (id, (value, _)) in &reference {
        assert_eq!(export_fields.get(id).map(|f| f.0), Some(*value), "{id}");
    }
    // R3 is marked do not populate in the board. The component layer has no such flag, so the
    // export reads it as fitted; the set's note says so.
    assert_eq!(reference["R3"], ("4k7", false));
    assert_eq!(export_fields["R3"], ("4k7", true));
    assert!(has_note(&export.notes, "no do-not-populate flag"));
    // The board's manufacturer part numbers (R1 and R2) and its footprint flags have no place
    // in the board model; the KiCad reading counts them.
    assert!(has_note(
        &notes,
        "field(s) not kept in the board model: MPN"
    ));
    Ok(())
}

#[test]
fn kicad_counts_footprint_flags_it_does_not_keep() -> Result<()> {
    let (reference, notes) = kicad("k10-dnp")?;
    let by_name: BTreeMap<_, _> = fields(&reference).into_iter().collect();
    assert!(!by_name["R2"].1, "R2 is do not populate");
    assert!(by_name["R3"].1 && by_name["R4"].1 && by_name["R5"].1);
    let note = notes
        .iter()
        .find(|n| {
            n.message
                .contains("footprint flag(s) not kept in the board model")
        })
        .map(|n| n.message.clone())
        .unwrap_or_default();
    // One each: exclude_from_pos_files (R3), exclude_from_bom (R4), board_only (R5).
    assert!(note.starts_with("3 "), "{note}");
    for flag in ["board_only", "exclude_from_bom", "exclude_from_pos_files"] {
        assert!(note.contains(flag), "{note}");
    }
    Ok(())
}
