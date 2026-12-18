//! Cross-format electrical checks on our original CC0 k10 boards.
#![cfg(all(
    feature = "kicad",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "gerber"
))]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use board_model::{connectivity, Board, CopperItem, InputFormat, ReadError};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    pads: usize,
    vias: usize,
    // Whether the net has poured copper. Formats split one pour into different
    // numbers of regions (a Gerber region per filled piece), so we compare only
    // presence here; the connectivity check compares the pour islands.
    pours: bool,
}

fn counts(board: &Board) -> BTreeMap<String, Counts> {
    let mut nets = BTreeMap::<String, Counts>::new();
    for item in &board.copper {
        // Unassigned copper has no net name; it must not become a fictitious net.
        let Some(net) = item.net() else { continue };
        let count = nets.entry(net.to_owned()).or_default();
        match item {
            CopperItem::Pad { .. } | CopperItem::PolygonPad { .. } => count.pads += 1,
            CopperItem::Via { .. } => count.vias += 1,
            CopperItem::Region { .. } => count.pours = true,
            CopperItem::Track { .. } | CopperItem::TrackArc { .. } => {}
        }
    }
    nets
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

fn checked(board: &Board, context: &str) -> connectivity::Connectivity {
    let (result, notes) = connectivity::check(board);
    assert!(result.complete, "{context}: {notes:?}");
    result
}

fn compare(reference: &Board, export: &Board, context: &str) {
    assert_eq!(
        counts(export),
        counts(reference),
        "{context}: net item counts"
    );
    // Compare island counts, including disconnected nets and pour-only islands,
    // and the names of every short. Some fixtures deliberately contain opens.
    assert_eq!(
        checked(export, context),
        checked(reference, context),
        "{context}: connectivity"
    );
}

#[test]
fn k10_nets_agree_across_every_available_export() -> Result<()> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let ipc = crates.join("ipc2581/tests/boards");
    let odb = crates.join("odbpp/tests/boards");
    let gerber = crates.join("gerber/tests/boards");
    let kicad = crates.join("kicad-pcb/tests/boards");
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(&ipc)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "xml") {
            if let Some(name) = path.file_stem().and_then(|n| n.to_str()) {
                if name.starts_with("k10-") {
                    names.insert(name.to_owned());
                }
            }
        }
    }
    for root in [&odb, &gerber] {
        for entry in std::fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_dir() && name.starts_with("k10-") {
                names.insert(name);
            }
        }
    }
    assert_eq!(names.len(), 13, "update coverage when exports are added");
    let mut formats = [0; 3];
    for name in names {
        let mut source = kicad.join(format!("{name}.kicad_pcb"));
        if !source.exists() {
            // The library-model export has its own committed KiCad source.
            source = ipc.join("sources").join(format!("{name}.kicad_pcb"));
        }
        let reference = kicad_pcb::KiCad.read(&std::fs::read(source)?)?.board;
        checked(&reference, &name);
        let xml = ipc.join(format!("{name}.xml"));
        if xml.exists() {
            let export = ipc2581::Ipc2581.read(&std::fs::read(xml)?)?.board;
            compare(&reference, &export, &format!("{name}: IPC-2581"));
            formats[0] += 1;
        }
        let job = odb.join(&name);
        if job.is_dir() {
            let export = odbpp::read_job(
                &std::fs::read(job.join(odbpp::INFO_PATH))?,
                &std::fs::read(job.join(odbpp::MATRIX_PATH))?,
            )?
            .read(&Folder(job))?
            .board;
            compare(&reference, &export, &format!("{name}: ODB++"));
            formats[1] += 1;
        }
        let set = gerber.join(&name);
        if set.is_dir() {
            let mut files = Vec::new();
            for entry in std::fs::read_dir(set)? {
                let entry = entry?;
                if entry.file_type()?.is_file() && entry.file_name() != "README.txt" {
                    files.push(gerber::SetFile {
                        name: entry.file_name().to_string_lossy().into_owned(),
                        bytes: std::fs::read(entry.path())?,
                    });
                }
            }
            files.sort_by(|a, b| a.name.cmp(&b.name));
            let export = gerber::read_set(&format!("{name}-job.gbrjob"), &files)?.board;
            compare(&reference, &export, &format!("{name}: Gerber"));
            formats[2] += 1;
        }
    }
    assert_eq!(formats, [13, 12, 1]);
    Ok(())
}
