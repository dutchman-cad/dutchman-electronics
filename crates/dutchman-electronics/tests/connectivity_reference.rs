#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(any(
    feature = "altium",
    feature = "kicad",
    feature = "eagle",
    feature = "tscircuit",
    feature = "ipc2581",
    feature = "gencad",
    feature = "fritzing",
    feature = "gerber",
    feature = "odbpp",
    feature = "librepcb"
))]
//! Differential checks on repository fixtures, without downloading any input.
use std::path::{Path, PathBuf};

use board_model::connectivity;
#[cfg(any(
    feature = "altium",
    feature = "kicad",
    feature = "eagle",
    feature = "tscircuit",
    feature = "ipc2581",
    feature = "gencad",
    feature = "fritzing"
))]
use board_model::InputFormat;

fn files(dir: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            files(&entry.path(), found)?;
        } else {
            found.push(entry.path());
        }
    }
    Ok(())
}

fn compare(board: &board_model::Board, path: &Path) {
    // The new check also answers boards the reference could not finish.
    if let Ok(expected) = connectivity::reference_check(board) {
        let (actual, notes) = connectivity::check(board);
        assert_eq!(actual, expected, "{}: {notes:?}", path.display());
    }
}

#[cfg(any(
    feature = "altium",
    feature = "kicad",
    feature = "eagle",
    feature = "tscircuit",
    feature = "ipc2581",
    feature = "gencad",
    feature = "fritzing"
))]
fn audit(reader: &dyn InputFormat, crate_name: &str, extensions: &[&str]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_name)
        .join("tests/boards");
    let mut paths = Vec::new();
    files(&root, &mut paths).unwrap();
    for extra in ["twins", "open-hardware"] {
        let extra = root.parent().unwrap().join(extra);
        if extra.is_dir() {
            files(&extra, &mut paths).unwrap();
        }
    }
    paths.sort();
    let mut read = false;
    for path in paths {
        if !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
        {
            continue;
        }
        // Some fixture files intentionally exercise reader refusals.
        if let Ok(outcome) = reader.read(&std::fs::read(&path).unwrap()) {
            compare(&outcome.board, &path);
            read = true;
        }
    }
    assert!(read, "no readable fixtures for {crate_name}");
}

#[test]
fn repository_fixtures_keep_completed_contact_answers() {
    #[cfg(feature = "altium")]
    audit(&altium_pcbdoc::Altium, "altium-pcbdoc", &["PcbDoc"]);
    #[cfg(feature = "kicad")]
    audit(&kicad_pcb::KiCad, "kicad-pcb", &["kicad_pcb"]);
    #[cfg(feature = "eagle")]
    audit(&eagle_brd::Eagle, "eagle-brd", &["brd"]);
    #[cfg(feature = "tscircuit")]
    audit(&tscircuit_json::CircuitJson, "tscircuit-json", &["json"]);
    #[cfg(feature = "ipc2581")]
    audit(&ipc2581::Ipc2581, "ipc2581", &["xml"]);
    #[cfg(feature = "gencad")]
    audit(&gencad::Gencad, "gencad", &["cad"]);
    #[cfg(feature = "fritzing")]
    audit(&fritzing::Fritzing, "fritzing", &["fz", "fzz"]);
}

#[cfg(any(feature = "odbpp", feature = "librepcb"))]
struct Folder(PathBuf);

#[cfg(any(feature = "odbpp", feature = "librepcb"))]
impl Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => {
                Err(board_model::ReadError::TooLarge { bytes: bytes.len() })
            }
            Ok(bytes) => Ok(Some(bytes)),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(feature = "odbpp")]
impl odbpp::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        self.file(path, most)
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

#[cfg(feature = "librepcb")]
impl librepcb::Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        self.file(path, most)
    }
}

#[test]
#[cfg(feature = "odbpp")]
fn odbpp_fixture_jobs_keep_completed_answers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../odbpp/tests/boards");
    let mut paths = Vec::new();
    files(&root, &mut paths).unwrap();
    for path in paths.into_iter().filter(|p| p.ends_with(odbpp::INFO_PATH)) {
        let folder = path.parent().unwrap().parent().unwrap();
        let job = odbpp::read_job(
            &std::fs::read(&path).unwrap(),
            &std::fs::read(folder.join(odbpp::MATRIX_PATH)).unwrap(),
        )
        .unwrap();
        compare(&job.read(&Folder(folder.into())).unwrap().board, &path);
    }
}

#[test]
#[cfg(feature = "librepcb")]
fn librepcb_fixture_projects_keep_completed_answers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../librepcb/tests/boards");
    let mut paths = Vec::new();
    files(&root, &mut paths).unwrap();
    for path in paths
        .into_iter()
        .filter(|p| p.ends_with(librepcb::VERSION_PATH))
    {
        let folder = Folder(path.parent().unwrap().into());
        for board in librepcb::board_paths(&folder).unwrap() {
            compare(
                &librepcb::read_project(&folder, Some(&board)).unwrap().board,
                &path,
            );
        }
    }
}

#[test]
#[cfg(feature = "gerber")]
fn gerber_fixture_sets_keep_completed_answers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gerber/tests/boards");
    let mut paths = Vec::new();
    files(&root, &mut paths).unwrap();
    let folders: std::collections::BTreeSet<_> = paths.iter().filter_map(|p| p.parent()).collect();
    let mut read = false;
    for folder in folders {
        let mut set: Vec<_> = paths
            .iter()
            .filter(|p| p.parent() == Some(folder))
            .map(|p| gerber::SetFile {
                name: p.file_name().unwrap().to_string_lossy().into_owned(),
                bytes: std::fs::read(p).unwrap(),
            })
            .collect();
        set.sort_by(|a, b| a.name.cmp(&b.name));
        for entry in &set {
            if gerber::is_set_file(&entry.bytes) {
                if let Ok(outcome) = gerber::read_set(&entry.name, &set) {
                    compare(&outcome.board, &folder.join(&entry.name));
                    read = true;
                }
            }
        }
    }
    assert!(read);
}

#[cfg(all(feature = "fritzing", any(feature = "gerber", feature = "odbpp")))]
#[path = "../../fritzing/tests/common/mod.rs"]
mod fritzing_archive;

#[test]
#[cfg(all(feature = "fritzing", any(feature = "gerber", feature = "odbpp")))]
fn packed_fritzing_fixtures_keep_completed_answers() {
    for sketch in [fritzing_archive::SKETCH, fritzing_archive::SHAPED] {
        let bytes =
            fritzing_archive::packed(sketch, fritzing_archive::PART, fritzing_archive::DRAWING);
        let board = fritzing_archive::read(&bytes).board;
        compare(&board, Path::new("generated sketch archive"));
    }
}

#[test]
#[cfg(feature = "tscircuit")]
fn circuit_json_panel_selections_keep_completed_answers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tscircuit-json/tests/boards/feature-sweep/panel.circuit.json");
    let bytes = std::fs::read(&root).unwrap();
    for selection in ["1", "2"] {
        compare(
            &tscircuit_json::CircuitJson
                .read_board(&bytes, Some(selection))
                .unwrap()
                .board,
            &root,
        );
    }
}
