//! We compare our CC0 exports with their source boards through the readers' public APIs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
#![cfg(all(
    feature = "kicad",
    feature = "odbpp",
    feature = "ipc2581",
    feature = "gerber"
))]

use board_model::{Board, InputFormat, Placement, ReadError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn fixtures(crate_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_name)
        .join("tests/boards")
}

fn source(name: &str) -> Result<Board> {
    Ok(kicad_pcb::KiCad
        .read(&std::fs::read(
            fixtures("kicad-pcb").join(format!("{name}.kicad_pcb")),
        )?)?
        .board)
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

fn parts(board: &Board) -> BTreeMap<&str, &Placement> {
    let parts: BTreeMap<_, _> = board
        .components
        .iter()
        .map(|part| (part.designator.as_str(), part))
        .collect();
    assert_eq!(parts.len(), board.components.len(), "duplicate designators");
    parts
}

fn compare(reference: &Board, export: &Board, format: &str, name: &str) {
    let reference = parts(reference);
    let export = parts(export);
    assert_eq!(
        reference.keys().collect::<Vec<_>>(),
        export.keys().collect::<Vec<_>>(),
        "{format} {name}: designators"
    );
    for (id, expected) in reference {
        let actual = export[id];
        assert_eq!(actual.side, expected.side, "{format} {name} {id}: side");
        let distance = (actual.at.x - expected.at.x).hypot(actual.at.y - expected.at.y);
        assert!(
            distance <= 0.001,
            "{format} {name} {id}: center differs by {distance} mm"
        );
        let angle = (actual.rotation_deg - expected.rotation_deg + 180.0).rem_euclid(360.0) - 180.0;
        assert!(
            angle.abs() <= 0.001,
            "{format} {name} {id}: rotation differs by {angle} degrees"
        );
        // These literal names come from CMP records in our ODB++ exports and
        // Component packageRef attributes in our IPC-2581 exports. KiCad's reader
        // keeps the footprint's short name. ODB++ writes the library prefix into
        // the CMP name; IPC-2581 writes a generated package ID with a suffix.
        // Neither export supplies the original library-qualified footprint ID here.
        let package = match (format, expected.footprint.as_str()) {
            ("ODB++", "R_0603") => "test_R_0603",
            ("ODB++", "Header") => "test_Header",
            ("ODB++", "Part") => "test_Part",
            ("IPC-2581", "R_0603") => "R_0603_1",
            ("IPC-2581", "Header") => "Header_1",
            ("IPC-2581", "Part") => "Part_1",
            _ => expected.footprint.as_str(),
        };
        assert_eq!(actual.footprint, package, "{format} {name} {id}: package");
    }
}

#[test]
fn odbpp_and_ipc2581_parts_agree_with_kicad() -> Result<()> {
    for name in [
        "k10-empty-outline",
        "k10-four-layer-stackup",
        "k10-one-track-arc-via",
        "k10-one-zone",
        "k10-outline-shapes",
        "k10-silkscreen",
        "k10-via-tenting-spans",
        "k10-via-fill",
        "k10-one-resistor",
        "k10-one-bottom-resistor",
        "k10-one-thru-hole-pads",
        "k10-model-placements",
    ] {
        let reference = source(name)?;
        let folder = Folder(fixtures("odbpp").join(name));
        let job = odbpp::read_job(
            &std::fs::read(folder.0.join(odbpp::INFO_PATH))?,
            &std::fs::read(folder.0.join(odbpp::MATRIX_PATH))?,
        )?;
        compare(&reference, &job.read(&folder)?.board, "ODB++", name);
        let ipc = ipc2581::Ipc2581.read(&std::fs::read(
            fixtures("ipc2581").join(format!("{name}.xml")),
        )?)?;
        compare(&reference, &ipc.board, "IPC-2581", name);
    }
    Ok(())
}

#[test]
fn gerber_x3_parts_agree_with_kicad() -> Result<()> {
    for (name, folder) in [
        ("k10-all-features", "kicad-all-features"),
        ("k10-oval-drills", "kicad-oval-drills"),
    ] {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(fixtures("gerber").join(folder))? {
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
        let export = gerber::read_set(&format!("{name}-job.gbrjob"), &files)?;
        compare(&source(name)?, &export.board, "Gerber X3", name);
    }
    Ok(())
}
