//! Every test board of every format, read, written to JSON with serde, read back, and compared.
//! The two outcomes must be equal in all that the JSON holds, and every float must have the same bits.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "gencad",
    feature = "fritzing"
))]

use board_model::{ReadError, ReadOutcome};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type Failure = Box<dyn std::error::Error>;

/// An ODB++ job folder as a job tree.
struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The folders that hold test boards: every crate's `tests/boards` and the open-hardware boards.
fn board_roots() -> Result<Vec<PathBuf>, Failure> {
    let mut roots = Vec::new();
    for entry in std::fs::read_dir(repository().join("crates"))? {
        let crate_dir = entry?.path();
        for name in ["boards", "open-hardware"] {
            let root = crate_dir.join("tests").join(name);
            if root.is_dir() {
                roots.push(root);
            }
        }
    }
    roots.sort();
    Ok(roots)
}

/// Every folder under `root`, `root` first, in name order.
fn folders(root: &Path, out: &mut Vec<PathBuf>) -> Result<(), Failure> {
    out.push(root.to_path_buf());
    let mut children = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            children.push(path);
        }
    }
    children.sort();
    for child in children {
        folders(&child, out)?;
    }
    Ok(())
}

fn files_of(folder: &Path) -> Result<Vec<PathBuf>, Failure> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Every board the repository holds that a reader accepts, with the id of its format. A file or
/// folder a reader refuses (a hostile or half-made input, a file that is not a board) is left out.
fn boards() -> Result<Vec<(String, String, ReadOutcome)>, Failure> {
    let repository = repository().canonicalize()?;
    let shown = |p: &Path| {
        p.canonicalize()
            .ok()
            .and_then(|c| c.strip_prefix(&repository).ok().map(Path::to_path_buf))
            .unwrap_or_else(|| p.to_path_buf())
            .to_string_lossy()
            .replace('\\', "/")
    };
    let mut found = Vec::new();
    let mut all_folders = Vec::new();
    for root in board_roots()? {
        folders(&root, &mut all_folders)?;
    }
    for folder in all_folders {
        let files = files_of(&folder)?;
        // An ODB++ job folder.
        if folder.join(INFO_PATH).is_file() && folder.join(MATRIX_PATH).is_file() {
            let job = read_job(
                &std::fs::read(folder.join(INFO_PATH))?,
                &std::fs::read(folder.join(MATRIX_PATH))?,
            );
            if let Ok(outcome) = job.and_then(|j| j.read(&Folder(folder.clone()))) {
                found.push(("odbpp".to_string(), shown(&folder), outcome));
            }
        }
        // Gerber sets: one read per job file, else one for the folder's first set file.
        let mut set = Vec::new();
        let mut jobs = Vec::new();
        let mut first = None;
        for path in &files {
            let bytes = std::fs::read(path)?;
            let head = bytes.get(..bytes.len().min(4096)).unwrap_or_default();
            if !gerber::is_set_file(head) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if gerber::set_file_kind(head) == Some(gerber::SetFileKind::Job) {
                jobs.push(name.clone());
            }
            first.get_or_insert_with(|| name.clone());
            set.push(gerber::SetFile { name, bytes });
        }
        let entries: Vec<String> = if jobs.is_empty() {
            first.into_iter().collect()
        } else {
            jobs
        };
        for entry in entries {
            if let Ok(outcome) = gerber::read_set(&entry, &set) {
                found.push(("gerber".to_string(), shown(&folder.join(&entry)), outcome));
            }
        }
        // Single-file formats.
        for path in files {
            let bytes = std::fs::read(&path)?;
            let head = bytes.get(..bytes.len().min(4096)).unwrap_or_default();
            let extension = dutchman_electronics::extension_of(&path);
            let Some(format) = dutchman_electronics::detect(head, extension.as_deref()) else {
                continue;
            };
            if matches!(format.id(), "gerber_x2" | "odbpp") || gerber::is_set_file(head) {
                continue;
            }
            if let Ok(outcome) = format.read(&bytes) {
                found.push((format.id().to_string(), shown(&path), outcome));
            }
        }
    }
    Ok(found)
}

/// The first place two texts differ, for a failure message.
fn first_difference(a: &str, b: &str) -> String {
    let at = a
        .bytes()
        .zip(b.bytes())
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| a.len().min(b.len()));
    let from = at.saturating_sub(60);
    let cut = |s: &str| {
        s.get(from..(at + 60).min(s.len()))
            .unwrap_or_default()
            .to_string()
    };
    format!(
        "first difference near byte {at}:\n  before: {}\n  after:  {}",
        cut(a),
        cut(b)
    )
}

/// The outcome without what the board model says it does not write to JSON. Each such field is
/// named here, so a new one makes the test fail until it is named too.
fn written(outcome: &ReadOutcome) -> ReadOutcome {
    let mut out = outcome.clone();
    let board = &mut out.board;
    if let Some(stack) = &mut board.stack {
        stack.assumed = false;
    }
    board.keepouts.clear();
    board.unplaced_copper.clear();
    board.net_classes.clear();
    board.differential_pairs.clear();
    board.part_classes.clear();
    board.nets_stated = false;
    board.fabrication = Default::default();
    board.dimensions.clear();
    board.marks = Default::default();
    board.kept = Default::default();
    board.appearance.color_words.names_only = Default::default();
    board.appearance.line_styles.clear();
    board.appearance.default_colors = false;
    board.appearance.view_colors = false;
    board.strata.clear();
    board.pad_paste.clear();
    board.hole_paste.clear();
    board.footprint_mask.clear();
    board.footprint_paste.clear();
    board.further_layers.clear();
    board.outer_pads.clear();
    board.pours.clear();
    board.pour_notes.clear();
    board.zone_settings = Default::default();
    board.shown_names.clear();
    board.outline_width = None;
    board.thickness_assumed = false;
    board.outline_segment_widths.clear();
    for rule in &mut board.design_rules {
        rule.least_clearance = None;
    }
    out
}

#[test]
fn every_test_board_survives_a_json_round_trip() -> Result<(), Failure> {
    let boards = boards()?;
    let mut per_format: BTreeMap<String, usize> = BTreeMap::new();
    for (format, name, outcome) in &boards {
        *per_format.entry(format.clone()).or_default() += 1;
        let json = serde_json::to_string(outcome)?;
        let outcome = &written(outcome);
        let back: ReadOutcome = serde_json::from_str(&json)
            .map_err(|e| format!("{name} ({format}): cannot read its JSON back: {e}"))?;
        // `Debug` prints every float with all the digits that tell it apart, and NaN as NaN, so
        // equal text is equal bits (and `-0.0` is not `0.0`); `==` backs it up where no NaN is.
        let (before, after) = (format!("{outcome:?}"), format!("{back:?}"));
        assert!(
            before == after,
            "{name} ({format}) changed in the JSON round trip: {}",
            first_difference(&before, &after)
        );
        assert!(
            back == *outcome,
            "{name} ({format}) is not equal after the round trip"
        );
        // The JSON itself is stable: writing the copy gives the same text.
        assert_eq!(serde_json::to_string(&back)?, json, "{name} ({format})");
    }
    for format in [
        "altium_pcbdoc",
        "kicad_pcb",
        "tscircuit_circuit_json",
        "gerber",
        "eagle_brd",
        "ipc2581",
        "odbpp",
        "gencad",
        "fritzing",
    ] {
        let count = per_format.get(format).copied().unwrap_or(0);
        assert!(count > 0, "no {format} test board was read: {per_format:?}");
    }
    Ok(())
}
