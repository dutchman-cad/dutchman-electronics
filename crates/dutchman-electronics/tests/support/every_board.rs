//! Every test board of this repository, by format, and one conversion of a board in memory.
//!
//! The boards are those that `json_roundtrip.rs` collects: every crate's `tests/boards` and
//! `tests/open-hardware`. A file that its reader refuses is left out, as there.
//!
//! A format with many boards is split into parts, so that no single test takes long. The parts
//! take turns through the sorted list, so each one gets small and large boards.
#![allow(dead_code, unused_imports, unused_macros)]

use board_model::ReadOutcome;
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::Document;
use dutchman_electronics::convert::{self, Target};
use dutchman_electronics::package;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many wrong things one failing test prints. The rest is counted.
const MOST_PRINTED: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Altium,
    /// Our own KiCad boards.
    Kicad,
    /// The openly licensed KiCad boards, which are larger.
    OpenHardware,
    Tscircuit,
    Gerber,
    Eagle,
    Ipc2581,
    Odbpp,
    Easyeda,
    Librepcb,
    Gencad,
    Fritzing,
}

impl Format {
    pub fn is_kicad(self) -> bool {
        matches!(self, Format::Kicad | Format::OpenHardware)
    }

    /// The ID that the reader of the format gives itself.
    fn id(self) -> &'static str {
        match self {
            Format::Altium => "altium_pcbdoc",
            Format::Kicad | Format::OpenHardware => "kicad_pcb",
            Format::Tscircuit => "tscircuit_circuit_json",
            Format::Gerber => "gerber_x2",
            Format::Eagle => "eagle_brd",
            Format::Ipc2581 => "ipc2581",
            Format::Odbpp => "odbpp",
            Format::Easyeda => "easyeda_std",
            Format::Librepcb => "librepcb",
            Format::Gencad => "gencad",
            Format::Fritzing => "fritzing",
        }
    }
}

/// One board file, the project file of a LibrePCB board, or the folder of an ODB++ job.
#[derive(Clone, Debug)]
pub struct Source {
    pub format: Format,
    /// The path from the root of the repository, with `/`.
    pub name: String,
    pub path: PathBuf,
}

/// Makes one test for each part of each format. `$check` takes a [`Source`] and what its reader
/// gives, and returns what is wrong.
macro_rules! every_format {
    ($check:path) => {
        every_format! { $check;
            altium_1: Altium 0 of 8;
            altium_2: Altium 1 of 8;
            altium_3: Altium 2 of 8;
            altium_4: Altium 3 of 8;
            altium_5: Altium 4 of 8;
            altium_6: Altium 5 of 8;
            altium_7: Altium 6 of 8;
            altium_8: Altium 7 of 8;
            kicad_1: Kicad 0 of 6;
            kicad_2: Kicad 1 of 6;
            kicad_3: Kicad 2 of 6;
            kicad_4: Kicad 3 of 6;
            kicad_5: Kicad 4 of 6;
            kicad_6: Kicad 5 of 6;
            open_hardware_1: OpenHardware 0 of 4;
            open_hardware_2: OpenHardware 1 of 4;
            open_hardware_3: OpenHardware 2 of 4;
            open_hardware_4: OpenHardware 3 of 4;
            tscircuit: Tscircuit 0 of 1;
            gerber_1: Gerber 0 of 2;
            gerber_2: Gerber 1 of 2;
            eagle_1: Eagle 0 of 4;
            eagle_2: Eagle 1 of 4;
            eagle_3: Eagle 2 of 4;
            eagle_4: Eagle 3 of 4;
            ipc2581: Ipc2581 0 of 1;
            odbpp_1: Odbpp 0 of 4;
            odbpp_2: Odbpp 1 of 4;
            odbpp_3: Odbpp 2 of 4;
            odbpp_4: Odbpp 3 of 4;
            easyeda: Easyeda 0 of 1;
            librepcb: Librepcb 0 of 1;
            gencad_1: Gencad 0 of 2;
            gencad_2: Gencad 1 of 2;
            fritzing: Fritzing 0 of 1;
        }
    };
    ($check:path; $($name:ident: $format:ident $part:literal of $parts:literal;)*) => {
        $(
            #[test]
            fn $name() {
                crate::every_board::each(
                    crate::every_board::Format::$format,
                    ($part, $parts),
                    &$check,
                );
            }
        )*
    };
}
pub(crate) use every_format;

/// Runs `check` on part `part` of `parts` of a format's boards, and fails with everything that is
/// wrong on all of them, not with the first thing alone.
pub fn each(
    format: Format,
    (part, parts): (usize, usize),
    check: &dyn Fn(&Source, &ReadOutcome) -> Vec<String>,
) {
    let mut checked = 0_usize;
    let mut wrong = Vec::new();
    let own = sources(format).into_iter().skip(part).step_by(parts);
    for source in own {
        let Ok(read) = read(&source.path) else {
            continue;
        };
        checked += 1;
        let found = check(&source, &read);
        wrong.extend(found.into_iter().map(|w| format!("{}: {w}", source.name)));
    }
    assert!(
        checked > 0,
        "no board of {format:?} was read in part {part} of {parts}, so nothing was checked"
    );
    fail_with(&wrong, &format!("{checked} board(s) of {format:?}"));
}

/// Fails when the list is not empty.
pub fn fail_with(wrong: &[String], what: &str) {
    let shown = wrong.iter().take(MOST_PRINTED).cloned();
    let shown: Vec<String> = shown.collect();
    assert!(
        wrong.is_empty(),
        "{} thing(s) are wrong on {what}; the first {}:\n{}",
        wrong.len(),
        shown.len(),
        shown.join("\n")
    );
}

/// The board as `convert` reads it.
pub fn read(path: &Path) -> Result<ReadOutcome, String> {
    let input = package::open(path, &package::Open::default())?;
    package::read_design(&input, None, None).map(|(_, read)| read)
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn children(folder: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let all = std::fs::read_dir(folder).unwrap();
    let mut all: Vec<PathBuf> = all.map(|entry| entry.unwrap().path()).collect();
    all.sort();
    all.into_iter().partition(|path| path.is_dir())
}

fn head_of(path: &Path) -> Vec<u8> {
    let mut head = Vec::new();
    // As many bytes as the command looks at.
    let most = dutchman_electronics::DETECT_HEAD_BYTES as u64;
    let file = File::open(path).unwrap().take(most);
    std::io::BufReader::new(file)
        .read_to_end(&mut head)
        .unwrap();
    head
}

/// Every board of a format, in the order of the paths.
pub fn sources(format: Format) -> Vec<Source> {
    let repository = repository();
    let (crates, _) = children(&repository.join("crates"));
    let mut folders = Vec::new();
    for own in crates {
        for name in ["boards", "open-hardware"] {
            if (name == "open-hardware") != (format == Format::OpenHardware) {
                continue;
            }
            let root = own.join("tests").join(name);
            if root.is_dir() {
                folders.push(root);
            }
        }
    }
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        let (below, files) = children(&folder);
        folders.extend(below);
        match format {
            Format::Odbpp => {
                let job = [odbpp::INFO_PATH, odbpp::MATRIX_PATH];
                if job.iter().all(|path| folder.join(path).is_file()) {
                    found.push(folder);
                }
            }
            Format::Gerber => found.extend(gerber_entries(files)),
            // The file that a person opens names the folder of the whole project.
            Format::Librepcb => found.extend(
                files
                    .into_iter()
                    .filter(|path| path.extension().is_some_and(|e| e == "lpp")),
            ),
            _ => found.extend(files.into_iter().filter(|path| is_of(path, format))),
        }
    }
    found.sort();
    found
        .into_iter()
        .map(|path| Source {
            format,
            name: path
                .strip_prefix(&repository)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/"),
            path,
        })
        .collect()
}

/// One entry for each job file of a folder of Gerber files, else its first file.
fn gerber_entries(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let set: Vec<(PathBuf, Vec<u8>)> = files
        .into_iter()
        .map(|path| {
            let head = head_of(&path);
            (path, head)
        })
        .filter(|(_, head)| gerber::is_set_file(head))
        .collect();
    let is_job =
        |head: &[u8]| matches!(gerber::set_file_kind(head), Some(gerber::SetFileKind::Job));
    let jobs: Vec<PathBuf> = set
        .iter()
        .filter(|(_, head)| is_job(head))
        .map(|(path, _)| path.clone())
        .collect();
    if jobs.is_empty() {
        set.into_iter().map(|(path, _)| path).take(1).collect()
    } else {
        jobs
    }
}

fn is_of(path: &Path, format: Format) -> bool {
    let extension = dutchman_electronics::extension_of(path);
    // Opening a tscircuit source could start its build tool, and its Circuit JSON is here too.
    if extension.as_deref() == Some("tsx") {
        return false;
    }
    let head = head_of(path);
    if gerber::is_set_file(&head) {
        return false;
    }
    dutchman_electronics::detect(&head, extension.as_deref())
        .is_some_and(|found| found.id() == format.id())
}

/// A new file, and the board that its reader gives back.
pub struct New {
    pub document: Document,
    pub bytes: Vec<u8>,
    pub notes: Vec<Note>,
    /// How many files of 3D models go beside it.
    pub models: usize,
    pub back: ReadOutcome,
}

/// Converts a board that is in memory, in the steps of `convert`.
///
/// Three steps of the command are not here. It widens texts to the fonts of this computer, which
/// makes the result differ between computers; it takes model files and the project file from
/// beside the board, which a changed board in memory does not have. The tests that need those
/// run the command itself ([`command`]).
pub fn write(read: &ReadOutcome, from_kicad: bool, target: Target) -> Result<New, String> {
    let mut read = read.clone();
    let to_kicad = target == Target::Kicad;
    read.keep_zone_notes(target != Target::Tscircuit);
    let budget = convert::limits(target);
    let document = if from_kicad && to_kicad {
        board_neutral::convert_read_keeping_links(&read, &budget, true)
    } else {
        board_neutral::convert_read_with_bodies(&read, &budget)
    }
    .map_err(|refusal| refusal.to_string())?;
    let (bytes, notes, models) = encode(&document, target)?;
    let mut new = New {
        back: read_back(&bytes, target)?,
        document,
        bytes,
        notes,
        models,
    };
    if to_kicad {
        let kept = dutchman_board_format_kicad::SharedSettings::new(&new.document);
        new.notes.retain(|note| !kept.keeps(note));
        board_neutral::leave_out_kept_purposes(&read.board, &mut new.notes);
    }
    Ok(new)
}

/// The file, every note, and the number of model files.
pub fn encode(document: &Document, target: Target) -> Result<(Vec<u8>, Vec<Note>, usize), String> {
    let budget = Budget::default();
    match target {
        Target::Kicad => {
            let (encoded, models) =
                dutchman_board_format_kicad::encode_with_models(document, &budget, false)
                    .map_err(|refusal| refusal.to_string())?;
            // This writer gives its own notes only; the other one also gives the document's.
            let mut notes = document.notes.clone();
            notes.extend(encoded.notes);
            Ok((encoded.bytes, notes, models.len()))
        }
        Target::Tscircuit => {
            let (encoded, models) =
                dutchman_board_format_tscircuit::encode_with_models(document, &budget, false)
                    .map_err(|refusal| refusal.to_string())?;
            Ok((encoded.bytes, encoded.notes, models.len()))
        }
        Target::Neutral => {
            let encoded = dutchman_board_format_neutral::encode(document, &budget)
                .map_err(|refusal| refusal.to_string())?;
            Ok((encoded.bytes, document.notes.clone(), 0))
        }
    }
}

/// Reads a new KiCad board or Circuit JSON file.
pub fn read_back(bytes: &[u8], target: Target) -> Result<ReadOutcome, String> {
    match target {
        Target::Kicad => kicad_pcb::read_for_design(bytes, &kicad_pcb::Variables::default()),
        Target::Tscircuit => tscircuit_json::CircuitJson.read_design(bytes, None),
        Target::Neutral => return Err("a neutral file has no board reader".into()),
    }
    .map_err(|error| format!("the new file cannot be read: {error}"))
}

/// A folder that goes away with the test.
pub struct Scratch(pub PathBuf);

impl Scratch {
    /// `tag` is only for people: a count keeps two folders apart whose tags differ in a sign.
    pub fn new(tag: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let count = MADE.fetch_add(1, Ordering::Relaxed);
        let safe: String = tag
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let name = format!("de-every-board-{safe}-{}-{count}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The name of the new file for a target.
pub fn file_name(target: Target) -> &'static str {
    match target {
        Target::Kicad => "new.kicad_pcb",
        Target::Tscircuit => "new.circuit.json",
        Target::Neutral => "new.json",
    }
}

/// What the command showed of one conversion, copied.
pub struct Shown {
    pub source: ReadOutcome,
    pub document: Document,
    pub notes: Vec<Note>,
    /// The new files, the board first: the command puts it in place last and lists it first.
    pub written: Vec<PathBuf>,
}

impl Shown {
    /// The new board.
    pub fn board(&self) -> &Path {
        self.written.first().unwrap()
    }
}

/// Runs the command itself on a file, into `folder`.
pub fn command(input: &Path, target: Target, folder: &Path) -> Result<Shown, String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let request = convert::Request {
        input: input.to_path_buf(),
        target,
        out: folder.join(file_name(target)),
        notes: false,
        strict: false,
        force: false,
        board: None,
        project: None,
        entry: None,
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        module_map: None,
        heatsink_map: None,
    };
    let mut shown = None;
    let outcome = convert::run_seen(&request, &mut |seen| {
        shown = Some((
            seen.source.clone(),
            seen.document.clone(),
            seen.notes.to_vec(),
        ));
    });
    let written = outcome.written?;
    let (source, document, notes) = shown.ok_or("the command showed nothing")?;
    Ok(Shown {
        source,
        document,
        notes,
        written,
    })
}
