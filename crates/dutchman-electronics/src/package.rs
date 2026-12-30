//! `read <file> --out <dir> --json`: a board file into a placed-parts package
//! (`dutchman.parts/1`, dutchman-cad/dutchman#1005) that Dutchman writes into SolidCraft.
//!
//! The package is a folder of model files (STEP by default) plus a manifest printed on stdout:
//! - `models`: each geometry file once, `{id, file}` (file names relative to the folder),
//!   with `format` for a negotiated non-STEP file; absent means STEP,
//! - `parts`: placed instances, `{name, model, transform, notes}`; `name` is the stable
//!   identity (the board itself is `Board`, each component its designator),
//! - `overlays`: copper, silkscreen and solder mask as flat areas on the board's faces (see
//!   `overlay`), each with a color,
//! - a `Plating` part when the board has plated holes: the copper lining them, one tube each, all
//!   in one STEP file,
//! - `notes`: everything read but not in the package, as `Info`, `Degraded` or `Dropped`.
//!
//! The file may also be an Altium project (`.PrjPcb`, with the `altium` feature): [`open`] then
//! reads the board it holds. The reader never opens a file itself: this module opens the project
//! and its board, and fills in the board's texts that refer to the project's parameters or to
//! Altium's special strings (`altium_pcbdoc::special_strings`).

use std::io::Read;
use std::path::{Path, PathBuf};

use board_model::{
    Board, CopperItem, EmbeddedModel, ModelRef, ModelSource, Note, Placement, Severity, Side,
    MAX_INPUT_BYTES,
};
use serde_json::{json, Value};

use crate::colors::{hex, pad_look, BOARD_COLOR, BOARD_FINISH, BODY_FINISH, TSCIRCUIT_EDGE_COLOR};
pub use crate::model_format::AcceptModels;
pub use crate::standard::Bodies;
use crate::standard::{Bare, Recognizer, Standard};

mod block_height;
mod motion;
mod over_block;

/// Schema of the package manifest.
pub const PARTS_SCHEMA: &str = "dutchman.parts/1";
/// The longest parameter value taken, in bytes, from `--param` and from a project: every text
/// that refers to a parameter gets its own copy of the value.
#[cfg(feature = "altium")]
pub use altium_pcbdoc::project::MAX_PARAMETER_VALUE;
/// The longest parameter value taken, in bytes, from `--param`.
#[cfg(not(feature = "altium"))]
pub const MAX_PARAMETER_VALUE: usize = 64 * 1024;
/// The board's own part name, stable across conversions.
pub const BOARD_PART: &str = "Board";
/// The board's model id and file.
pub const BOARD_MODEL: &str = "board";
/// The manifest's file in the package folder (the same JSON the command prints).
pub const MANIFEST_FILE: &str = "manifest.json";
pub const BOARD_FILE: &str = "board.step";
/// The plating's part name, reserved like [`BOARD_PART`]: no component takes it.
pub const PLATING_PART: &str = "Plating";
/// The plating's model id and file.
pub const PLATING_MODEL: &str = "plating";
pub const PLATING_FILE: &str = "plating.step";
/// How thick the copper lining a plated hole is, in mm (a common 25 micrometers). Board files do
/// not give it, so it is assumed and a note says so.
pub const PLATING_THICKNESS: f64 = 0.025;
/// The folder (`group`) a loader puts the components of each side in, and the overlays in. The
/// `Board` and `Plating` parts have none and stay at the top level.
pub const GROUP_TOP: &str = "Components top";
pub const GROUP_BOTTOM: &str = "Components bottom";
pub const GROUP_LAYERS: &str = "Layers";
/// The folder of the 3D bodies that belong to no part.
pub const GROUP_FREE: &str = "Free bodies";
/// The most bodies one part gets; more are left out, with a note.
pub const MAX_BODIES_PER_PART: usize = 256;
/// The most free bodies the package holds; more are left out, with a note.
pub const MAX_FREE_BODIES: usize = 10_000;
/// The most bodies (of parts and free) the package holds in all.
pub const MAX_BODIES: usize = 100_000;

/// A package before it is written: the manifest and its files.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub manifest: Value,
    /// (file name relative to the package folder, contents)
    pub files: Vec<(String, Vec<u8>)>,
    /// The parts without a real 3D body: each `{designator, footprint, value, body}`, where
    /// `body` is `box` for a plain box over the footprint and `none` for no body at all. They
    /// are not in the manifest, whose notes say the same in words.
    pub without_model: Vec<Value>,
}

impl Package {
    /// Adds notes (manifest notes: `{severity, message}`) to the manifest's.
    pub fn add_notes(&mut self, more: Vec<Value>) {
        if let Some(notes) = self.manifest.get_mut("notes").and_then(Value::as_array_mut) {
            notes.extend(more);
        }
    }
}

/// A note as the manifest carries it.
fn note(n: &Note) -> Value {
    let severity = match n.severity {
        Severity::Dropped => "Dropped",
        Severity::Warning => "Degraded",
        Severity::Info => "Info",
    };
    json!({ "severity": severity, "message": n.message })
}

/// Reads a board file with the default choices for a tscircuit entry.
pub fn read_input(path: &Path) -> Result<Vec<u8>, String> {
    read_input_selected(path, &Selection::default())
}

/// Reads bytes using the same mode passed to `build_selected`.
/// A tscircuit entry follows saved Circuit JSON or exports to a temporary file.
pub fn read_input_selected(path: &Path, selection: &Selection<'_>) -> Result<Vec<u8>, String> {
    #[cfg(feature = "tscircuit")]
    if crate::extension_of(path).as_deref() == Some("tsx") {
        return crate::tsx::load(path, selection.tscircuit_mode).map(|(bytes, _, _)| bytes);
    }
    #[cfg(not(feature = "tscircuit"))]
    let _ = selection;
    read_file(path)
}

/// Reads a file, refusing one bigger than the model's limit before loading it.
pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("cannot read {shown}: {e}"))?;
    let limit = u64::try_from(MAX_INPUT_BYTES).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read {shown}: {e}"))?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!("{shown} is larger than {MAX_INPUT_BYTES} bytes"));
    }
    Ok(bytes)
}

/// A board file to read, with the parameters its texts may refer to.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub circuit_json_source: Option<Value>,
    /// The board file itself (inside the project's folder when it came from a project).
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    /// (name, value), each name once in any case.
    pub parameters: Vec<(String, String)>,
    /// Assembly variants supplied by the Altium project.
    pub variants: Vec<board_model::Variant>,
    /// Notes on how the input was opened (manifest notes), to add to the package's.
    pub notes: Vec<Value>,
}

/// How a linked tscircuit entry supplies Circuit JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TscircuitMode {
    FollowBuild,
    Build,
}

impl TscircuitMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "follow-build" => Some(Self::FollowBuild),
            "build" => Some(Self::Build),
            _ => None,
        }
    }
}

/// What `read` was asked to open besides the file itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open<'a> {
    pub tscircuit_mode: Option<TscircuitMode>,
    /// For a project: which of its boards (file name, with or without `.PcbDoc`, any case).
    pub board: Option<&'a str>,
    /// For a board: the project whose parameters its texts use, without opening its links.
    pub project: Option<&'a Path>,
    /// Parameters given by hand; a name given here wins over the project's.
    pub parameters: &'a [(String, String)],
}

/// Opens what `read` was given. A board file is read as it is, with the parameters of
/// `with.project` when given. An Altium project (`.PrjPcb`) gives its board, the only one or
/// the one `with.board` names, from inside the project's folder: a link that is absolute or
/// leaves that folder is refused, and such a board can be read by passing it as the file with
/// the project as `with.project`.
pub fn open(path: &Path, with: &Open<'_>) -> Result<Input, String> {
    // An ODB++ job is a tree of files, read whole by `build_selected` from its path.
    #[cfg(feature = "odbpp")]
    if crate::odb_job::is_job(path) {
        if with.board.is_some() || with.project.is_some() {
            return Err("--board and --project do not apply to an ODB++ job".into());
        }
        return Ok(Input {
            circuit_json_source: None,
            path: path.to_path_buf(),
            bytes: Vec::new(),
            parameters: with.parameters.to_vec(),
            variants: Vec::new(),
            notes: Vec::new(),
        });
    }
    // So is a LibrePCB project, whose board `--board` chooses.
    #[cfg(feature = "librepcb")]
    if crate::librepcb_project::is_project(path) {
        if with.project.is_some() {
            return Err("--project does not apply to a LibrePCB project".into());
        }
        return Ok(Input {
            circuit_json_source: None,
            path: path.to_path_buf(),
            bytes: Vec::new(),
            parameters: with.parameters.to_vec(),
            variants: Vec::new(),
            notes: Vec::new(),
        });
    }
    #[cfg(feature = "gerber")]
    let folder_entry = path
        .is_dir()
        .then(|| crate::gerber_folder::entry(path))
        .transpose()?;
    #[cfg(feature = "gerber")]
    let path = folder_entry.as_deref().unwrap_or(path);
    #[cfg(feature = "tscircuit")]
    let (bytes, source, source_notes) = if crate::extension_of(path).as_deref() == Some("tsx") {
        let (bytes, source, notes) = crate::tsx::load(path, with.tscircuit_mode)?;
        (bytes, Some(source), notes)
    } else {
        (read_input(path)?, None, Vec::new())
    };
    #[cfg(not(feature = "tscircuit"))]
    let (bytes, source, source_notes): (_, Option<Value>, Vec<Value>) =
        (read_input(path)?, None, Vec::new());
    let mut input = if is_project(path) {
        if with.project.is_some() {
            return Err("--project goes with a board file, not with a project".into());
        }
        project_board(path, &bytes, with.board)?
    } else if let Some(name) = with.board.filter(|_| !is_circuit_json(path, &bytes)) {
        return Err(format!(
            "--board {name} chooses a board of a project or a tscircuit panel, but {} is neither",
            path.display()
        ));
    } else {
        let (parameters, variants, notes) = match with.project {
            Some(project) if is_kicad_project(project) => {
                (variables_of(project)?, Vec::new(), Vec::new())
            }
            Some(project) => project_details(project)?,
            None if is_kicad_board(path) => {
                let (parameters, notes) = variables_next_to(path);
                (parameters, Vec::new(), notes)
            }
            None => parameters_next_to(path),
        };
        Input {
            circuit_json_source: None,
            path: path.to_path_buf(),
            bytes,
            parameters,
            variants,
            notes,
        }
    };
    // KiCad's text variable names are case-sensitive; Altium's parameter names are not.
    let kicad = is_kicad_board(&input.path);
    for (name, value) in with.parameters {
        let known = input.parameters.iter_mut().find(|(n, _)| {
            if kicad {
                n == name
            } else {
                n.eq_ignore_ascii_case(name)
            }
        });
        match known {
            Some((_, v)) => v.clone_from(value),
            None => input.parameters.push((name.clone(), value.clone())),
        }
    }
    input.circuit_json_source = source;
    input.notes.extend(source_notes);
    Ok(input)
}

/// Lists the file's layers with their original roles.
pub fn list_layers(
    path: &Path,
    board: Option<&str>,
) -> Result<(&'static str, Vec<board_model::LayerListing>), String> {
    list_layers_mapped(path, board, &board_model::LayerMap::default())
}

/// What `layers` lists for a board file, or the board of an Altium project (`board` chooses
/// one as `read --board` does): the format's id and every layer the file defines. A format that
/// takes no `--layer` is refused by name; a `.tsx` is refused before it would be built. With a
/// `mapping`, each layer it names shows its new role.
pub fn list_layers_mapped(
    path: &Path,
    board: Option<&str>,
    mapping: &board_model::LayerMap,
) -> Result<(&'static str, Vec<board_model::LayerListing>), String> {
    let mapped = |(format, listed): (&'static str, Vec<board_model::LayerListing>)| {
        crate::layer_roles::mapped(listed, mapping).map(|listed| (format, listed))
    };
    let format_of = |path: &Path, head: &[u8]| {
        let extension =
            crate::extension_of(path).map(|e| if e == "tsx" { "circuit.json".into() } else { e });
        crate::detect(head, extension.as_deref())
            .ok_or_else(|| "not a board file this module reads".to_string())
    };
    #[cfg(feature = "odbpp")]
    if let Some(listed) = crate::odb_job::layers_of(path, mapping)? {
        return Ok(("odbpp", listed));
    }
    #[cfg(feature = "librepcb")]
    if let Some(listed) = crate::librepcb_project::layers_of(path, board)? {
        if !mapping.0.is_empty() {
            return Err("--layer does not apply to a LibrePCB project yet".into());
        }
        return Ok(("librepcb", listed));
    }
    let input = open(
        path,
        &Open {
            board,
            ..Open::default()
        },
    )?;
    let head = input
        .bytes
        .get(..input.bytes.len().min(crate::DETECT_HEAD_BYTES))
        .unwrap_or_default();
    let format = format_of(&input.path, head)?;
    #[cfg(feature = "gerber")]
    if format.id() == "gerber_x2" {
        return crate::gerber_set::layers(&input.path, &input.bytes, mapping)
            .map(|l| (format.id(), l));
    }
    #[cfg(feature = "tscircuit")]
    if format.id() == "tscircuit_circuit_json" {
        return tscircuit_json::CircuitJson
            .layers_of_board(&input.bytes, board)
            .map_err(|e| e.to_string())
            .and_then(|l| mapped((format.id(), l)));
    }
    let listed = format.layers(&input.bytes).map_err(|e| e.to_string())?;
    // A role that `read` refuses for a layer is refused here in the same words.
    if matches!(format.id(), "ipc2581" | "gencad") && !mapping.0.is_empty() {
        format
            .read_mapped(&input.bytes, mapping)
            .map_err(|e| e.to_string())?;
    }
    mapped((format.id(), listed))
}

/// Project data passed to the package, without learning format details here.
type ProjectDetails = (Vec<(String, String)>, Vec<board_model::Variant>, Vec<Value>);

#[cfg(feature = "altium")]
fn project_details(project: &Path) -> Result<ProjectDetails, String> {
    let bytes = read_input(project)?;
    let project =
        altium_pcbdoc::project::read(&bytes).map_err(|e| format!("{}: {e}", project.display()))?;
    Ok((
        project.parameters,
        project.variants,
        project.notes.iter().map(note).collect(),
    ))
}

#[cfg(not(feature = "altium"))]
fn project_details(project: &Path) -> Result<ProjectDetails, String> {
    Err(format!(
        "{}: this build does not read Altium projects",
        project.display()
    ))
}

/// The most `.PrjPcb` files looked at in a board's folder.
#[cfg(feature = "altium")]
const MAX_PROJECTS_NEXT_TO_BOARD: usize = 64;

/// The parameters of the project that sits in the board's own folder and links the board, for a
/// board passed without `--project`, and the notes on that. The folder is looked at once, not
/// below: at most [`MAX_PROJECTS_NEXT_TO_BOARD`] `.PrjPcb` files, each at most `MAX_INPUT_BYTES`
/// long and read like any project. One project that links the board gives its parameters; several
/// give none (a warning names them); none gives none, silently. A project that is a symbolic
/// link leading out of the folder is not read.
#[cfg(feature = "altium")]
fn parameters_next_to(board: &Path) -> ProjectDetails {
    let is_board = board
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pcbdoc"));
    let (Some(file), true) = (board.file_name().and_then(|f| f.to_str()), is_board) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let folder = match board.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let Ok(real_folder) = folder.canonicalize() else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let mut found: Vec<PathBuf> = Vec::new();
    let mut too_many = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let is_prj = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("prjpcb"));
        if !is_prj {
            continue;
        }
        if found.len() >= MAX_PROJECTS_NEXT_TO_BOARD {
            too_many = true;
            break;
        }
        found.push(path);
    }
    found.sort();
    let warn = |message: String| json!({ "severity": "Degraded", "message": message });
    let mut notes = Vec::new();
    if too_many {
        notes.push(warn(format!(
            "more than {MAX_PROJECTS_NEXT_TO_BOARD} project files (.PrjPcb) next to the board; \
             only {MAX_PROJECTS_NEXT_TO_BOARD} were looked at. Use --project to name the project"
        )));
    }
    let mut linking: Vec<(String, altium_pcbdoc::project::Project)> = Vec::new();
    for path in &found {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let skipped = |why: &str| {
            warn(format!(
                "the project {name} next to the board was not used: {why}"
            ))
        };
        let inside = path
            .canonicalize()
            .is_ok_and(|real| real.starts_with(&real_folder));
        if !inside {
            notes.push(skipped(
                "it leads out of the board's folder through a symbolic link",
            ));
            continue;
        }
        let too_big = std::fs::metadata(path)
            .map(|m| m.len() > u64::try_from(MAX_INPUT_BYTES).unwrap_or(u64::MAX))
            .unwrap_or(false);
        if too_big {
            notes.push(skipped(&format!(
                "it is larger than {MAX_INPUT_BYTES} bytes"
            )));
            continue;
        }
        let project = match read_input(path)
            .and_then(|bytes| altium_pcbdoc::project::read(&bytes).map_err(|e| e.to_string()))
        {
            Ok(project) => project,
            Err(e) => {
                notes.push(skipped(&e));
                continue;
            }
        };
        if project.boards.iter().any(|link| links_to(link, file)) {
            linking.push((name, project));
        }
    }
    match linking.len() {
        0 => (Vec::new(), Vec::new(), notes),
        1 => {
            let (name, project) = linking.remove(0);
            notes.extend(project.notes.iter().map(note));
            notes.push(json!({
                "severity": "Info",
                "message": format!("parameters taken from {name} next to the board"),
            }));
            (project.parameters, project.variants, notes)
        }
        n => {
            let names: Vec<String> = linking.into_iter().map(|(name, _)| name).collect();
            notes.push(warn(format!(
                "{n} projects next to the board link it ({}); none of their parameters are \
             used. Use --project to name the one to take them from",
                names.join(", ")
            )));
            (Vec::new(), Vec::new(), notes)
        }
    }
}

#[cfg(not(feature = "altium"))]
fn parameters_next_to(_: &Path) -> ProjectDetails {
    (Vec::new(), Vec::new(), Vec::new())
}

/// True when a project's link (`\` or `/`, any case, a leading `.\` allowed) names the file
/// `file` in the project's own folder.
#[cfg(feature = "altium")]
fn links_to(link: &str, file: &str) -> bool {
    if altium_pcbdoc::project::link_problem(link).is_some() {
        return false;
    }
    let mut parts = link
        .split(['\\', '/'])
        .filter(|p| !p.is_empty() && *p != ".");
    matches!((parts.next(), parts.next()), (Some(only), None) if only.eq_ignore_ascii_case(file))
}

/// True for a KiCad board file (`.kicad_pcb`, in any case), when this build reads KiCad.
fn is_kicad_board(path: &Path) -> bool {
    cfg!(feature = "kicad") && has_extension(path, "kicad_pcb")
}

/// True for a KiCad project file (`.kicad_pro`, in any case), when this build reads KiCad.
pub(crate) fn is_kicad_project(path: &Path) -> bool {
    cfg!(feature = "kicad") && has_extension(path, "kicad_pro")
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// The bytes of the file of the board's own name with `extension` in the board's folder, the one
/// KiCad opens with the board. `None` when there is none. A file that cannot be used gives the
/// reason: one that is larger than [`MAX_INPUT_BYTES`], or a symbolic link leading out of the
/// folder.
#[cfg(feature = "kicad")]
pub(crate) fn file_beside(board: &Path, extension: &str) -> Result<Option<Vec<u8>>, String> {
    let beside = board.with_extension(extension);
    if !beside.is_file() {
        return Ok(None);
    }
    let folder = match board.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let inside = match (folder.canonicalize(), beside.canonicalize()) {
        (Ok(f), Ok(p)) => p.starts_with(f),
        _ => false,
    };
    if !inside {
        return Err("it leads out of the board's folder through a symbolic link".into());
    }
    let found = std::fs::metadata(&beside).map_err(|_| "it cannot be read".to_string())?;
    if found.len() > u64::try_from(MAX_INPUT_BYTES).unwrap_or(u64::MAX) {
        return Err(format!("it is larger than {MAX_INPUT_BYTES} bytes"));
    }
    std::fs::read(&beside)
        .map(Some)
        .map_err(|_| "it cannot be read".to_string())
}

/// The text variables of a KiCad project file given with `--project`. A file that cannot be used
/// is an error: who names a file wants it used.
#[cfg(feature = "kicad")]
fn variables_of(project: &Path) -> Result<Vec<(String, String)>, String> {
    let bytes = read_input(project)?;
    kicad_pcb::project_variables(&bytes).map_err(|e| format!("{}: {e}", project.display()))
}

#[cfg(not(feature = "kicad"))]
fn variables_of(project: &Path) -> Result<Vec<(String, String)>, String> {
    Err(format!(
        "{}: this build does not read KiCad projects",
        project.display()
    ))
}

/// The text variables of the KiCad project beside a board passed without `--project`; see
/// [`file_beside`]. None there gives none, silently; one that cannot be used gives a warning
/// naming it (by its file name only).
#[cfg(feature = "kicad")]
fn variables_next_to(board: &Path) -> (Vec<(String, String)>, Vec<Value>) {
    let project = board.with_extension("kicad_pro");
    let name = project
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let skipped = |why: &str| {
        let message = format!(
            "the project {name} next to the board was not used: {why}; nothing of it is in the \
             result, neither text variables nor design rules"
        );
        (
            Vec::new(),
            vec![json!({ "severity": "Degraded", "message": message })],
        )
    };
    let bytes = match file_beside(board, "kicad_pro") {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return (Vec::new(), Vec::new()),
        Err(why) => return skipped(&why),
    };
    match kicad_pcb::project_variables(&bytes) {
        Ok(variables) => (
            variables,
            vec![json!({
                "severity": "Info",
                "message": format!("text variables taken from {name} next to the board"),
            })],
        ),
        Err(e) => skipped(&e),
    }
}

#[cfg(not(feature = "kicad"))]
fn variables_next_to(_: &Path) -> (Vec<(String, String)>, Vec<Value>) {
    (Vec::new(), Vec::new())
}

/// Reads a board file. A KiCad board gets its file name (no folder) and `parameters`, its
/// project's text variables, for the texts that use them.
fn read_board(
    format: &dyn board_model::InputFormat,
    path: &Path,
    bytes: &[u8],
    parameters: &[(String, String)],
    entry: Option<&str>,
) -> Result<board_model::ReadOutcome, String> {
    #[cfg(feature = "kicad")]
    if format.id() == board_model::InputFormat::id(&kicad_pcb::KiCad) {
        let variables = kicad_pcb::Variables {
            file_name: path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string),
            project: parameters.to_vec(),
        };
        return kicad_pcb::read_for_step(bytes, &variables).map_err(|e| e.to_string());
    }
    // A Gerber set is the folder of the file given, or a ZIP: its other files are gathered here.
    #[cfg(feature = "gerber")]
    if format.id() == board_model::InputFormat::id(&gerber::Gerber) {
        return crate::gerber_set::read(path, bytes, entry);
    }
    if let (Some(name), "fritzing") = (entry, format.id()) {
        return Err(format!(
            "--entry {name} picks a file inside a ZIP of fab outputs, but {} is a Fritzing sketch",
            path.display()
        ));
    }
    let _ = (path, parameters, entry);
    format.read(bytes).map_err(|e| e.to_string())
}

/// True for an Altium project file (`.PrjPcb`, in any case), when this build reads Altium.
/// Whether `bytes` (or the `.tsx` source exported to them) are Circuit JSON, whose panel
/// boards `--board` chooses by index.
fn is_circuit_json(path: &Path, bytes: &[u8]) -> bool {
    let extension =
        crate::extension_of(path).map(|e| if e == "tsx" { "circuit.json".into() } else { e });
    let head = bytes
        .get(..bytes.len().min(crate::DETECT_HEAD_BYTES))
        .unwrap_or_default();
    crate::detect(head, extension.as_deref()).is_some_and(|f| f.id() == "tscircuit_circuit_json")
}

fn is_project(path: &Path) -> bool {
    cfg!(feature = "altium")
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("prjpcb"))
}

/// The board a project holds, read from the project's folder, with the project's parameters.
#[cfg(feature = "altium")]
fn project_board(path: &Path, bytes: &[u8], choice: Option<&str>) -> Result<Input, String> {
    let project =
        altium_pcbdoc::project::read(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let listed = project.boards.join(", ");
    let index = match (choice, project.boards.len()) {
        (_, 0) => return Err(format!("{} holds no board (.PcbDoc)", path.display())),
        (None, 1) => 0,
        (None, n) => {
            return Err(format!(
                "{} holds {n} boards ({listed}); choose one with --board NAME",
                path.display()
            ));
        }
        (Some(wanted), _) => {
            let matches: Vec<usize> = project
                .boards
                .iter()
                .enumerate()
                .filter(|(_, link)| names_board(link, wanted))
                .map(|(i, _)| i)
                .collect();
            match matches.as_slice() {
                [one] => *one,
                [] => {
                    return Err(format!(
                        "{} holds no board named {wanted} (it holds {listed})",
                        path.display()
                    ));
                }
                _ => {
                    return Err(format!(
                        "{wanted} is ambiguous: {} holds {} boards of that name ({listed}); \
                         give the board's folder too, as the project lists it",
                        path.display(),
                        matches.len()
                    ));
                }
            }
        }
    };
    let link = project.boards.get(index).ok_or("no such board")?;
    if let Some(why) = altium_pcbdoc::project::link_problem(link) {
        return Err(format!(
            "the project's link to {link} {why}, so it is not followed; to read that board, pass \
             it as the file and add --project {}",
            path.display()
        ));
    }
    let relative = link.replace('\\', "/");
    let folder = path.parent().unwrap_or(Path::new("."));
    let board_path = folder.join(&relative);
    let cannot = |e: &dyn std::fmt::Display| {
        format!(
            "the project's board {relative} cannot be read ({e}); it must sit where the project \
             says, relative to the project's folder"
        )
    };
    // A link inside the folder can still lead out of it through a symbolic link (or a
    // junction); the board is read only when its real place is inside the project's folder.
    let real_folder = folder.canonicalize().map_err(|e| cannot(&e))?;
    let real_board = board_path.canonicalize().map_err(|e| cannot(&e))?;
    if !real_board.starts_with(&real_folder) {
        return Err(format!(
            "the project's link to {link} leads out of the project's folder through a symbolic \
             link, so it is not followed; to read that board, pass it as the file and add \
             --project {}",
            path.display()
        ));
    }
    let bytes = read_input(&real_board).map_err(|e| cannot(&e))?;
    Ok(Input {
        circuit_json_source: None,
        path: board_path,
        bytes,
        parameters: project.parameters,
        variants: project.variants,
        notes: project.notes.iter().map(note).collect(),
    })
}

/// True when `wanted` names the board a project links to as `link`: the whole link (with `\`
/// or `/`), the file name, or the file name without `.PcbDoc`, in any case.
#[cfg(feature = "altium")]
fn names_board(link: &str, wanted: &str) -> bool {
    let same = |a: &str, b: &str| {
        a.replace('\\', "/")
            .eq_ignore_ascii_case(&b.replace('\\', "/"))
    };
    let file = link.rsplit(['\\', '/']).next().unwrap_or(link);
    same(link, wanted)
        || same(file, wanted)
        || file
            .rsplit_once('.')
            .is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(wanted))
}

#[cfg(not(feature = "altium"))]
fn project_board(path: &Path, _: &[u8], _: Option<&str>) -> Result<Input, String> {
    Err(format!(
        "{}: this build does not read Altium projects",
        path.display()
    ))
}

/// Builds the package for a board file's bytes. `path` gives the extension and, when the file
/// names no board, the board's name. An Altium board's texts that refer to one of `parameters`
/// (name, value) or to Altium's special strings get their value. The board's folder and that
/// folder's `Models` folder, then `model_folders`, are where linked model files are looked for
/// (see [`crate::linked`]).
pub fn build(
    path: &Path,
    bytes: &[u8],
    parameters: &[(String, String)],
    model_folders: &[PathBuf],
    copper: crate::overlay::Copper,
) -> Result<Package, String> {
    build_with_bodies(
        path,
        bytes,
        parameters,
        model_folders,
        copper,
        Bodies::default(),
    )
}

/// The overlay kinds a loader says it can draw beyond the ones every loader knows (`--accept-overlay`).
/// Without one, the package holds only `copper`, `silkscreen` and `mask`, and the mask is opaque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accept {
    /// The loader draws `laminate` overlays and see-through masks.
    pub laminate: bool,
}

impl Accept {
    /// The overlay kinds that can be negotiated.
    pub const LAMINATE: &'static str = "laminate";
    /// The overlay kinds that can be negotiated.
    pub const KINDS: &'static [&'static str] = &[Self::LAMINATE];

    /// Adds the kind named `kind`, or says which kinds there are.
    pub fn accept(&mut self, kind: &str) -> Result<(), String> {
        match kind {
            Self::LAMINATE => self.laminate = true,
            other => {
                return Err(format!(
                    "--accept-overlay {other}: not a kind we can negotiate; accepted: {}",
                    Self::KINDS.join(", ")
                ));
            }
        }
        Ok(())
    }
}

/// [`build`], with the choice of which bodies the parts get (`--bodies`, see [`Bodies`]).
pub fn build_with_bodies(
    path: &Path,
    bytes: &[u8],
    parameters: &[(String, String)],
    model_folders: &[PathBuf],
    copper: crate::overlay::Copper,
    bodies: Bodies,
) -> Result<Package, String> {
    build_accepting(
        path,
        bytes,
        parameters,
        model_folders,
        copper,
        bodies,
        Accept::default(),
    )
}

/// [`build_with_bodies`], with the overlay kinds the loader accepts (`--accept-overlay`). Without
/// `laminate` there is no laminate overlay and the mask's `opacity` is 1.0, so an older loader
/// gets a correct board: copper hidden under an opaque mask.
pub fn build_accepting(
    path: &Path,
    bytes: &[u8],
    parameters: &[(String, String)],
    model_folders: &[PathBuf],
    copper: crate::overlay::Copper,
    bodies: Bodies,
    accept: Accept,
) -> Result<Package, String> {
    build_selected(
        path,
        bytes,
        parameters,
        model_folders,
        &Selection {
            copper,
            bodies,
            accept,
            ..Selection::default()
        },
    )
}

/// Package choices, including the project's variants when opening an Altium input.
#[derive(Default)]
pub struct Selection<'a> {
    /// Include the board data file for Altium boards. Off by default to keep existing package hashes.
    pub altium_board_data: bool,
    /// One-based tscircuit panel board index.
    pub board: Option<&'a str>,
    /// None follows saved dist output when present, otherwise exports temporarily.
    pub tscircuit_mode: Option<TscircuitMode>,
    /// Host discovery is explicit so fixture builds remain reproducible.
    pub system_paths: Option<&'a crate::linked::SystemPaths>,
    pub copper: crate::overlay::Copper,
    pub bodies: Bodies,
    /// Whether solder mask follows copper relief.
    pub mask: crate::overlay::Mask,
    pub accept: Accept,
    /// Additional model formats the loader converts.
    pub accept_models: AcceptModels,
    /// Explicit board-layer roles; empty preserves the reader defaults.
    pub layer_map: Option<&'a board_model::LayerMap>,
    /// For a ZIP of Gerber fab outputs: the file inside it to enter the set by (`--entry`).
    pub entry: Option<&'a str>,
    pub variant: Option<&'a str>,
    pub variants: &'a [board_model::Variant],
    /// The colors the person asks for, which win over the file's.
    pub look: Option<&'a crate::look::Look>,
    /// The person's own table of the parts' 3D models, which wins over the file's.
    pub model_map: Option<&'a crate::model_map::ModelMap>,
    /// The person's own table of the sockets and plugs on the board.
    pub module_map: Option<&'a crate::module_map::ModuleMap>,
    /// The person's own table of the chips that take a heat sink, for the board data.
    pub heatsink_map: Option<&'a crate::heatsink_map::HeatsinkMap>,
    /// Where the 3D models a tscircuit board links by URL come from. `None` downloads nothing
    /// and reads no cache: such a model keeps its generic body.
    #[cfg(feature = "tscircuit")]
    pub downloads: Option<&'a crate::download::Downloader>,
}

/// The board of the ODB++ job `path` holds, when it holds one and this build reads them.
/// Its files are read from the folder or ZIP itself, so no ZIP entry applies. `design` is true for
/// a conversion, which keeps drawings that a package does not show.
fn odb_board(
    path: &Path,
    selection: &Selection<'_>,
    design: bool,
) -> Result<Option<board_model::ReadOutcome>, String> {
    #[cfg(feature = "odbpp")]
    let none = board_model::LayerMap::default();
    #[cfg(feature = "odbpp")]
    let map = selection.layer_map.unwrap_or(&none);
    #[cfg(feature = "odbpp")]
    let what_for = if design {
        crate::odb_job::For::Design
    } else {
        crate::odb_job::For::Package
    };
    #[cfg(feature = "odbpp")]
    if let Some(outcome) = crate::odb_job::read(path, map, what_for)? {
        if let Some(name) = selection.entry {
            return Err(format!(
                "--entry {name} picks a file inside a ZIP of Gerber files, not of an ODB++ job"
            ));
        }
        return Ok(Some(outcome));
    }
    let _ = (path, selection, design);
    Ok(None)
}

/// The board of a path that holds a tree of files, an ODB++ job or a LibrePCB project, with its
/// format; `Ok(None)` when it holds neither.
#[allow(clippy::type_complexity)]
fn tree_board(
    path: &Path,
    selection: &Selection<'_>,
    design: bool,
) -> Result<Option<(Box<dyn board_model::InputFormat>, board_model::ReadOutcome)>, String> {
    #[cfg(feature = "librepcb")]
    if let Some(outcome) = crate::librepcb_project::read(path, selection.board)? {
        if selection.layer_map.is_some() {
            return Err("--layer does not apply to a LibrePCB project yet".into());
        }
        if let Some(name) = selection.entry {
            return Err(format!(
                "--entry {name} picks a file inside a ZIP of Gerber files, not of a LibrePCB project; choose a board with --board"
            ));
        }
        return Ok(crate::librepcb().map(|format| (format, outcome)));
    }
    Ok(crate::odbpp().zip(odb_board(path, selection, design)?))
}

/// Reads the original design without a layer mapping.
pub fn read_design(
    input: &Input,
    board: Option<&str>,
    entry: Option<&str>,
) -> Result<(String, board_model::ReadOutcome), String> {
    read_design_mapped(input, board, entry, &board_model::LayerMap::default())
}

/// Reads an opened board for `convert`, as the design holds it: the texts as the editor shows
/// them, every part whether fitted or not, and no 3D models looked for. Gives the format's name
/// and the board, with the notes on how it was opened. The layers a `mapping` names have the roles it
/// gives them.
pub fn read_design_mapped(
    input: &Input,
    board: Option<&str>,
    entry: Option<&str>,
    mapping: &board_model::LayerMap,
) -> Result<(String, board_model::ReadOutcome), String> {
    let selection = Selection {
        board,
        entry,
        layer_map: (!mapping.0.is_empty()).then_some(mapping),
        ..Selection::default()
    };
    let head = input
        .bytes
        .get(..input.bytes.len().min(crate::DETECT_HEAD_BYTES))
        .unwrap_or_default();
    let (tree_format, tree) = tree_board(&input.path, &selection, true)?.unzip();
    let format = match tree_format {
        Some(format) => format,
        None => {
            let extension = crate::extension_of(&input.path).map(|e| {
                if e == "tsx" {
                    "circuit.json".into()
                } else {
                    e
                }
            });
            crate::detect(head, extension.as_deref())
                .ok_or_else(|| "not a board file this module reads".to_string())?
        }
    };
    if let (Some(name), false, None) = (entry, crate::is_archive(head), &tree) {
        return Err(format!(
            "--entry {name} picks a file inside a ZIP, but {} is not a ZIP",
            input.path.display()
        ));
    }
    let mut outcome = match tree {
        Some(outcome) => outcome,
        None => read_design_board(format.as_ref(), input, &selection)?,
    };
    if !input.variants.is_empty() {
        outcome.board.variants.clone_from(&input.variants);
    }
    #[cfg(feature = "altium")]
    if format.id() == board_model::InputFormat::id(&altium_pcbdoc::Altium) {
        let notes =
            altium_pcbdoc::special_strings::resolve_texts(&mut outcome.board, &input.parameters);
        outcome.notes.extend(notes);
    }
    let b = &outcome.board;
    if b.outline.outer.segments.is_empty()
        && b.copper.is_empty()
        && b.components.is_empty()
        && b.graphics.is_empty()
        && b.texts.is_empty()
    {
        // A version that is not read comes back as an empty board with the reason in a note.
        let why = outcome
            .notes
            .iter()
            .find(|n| n.severity == Severity::Dropped)
            .map_or("nothing was found on the board", |n| n.message.as_str());
        return Err(format!("cannot convert {}: {why}", input.path.display()));
    }
    if outcome.board.name.trim().is_empty() {
        let stem = input.path.file_stem().and_then(|s| s.to_str());
        let stem = stem.unwrap_or("board");
        outcome.board.name = stem.strip_suffix(".circuit").unwrap_or(stem).to_string();
    }
    outcome.notes.extend(input.notes.iter().map(|n| {
        Note {
            severity: match n.get("severity").and_then(Value::as_str) {
                Some("Dropped") => Severity::Dropped,
                Some("Degraded") => Severity::Warning,
                _ => Severity::Info,
            },
            message: n
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        }
    }));
    Ok((format.name().to_string(), outcome))
}

/// Reads one board file for [`read_design`].
fn read_design_board(
    format: &dyn board_model::InputFormat,
    input: &Input,
    selection: &Selection<'_>,
) -> Result<board_model::ReadOutcome, String> {
    // A design file also keeps what a package leaves out, and a mapping changes only what is on the
    // layers it names. Each reader says what it keeps.
    let none = board_model::LayerMap::default();
    let mapping = selection.layer_map.unwrap_or(&none);
    #[cfg(feature = "ipc2581")]
    if format.id() == board_model::InputFormat::id(&ipc2581::Ipc2581) {
        return ipc2581::Ipc2581
            .read_for_design(&input.bytes, mapping)
            .map_err(|e| e.to_string());
    }
    #[cfg(feature = "tscircuit")]
    if format.id() == "tscircuit_circuit_json" {
        return tscircuit_json::CircuitJson
            .read_design_mapped(&input.bytes, selection.board, mapping)
            .map_err(|e| e.to_string());
    }
    #[cfg(feature = "eagle")]
    if format.id() == board_model::InputFormat::id(&eagle_brd::Eagle) {
        return eagle_brd::read_for_design(&input.bytes, mapping).map_err(|e| e.to_string());
    }
    // A design file keeps what is drawn on the mechanical layers. A package shows a finished board.
    #[cfg(feature = "altium")]
    if format.id() == board_model::InputFormat::id(&altium_pcbdoc::Altium) {
        return altium_pcbdoc::Altium
            .read_for_design(&input.bytes, mapping)
            .map_err(|e| e.to_string());
    }
    // `read_board` shows KiCad's texts as its STEP export does, which leaves board properties
    // unexpanded. A design file also keeps the fabrication, courtyard, and user layers.
    #[cfg(feature = "kicad")]
    if format.id() == board_model::InputFormat::id(&kicad_pcb::KiCad) {
        let variables = kicad_pcb::Variables {
            file_name: input
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string),
            project: input.parameters.clone(),
        };
        return kicad_pcb::read_for_design_mapped(&input.bytes, &variables, mapping)
            .map_err(|e| e.to_string());
    }
    // A design file also keeps a Gerber set's paste, drawings, and part data fields.
    #[cfg(feature = "gerber")]
    if format.id() == board_model::InputFormat::id(&gerber::Gerber) {
        if mapping.0.is_empty() {
            return crate::gerber_set::read_with(
                &input.path,
                &input.bytes,
                selection.entry,
                &gerber::read_set_for_design,
            );
        }
        return crate::gerber_set::read_design_mapped(
            &input.path,
            &input.bytes,
            selection.entry,
            mapping,
        );
    }
    // The other formats have nothing to add to a design.
    if !mapping.0.is_empty() {
        return read_mapped_board(format, &input.path, &input.bytes, selection.entry, mapping);
    }
    read_board(
        format,
        &input.path,
        &input.bytes,
        &input.parameters,
        selection.entry,
    )
}

/// Builds a package with an explicit assembly choice.
pub fn build_selected(
    path: &Path,
    bytes: &[u8],
    parameters: &[(String, String)],
    model_folders: &[PathBuf],
    selection: &Selection<'_>,
) -> Result<Package, String> {
    let extension =
        crate::extension_of(path).map(|e| if e == "tsx" { "circuit.json".into() } else { e });
    let head = bytes
        .get(..bytes.len().min(crate::DETECT_HEAD_BYTES))
        .unwrap_or_default();
    let (tree_format, tree) = tree_board(path, selection, false)?.unzip();
    let format = match tree_format {
        Some(format) => format,
        None => crate::detect(head, extension.as_deref())
            .ok_or_else(|| "not a board file this module reads".to_string())?,
    };
    if let (Some(name), false, None) = (selection.entry, crate::is_archive(head), &tree) {
        return Err(format!(
            "--entry {name} picks a file inside a ZIP, but {} is not a ZIP",
            path.display()
        ));
    }
    let selected_tscircuit = {
        #[cfg(feature = "tscircuit")]
        {
            if format.id() == "tscircuit_circuit_json" {
                Some(
                    tscircuit_json::CircuitJson
                        .read_board_mapped(
                            bytes,
                            selection.board,
                            selection
                                .layer_map
                                .unwrap_or(&board_model::LayerMap::default()),
                        )
                        .map_err(|e| e.to_string())?,
                )
            } else {
                None
            }
        }
        #[cfg(not(feature = "tscircuit"))]
        {
            None::<board_model::ReadOutcome>
        }
    };
    let mut body_artwork = (Vec::new(), Vec::new());
    let mut outcome = if let Some(outcome) = tree {
        without_paste(outcome, format.as_ref(), selection.layer_map)
    } else if let Some(outcome) = selected_tscircuit {
        outcome
    } else if let Some(outcome) = crate::part_text::read(format.as_ref(), bytes, selection) {
        let (outcome, artwork, layers) = outcome?;
        body_artwork = (artwork, layers);
        outcome
    } else if let Some(mapping) = selection.layer_map {
        #[cfg(feature = "kicad")]
        if format.id() == "kicad_pcb" {
            let variables = kicad_pcb::Variables {
                file_name: path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string),
                project: parameters.to_vec(),
            };
            kicad_pcb::read_for_step_mapped(bytes, &variables, mapping)
                .map_err(|e| e.to_string())?
        } else {
            read_mapped_board(format.as_ref(), path, bytes, selection.entry, mapping)?
        }
        #[cfg(not(feature = "kicad"))]
        {
            read_mapped_board(format.as_ref(), path, bytes, selection.entry, mapping)?
        }
    } else {
        read_board(format.as_ref(), path, bytes, parameters, selection.entry)?
    };
    if !selection.variants.is_empty() {
        outcome.board.variants = selection.variants.to_vec();
    }
    let selected_notes = crate::variant::apply(&mut outcome.board, selection.variant)?;
    outcome.notes.extend(selected_notes);
    if let Some(look) = selection.look {
        look.apply(&mut outcome);
    }
    crate::part_text::note_ignored(format.as_ref(), selection.look, &mut outcome);
    let mut colors = selection
        .model_map
        .map(|map| map.apply_path(path, selection.board, &mut outcome))
        .transpose()?
        .unwrap_or_default();
    if selection.module_map.is_some() {
        let unused = crate::module_map::ModuleMap::not_looked_for(format.id());
        outcome.notes.extend(unused);
    }
    if selection.heatsink_map.is_some() {
        outcome
            .notes
            .extend(crate::heatsink_map::unused_note(format.id()));
    }
    #[cfg(feature = "altium")]
    if format.id() == board_model::InputFormat::id(&altium_pcbdoc::Altium) {
        let notes = altium_pcbdoc::special_strings::resolve_texts(&mut outcome.board, parameters);
        outcome.notes.extend(notes);
    }
    #[cfg(not(feature = "altium"))]
    let _ = parameters;

    // `--bodies none`: the parts lose their models before any is looked for, so nothing is
    // downloaded and no folder or KiCad install is searched.
    let looks_for_models = selection.bodies != Bodies::None;
    if !looks_for_models {
        without_bodies(&mut outcome);
    }
    let saved = saved_version(head);
    let search = crate::linked::Search::new(
        path,
        model_folders,
        saved.as_deref(),
        selection.system_paths.filter(|_| looks_for_models),
    );
    let kicad = format.id() == "kicad_pcb";
    // The models a tscircuit board links by URL are downloaded (or read from the cache) first.
    #[cfg(feature = "tscircuit")]
    if looks_for_models && format.id() == "tscircuit_circuit_json" {
        let off;
        let downloader = match selection.downloads {
            Some(d) => d,
            None => {
                off = crate::download::Downloader::off();
                &off
            }
        };
        let notes = crate::download::resolve(&mut outcome, downloader);
        outcome.notes.extend(notes);
        // Then the files beside the board, which no setting for downloads stops.
        let notes = crate::download::resolve_beside(&mut outcome, path);
        outcome.notes.extend(notes);
    }
    // A Circuit JSON file is followed to nothing else of its own accord: what is left is looked
    // for by name in the `--models` folders only, never where the file points.
    let circuit_json = format.id() == "tscircuit_circuit_json";
    if looks_for_models && !(circuit_json && model_folders.is_empty()) {
        let folders = if circuit_json {
            model_folders.to_vec()
        } else {
            crate::linked::folders(path, model_folders)
        };
        let linked_notes = crate::linked::resolve_with(
            &mut outcome,
            format.as_ref(),
            &folders,
            kicad.then_some(&search),
        );
        outcome.notes.extend(linked_notes);
    }
    let lights = std::mem::take(&mut colors.1);
    let colored_styles = colors.apply_for(&mut outcome, selection.bodies, format.id());
    let name = if outcome.board.name.trim().is_empty() {
        {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("board");
            stem.strip_suffix(".circuit").unwrap_or(stem).to_string()
        }
    } else {
        outcome.board.name.clone()
    };
    let changed_values: Vec<_> = outcome
        .board
        .variants
        .iter()
        .find(|v| Some(v.name.as_str()) == selection.variant)
        .into_iter()
        .flat_map(|v| &v.values)
        .cloned()
        .collect();
    let mut package = build_outcome_with_artwork(
        outcome,
        format.as_ref(),
        &name,
        selection,
        body_artwork,
        Some((path, bytes)),
        &lights,
    )?;
    colored_styles.apply(&mut package);
    #[cfg(feature = "tscircuit")]
    if format.id() == "tscircuit_circuit_json" {
        let (source, saved) = crate::tsx::source(path, selection.tscircuit_mode)?;
        let inputs = match saved {
            Some(saved) => crate::source_inputs::circuit_json(path, &saved)?,
            None => crate::source_inputs::collect(path)?,
        };
        if let Some(map) = package.manifest.as_object_mut() {
            map.insert("source_inputs".into(), json!(inputs));
            map.insert("circuit_json_source".into(), source);
        }
    }
    if kicad {
        if let Some(map) = package.manifest.as_object_mut() {
            map.insert("kicad_install_found".into(), json!(search.install_found));
        }
    }
    if let (Some(variant), Some(manifest)) = (selection.variant, package.manifest.as_object_mut()) {
        manifest.insert("variant".into(), json!(variant));
        if let Some(parts) = manifest.get_mut("parts").and_then(Value::as_array_mut) {
            for part in parts {
                if let Some(value) = changed_values
                    .iter()
                    .rev()
                    .find(|v| part["name"] == v.designator)
                {
                    if let Some(part) = part.as_object_mut() {
                        part.insert("comment".into(), json!(value.comment));
                    }
                }
            }
        }
    }
    Ok(package)
}

/// Leaves out the solder paste that the board of an ODB++ job or a LibrePCB project still has: no
/// package of one draws it.
fn without_paste(
    outcome: board_model::ReadOutcome,
    format: &dyn board_model::InputFormat,
    map: Option<&board_model::LayerMap>,
) -> board_model::ReadOutcome {
    let _ = map;
    match format.id() {
        #[cfg(feature = "odbpp")]
        "odbpp" => {
            crate::odb_job::without_paste(outcome, map.unwrap_or(&board_model::LayerMap::default()))
        }
        #[cfg(feature = "librepcb")]
        "librepcb" => crate::librepcb_project::without_paste(outcome),
        _ => outcome,
    }
}

/// Builds a package from an already read board, including its notes, models and fonts.
/// Linked models and text parameters must be resolved before calling this function.
pub fn build_outcome(
    outcome: board_model::ReadOutcome,
    format: &dyn board_model::InputFormat,
    name: &str,
    copper: crate::overlay::Copper,
    bodies: Bodies,
    accept: Accept,
) -> Result<Package, String> {
    let outcome = without_paste(outcome, format, None);
    build_outcome_selected(
        outcome,
        format,
        name,
        &Selection {
            copper,
            bodies,
            accept,
            ..Selection::default()
        },
        None,
        &[],
    )
}

/// Builds the already read board using the selected rendering policies. `source` is the board
/// file and its bytes, when we have them, for the board data file.
fn build_outcome_selected(
    outcome: board_model::ReadOutcome,
    format: &dyn board_model::InputFormat,
    name: &str,
    selection: &Selection<'_>,
    source: Option<(&Path, &[u8])>,
    lights: &[crate::model_map_light::Request],
) -> Result<Package, String> {
    let none = (Vec::new(), Vec::new());
    build_outcome_with_artwork(outcome, format, name, selection, none, source, lights)
}

fn build_outcome_with_artwork(
    mut outcome: board_model::ReadOutcome,
    format: &dyn board_model::InputFormat,
    name: &str,
    selection: &Selection<'_>,
    body_artwork: (Vec<board_model::Graphic>, Vec<board_model::Layer>),
    source: Option<(&Path, &[u8])>,
    lights: &[crate::model_map_light::Request],
) -> Result<Package, String> {
    let Selection {
        copper,
        bodies,
        accept,
        mask,
        ..
    } = *selection;
    if bodies == Bodies::None {
        without_bodies(&mut outcome);
    }
    crate::linked::embed_scales(&mut outcome);
    let (connectivity, connectivity_notes) = board_model::connectivity::check(&outcome.board);
    outcome.notes.extend(connectivity_notes);
    // The solid has one size for a via, whatever its rings are on other layers.
    let ringed = outcome.board.via_rings.len();
    if ringed > 0 {
        outcome.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{ringed} via(s) with ring sizes of their own on some layers: those sizes are \
                 omitted, and each is drawn at its top size"
            ),
        });
    }
    let board = outcome.board;
    // The printed-layer choice changes only overlays. Replacement bodies still use all of the
    // package's original outline, including lines on an omitted name/value layer.
    let body_board = (!body_artwork.0.is_empty() || !body_artwork.1.is_empty()).then(|| {
        let mut full = board.clone();
        full.graphics.extend(body_artwork.0);
        if !body_artwork.1.is_empty() {
            full.layers = body_artwork.1;
        }
        full
    });
    // When there is no outline to make a board from, the reader's own words say why (an older
    // KiCad file, an outline that does not close), so the first Dropped note comes with the
    // error. Any other failure keeps its own message.
    let why = if board.outline.outer.segments.is_empty() {
        outcome
            .notes
            .iter()
            .find(|n| n.severity == Severity::Dropped)
            .map(|n| n.message.clone())
    } else {
        None
    };
    // A reader that refused the whole file (a KiCad board older than 9) returns no layers and one
    // note; that note alone is the error, in plain words, rather than "no outline" before it.
    let refused = board.layers.is_empty() && outcome.notes.len() == 1;
    let step = board_step::write(&board, name).map_err(|e| match &why {
        Some(why) if refused => why.clone(),
        Some(why) => format!("{e}: {why}"),
        None => e.to_string(),
    })?;

    let kicad_geometry = format.id() == "kicad_pcb";
    let gerber_geometry = format.id() == "gerber_x2";
    #[cfg(feature = "tscircuit")]
    let tscircuit_geometry = format.id() == "tscircuit_circuit_json";
    let overlay_thickness = step.thickness;
    let board_ref = &board;
    let fonts = &outcome.fonts;
    std::thread::scope(|scope| {
        let render = || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                #[cfg(feature = "tscircuit")]
                if tscircuit_geometry {
                    return crate::overlay::tscircuit_overlays(board_ref, fonts, overlay_thickness, BOARD_PART, copper, mask);
                }
                if kicad_geometry {
                    crate::overlay::kicad_overlays(board_ref, fonts, overlay_thickness, BOARD_PART, copper, mask)
                } else if gerber_geometry {
                    crate::overlay::gerber_overlays(board_ref, fonts, overlay_thickness, BOARD_PART, copper, mask)
                } else {
                    crate::overlay::overlays_with_mask(board_ref, fonts, overlay_thickness, BOARD_PART, copper, mask)
                }
            })).unwrap_or_else(|_| (Vec::new(), vec![json!({
                "severity": "Dropped",
                "message": "the laminate, copper, finish, silkscreen, and solder mask overlays could not be drawn",
            })]))
        };
        // We start only after STEP succeeds. Plating and components read the same board
        // independently; failed worker creation uses the serial path.
        let worker = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn_scoped(scope, render)
            .ok();
        let mut notes: Vec<Value> = outcome.notes.iter().map(note).collect();
        let board_notes: Vec<Value> = step.notes.iter().map(note).collect();
        // What was left out of the board solid is said in the package's own notes too, not only on
        // the Board part.
        notes.extend(board_notes.iter().cloned());
        let mut models = vec![json!({ "id": BOARD_MODEL, "file": BOARD_FILE })];
        let mut parts = vec![json!({
            "name": BOARD_PART,
            "model": BOARD_MODEL,
            "transform": IDENTITY,
            "color": board.appearance.board_edge.as_ref().map_or_else(
                || {
                    match format.id() {
                        "kicad_pcb" => "#adb393",
                        "tscircuit_circuit_json" => TSCIRCUIT_EDGE_COLOR,
                        _ => BOARD_COLOR,
                    }
                    .to_string()
                },
                hex,
            ),
            "metallic": BOARD_FINISH.metallic,
            "roughness": BOARD_FINISH.roughness,
            "notes": board_notes,
        })];
        let plated = plating(&board, &step);
        let mut files = vec![(BOARD_FILE.to_string(), step.text.into_bytes())];
        let recognizer = Recognizer::new(body_board.as_ref().unwrap_or(&board))
            .with_tscircuit(format.id() == "tscircuit_circuit_json")
            .with_kicad(format.id() == "kicad_pcb")
            .with_legacy_buttons(format.id().starts_with("altium"));
        let mut placed = components_accepting(
            &board.components,
            &outcome.models,
            step.thickness,
            &board.free_models,
            Some((&recognizer, bodies)),
            (MAX_BODIES, selection.accept_models),
        );
        if let Some(stack) = &board.stack {
            for part in &mut placed.parts {
                let delta = if part["group"] == GROUP_TOP {
                    stack.part_plane[0] - step.thickness
                } else if part["group"] == GROUP_BOTTOM {
                    stack.part_plane[1]
                } else {
                    continue;
                };
                if let Some(z) = part.pointer_mut("/transform/2/3") {
                    if let Some(old) = z.as_f64() {
                        *z = json!(old + delta);
                    }
                }
            }
        }
        models.extend(placed.models.iter().map(|(id, file, _)| {
            let mut entry = json!({ "id": id, "file": file });
            if let (Some(format), Some(map)) = (placed.formats.get(id), entry.as_object_mut()) {
                map.insert("format".into(), json!(format));
            }
            entry
        }));
        files.extend(
            placed
                .models
                .into_iter()
                .map(|(_, file, bytes)| (file, bytes)),
        );
        let model_sources: std::collections::BTreeMap<_, _> = [
            "embedded", "file", "project", "kicad", "user", "standard", "board", "missing",
        ]
        .into_iter()
        .map(|key| (key, placed.sources.get(key).copied().unwrap_or(0)))
        .collect();
        if placed.missing_more > 0 {
            notes.push(json!({"severity": "Degraded", "message": format!("{} more missing models are not listed (limit 1000)", placed.missing_more)}));
        }
        let mut table_notes = Vec::new();
        let board_data = source.and_then(|(path, bytes)| {
            if format.id() == "altium_pcbdoc" && !selection.altium_board_data {
                return None;
            }
            let planes = board
                .stack
                .as_ref()
                .map_or([step.thickness, 0.0], |s| s.part_plane);
            let planes = Some(planes);
            let drawn: std::collections::BTreeSet<&str> = placed
                .parts
                .iter()
                .filter_map(|p| p.get("name").and_then(Value::as_str))
                .collect();
            let bodies_by_index: std::collections::BTreeMap<usize, &str> = placed
                .names
                .iter()
                .filter(|(_, name)| drawn.contains(name.as_str()))
                .map(|(index, name)| (*index, name.as_str()))
                .collect();
            crate::board_data::build(
                &crate::board_data::Request {
                    board: &board,
                    embedded: &outcome.models,
                    format: format.id(),
                    name,
                    path,
                    bytes,
                    bodies: (bodies, selection.accept_models),
                    planes,
                    modules: selection.module_map,
                    heatsinks: selection.heatsink_map,
                    lights,
                },
                &|index| bodies_by_index.get(&index).map(|n| (*n).to_string()),
                &mut table_notes,
            )
        });
        if source.is_none() || (format.id() == "altium_pcbdoc" && !selection.altium_board_data) {
            table_notes.extend(crate::model_map_light::unavailable(lights, &board));
        }
        notes.extend(table_notes.iter().map(note));
        let missing_models = placed.missing_models;
        let kicad_version = placed.kicad_version;
        parts.extend(placed.parts);
        notes.extend(placed.notes);
        notes.extend(plated.notes);
        // The plating takes the top finish; a process we do not know is named once, in a note.
        let (plating_look, _) = pad_look(board.appearance.top_finish.as_ref());
        notes.extend(finish_notes(&board));
        if let Some(text) = plated.text {
            models.push(json!({ "id": PLATING_MODEL, "file": PLATING_FILE }));
            parts.push(json!({
                "name": PLATING_PART,
                "model": PLATING_MODEL,
                "transform": IDENTITY,
                "color": plating_look.color,
                "metallic": plating_look.finish.metallic,
                "roughness": plating_look.finish.roughness,
                "notes": [],
            }));
            files.push((PLATING_FILE.to_string(), text.into_bytes()));
        }
        let (mut overlays, overlay_notes) = match worker {
            Some(worker) => worker.join().unwrap_or_else(|_| render()),
            None => render(),
        };
        if !accept.laminate {
            negotiate_down(&mut overlays, mask);
        }
        notes.extend(overlay_notes);
        let board_data = board_data.map(|built| {
            notes.extend(
                built
                    .notes
                    .iter()
                    .map(|message| json!({"severity": "Info", "message": message})),
            );
            let mut bytes = built.data.to_json().to_string().into_bytes();
            bytes.push(b'\n');
            files.push((crate::board_data::FILE.to_string(), bytes));
            json!({"schema": crate::board_data::SCHEMA, "file": crate::board_data::FILE})
        });
        let mut manifest = json!({
            "model_sources": model_sources,
            "missing_models": missing_models,
            "schema": PARTS_SCHEMA,
            "ok": true,
            "name": name,
            "units": "mm",
            "connectivity": {
                "complete": connectivity.complete,
                "nets": connectivity.nets.iter().map(|(net, islands)| {
                    json!({"net": net, "islands": islands})
                }).collect::<Vec<_>>(),
                "isolated": connectivity.isolated.iter().map(|(net, areas)| {
                    json!({"net": net, "areas": areas})
                }).collect::<Vec<_>>(),
                "shorts": connectivity.shorts,
            },
            "nets": board.copper.iter().filter_map(board_model::CopperItem::net)
                .collect::<std::collections::BTreeSet<_>>(),
            "variants": board.variants.iter().map(|v| &v.name).collect::<Vec<_>>(),
            "source": { "format": format.id(), "format_name": format.name() },
        });
        if format.id() == "kicad_pcb" {
            if let Some(map) = manifest.as_object_mut() {
                map.insert("kicad_install_found".into(), json!(false));
            }
            if let Some(version) = kicad_version {
                if let Some(map) = manifest.as_object_mut() {
                    map.insert("kicad_version_used".into(), json!(version));
                }
            }
        }
        if let Some(map) = manifest.as_object_mut() {
            // These arrays already contain JSON values, including every overlay coordinate.
            // Moving them avoids a second complete serialization and allocation pass.
            map.insert("models".into(), Value::Array(models));
            map.insert("parts".into(), Value::Array(parts));
            map.insert("overlays".into(), Value::Array(overlays));
            map.insert("notes".into(), Value::Array(notes));
            if let Some(board_data) = board_data {
                map.insert("board_data".into(), board_data);
            }
        }
        Ok(Package {
            manifest,
            files,
            without_model: placed.without_model,
        })
    })
}

/// `--bodies none`: every part is treated as one whose models are all hidden (no models, and
/// `models_hidden`), so [`components_accepting`] leaves it out of the parts with no body, no
/// standard or generic body and no missing-model row or note. Free bodies and the board's
/// embedded models go too. One Info note counts what had bodies; calling this again adds none.
fn without_bodies(outcome: &mut board_model::ReadOutcome) {
    let mut parts = 0usize;
    for p in &mut outcome.board.components {
        if !(p.models_hidden && p.models.is_empty()) {
            parts = parts.saturating_add(1);
        }
        p.models.clear();
        p.models_hidden = true;
    }
    let free = outcome.board.free_models.len();
    outcome.board.free_models.clear();
    outcome.models.clear();
    if parts == 0 && free == 0 {
        return;
    }
    let mut counts = vec![format!("{parts} component(s)")];
    if free > 0 {
        counts.push(format!("{free} free 3D bod(ies)"));
    }
    let counts = board_model::english_list(&counts, board_model::Conjunction::And);
    outcome.notes.push(Note {
        severity: Severity::Info,
        message: format!("--bodies none: no 3D bodies for {counts}"),
    });
}

/// Makes the overlays what a loader that knows only `copper`, `silkscreen` and `mask` can draw:
/// no `laminate` overlay, and an opaque mask. With no laminate sheet the mask and the silkscreen
/// over bare laminate lie on the board face, so they drop by the sheet's thickness; those over
/// copper stay on the copper. Flat mask mode keeps its heights, starting at the board face.
/// A flat overlay (no `thickness`) is left where it is.
fn negotiate_down(list: &mut Vec<Value>, mask: crate::overlay::Mask) {
    list.retain(|o| o["kind"] != "laminate");
    for o in list.iter_mut() {
        let over_laminate = mask == crate::overlay::Mask::Conformal
            && matches!(o["kind"].as_str(), Some("mask" | "silkscreen"))
            && !o["name"]
                .as_str()
                .is_some_and(|n| n.ends_with(" over copper"))
            && o.get("thickness").is_some();
        let sign = match o["side"].as_str() {
            Some("top") => 1.0,
            Some("bottom") => -1.0,
            _ => continue,
        };
        let z = o["z"].as_f64();
        let Some(map) = o.as_object_mut() else {
            continue;
        };
        if let (true, Some(z)) = (over_laminate, z) {
            let z = z - sign * crate::overlay::LAMINATE_THICKNESS;
            map.insert("z".into(), json!((z * 1e6).round() / 1e6));
        }
        if map.get("kind").and_then(Value::as_str) == Some("mask") {
            map.insert("opacity".into(), json!(1.0));
        }
    }
}

/// An Info note for each side whose surface finish process we do not know, whose pads are drawn
/// gold. A side whose process is empty says nothing to name, so has no note. The plating (which
/// takes the top finish) is mentioned only for the top side.
fn finish_notes(board: &Board) -> Vec<Value> {
    let mut notes = Vec::new();
    for (side, finish) in [
        ("top", &board.appearance.top_finish),
        ("bottom", &board.appearance.bottom_finish),
    ] {
        let Some(f) = finish else { continue };
        let process = f.process.trim();
        if process.is_empty() || pad_look(Some(f)).1 {
            continue;
        }
        let plating = if side == "top" {
            " and the plating"
        } else {
            ""
        };
        notes.push(json!({
            "severity": "Info",
            "message": format!(
                "the {side} surface finish process \"{process}\" is not one we know, so the \
                 {side} pads{plating} are drawn gold"
            ),
        }));
    }
    notes
}

/// The plating's STEP file (when there is any) and the notes on it.
struct Plating {
    text: Option<String>,
    notes: Vec<Value>,
}

/// The copper lining the plated holes: one tube for each, from the board's bottom (z 0) to its top
/// (z = `thickness`), in the Board's frame; for overlapping holes cut as one opening, one tube
/// following the union's wall. Plated holes are every via, and every pad whose drill the board
/// model marks `plated`, but only those the board solid was actually cut with (`step`, from
/// `board_step::write`): a tube in a hole that was not cut would float in the air or run through
/// the substrate. A tube's outer radius is the drill radius, its inner one that less
/// [`PLATING_THICKNESS`]. No text when no hole is plated, or when the tubes cannot be written;
/// a hole not cut, too small to line, or past the cap, or a failure, says so in a note.
fn plating(board: &Board, step: &board_step::BoardStep) -> Plating {
    let thickness = step.thickness;
    let wanted = board
        .copper
        .iter()
        .filter(|item| match item {
            CopperItem::Via { .. } => true,
            CopperItem::Pad { hole, plated, .. } | CopperItem::PolygonPad { hole, plated, .. } => {
                hole.is_some() && *plated
            }
            _ => false,
        })
        .count();
    let not_cut = wanted.saturating_sub(step.plated_holes_cut());
    let mut list = Vec::new();
    let mut unions = Vec::new();
    let mut left_out = 0usize;
    for hole in step.holes.iter().filter(|h| h.plated) {
        let filled = board.copper.iter().any(|item| {
            matches!(item, CopperItem::Via { at, protection, .. }
                if protection.filled == Some(true)
                    && (at.x - hole.at.x).hypot(at.y - hole.at.y) < 0.001)
        });
        let inner_radius = if filled {
            0.0
        } else {
            hole.radius - PLATING_THICKNESS
        };
        // A square or slot is lined when its narrowest size leaves room inside the plating.
        let room = hole.shape.map_or(inner_radius, |s| {
            s.inset(PLATING_THICKNESS).map_or(0.0, |b| b.width() / 2.0)
        });
        if (!filled && room <= board_step::TOLERANCE) || list.len() >= board_step::MAX_TUBES {
            left_out = left_out.saturating_add(hole.plated_count);
            continue;
        }
        list.push(board_step::Tube {
            at: hole.at,
            outer_radius: hole.radius,
            inner_radius,
            span: hole.span,
            shape: hole.shape,
        });
    }
    for merged in step.merged.iter().filter(|m| m.plated) {
        let lined = merged
            .circles
            .iter()
            .all(|(_, radius)| radius - PLATING_THICKNESS > board_step::TOLERANCE);
        if !lined || list.len().saturating_add(unions.len()) >= board_step::MAX_TUBES {
            left_out = left_out.saturating_add(merged.plated_count);
            continue;
        }
        let tube = board_step::UnionTube {
            outline: merged.outline.clone(),
            islands: merged.islands.clone(),
            circles: merged.circles.clone(),
            wall: PLATING_THICKNESS,
            span: merged.span,
        };
        // A failed union must not prevent the other openings from receiving copper.
        if board_step::tubes_and_unions(
            &[],
            std::slice::from_ref(&tube),
            0.0,
            thickness,
            PLATING_PART,
        )
        .is_err()
        {
            left_out = left_out.saturating_add(merged.plated_count);
            continue;
        }
        unions.push(tube);
    }
    let mut notes = Vec::new();
    if board.copper.iter().any(|item| {
        matches!(item, CopperItem::Via { protection, .. }
            if protection.capped == Some(true) || protection.plugged.contains(&Some(true)))
    }) {
        notes.push(json!({
            "severity": "Info",
            "message": "via caps and plugs are not modeled in the Plating part"
        }));
    }
    if board.copper.iter().any(|item| {
        matches!(item, CopperItem::Via { protection, .. }
            if protection.covered.contains(&Some(true)))
    }) {
        notes.push(json!({
            "severity": "Info",
            "message": "via covers are not modeled"
        }));
    }
    if not_cut > 0 {
        notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{not_cut} plated drilled hole(s) were not cut into the board, so have no plating"
            ),
        }));
    }
    if left_out > 0 {
        notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{left_out} plated drilled hole(s) are too small to line with {PLATING_THICKNESS} mm of \
                 plating, have an outline that cannot be lined, or are past the first {} tubes, and have no plating",
                board_step::MAX_TUBES
            ),
        }));
    }
    if list.is_empty() && unions.is_empty() && !step.edge_holes.iter().any(|h| h.plated) {
        return Plating { text: None, notes };
    }
    match board_step::tubes_unions_and_edges(
        &list,
        &unions,
        &step.edge_holes,
        PLATING_THICKNESS,
        0.0,
        thickness,
        PLATING_PART,
    ) {
        Ok(step) => {
            notes.extend(step.notes.iter().map(note));
            if step.stats.faces == 0 {
                return Plating { text: None, notes };
            }
            notes.push(json!({
                "severity": "Info",
                "message": format!(
                    "the plating inside each plated hole (every via, and every pad with a \
                     plated drill) is assumed {PLATING_THICKNESS} mm thick: the board file does \
                     not give it"
                ),
            }));
            Plating {
                text: Some(step.text),
                notes,
            }
        }
        Err(why) => {
            notes.push(json!({
                "severity": "Dropped",
                "message": format!("the plating of plated holes could not be written: {why}"),
            }));
            Plating { text: None, notes }
        }
    }
}

/// A part's placement: 3 rows of 4, rotation then translation (mm) in the last column.
type Transform = [[f64; 4]; 3];

const IDENTITY: Transform = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];
/// The most designators one note lists by name.
const MAX_NAMED: usize = 20;

/// The transform that applies `b` first and then `a`.
fn compose(a: &Transform, b: &Transform) -> Transform {
    let mut out = [[0.0; 4]; 3];
    for (row, a_row) in out.iter_mut().zip(a) {
        for (col, cell) in row.iter_mut().enumerate() {
            let along: f64 = a_row
                .iter()
                .zip(b)
                .map(|(x, b_row)| x * b_row.get(col).copied().unwrap_or(0.0))
                .sum();
            let moved = if col == 3 {
                a_row.get(3).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            *cell = along + moved;
        }
    }
    // Rounding noise such as 6e-17 for an exact zero would only make the manifest harder to read.
    for cell in out.iter_mut().flatten() {
        if cell.abs() < 1e-12 {
            *cell = 0.0;
        }
    }
    out
}

fn translation(x: f64, y: f64, z: f64) -> Transform {
    [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]]
}

/// A turn of `deg` degrees about the X (0), Y (1) or Z (2) axis, counter-clockwise looking
/// down the axis.
fn turn(axis: usize, deg: f64) -> Transform {
    let (s, c) = deg.to_radians().sin_cos();
    match axis {
        0 => [[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0]],
        1 => [[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0]],
        _ => [[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
    }
}

/// The component's own frame in board coordinates (see `board_model::Placement`).
fn part_frame(p: &Placement, thickness: f64) -> Transform {
    let (z, flip) = match p.side {
        Side::Top => (thickness, IDENTITY),
        Side::Bottom => (0.0, turn(0, 180.0)),
    };
    let turned = compose(&translation(p.at.x, p.at.y, z), &turn(2, p.rotation_deg));
    compose(&turned, &flip)
}

/// `base`, or `base (2)`, `base (3)` ... when taken; the name is then taken.
fn unique_name(used: &mut std::collections::BTreeSet<String>, base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 2usize;
    while used.contains(&name) {
        name = format!("{base} ({n})");
        n = n.saturating_add(1);
    }
    used.insert(name.clone());
    name
}

/// What the bodies of a package share: equal bodies share one model file.
#[derive(Default)]
struct Models {
    accepted: AcceptModels,
    /// Embedded model id to model id in the package.
    unpacked: std::collections::BTreeMap<String, String>,
    /// Extruded body (outline and heights) to model id.
    extruded: std::collections::BTreeMap<String, String>,
    /// Sphere radius (as text, exact) to model id.
    spheres: std::collections::BTreeMap<String, String>,
}

/// Why a body could not be placed.
enum Lost {
    Missing,
    External(String),
    Failed(String),
}

/// The model id (in the package) for one body, writing its file the first time.
fn body_model(
    ctx: &mut Models,
    model: &ModelRef,
    embedded: &[EmbeddedModel],
    placed: &mut Placed,
) -> Result<String, Lost> {
    match &model.source {
        ModelSource::Embedded { id } => {
            if let Some(model_id) = ctx.unpacked.get(id.as_str()) {
                return Ok(model_id.clone());
            }
            match embedded.iter().find(|m| &m.id == id) {
                Some(m)
                    if crate::linked::is_step(&m.step)
                        || ctx.accepted.format(&m.name, &m.step).is_some() =>
                {
                    let model_id = format!("model-{}", placed.models.len().saturating_add(1));
                    let extra = ctx
                        .accepted
                        .format(&m.name, &m.step)
                        .filter(|_| !crate::linked::is_step(&m.step));
                    let file = match m
                        .id
                        .strip_prefix("scaled:")
                        .and_then(|id| id.rsplit_once("@x"))
                        .and_then(|(_, scale)| scale.parse::<f64>().ok())
                        .filter(|scale| scale.is_finite() && *scale > 0.0)
                    {
                        Some(scale) => format!("{model_id}@x{scale}.step"),
                        None => format!("{model_id}.step"),
                    };
                    let file = if let Some(format) = extra {
                        placed.formats.insert(model_id.clone(), format);
                        let suffix = match format {
                            "parasolid_text" => "x_t",
                            other => other,
                        };
                        format!("{model_id}.{suffix}")
                    } else {
                        file
                    };
                    placed.models.push((model_id.clone(), file, m.step.clone()));
                    ctx.unpacked.insert(m.id.clone(), model_id.clone());
                    Ok(model_id)
                }
                Some(m) => Err(Lost::Failed(format!("{} is not a STEP file", m.name))),
                None => Err(Lost::Missing),
            }
        }
        ModelSource::External { file, .. } => Err(Lost::External(file.clone())),
        ModelSource::Extruded {
            outline,
            standoff,
            height,
        } => {
            let key = format!("{outline:?} {standoff} {height}");
            if let Some(id) = ctx.extruded.get(&key) {
                return Ok(id.clone());
            }
            let id = format!("model-{}", placed.models.len().saturating_add(1));
            let step = board_step::prism(outline, *standoff, *height, &id)
                .map_err(|why| Lost::Failed(why.to_string()))?;
            placed
                .models
                .push((id.clone(), format!("{id}.step"), step.text.into_bytes()));
            ctx.extruded.insert(key, id.clone());
            Ok(id)
        }
        ModelSource::Sphere { center, z, radius } => {
            if !(center.x.is_finite() && center.y.is_finite() && z.is_finite()) {
                return Err(Lost::Failed(format!(
                    "a sphere centered at ({}, {}, {z}) is not at a place",
                    center.x, center.y
                )));
            }
            // One model per radius, at the origin: the part's transform puts it in place.
            let key = format!("{radius:?}");
            if let Some(id) = ctx.spheres.get(&key) {
                return Ok(id.clone());
            }
            let id = format!("model-{}", placed.models.len().saturating_add(1));
            let step =
                board_step::sphere(*radius, &id).map_err(|why| Lost::Failed(why.to_string()))?;
            placed
                .models
                .push((id.clone(), format!("{id}.step"), step.text.into_bytes()));
            ctx.spheres.insert(key, id.clone());
            Ok(id)
        }
    }
}

/// The manifest part of one body: `frame` is the part's frame (or the board's, for a free
/// body) and the body's own offset and rotation go on top of it.
fn body_part(
    model: &ModelRef,
    name: &str,
    id: &str,
    frame: &Transform,
    group: &str,
    notes: &mut Vec<Value>,
) -> Result<Value, Lost> {
    let [rx, ry, rz] = model.rotation_deg;
    let [dx, dy, dz] = model.offset;
    let mut on_part = compose(
        &translation(dx, dy, dz),
        &compose(&turn(2, rz), &compose(&turn(1, ry), &turn(0, rx))),
    );
    // A sphere's file is centered on the origin; its place is part of the body.
    if let ModelSource::Sphere { center, z, .. } = &model.source {
        on_part = compose(&on_part, &translation(center.x, center.y, *z));
    }
    let transform = compose(frame, &on_part);
    if !transform.iter().flatten().all(|number| number.is_finite()) {
        return Err(Lost::Failed("the body's placement is not finite".into()));
    }
    let mut part_notes = Vec::new();
    // A tilt about X is confirmed on top- and bottom-side parts by the tenth batch of test
    // boards; a tilt about Y is on none of them yet.
    if ry != 0.0 {
        part_notes.push(json!({
            "severity": "Degraded",
            "message": "the model is tilted about Y on its part; no test board confirms \
                        that turn yet",
        }));
    }
    let mut part = json!({
        "name": name,
        "model": id,
        "transform": transform,
        "group": group,
        "notes": part_notes,
    });
    // An extruded body or sphere the file colors; an embedded STEP model keeps its own colors.
    if let Some(color) = &model.color {
        if let Some(o) = color
            .opacity
            .filter(|o| !o.is_finite() || !(0.0..=1.0).contains(o))
        {
            notes.push(json!({
                "severity": "Info",
                "message": format!("{name}'s 3D body opacity {o} is not between 0 and 1, so it is drawn opaque"),
            }));
        } else if color.opacity == Some(0.0) {
            notes.push(json!({
                "severity": "Info",
                "message": format!("{name}'s 3D body is fully transparent, as the board file says"),
            }));
        }
    }
    if let (Some(color), Some(map)) = (&model.color, part.as_object_mut()) {
        map.insert("color".into(), json!(hex(color)));
        map.insert(
            "opacity".into(),
            json!(color
                .opacity
                .filter(|o| o.is_finite() && (0.0..=1.0).contains(o))
                .unwrap_or(1.0)),
        );
        map.insert("metallic".into(), json!(BODY_FINISH.metallic));
        map.insert("roughness".into(), json!(BODY_FINISH.roughness));
    }
    if let (Some(opacity), Some(map)) = (model.opacity, part.as_object_mut()) {
        if opacity.is_finite() {
            map.insert("opacity".into(), json!(opacity.clamp(0.0, 1.0)));
        } else {
            notes.push(json!({
                "severity": "Info",
                "message": format!("{name}'s non-finite 3D model opacity was ignored"),
            }));
        }
    }
    Ok(part)
}

/// The placed components: model files `(id, file, bytes)`, parts, and package notes.
#[derive(Default)]
struct Placed {
    formats: std::collections::BTreeMap<String, &'static str>,
    models: Vec<(String, String, Vec<u8>)>,
    parts: Vec<Value>,
    notes: Vec<Value>,
    sources: std::collections::BTreeMap<String, usize>,
    missing_models: Vec<Value>,
    missing_more: usize,
    kicad_version: Option<String>,
    without_model: Vec<Value>,
    /// Each component's index and the name of its body, whether or not it got one.
    names: Vec<(usize, String)>,
}

fn saved_version(head: &[u8]) -> Option<String> {
    String::from_utf8_lossy(head)
        .split_once("(generator_version")
        .and_then(|(_, s)| s.split(')').next())
        .map(|s| s.trim().trim_matches('"').to_string())
}

/// A part without a real 3D body, for [`Package::without_model`].
fn bare_part(p: &Placement, body: &str) -> Value {
    json!({"designator": p.designator, "footprint": p.footprint, "value": p.comment, "body": body})
}

fn record_component(placed: &mut Placed, p: &Placement, source: Option<&str>) {
    record_component_status(placed, p, source, false, false);
}

fn record_component_status(
    placed: &mut Placed,
    p: &Placement,
    source: Option<&str>,
    partial: bool,
    unresolved: bool,
) {
    let source = source.unwrap_or("missing");
    if let Some(version) = source.strip_prefix("kicad/") {
        placed.kicad_version.get_or_insert_with(|| version.into());
    }
    let label = source.split('/').next().unwrap_or(source);
    *placed.sources.entry(label.into()).or_default() += 1;
    if label == "missing" {
        placed.without_model.push(bare_part(p, "none"));
    }
    let links: Vec<_> = p
        .models
        .iter()
        .filter_map(|m| match &m.source {
            ModelSource::External { file, .. } => Some(file.as_str()),
            _ => None,
        })
        .collect();
    if !links.is_empty() || label == "missing" || partial || unresolved {
        if placed.missing_models.len() < 1000 {
            placed.missing_models.push(json!({"designator": p.designator, "footprint": p.footprint,
                "link": links.first().copied().unwrap_or_default(), "partial": partial,
                "fallback": if label == "standard" || label == "board" { Some(label) } else { None }}));
        } else {
            placed.missing_more = placed.missing_more.saturating_add(1);
        }
    }
}

/// "R1, R2, and 3 more"
fn named(list: &[String]) -> String {
    let mut shown: Vec<String> = list.iter().take(MAX_NAMED).cloned().collect();
    let more = list.len().saturating_sub(MAX_NAMED);
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    board_model::english_list(&shown, board_model::Conjunction::And)
}

/// Each component with a model the package can build becomes a part named by its designator.
#[cfg(test)]
fn components(list: &[Placement], embedded: &[EmbeddedModel], thickness: f64) -> Placed {
    components_with(list, embedded, thickness, &[], None)
}

/// [`components`], and with `standard` (what recognizes a part's package, and which bodies are
/// wanted) a part with no model at all gets the standard body of its package; with
/// [`Bodies::Standard`] so does one whose model is a plain extruded body.
#[cfg(test)]
fn components_with(
    list: &[Placement],
    embedded: &[EmbeddedModel],
    thickness: f64,
    free: &[ModelRef],
    standard: Option<(&Recognizer<'_>, Bodies)>,
) -> Placed {
    components_with_limit(list, embedded, thickness, free, standard, MAX_BODIES)
}

/// The package body limit is supplied separately so small tests can reach it.
#[cfg(test)]
fn components_with_limit(
    list: &[Placement],
    embedded: &[EmbeddedModel],
    thickness: f64,
    free: &[ModelRef],
    standard: Option<(&Recognizer<'_>, Bodies)>,
    max_bodies: usize,
) -> Placed {
    components_accepting(
        list,
        embedded,
        thickness,
        free,
        standard,
        (max_bodies, AcceptModels::default()),
    )
}

fn components_accepting(
    list: &[Placement],
    embedded: &[EmbeddedModel],
    thickness: f64,
    free: &[ModelRef],
    standard: Option<(&Recognizer<'_>, Bodies)>,
    limits: (usize, AcceptModels),
) -> Placed {
    let (max_bodies, accepted) = limits;
    let mut placed = Placed::default();
    // Equal standard bodies share their two model files.
    let mut standard_models: std::collections::BTreeMap<String, String> = Default::default();
    // Each package, with the parts that got it.
    let mut recognized: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    // The same for the generic bodies of tscircuit parts.
    #[cfg(feature = "tscircuit")]
    let mut generic: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    // The same, for parts whose plain extruded body the standard one replaced.
    let mut replaced: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    // The same, for parts whose extruded body could not be built.
    let mut stood_in: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut used =
        std::collections::BTreeSet::from([BOARD_PART.to_string(), PLATING_PART.to_string()]);
    // Equal extruded bodies share one model file; so do parts naming the same embedded model.
    let mut ctx = Models {
        accepted,
        ..Models::default()
    };
    let (mut no_model, mut missing, mut external, mut failed) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // Test points, solder jumpers, logos, and the like.
    let mut bare = Vec::new();
    // Parts with one pad or none whose names tell nothing.
    let mut untold = Vec::new();
    let mut bodies_placed = 0usize;
    let mut over_part = Vec::new();
    let mut total_over = 0usize;
    for (index, p) in list.iter().enumerate() {
        if p.models_hidden && p.models.is_empty() {
            continue;
        }
        let base = match p.designator.trim() {
            "" => format!("Part {}", index.saturating_add(1)),
            d => d.to_string(),
        };
        let name = unique_name(&mut used, &base);
        placed.names.push((index, name.clone()));
        // A part has no usable model at all when it names none, or only links to files that
        // were not found; a plain extruded body is replaced when `--bodies standard` asks.
        let all_external = p.models.iter().all(|m| match &m.source {
            ModelSource::External { .. } => true,
            ModelSource::Embedded { id } => !embedded.iter().any(|e| {
                &e.id == id
                    && (crate::linked::is_step(&e.step)
                        || accepted.format(&e.name, &e.step).is_some())
            }),
            _ => false,
        });
        let extruded_body = !p.models.is_empty()
            && p.models
                .iter()
                .all(|m| matches!(m.source, ModelSource::Extruded { .. }));
        let wants_standard = match standard {
            None => false,
            Some((_, bodies)) => all_external || (extruded_body && bodies == Bodies::Standard),
        };
        // On a tscircuit board the body tscircuit itself draws for the footprint string comes
        // first, as it would in its own 3D view.
        #[cfg(feature = "tscircuit")]
        if let (true, Some((recognizer, _))) = (wants_standard, standard) {
            if let Some(found) = recognizer.generic(p) {
                match generic_parts(
                    &name,
                    (p, thickness),
                    &found,
                    &mut standard_models,
                    &mut placed,
                    &mut used,
                ) {
                    Ok(()) => {
                        generic.entry(found.package.clone()).or_default().push(name);
                        record_component_status(
                            &mut placed,
                            p,
                            Some("standard"),
                            false,
                            all_external && !p.models.is_empty(),
                        );
                        continue;
                    }
                    Err(why) => placed.notes.push(json!({
                        "severity": "Degraded",
                        "message": format!(
                            "{name}: the generic {} body could not be written ({why})",
                            found.package
                        ),
                    })),
                }
            }
        }
        let mut replacement = None;
        if let (true, Some((recognizer, _))) = (wants_standard, standard) {
            if let Some(message) = recognizer.rejection_note(p) {
                placed
                    .notes
                    .push(json!({"severity": "Degraded", "message": message}));
            }
            let found = standard_body(recognizer, p, extruded_body);
            if let Some((found, height_note, stands_in)) = found {
                let origin = if stands_in {
                    "standing in for the board's extruded body, which could not be built"
                } else if extruded_body {
                    "replacing the board's plain extruded body (--bodies standard)"
                } else {
                    "no usable 3D model in the file"
                };
                match standard_parts(
                    &name,
                    (p, thickness),
                    (&found, origin, height_note.as_ref()),
                    &mut standard_models,
                    &mut placed,
                    &mut used,
                ) {
                    Ok(()) => {
                        let list = if stands_in {
                            &mut stood_in
                        } else if extruded_body {
                            &mut replaced
                        } else {
                            &mut recognized
                        };
                        list.entry(found.package.clone())
                            .or_default()
                            .push(name.clone());
                        if !extruded_body || stands_in || p.models.len() == 1 {
                            record_component_status(
                                &mut placed,
                                p,
                                Some("standard"),
                                false,
                                all_external && !p.models.is_empty(),
                            );
                            continue;
                        }
                        // Altium supplies the lowest body first, also for ordinary file bodies.
                        replacement = Some(found);
                    }
                    // The file's own extruded body is better than none.
                    Err(why) if extruded_body => placed.notes.push(json!({
                        "severity": "Degraded",
                        "message": format!(
                            "{name}: the standard {} body could not be written ({why}); the \
                             board's extruded body is used",
                            found.package
                        ),
                    })),
                    Err(why) => {
                        failed.push(format!("{name}: {why}"));
                        record_component(&mut placed, p, None);
                        continue;
                    }
                }
            }
        }
        if all_external {
            if let Some((recognizer, Bodies::Standard)) = standard {
                match recognizer.bare(p).filter(|_| p.models.is_empty()) {
                    Some(Bare::Named) => {
                        bare.push(name);
                        continue;
                    }
                    Some(Bare::FewPads) => {
                        untold.push(name);
                        record_component(&mut placed, p, None);
                        continue;
                    }
                    None => {}
                }
                if let Some(solid) = recognizer.footprint_box(p) {
                    let id = format!("model-{}", placed.models.len().saturating_add(1));
                    match board_step::solids(std::slice::from_ref(&solid), &id, "Footprint box") {
                        Ok(step) => {
                            placed.models.push((id.clone(), format!("{id}.step"), step.text.into_bytes()));
                            placed.parts.push(json!({
                                "name": name, "model": id, "model_source": "standard",
                                "transform": part_frame(p, thickness),
                                "group": if p.side == Side::Top { GROUP_TOP } else { GROUP_BOTTOM },
                                "color": "#26262a", "notes": [{ "severity": "Degraded",
                                    "message": format!("footprint box of assumed height {:.3} mm", solid.to) }],
                            }));
                            placed.without_model.push(bare_part(p, "box"));
                            record_component_status(&mut placed, p, Some("standard"), false, !p.models.is_empty());
                            continue;
                        }
                        Err(why) => placed.notes.push(json!({"severity": "Degraded",
                            "message": format!("{name}: footprint box could not be written ({why})")})),
                    }
                }
            }
        }
        if p.models.is_empty() {
            no_model.push(name);
            record_component(&mut placed, p, None);
            continue;
        }
        let group = match p.side {
            Side::Top => GROUP_TOP,
            Side::Bottom => GROUP_BOTTOM,
        };
        let frame = part_frame(p, thickness);
        if p.models.len() > MAX_BODIES_PER_PART {
            over_part.push(format!("{name} ({})", p.models.len()));
        }
        let mut component_source = replacement.as_ref().map(|_| "standard");
        let mut successful = usize::from(replacement.is_some());
        for (k, model) in p.models.iter().take(MAX_BODIES_PER_PART).enumerate() {
            if k == 0 && replacement.is_some() {
                bodies_placed = bodies_placed.saturating_add(1);
                continue;
            }
            if bodies_placed >= max_bodies {
                total_over = total_over
                    .saturating_add(p.models.len().min(MAX_BODIES_PER_PART).saturating_sub(k));
                if k == 0 {
                    no_model.push(format!(
                        "{name} (main body left out by the package body limit)"
                    ));
                }
                break;
            }
            bodies_placed = bodies_placed.saturating_add(1);
            // The first body is the part itself; the others are "<designator> body 2", ...
            let body_name = if k == 0 {
                name.clone()
            } else {
                unique_name(&mut used, &format!("{name} body {}", k.saturating_add(1)))
            };
            let source = crate::linked::model_source(model);
            let adjusted = replacement.as_ref().and_then(|found| {
                p.models
                    .first()
                    .map(|main| retained_body(model, main, found, &body_name, &mut placed.notes))
            });
            let model = adjusted.as_ref().unwrap_or(model);
            let outcome = body_model(&mut ctx, model, embedded, &mut placed)
                .and_then(|id| body_part(model, &body_name, &id, &frame, group, &mut placed.notes));
            match outcome {
                Ok(mut part) => {
                    component_source.get_or_insert(source);
                    if let Some(map) = part.as_object_mut() {
                        map.insert(
                            "model_source".into(),
                            json!(source.split('/').next().unwrap_or(source)),
                        );
                    }
                    successful = successful.saturating_add(1);
                    placed.parts.push(part);
                }
                Err(Lost::Missing) => missing.push(body_name),
                Err(Lost::External(file)) => external.push(format!("{body_name} ({file})")),
                Err(Lost::Failed(why)) => failed.push(format!("{body_name}: {why}")),
            }
        }
        record_component_status(
            &mut placed,
            p,
            component_source,
            successful > 0 && successful < p.models.len(),
            successful < p.models.len(),
        );
    }
    if !over_part.is_empty() {
        placed.notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{} component(s) have more than {MAX_BODIES_PER_PART} 3D bodies; the rest of \
                 each were left out: {}",
                over_part.len(),
                named(&over_part)
            ),
        }));
    }
    // Bodies that belong to no part sit in board coordinates, z up from the board's top face.
    let free_frame = translation(0.0, 0.0, thickness);
    let mut free_over = 0usize;
    for (k, model) in free.iter().enumerate() {
        if k >= MAX_FREE_BODIES || bodies_placed >= max_bodies {
            free_over = free.len().saturating_sub(MAX_FREE_BODIES);
            total_over =
                total_over.saturating_add(free.len().min(MAX_FREE_BODIES).saturating_sub(k));
            break;
        }
        bodies_placed = bodies_placed.saturating_add(1);
        let body_name = unique_name(&mut used, &format!("Free body {}", k.saturating_add(1)));
        let outcome = body_model(&mut ctx, model, embedded, &mut placed).and_then(|id| {
            body_part(
                model,
                &body_name,
                &id,
                &free_frame,
                GROUP_FREE,
                &mut placed.notes,
            )
        });
        match outcome {
            Ok(part) => placed.parts.push(part),
            Err(Lost::Missing) => missing.push(body_name),
            Err(Lost::External(file)) => external.push(format!("{body_name} ({file})")),
            Err(Lost::Failed(why)) => failed.push(format!("{body_name}: {why}")),
        }
    }
    if free_over > 0 {
        placed.notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{free_over} free 3D bod(ies) were left out: the package holds at most \
                 {MAX_FREE_BODIES} free bodies and {max_bodies} bodies in all"
            ),
        }));
    }
    if total_over > 0 {
        placed.notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{total_over} bodies left out: the package holds at most {max_bodies} bodies"
            ),
        }));
    }
    if !bare.is_empty() {
        placed.notes.push(json!({
            "severity": "Info",
            "message": format!(
                "{} component(s) are named as bare copper or print, such as a test point, a solder \
                 jumper, or a logo, and have no 3D body: {}",
                bare.len(),
                named(&bare)
            ),
        }));
    }
    if !untold.is_empty() {
        placed.notes.push(json!({
            "severity": "Degraded",
            "message": format!(
                "{} component(s) have no body drawn: each footprint has one pad or none and its \
                 name does not tell what it is: {}",
                untold.len(),
                named(&untold)
            ),
        }));
    }
    for (package, parts) in &recognized {
        placed.notes.push(json!({
            "severity": "Info",
            "message": format!(
                "{} component(s) have no usable 3D model; each got a standard {package} body \
                 (recognized from its pads): {}",
                parts.len(),
                named(parts)
            ),
        }));
    }
    #[cfg(feature = "tscircuit")]
    for (package, parts) in &generic {
        placed.notes.push(json!({
            "severity": "Info",
            "message": format!(
                "{} component(s) have no usable 3D model; each got tscircuit's generic {package} \
                 body, the one tscircuit draws for its footprint string: {}",
                parts.len(),
                named(parts)
            ),
        }));
    }
    for (package, parts) in &replaced {
        placed.notes.push(json!({
            "severity": "Info",
            "message": format!(
                "{} component(s) had a plain extruded body, replaced by a standard {package} \
                 body (--bodies standard): {}",
                parts.len(),
                named(parts)
            ),
        }));
    }
    for (package, parts) in &stood_in {
        placed.notes.push(json!({
            "severity": "Degraded",
            "message": format!(
                "{} component(s) have a 3D body in the file that could not be built; each got a \
                 standard {package} body (recognized from its pads): {}",
                parts.len(),
                named(parts)
            ),
        }));
    }
    for (list, what) in [
        (
            no_model,
            "component(s) have no 3D model and are not in the package",
        ),
        (
            missing,
            "component(s) name a 3D model the board does not hold",
        ),
        (
            external,
            "component(s) link to a 3D model file that was not found or not used (see the \
             notes on linked model files) and are not in the package",
        ),
        (
            failed,
            "component(s) have a 3D model that could not be used",
        ),
    ] {
        if !list.is_empty() {
            placed.notes.push(json!({
                "severity": "Dropped",
                "message": format!("{} {what}: {}", list.len(), named(&list)),
            }));
        }
    }
    placed
}

/// Adds the models of a generic tscircuit body (once for equal ones) and its parts, the first
/// named `name` and the others "<name> leads", "<name> pins", ... (made unique), in the
/// component's group.
#[cfg(feature = "tscircuit")]
fn generic_parts(
    name: &str,
    (p, thickness): (&Placement, f64),
    found: &crate::tsc_bodies::Body,
    models: &mut std::collections::BTreeMap<String, String>,
    placed: &mut Placed,
    used: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    // Write every model before adding any, so a failure leaves nothing behind.
    let mut ids: Vec<String> = Vec::new();
    let mut fresh: Vec<(String, String, Vec<u8>)> = Vec::new();
    for group in &found.groups {
        let key = format!("{:?}", group.shapes);
        let cached = models.get(&key).cloned().or_else(|| {
            fresh
                .iter()
                .find(|(k, ..)| *k == key)
                .map(|(_, id, _)| id.clone())
        });
        let id = match cached {
            Some(id) => id,
            None => {
                let id = format!(
                    "model-{}",
                    placed
                        .models
                        .len()
                        .saturating_add(fresh.len())
                        .saturating_add(1)
                );
                let step = board_step::shapes(
                    &group.shapes,
                    &id,
                    &format!("tscircuit generic {} body", found.package),
                )
                .map_err(|e| e.to_string())?;
                fresh.push((key, id.clone(), step.text.into_bytes()));
                id
            }
        };
        ids.push(id);
    }
    for (key, id, bytes) in fresh {
        placed
            .models
            .push((id.clone(), format!("{id}.step"), bytes));
        models.insert(key, id);
    }
    let group = match p.side {
        Side::Top => GROUP_TOP,
        Side::Bottom => GROUP_BOTTOM,
    };
    // Match the viewer's CAD rotation in its Y-up scene, including the Y flip
    // of bottom bodies. The PCB placement itself remains counterclockwise.
    let mut viewer_placement = p.clone();
    viewer_placement.rotation_deg = match p.side {
        Side::Top => -p.rotation_deg,
        Side::Bottom => 180.0 - p.rotation_deg,
    };
    let transform = part_frame(&viewer_placement, thickness);
    for (k, (g, model)) in found.groups.iter().zip(&ids).enumerate() {
        let part = if k == 0 {
            name.to_string()
        } else {
            let mut part = format!("{name} {}", g.label);
            let mut n = 2usize;
            while used.contains(&part) {
                part = format!("{name} {} ({n})", g.label);
                n = n.saturating_add(1);
            }
            used.insert(part.clone());
            part
        };
        let mut notes = vec![json!({
            "severity": "Info",
            "message": format!(
                "generic {} body of footprint {} as tscircuit draws it (no 3D model in the file)",
                found.package, p.footprint
            ),
        })];
        for extra in &found.notes {
            notes.push(json!({
                "severity": "Info",
                "message": format!("{}: {extra}", found.package),
            }));
        }
        placed.parts.push(json!({
            "name": part,
            "model_source": "standard",
            "model": model,
            "transform": transform,
            "group": group,
            "color": g.color,
            "opacity": 1.0,
            "metallic": BODY_FINISH.metallic,
            "roughness": g.roughness,
            "notes": notes,
        }));
    }
    Ok(())
}

/// The horizontal base and top planes of an upright extrusion in the component frame.
/// A turn about Z preserves these planes; a tilt does not establish top-surface attachment.
fn upright_planes(model: &ModelRef) -> Option<(f64, f64)> {
    let ModelSource::Extruded {
        standoff, height, ..
    } = &model.source
    else {
        return None;
    };
    let [rx, ry, _] = model.rotation_deg;
    let [_, _, dz] = model.offset;
    let (base, top) = (standoff + dz, height + dz);
    (rx == 0.0 && ry == 0.0 && base.is_finite() && top.is_finite() && top > base)
        .then_some((base, top))
}

/// An upright body's footprint in the component frame, using the overlay contour sampler.
fn body_footprint(model: &ModelRef) -> Option<geo::Polygon<f64>> {
    use geo::{CoordsIter, MapCoords};
    upright_planes(model)?;
    let ModelSource::Extruded { outline, .. } = &model.source else {
        return None;
    };
    let polygon = crate::overlay::contour(outline)?;
    let [_, _, rz] = model.rotation_deg;
    let [dx, dy, _] = model.offset;
    if ![rz, dx, dy].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (sin, cos) = rz.to_radians().sin_cos();
    let transformed = polygon.map_coords(|p| geo::Coord {
        x: p.x * cos - p.y * sin + dx,
        y: p.x * sin + p.y * cos + dy,
    });
    let finite = transformed
        .coords_iter()
        .all(|p| p.x.is_finite() && p.y.is_finite());
    finite.then_some(transformed)
}

/// Keeps an extra body's geometry and placement, lifting only an upright body whose base
/// matched the old upright body's top within 0.001 mm and is below the standard body's top.
/// Both old and new footprints must overlap the extra's footprint.
pub(crate) fn retained_body(
    model: &ModelRef,
    main: &ModelRef,
    found: &Standard,
    name: &str,
    notes: &mut Vec<Value>,
) -> ModelRef {
    use geo::Intersects;
    let mut kept = model.clone();
    let footprint = body_footprint(model);
    if let Some(footprint) = &footprint {
        let overlaps_standard = found
            .body
            .iter()
            .filter(|s| s.axis == board_step::Axis::Z)
            .filter_map(|s| crate::overlay::contour(&s.outline))
            .any(|outline| footprint.intersects(&outline));
        if !overlaps_standard {
            return kept;
        }
    }
    let on_old_body = footprint
        .as_ref()
        .zip(body_footprint(main))
        .is_some_and(|(extra, main)| extra.intersects(&main));
    let top = found
        .body
        .iter()
        .filter(|s| s.axis == board_step::Axis::Z)
        .map(|s| s.from.max(s.to))
        .filter(|z| z.is_finite())
        .reduce(f64::max);
    if let Some(top) = top {
        match (upright_planes(model), upright_planes(main)) {
            (Some((base, _)), Some((_, old_top)))
                if on_old_body && base < top && (base - old_top).abs() <= 0.001 => {
                let dz = model.offset[2] + (top - base);
                if dz.is_finite() {
                    kept.offset[2] = dz;
                    notes.push(json!({
                        "severity": "Info",
                        "message": format!("{name}: lifted onto the standard body's top surface; its base was on the replaced body's top (within 0.001 mm)"),
                    }));
                }
            }
            (Some((base, _)), _) if base >= top => {}
            _ => notes.push(json!({
                "severity": "Degraded",
                "message": format!("{name}: kept at its original placement; it may overlap the standard body, but attachment to the replaced body's top was not established"),
            })),
        }
    }
    kept
}

/// The standard body that the package writes for a part, with what its note says about its size,
/// and whether it stands in for an extruded body of the file that could not be built. Sized once,
/// so that extra bodies sit on the body as written.
pub(crate) fn standard_body(
    recognizer: &Recognizer<'_>,
    p: &Placement,
    extruded_body: bool,
) -> Option<(Standard, Option<Value>, bool)> {
    let older = |found| {
        let (found, note) = sized(p, found);
        (found, note, false)
    };
    if !extruded_body {
        return recognizer.recognize(p).map(older);
    }
    let over = |found: Standard| match p.height.is_none().then(|| over_block::led(p, &found)) {
        Some(Some((found, note))) => (found, Some(note), false),
        _ => older(found),
    };
    recognizer.recognize_over_body(p).map(over).or_else(|| {
        let chosen = over_block::choose(p, recognizer.recognize(p)?)?;
        Some((chosen.found, Some(chosen.note), chosen.stands_in))
    })
}

/// A recognized package sized to the part's stated height (`.CHgt` in a Gerber set), or to
/// its own plain block's top, with a note saying so or why the standard height stays.
fn sized(p: &Placement, found: Standard) -> (Standard, Option<Value>) {
    let Some(height) = p.height else {
        return block_height::sized(p, found);
    };
    match found.with_height(height) {
        Ok(resized) => {
            let note = json!({
                "severity": "Info",
                "message": format!(
                    "height {height:.3} mm, the part's height as the file gives it (.CHgt in a \
                     Gerber set), in place of the standard {:.3} mm",
                    found.height()
                ),
            });
            (resized, Some(note))
        }
        Err(why) => {
            let note = json!({
                "severity": "Degraded",
                "message": format!(
                    "the part's height as the file gives it, {height:.3} mm, was not used \
                     ({why}); the body keeps the standard {:.3} mm",
                    found.height()
                ),
            });
            (found, Some(note))
        }
    }
}

/// Adds the two models of a standard body (once for equal ones) and its two parts, the body
/// named `name` and the leads "<name> leads" (made unique), in the component's group;
/// `height_note` goes on the body.
fn standard_parts(
    name: &str,
    (p, thickness): (&Placement, f64),
    (found, origin, height_note): (&Standard, &str, Option<&Value>),
    models: &mut std::collections::BTreeMap<String, String>,
    placed: &mut Placed,
    used: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    // Write both models before adding either, so a failure leaves nothing behind.
    let mut ids: Vec<String> = Vec::new();
    let mut fresh: Vec<(String, String, Vec<u8>)> = Vec::new();
    let mut pieces = vec![
        (&found.body, found.body_look, "body", None),
        (&found.leads, found.leads_look, "leads", None),
    ];
    pieces.extend(
        found
            .extras
            .iter()
            .map(|e| (&e.solids, e.look, e.name, e.motion)),
    );
    // A part without leads of its own, such as a mounting hole's spacer, has no second model.
    pieces.retain(|(solids, _, what, _)| *what == "body" || !solids.is_empty());
    for (solids, _, what, _) in &pieces {
        let key = format!("{solids:?}");
        let cached = models.get(&key).cloned().or_else(|| {
            fresh
                .iter()
                .find(|(k, ..)| *k == key)
                .map(|(_, id, _)| id.clone())
        });
        let id = match cached {
            Some(id) => id,
            None => {
                let id = format!(
                    "model-{}",
                    placed
                        .models
                        .len()
                        .saturating_add(fresh.len())
                        .saturating_add(1)
                );
                let step = board_step::solids(solids, &id, &format!("Standard {what}"))
                    .map_err(|e| e.to_string())?;
                fresh.push((key, id.clone(), step.text.into_bytes()));
                id
            }
        };
        ids.push(id);
    }
    for (key, id, bytes) in fresh {
        placed
            .models
            .push((id.clone(), format!("{id}.step"), bytes));
        models.insert(key, id);
    }
    let group = match p.side {
        Side::Top => GROUP_TOP,
        Side::Bottom => GROUP_BOTTOM,
    };
    let transform = part_frame(p, thickness);
    for (model, (_, look, what, motion)) in ids.iter().zip(&pieces) {
        let mut part = name.to_string();
        if *what != "body" {
            part = format!("{name} {what}");
            let mut n = 2usize;
            while used.contains(&part) {
                part = format!("{name} {what} ({n})");
                n = n.saturating_add(1);
            }
            used.insert(part.clone());
        }
        let mut notes = vec![json!({
            "severity": "Info",
            "message": format!(
                "standard {what} of a {}, recognized from the pads ({origin})",
                found.package
            ),
        })];
        for extra in &found.notes {
            notes.push(json!({
                "severity": "Info",
                "message": format!("{}: {extra}", found.package),
            }));
        }
        if let (Some(note), "body") = (height_note, *what) {
            notes.push(note.clone());
        }
        let mut entry = json!({
            "name": part,
            "model_source": "standard",
            "model": model,
            "transform": transform,
            "group": group,
            "color": look.color,
            "opacity": 1.0,
            "metallic": BODY_FINISH.metallic,
            "roughness": look.roughness,
            "notes": notes,
        });
        if let (Some(motion), Some(fields)) = (motion, entry.as_object_mut()) {
            let moves = self::motion::in_board(*motion, &transform);
            fields.insert("motion".to_string(), moves);
        }
        placed.parts.push(entry);
    }
    Ok(())
}

/// Writes the package's files into `dir` (made if missing). Each file is written beside its
/// final name first and then renamed, so a reader never sees half a file.
pub fn write(dir: &Path, package: &Package) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let put = |name: &str, contents: &[u8]| {
        let target = dir.join(name);
        let partial = dir.join(format!(".{name}.partial"));
        std::fs::write(&partial, contents)
            .and_then(|()| std::fs::rename(&partial, &target))
            .map_err(|e| format!("cannot write {}: {e}", target.display()))
    };
    for (name, contents) in &package.files {
        let plain = Path::new(name)
            .file_name()
            .is_some_and(|f| f == name.as_str());
        if !plain || name == MANIFEST_FILE {
            return Err(format!("refusing a package file named {name}"));
        }
        put(name, contents)?;
    }
    // Last, so a folder that holds a manifest holds every file it names.
    // We stream the coordinate tree instead of holding another complete JSON byte buffer.
    // Flush and close the partial file before publishing it, including on Windows.
    use std::io::Write;
    let target = dir.join(MANIFEST_FILE);
    let partial = dir.join(format!(".{MANIFEST_FILE}.partial"));
    let cannot = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", target.display());
    let file = std::fs::File::create(&partial).map_err(|e| cannot(&e))?;
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
    serde_json::to_writer(&mut writer, &package.manifest).map_err(|e| cannot(&e))?;
    writer.flush().map_err(|e| cannot(&e))?;
    drop(writer);
    std::fs::rename(&partial, &target).map_err(|e| cannot(&e))
}

/// The failure reply.
pub fn error(message: &str) -> Value {
    crate::module::error(PARTS_SCHEMA, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "tscircuit")]
    #[test]
    fn panel_board_choice_reaches_reader() {
        let bytes =
            include_bytes!("../../tscircuit-json/tests/boards/feature-sweep/panel.circuit.json");
        let error = build_selected(
            Path::new("panel.circuit.json"),
            bytes,
            &[],
            &[],
            &Selection {
                board: Some("missing"),
                ..Selection::default()
            },
        )
        .err()
        .unwrap();
        assert!(error.contains("choices: 1, 2"), "{error}");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn negotiated_models_keep_bytes_and_step_placement() -> Result<(), Box<dyn std::error::Error>> {
        use board_model::InputFormat;
        let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/one-step-resistor.PcbDoc");
        let outcome = altium_pcbdoc::Altium.read(bytes)?;
        let selection = Selection {
            bodies: Bodies::File,
            ..Selection::default()
        };
        let reference = build_outcome_selected(
            outcome.clone(),
            &altium_pcbdoc::Altium,
            "test",
            &selection,
            None,
            &[],
        )?;
        // Synthetic signatures test only the package contract, not new Altium layouts.
        let mut iges = vec![b' '; 80];
        iges[72..80].copy_from_slice(b"S      1");
        for (name, format, data) in [
            (
                "box.SLDPRT",
                "sldprt",
                vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1],
            ),
            ("box.IGS", "iges", iges),
            (
                "box.X_T",
                "parasolid_text",
                b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_vec(),
            ),
        ] {
            let mut modified = outcome.clone();
            modified.models[0].name = name.into();
            modified.models[0].step = data.clone();
            let legacy = components(&modified.board.components, &modified.models, 1.6);
            assert!(legacy.parts.is_empty());
            assert!(legacy.notes.iter().any(|n| n["severity"] == "Dropped"
                && n["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("not a STEP file")));
            let mut accepted = AcceptModels::default();
            accepted.accept(format)?;
            let negotiated = Selection {
                accept_models: accepted,
                bodies: Bodies::File,
                ..Selection::default()
            };
            let pkg = build_outcome_selected(
                modified,
                &altium_pcbdoc::Altium,
                "test",
                &negotiated,
                None,
                &[],
            )?;
            assert_eq!(pkg.manifest["parts"], reference.manifest["parts"]);
            let entry = pkg.manifest["models"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["format"] == format)
                .unwrap();
            assert_eq!(
                pkg.files
                    .iter()
                    .find(|(file, _)| file == entry["file"].as_str().unwrap())
                    .unwrap()
                    .1,
                data
            );
            assert!(reference.manifest["models"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m.get("format").is_none()));
        }
        Ok(())
    }

    #[test]
    fn saved_version_survives_a_cut_utf8_character() {
        assert_eq!(
            saved_version(b"(generator_version \"9.0\") \xc3").as_deref(),
            Some("9.0")
        );
    }

    #[test]
    fn missing_and_partial_embedded_bodies_have_rows() {
        let mut p = part("R1", 0.0, 0.0, 0.0, Side::Top);
        let mut broken = p.models[0].clone();
        broken.source = ModelSource::Embedded {
            id: "absent".into(),
        };
        p.models.push(broken.clone());
        let placed = components(&[p.clone()], &[], 1.6);
        assert_eq!(placed.missing_models[0]["partial"], true);
        p.models = vec![broken];
        let placed = components(&[p], &[], 1.6);
        assert_eq!(placed.sources.get("missing"), Some(&1));
        assert_eq!(placed.missing_models.len(), 1);
        assert_eq!(placed.missing_models[0]["partial"], false);
    }

    #[test]
    fn free_bodies_have_no_source_or_component_count() {
        let p = part("R1", 0.0, 0.0, 0.0, Side::Top);
        let placed = components_with(&[], &[], 1.6, &p.models, None);
        assert!(!placed.parts.is_empty());
        assert!(placed.parts.iter().all(|p| p.get("model_source").is_none()));
        assert!(placed.sources.is_empty());
        assert!(placed.missing_models.is_empty());
    }

    #[test]
    fn write_refuses_file_names_with_folders() {
        let dir = std::env::temp_dir().join(format!("de-pkg-{}", std::process::id()));
        let bad = Package {
            manifest: Value::Null,
            files: vec![("../escape.step".into(), b"x".to_vec())],
            without_model: Vec::new(),
        };
        let result = write(&dir, &bad);
        let clash = Package {
            manifest: Value::Null,
            files: vec![(MANIFEST_FILE.into(), b"x".to_vec())],
            without_model: Vec::new(),
        };
        let clashed = write(&dir, &clash);
        std::fs::remove_dir_all(&dir).ok();
        assert!(result.is_err());
        assert!(
            clashed.is_err(),
            "a model file may not take the manifest's name"
        );
    }

    #[test]
    fn write_puts_files_in_the_folder() {
        let dir = std::env::temp_dir().join(format!("de-pkg-ok-{}", std::process::id()));
        let good = Package {
            manifest: Value::Null,
            files: vec![("board.step".into(), b"ISO".to_vec())],
            without_model: Vec::new(),
        };
        let result = write(&dir, &good);
        let written = std::fs::read(dir.join("board.step"));
        let manifest = std::fs::read(dir.join(MANIFEST_FILE));
        let leftovers = std::fs::read_dir(&dir).map(|d| d.count());
        std::fs::remove_dir_all(&dir).ok();
        assert!(result.is_ok());
        assert_eq!(written.unwrap(), b"ISO");
        assert_eq!(manifest.unwrap(), b"null");
        assert_eq!(leftovers.unwrap(), 2, "no partial file left behind");
    }

    #[test]
    fn notes_use_dutchmans_severities() {
        let n = |severity| Note {
            severity,
            message: "m".into(),
        };
        assert_eq!(note(&n(Severity::Dropped))["severity"], "Dropped");
        assert_eq!(note(&n(Severity::Warning))["severity"], "Degraded");
        assert_eq!(note(&n(Severity::Info))["severity"], "Info");
    }

    use board_model::{Contour, ModelRef, Point, Segment};

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        let c = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let next = c.iter().cycle().skip(1);
        Contour {
            segments: c
                .iter()
                .zip(next)
                .map(|(a, b)| Segment::Line {
                    from: Point { x: a.0, y: a.1 },
                    to: Point { x: b.0, y: b.1 },
                })
                .collect(),
        }
    }

    fn part(designator: &str, x: f64, y: f64, rotation_deg: f64, side: Side) -> Placement {
        Placement {
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            designator: designator.into(),
            footprint: "0603".into(),
            at: Point { x, y },
            rotation_deg,
            side,
            models: vec![ModelRef {
                scale: [1.0; 3],
                opacity: None,
                name: String::new(),
                source: ModelSource::Extruded {
                    outline: rect(-0.8, -0.4, 0.8, 0.4),
                    standoff: 0.0,
                    height: 0.45,
                },
                offset: [0.0; 3],
                rotation_deg: [0.0; 3],
                color: None,
            }],
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    #[test]
    fn source_metadata_counts_components_and_bounds_missing_links() {
        let mut p = part("R1", 0.0, 0.0, 0.0, Side::Top);
        p.models.push(p.models[0].clone());
        let placed = components(&[p.clone()], &[], 1.6);
        assert_eq!(placed.parts.len(), 2);
        assert!(placed.parts.iter().all(|p| p["model_source"] == "board"));
        assert_eq!(placed.sources.get("board"), Some(&1));
        p.models[0].source = ModelSource::External {
            file: "absent.step".into(),
            checksum: None,
        };
        let placed = components(&[p.clone()], &[], 1.6);
        assert_eq!(placed.sources.get("board"), Some(&1));
        assert_eq!(placed.missing_models[0]["fallback"], "board");
        p.models.truncate(1);
        let placed = components(&[p.clone()], &[], 1.6);
        assert_eq!(placed.sources.get("missing"), Some(&1));
        assert!(placed.missing_models[0]["fallback"].is_null());
        let mut report = Placed::default();
        for _ in 0..1003 {
            record_component(&mut report, &p, None);
        }
        assert_eq!(report.missing_models.len(), 1000);
        assert_eq!(report.missing_more, 3);
        let board = Board {
            components: vec![p],
            copper: vec![smd_pad("R1", -0.8, 0.0), smd_pad("R1", 0.8, 0.0)],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let placed = components_with(
            &board.components,
            &[],
            1.6,
            &[],
            Some((&recognizer, Bodies::Standard)),
        );
        assert_eq!(placed.sources.get("standard"), Some(&1));
        assert_eq!(placed.missing_models[0]["fallback"], "standard");
        assert!(placed.parts.iter().all(|p| p["model_source"] == "standard"));
    }

    #[test]
    fn unreadable_embedded_models_receive_standard_fallback_and_a_missing_row() {
        let mut p = part("R1", 0.0, 0.0, 0.0, Side::Top);
        p.models[0].source = ModelSource::Embedded {
            id: "broken".into(),
        };
        let embedded = [EmbeddedModel {
            id: "broken".into(),
            name: "broken.step".into(),
            step: b"junk".to_vec(),
        }];
        let board = Board {
            components: vec![p],
            copper: vec![smd_pad("R1", -0.8, 0.0), smd_pad("R1", 0.8, 0.0)],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let placed = components_with(
            &board.components,
            &embedded,
            1.6,
            &[],
            Some((&recognizer, Bodies::Standard)),
        );
        assert_eq!(placed.sources.get("standard"), Some(&1));
        assert_eq!(placed.missing_models[0]["fallback"], "standard");
        assert_eq!(placed.missing_models[0]["partial"], false);
        let missing = components(&board.components, &embedded, 1.6);
        assert_eq!(missing.sources.get("missing"), Some(&1));
        assert_eq!(missing.missing_models.len(), 1);
    }

    #[test]
    fn escaped_designators_keep_identity_with_shared_bodies() {
        let designator = "R'é\\1";
        let board = Board {
            components: vec![
                part(designator, 0.0, 0.0, 0.0, Side::Top),
                part(designator, 2.0, 0.0, 0.0, Side::Top),
            ],
            ..Board::default()
        };
        let placed = components(&board.components, &[], 1.6);
        let json = serde_json::to_string(&placed.parts).unwrap();
        let parts: Vec<Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(parts[0]["name"], designator);
        assert_eq!(parts[1]["name"], format!("{designator} (2)"));
        assert_eq!(placed.models.len(), 1);
        let step = std::str::from_utf8(&placed.models[0].2).unwrap();
        assert!(step.contains("PRODUCT('model-1','model-1',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('model-1',"));
    }

    /// Where a point of the model lands on the board.
    fn apply(t: &Value, p: [f64; 3]) -> [f64; 3] {
        let m: Transform = serde_json::from_value(t.clone()).unwrap();
        let mut out = [0.0; 3];
        for (o, row) in out.iter_mut().zip(m) {
            *o = row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3];
        }
        out
    }

    /// Equal to 1e-5 mm: Altium stores lengths in 1/10000 mil, so 25 mm reads as 25.0000008.
    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn a_top_side_part_sits_on_the_top_face() {
        let placed = components(&[part("R1", 25.0, 15.0, 0.0, Side::Top)], &[], 1.6);
        assert_eq!(placed.models.len(), 1);
        assert!(placed.notes.is_empty(), "{:?}", placed.notes);
        let p = &placed.parts[0];
        assert_eq!(p["name"], "R1");
        assert_eq!(p["model"], "model-1");
        assert_eq!(
            p["transform"],
            json!([
                [1.0, 0.0, 0.0, 25.0],
                [0.0, 1.0, 0.0, 15.0],
                [0.0, 0.0, 1.0, 1.6]
            ])
        );
        // one-resistor's README: the box spans x 24.2 to 25.8, y 14.6 to 15.4, 0.45 high.
        assert!(close(
            apply(&p["transform"], [0.8, 0.4, 0.45]),
            [25.8, 15.4, 2.05]
        ));
    }

    #[test]
    fn a_turned_part_turns_its_model() {
        let placed = components(&[part("R1", 25.0, 15.0, 90.0, Side::Top)], &[], 1.6);
        let t = &placed.parts[0]["transform"];
        // one-rotated-step-resistor's README: the +X end of the model turned onto +Y.
        assert!(close(apply(t, [1.6, 0.0, 0.0]), [25.0, 16.6, 1.6]));
    }

    #[test]
    fn a_bottom_side_part_is_flipped_onto_the_bottom_face() {
        // one-bottom-step-resistor's README: R1 flipped is at (25.4, 15) with rotation 180, and
        // the off-center box (x 0 to 1.6 in the model) spans x 23.8 to 25.4, projecting down.
        let placed = components(&[part("R1", 25.4, 15.0, 180.0, Side::Bottom)], &[], 1.6);
        let t = &placed.parts[0]["transform"];
        assert!(close(apply(t, [0.0, 0.0, 0.0]), [25.4, 15.0, 0.0]));
        assert!(close(apply(t, [1.6, 0.0, 0.0]), [23.8, 15.0, 0.0]));
        assert!(close(apply(t, [0.0, 0.0, 0.45]), [25.4, 15.0, -0.45]));
        // Half a turn about X in the part's frame: its +Y is the board's -Y before the turn by
        // 180, so +Y after it.
        assert!(close(apply(t, [0.0, 0.4, 0.0]), [25.4, 15.4, 0.0]));
    }

    #[test]
    fn a_models_own_offset_and_turn_come_before_the_part() {
        let mut r1 = part("R1", 10.0, 0.0, 90.0, Side::Top);
        if let Some(m) = r1.models.first_mut() {
            m.offset = [1.0, 0.0, 0.2];
            m.rotation_deg = [0.0, 0.0, 90.0];
        }
        let placed = components(&[r1], &[], 1.6);
        let t = &placed.parts[0]["transform"];
        // Model +X: turned 90 on the part (+Y), moved by the offset to (1, 1), then the part
        // turns 90: (-1, 1), at (10, 0) on the top face, 0.2 up.
        assert!(close(apply(t, [1.0, 0.0, 0.0]), [9.0, 1.0, 1.8]));
        assert!(placed.parts[0]["notes"].as_array().unwrap().is_empty());
    }

    #[test]
    fn equal_bodies_share_one_model_and_names_stay_unique() {
        let list = [
            part("R1", 10.0, 10.0, 0.0, Side::Top),
            part("R1", 20.0, 10.0, 0.0, Side::Top),
            part("Board", 30.0, 10.0, 0.0, Side::Top),
            part(" ", 40.0, 10.0, 0.0, Side::Top),
        ];
        let placed = components(&list, &[], 1.6);
        assert_eq!(placed.models.len(), 1);
        let names: Vec<&str> = placed
            .parts
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["R1", "R1 (2)", "Board (2)", "Part 4"]);
        assert!(placed.parts.iter().all(|p| p["model"] == "model-1"));
    }

    #[test]
    fn parts_without_a_buildable_model_are_named_in_a_note() {
        let mut none = part("R1", 0.0, 0.0, 0.0, Side::Top);
        none.models.clear();
        let mut embedded = part("U1", 0.0, 0.0, 0.0, Side::Top);
        let mut external = part("U2", 0.0, 0.0, 0.0, Side::Top);
        let mut flat = part("U3", 0.0, 0.0, 0.0, Side::Top);
        if let (Some(e), Some(x), Some(f)) = (
            embedded.models.first_mut(),
            external.models.first_mut(),
            flat.models.first_mut(),
        ) {
            e.source = ModelSource::Embedded { id: "{M}".into() };
            x.source = ModelSource::External {
                file: "soic8.step".into(),
                checksum: None,
            };
            f.source = ModelSource::Extruded {
                outline: rect(0.0, 0.0, 1.0, 1.0),
                standoff: 0.5,
                height: 0.5,
            };
        }
        let placed = components(&[none, embedded, external, flat], &[], 1.6);
        assert!(placed.parts.is_empty());
        let messages: Vec<&str> = placed
            .notes
            .iter()
            .map(|n| {
                assert_eq!(n["severity"], "Dropped");
                n["message"].as_str().unwrap()
            })
            .collect();
        assert_eq!(messages.len(), 4, "{messages:?}");
        assert!(messages[0].ends_with("no 3D model and are not in the package: R1"));
        assert!(messages[1].ends_with("name a 3D model the board does not hold: U1"));
        assert!(messages[2].ends_with(
            "link to a 3D model file that was not found or not used (see the notes on linked \
             model files) and are not in the package: U2 (soic8.step)"
        ));
        assert!(messages[3].contains("U3: cannot make the board solid"));
    }

    #[test]
    fn an_embedded_model_is_written_once_for_every_part_that_uses_it() {
        let mut r1 = part("R1", 10.0, 0.0, 0.0, Side::Top);
        let mut r2 = part("R2", 20.0, 0.0, 0.0, Side::Top);
        let mut r3 = part("R3", 30.0, 0.0, 0.0, Side::Top);
        for (p, id) in [(&mut r1, "A"), (&mut r2, "A"), (&mut r3, "B")] {
            if let Some(m) = p.models.first_mut() {
                m.source = ModelSource::Embedded { id: id.into() };
            }
        }
        let models = [
            EmbeddedModel {
                id: "A".into(),
                name: "box.step".into(),
                step: b"ISO-10303-21;\nHEADER;".to_vec(),
            },
            EmbeddedModel {
                id: "B".into(),
                name: "notes.txt".into(),
                step: b"hello".to_vec(),
            },
        ];
        let placed = components(&[r1, r2, r3], &models, 1.6);
        assert_eq!(placed.models.len(), 1);
        assert_eq!(placed.models[0].2, b"ISO-10303-21;\nHEADER;");
        let used: Vec<(&str, &str)> = placed
            .parts
            .iter()
            .map(|p| (p["name"].as_str().unwrap(), p["model"].as_str().unwrap()))
            .collect();
        assert_eq!(used, [("R1", "model-1"), ("R2", "model-1")]);
        assert_eq!(placed.notes.len(), 1);
        assert!(placed.notes[0]["message"]
            .as_str()
            .unwrap()
            .ends_with("could not be used: R3: notes.txt is not a STEP file"));
    }

    /// The box a model's box spans on the board once placed: (min, max).
    #[cfg(feature = "altium")]
    fn placed_box(t: &Value, lo: [f64; 3], hi: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for k in 0..8 {
            let corner = [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] });
            let p = apply(t, corner);
            for a in 0..3 {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
        }
        (min, max)
    }

    /// The part with this name in a manifest.
    #[cfg(feature = "altium")]
    fn part_named<'a>(m: &'a Value, name: &str) -> &'a Value {
        m["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()
    }

    #[cfg(feature = "altium")]
    fn package_of(name: &str) -> Package {
        let path = format!(
            "{}/../altium-pcbdoc/tests/boards/{name}.PcbDoc",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(&path).unwrap();
        build_laminate(Path::new(&path), &bytes, crate::overlay::Copper::Outer)
    }

    /// The package of a loader that accepts every overlay kind.
    #[cfg(feature = "altium")]
    fn build_laminate(path: &Path, bytes: &[u8], copper: crate::overlay::Copper) -> Package {
        build_accepting(
            path,
            bytes,
            &[],
            &[],
            copper,
            Bodies::File,
            Accept { laminate: true },
        )
        .unwrap()
    }

    #[cfg(feature = "altium")]
    #[test]
    fn without_accept_overlay_there_is_no_laminate_and_the_mask_is_opaque() {
        let path = format!(
            "{}/../altium-pcbdoc/tests/boards/one-blue-mask-resistor.PcbDoc",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(&path).unwrap();
        let kinds = |p: &Package| -> Vec<String> {
            p.manifest["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| o["kind"].as_str().unwrap().to_string())
                .collect()
        };
        let old = build(
            Path::new(&path),
            &bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
        )
        .unwrap();
        assert!(!kinds(&old).contains(&"laminate".to_string()));
        assert!(kinds(&old).contains(&"mask".to_string()));
        for o in old.manifest["overlays"].as_array().unwrap() {
            if o["kind"] == "mask" {
                assert_eq!(o["opacity"], 1.0, "{o}");
            }
        }
        let new = build_laminate(Path::new(&path), &bytes, crate::overlay::Copper::Outer);
        assert_eq!(kinds(&new).iter().filter(|k| *k == "laminate").count(), 2);
        for o in new.manifest["overlays"].as_array().unwrap() {
            if o["kind"] == "mask" {
                let opacity = o["opacity"].as_f64().unwrap();
                assert!((0.75..1.0).contains(&opacity), "{o}");
            }
        }
        // With no laminate sheet the coat and ink over bare laminate lie on the board face (5 um
        // lower); those over copper stay on the copper. Same areas, same thickness.
        for (o, n) in old.manifest["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| matches!(o["kind"].as_str(), Some("mask" | "silkscreen")))
            .filter_map(|o| {
                let n = new.manifest["overlays"]
                    .as_array()?
                    .iter()
                    .find(|n| n["name"] == o["name"])?;
                Some((o, n))
            })
        {
            let drop = if o["name"].as_str().unwrap().ends_with(" over copper") {
                0.0
            } else if o["side"] == "top" {
                0.005
            } else {
                -0.005
            };
            let (zo, zn) = (o["z"].as_f64().unwrap(), n["z"].as_f64().unwrap());
            assert!((zn - zo - drop).abs() < 1e-9, "{o} {n}");
            assert_eq!(o["areas"], n["areas"]);
            assert_eq!(o["thickness"], n["thickness"]);
        }
        // Everything else is the same.
        let others = |p: &Package| -> Vec<String> {
            kinds(p).into_iter().filter(|k| k != "laminate").collect()
        };
        assert_eq!(others(&old), others(&new));
    }

    #[test]
    fn accept_takes_laminate_and_refuses_the_rest_listing_what_is_accepted() {
        let mut a = Accept::default();
        assert!(!a.laminate);
        a.accept("laminate").unwrap();
        a.accept("laminate").unwrap();
        assert!(a.laminate);
        let err = a.accept("glass").unwrap_err();
        assert!(err.contains("glass") && err.contains("laminate"), "{err}");
    }

    /// Equal to the 0.001 mm the boards' README.txt gives.
    #[cfg(feature = "altium")]
    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.0015)
    }

    #[cfg(feature = "altium")]
    #[test]
    fn two_parts_sharing_one_step_model_share_one_file() {
        // shared-step-model's README: R1 and R2 hold the same embedded box-1608.step.
        let package = package_of("shared-step-model");
        let m = &package.manifest;
        let mut parts: Vec<(&str, &str)> = m["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["name"].as_str().unwrap(), p["model"].as_str().unwrap()))
            .collect();
        parts.sort();
        assert_eq!(
            parts,
            [("Board", "board"), ("R1", "model-1"), ("R2", "model-1")]
        );
        assert_eq!(package.files.len(), 2);
        assert!(package.files[1].1.starts_with(b"ISO-10303-21"));
        // box-1608.step is x -0.8 to 0.8; R2's body spans x 34.2 to 35.8, y 14.6 to 15.4.
        let (lo, hi) = placed_box(
            &part_named(m, "R2")["transform"],
            [-0.8, -0.4, 0.0],
            [0.8, 0.4, 0.45],
        );
        assert!(
            near(lo, [34.2, 14.6, 1.6]) && near(hi, [35.8, 15.4, 2.05]),
            "{lo:?} {hi:?}"
        );
    }

    #[cfg(feature = "altium")]
    #[test]
    fn two_different_step_models_give_two_files() {
        let package = package_of("two-step-models");
        assert_eq!(package.files.len(), 3);
        let m = &package.manifest;
        assert_ne!(part_named(m, "R1")["model"], part_named(m, "R2")["model"]);
        // R2 holds box-offset.step (x 0 to 1.6): its body spans x 35 to 36.6.
        let (lo, hi) = placed_box(
            &part_named(m, "R2")["transform"],
            [0.0, -0.4, 0.0],
            [1.6, 0.4, 0.45],
        );
        assert!(
            near(lo, [35.0, 14.6, 1.6]) && near(hi, [36.6, 15.4, 2.05]),
            "{lo:?} {hi:?}"
        );
    }

    #[cfg(feature = "altium")]
    #[test]
    fn turned_and_flipped_step_models_span_what_altium_shows() {
        // The eighth batch: box-offset.step (x 0 to 1.6, y -0.4 to 0.4, 0.45 high) turned 30
        // degrees on R1, then R1 flipped, then turned to 90. The README gives each body's span.
        let cases = [
            (
                "one-turned-step-resistor",
                [24.45, 15.260, 1.6],
                [26.236, 16.753, 2.05],
            ),
            (
                "one-bottom-turned-step-resistor",
                [23.8, 15.260, -0.45],
                [25.586, 16.753, 0.0],
            ),
            (
                "one-bottom-rotated-turned-step-resistor",
                [24.007, 14.45, -0.45],
                [25.5, 16.236, 0.0],
            ),
        ];
        for (board, want_lo, want_hi) in cases {
            let package = package_of(board);
            let r1 = &package.manifest["parts"][1];
            assert_eq!(r1["name"], "R1", "{board}");
            let (lo, hi) = placed_box(&r1["transform"], [0.0, -0.4, 0.0], [1.6, 0.4, 0.45]);
            assert!(
                near(lo, want_lo) && near(hi, want_hi),
                "{board}: {lo:?} {hi:?}"
            );
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn tilted_step_models_span_what_altium_shows() {
        // The tenth batch: box-offset.step (x 0 to 1.6, y -0.4 to 0.4, 0.45 high) tilted 90
        // degrees about X, so it reaches 0.4 above and below the board face it sits on. The
        // README gives each body's span. A tilt about X needs no Degraded note any more.
        let cases = [
            (
                "one-tilted-step-resistor",
                [25.0, 14.6, 1.2],
                [26.6, 15.05, 2.0],
            ),
            (
                "one-bottom-tilted-step-resistor",
                [23.8, 14.6, -0.4],
                [25.4, 15.05, 0.4],
            ),
            (
                "one-turned-tilted-step-resistor",
                [24.975, 14.654, 1.2],
                [26.586, 15.843, 2.0],
            ),
        ];
        for (board, want_lo, want_hi) in cases {
            let package = package_of(board);
            let r1 = part_named(&package.manifest, "R1");
            let (lo, hi) = placed_box(&r1["transform"], [0.0, -0.4, 0.0], [1.6, 0.4, 0.45]);
            assert!(
                near(lo, want_lo) && near(hi, want_hi),
                "{board}: {lo:?} {hi:?}"
            );
            assert_eq!(r1["notes"], json!([]), "{board}");
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_flipped_body_turned_to_90_lands_where_altium_drew_it() {
        // one-bottom-rotated-extruded-resistor's README: R1 at (25.4, 15), rotation 90, bottom;
        // the body's outline on the board is (25, 16.6), (25.4, 16.6), (25.8, 15), (25, 15). In
        // R1's frame it is (0, -0.4), (1.6, -0.4), (1.6, 0), (0, 0.4).
        let package = package_of("one-bottom-rotated-extruded-resistor");
        let t = &package.manifest["parts"][1]["transform"];
        let on_board = [
            ([0.0, -0.4, 0.0], [25.0, 15.0, 0.0]),
            ([1.6, -0.4, 0.0], [25.0, 16.6, 0.0]),
            ([1.6, 0.0, 0.0], [25.4, 16.6, 0.0]),
            ([0.0, 0.4, 0.45], [25.8, 15.0, -0.45]),
        ];
        for (model, board) in on_board {
            assert!(
                close(apply(t, model), board),
                "{model:?} -> {:?}",
                apply(t, model)
            );
        }
    }

    /// The net area of an overlay (outer rings minus holes), by the shoelace formula.
    #[cfg(feature = "altium")]
    fn overlay_area(o: &Value) -> f64 {
        let ring = |r: &Value| {
            let pts: Vec<(f64, f64)> = r
                .as_array()
                .unwrap()
                .iter()
                .map(|q| (q[0].as_f64().unwrap(), q[1].as_f64().unwrap()))
                .collect();
            let n = pts.len();
            (0..n)
                .map(|i| pts[i].0 * pts[(i + 1) % n].1 - pts[(i + 1) % n].0 * pts[i].1)
                .sum::<f64>()
                / 2.0
        };
        o["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                ring(&a["outer"]) + a["holes"].as_array().unwrap().iter().map(ring).sum::<f64>()
            })
            .sum()
    }

    /// all-features after thinning (#126): every overlay is still a valid multipolygon (rings that
    /// do not cross, holes inside, areas that do not touch), and the silkscreen, which had 15116
    /// points before thinning, keeps fewer than 8500 after we refine Altium circles and
    /// keep small pieces of ink at the copper split.
    #[cfg(feature = "altium")]
    #[test]
    fn thinned_overlays_stay_valid_and_the_silkscreen_loses_most_points() {
        use geo::Validation;
        let package = package_of("all-features");
        let ring = |r: &Value| {
            geo::LineString::from(
                r.as_array()
                    .unwrap()
                    .iter()
                    .map(|q| (q[0].as_f64().unwrap(), q[1].as_f64().unwrap()))
                    .collect::<Vec<_>>(),
            )
        };
        let mut silk_points = 0;
        for o in package.manifest["overlays"].as_array().unwrap() {
            let polygons: Vec<geo::Polygon> = o["areas"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| {
                    geo::Polygon::new(
                        ring(&a["outer"]),
                        a["holes"].as_array().unwrap().iter().map(ring).collect(),
                    )
                })
                .collect();
            let shape = geo::MultiPolygon::new(polygons);
            assert!(
                shape.is_valid(),
                "{}: {:?}",
                o["name"],
                shape.validation_errors()
            );
            if o["kind"] == "silkscreen" {
                silk_points += shape
                    .iter()
                    .map(|p| {
                        p.interiors().iter().map(|h| h.0.len() - 1).sum::<usize>()
                            + p.exterior().0.len()
                            - 1
                    })
                    .sum::<usize>();
            }
        }
        assert!(silk_points > 0 && silk_points < 8500, "{silk_points}");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn every_test_board_gives_a_package_with_sound_overlays() {
        let dir = format!(
            "{}/../altium-pcbdoc/tests/boards",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("PcbDoc") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let package = build_laminate(&path, &bytes, crate::overlay::Copper::Outer);
            // The board's thickness T: the top face of its STEP solid.
            let (_, step) = package
                .files
                .iter()
                .find(|(name, _)| name == BOARD_FILE)
                .unwrap();
            let t = point_heights(&String::from_utf8(step.clone()).unwrap())
                .into_iter()
                .fold(f64::MIN, f64::max);
            for p in package.manifest["parts"].as_array().unwrap() {
                // The board and plating stay at the top level; each component is in its side's
                // folder, and a body of no part in the free bodies' folder.
                let want = match p["name"].as_str().unwrap() {
                    BOARD_PART | PLATING_PART => None,
                    _ => Some([GROUP_TOP, GROUP_BOTTOM, GROUP_FREE]),
                };
                match want {
                    None => assert!(p.get("group").is_none(), "{}: {p}", path.display()),
                    Some(groups) => assert!(
                        groups.iter().any(|g| p["group"] == *g),
                        "{}: {p}",
                        path.display()
                    ),
                }
            }
            for o in package.manifest["overlays"].as_array().unwrap() {
                assert_eq!(o["part"], "Board");
                assert_eq!(o["group"], GROUP_LAYERS);
                assert!(overlay_area(o) > 0.0, "{}: {o}", path.display());
                let z = o["z"].as_f64().unwrap();
                // Laminate and copper start at the face, the finish on top of the copper, the mask
                // and silkscreen as below, and the bottom
                // side mirrors the top below z = 0.
                let name = o["name"].as_str().unwrap();
                let (offset, thickness) = match o["kind"].as_str().unwrap() {
                    "laminate" => (0.0, 0.005),
                    "copper" if name.starts_with("Finish") => (0.035, 0.004),
                    "copper" => (0.0, 0.035),
                    // The mask coat lies on the laminate's top or the copper's top; the
                    // silkscreen on top of the coat under it.
                    "mask" if name.ends_with(" over copper") => (0.005, 0.040),
                    "mask" => (0.005, 0.010),
                    _ if name.ends_with(" over copper") => (0.045, 0.015),
                    _ => (0.015, 0.015),
                };
                let want = if o["side"] == "top" {
                    t + offset
                } else {
                    -offset
                };
                assert!(
                    (z - want).abs() < 1e-5,
                    "{}: z {z}, want {want}",
                    path.display()
                );
                assert_eq!(o["thickness"], thickness, "{}: {o}", path.display());
                let color = o["color"].as_str().unwrap_or_default();
                assert!(
                    color.len() == 7 && color.starts_with('#'),
                    "{}: {o}",
                    path.display()
                );
                if o["kind"] == "mask" {
                    // The file's own opacity, at least 0.75, or 0.75 where it gives none.
                    let opacity = o["opacity"].as_f64().unwrap();
                    assert!(opacity > 0.0 && opacity <= 1.0, "{}: {o}", path.display());
                } else {
                    assert!(o.get("opacity").is_none(), "{}: {o}", path.display());
                }
            }
            // Every test board has a usable outline, so each side has a mask over laminate (a
            // board with no bare laminate left at all could lack it, none of ours does).
            let masks = package.manifest["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["kind"] == "mask" && !o["name"].as_str().unwrap().ends_with("copper"))
                .count();
            assert_eq!(masks, 2, "{}", path.display());
            let laminates = package.manifest["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["kind"] == "laminate")
                .count();
            assert_eq!(laminates, 2, "{}", path.display());
            seen += 1;
        }
        assert!(seen >= 37, "{seen} boards");
    }

    #[cfg(feature = "altium")]
    fn overlay_named<'a>(m: &'a Value, board: &str, name: &str) -> &'a Value {
        m["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == name)
            .unwrap_or_else(|| panic!("{board}: no {name}"))
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_solder_mask_is_the_board_less_openings_and_drills() {
        let mask = |board: &str, side: &str| {
            let package = package_of(board);
            overlay_area(overlay_named(
                &package.manifest,
                board,
                &format!("Solder mask {side}"),
            ))
        };
        // The outline is 50 x 30 = 1500 mm2 (README.txt, empty-outline).
        assert!((mask("empty-outline", "top") - 1500.0).abs() < 1e-3);
        // one-resistor: two bare SMD pads of 0.8 x 1.0 on the top, each opened by the board's
        // mask expansion rule of 0.1 mm a side: (0.8 + 0.2) * (1.0 + 0.2) = 1.2 mm2. The top mask
        // is 1500 - 2 * 1.2 = 1497.6; the bottom has no pads, so it stays 1500.
        assert!((mask("one-resistor", "top") - 1497.6).abs() < 1e-3);
        assert!((mask("one-resistor", "bottom") - 1500.0).abs() < 1e-3);
        // one-via: the file says the via is open on both sides (Altium's older boards do not tent
        // them), so each face has an opening of the via's 1.0 mm diameter grown by the rule's
        // 0.1 mm: radius 0.6, pi * 0.36 = 1.13097, so the mask is 1500 - 1.13097 = 1498.86903
        // (less a little for the polygon, so the tolerance is 0.02).
        let open_via = 1500.0 - std::f64::consts::PI * 0.6 * 0.6;
        assert!((mask("one-via", "top") - open_via).abs() < 0.02);
        assert!((mask("one-via", "bottom") - open_via).abs() < 0.02);
        // one-plated-pad: a round 2.0 mm pad on all layers with a 1.0 mm hole. Its opening is the
        // pad grown by the board's mask expansion rule of 0.1 mm to a radius of 1.1, on both
        // faces: 1500 - pi * 1.1^2 = 1496.19867, less a little for the 32-sided polygon
        // (16 * 1.1^2 * sin(11.25 deg) = 3.77694 mm2 against 3.80133), so the tolerance is 0.04.
        let open = 1500.0 - std::f64::consts::PI * 1.1 * 1.1;
        assert!((mask("one-plated-pad", "top") - open).abs() < 0.04);
        assert!((mask("one-plated-pad", "bottom") - open).abs() < 0.04);
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_mask_opens_each_pad_by_the_boards_expansion_rule() {
        // The mask-expansion boards are one-resistor (two bare SMD pads of 0.8 x 1.0 on the top)
        // with the rule at 0, 0.05, 0.15 and 0.2 mm: each pad's opening is (0.8 + 2e) * (1.0 + 2e)
        // on the 1500 mm2 outline. Altium stores the rule in mil, so allow 1e-3.
        for (board, e) in [
            ("mask-expansion-0", 0.0),
            ("mask-expansion-0-05", 0.05),
            ("mask-expansion-0-15", 0.15),
            ("mask-expansion-0-2", 0.2),
        ] {
            let package = package_of(board);
            // The mask is the part over bare laminate and the part over copper, which never
            // overlap.
            let top = overlay_area(overlay_named(&package.manifest, board, "Solder mask top"))
                + package.manifest["overlays"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|o| o["name"] == "Solder mask top over copper")
                    .map(overlay_area)
                    .sum::<f64>();
            let want = 1500.0 - 2.0 * (0.8 + 2.0 * e) * (1.0 + 2.0 * e);
            assert!((top - want).abs() < 1e-3, "{board}: {top}, expected {want}");
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_mask_cuts_the_boards_cutout_and_hole() {
        // outline-with-hole: a 10 x 10 cutout and a 3.0 mm unplated hole. The hole's pad is bare
        // copper (a ring of no width), so the hole is open all the same, and the opening grows by
        // the board's mask expansion rule of 0.1 mm to a radius of 1.6: 1500 - 100 - pi * 1.6^2
        // = 1391.95752. The opening is a 32-sided polygon, a little under the circle (16 *
        // 1.6^2 * sin(11.25 deg) = 7.99089 mm2 against 8.04248), so the tolerance is 0.08.
        let package = package_of("outline-with-hole");
        let top = overlay_named(&package.manifest, "outline-with-hole", "Solder mask top");
        let area = overlay_area(top);
        let want = 1400.0 - std::f64::consts::PI * 1.6 * 1.6;
        assert!((area - want).abs() < 0.08, "{area}");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_rounded_outline_with_a_round_cutout_gives_its_mask() {
        // outline-with-arcs: the 50 x 30 rectangle with corners rounded at radius 3, and a round
        // cutout of radius 2. Each corner loses (4 - pi) / 4 * 3^2 = 1.93142 mm2, four of them
        // 7.72567: 1500 - 7.72567 - pi * 2^2 = 1479.70796. The arcs are polylines a little inside
        // the true curves (the corners lose 0.18 mm2 more, the cutout 0.08 less), so the
        // original tolerance was 0.3. Snapping changes this face's area from
        // 1479.758470524 to 1478.745843665 mm2 (a loss of 1.012626859).
        // Moving v by d changes shoelace area by cross(previous-next, d)/2,
        // bounded by |d| times the two adjacent lengths / 2. For the four
        // moved outer endpoints, |d| < 0.014517 and those lengths sum to
        // < 140.725 mm; the one hole endpoint moves < 0.009677 with adjacent
        // lengths < 0.78794 mm. Thus the bound is < 1.026 mm2, including
        // already moved neighbors (no omitted cross term). All moves < CHORD.
        // Keep the old 0.3 mm2 allowance plus this local snapping bound.
        let package = package_of("outline-with-arcs");
        let top = overlay_named(&package.manifest, "outline-with-arcs", "Solder mask top");
        let want = 1500.0 - (4.0 - std::f64::consts::PI) * 9.0 - std::f64::consts::PI * 4.0;
        assert!(
            (overlay_area(top) - want).abs() < 0.3 + 1.026,
            "{}",
            overlay_area(top)
        );
        assert_eq!(top["areas"][0]["holes"].as_array().unwrap().len(), 1);
    }

    #[cfg(feature = "altium")]
    #[test]
    fn overlays_and_the_board_part_carry_their_colors() {
        let package = package_of("one-plated-pad");
        let m = &package.manifest;
        let color = |name: &str| overlay_named(m, "one-plated-pad", name)["color"].clone();
        for side in ["top", "bottom"] {
            assert_eq!(color(&format!("Solder mask {side}")), "#247832");
            assert_eq!(color(&format!("Finish {side}")), "#d6bd78");
        }
        assert_eq!(part_named(m, "Board")["color"], "#c8b27a");
        assert_eq!(part_named(m, "Board")["metallic"], 0.0);
        assert_eq!(part_named(m, "Board")["roughness"], 0.9);
        assert_eq!(
            overlay_named(m, "one-plated-pad", "Finish top")["roughness"],
            0.45
        );
        let mask = overlay_named(m, "one-plated-pad", "Solder mask top");
        let opacity = mask["opacity"].as_f64().unwrap();
        assert!(opacity > 0.0 && opacity <= 1.0, "{opacity}");
        assert_eq!(
            (&mask["metallic"], &mask["roughness"]),
            (&json!(0.0), &json!(0.35))
        );
        assert_eq!(mask["kind"], "mask");
        // The board is 1.6 mm thick (the file stores 1.600002 after its unit conversion).
        // A coat on the laminate's top: 1.6 + 0.005.
        assert!((mask["z"].as_f64().unwrap() - 1.605).abs() < 1e-4);
        let bottom = overlay_named(m, "one-plated-pad", "Solder mask bottom");
        assert_eq!(bottom["z"].as_f64().unwrap(), -0.005);
        // Copper is copper-colored whatever the mask, over a dark laminate sheet.
        let track = package_of("one-track");
        assert_eq!(
            overlay_named(&track.manifest, "one-track", "Copper top")["color"],
            "#b87333"
        );
        let laminate = overlay_named(&track.manifest, "one-track", "Laminate top");
        assert_eq!(laminate["kind"], "laminate");
        assert_eq!(laminate["color"], "#2a2f1c");
        assert!(laminate.get("opacity").is_none());
        let silk = package_of("one-overlay-line");
        assert_eq!(
            overlay_named(&silk.manifest, "one-overlay-line", "Silkscreen top")["color"],
            "#fafafa"
        );
        // An extruded body has the file's color (Altium's default gray, 128, 128, 128, opaque).
        let resistor = package_of("one-resistor");
        let r1 = part_named(&resistor.manifest, "R1");
        assert_eq!(
            (&r1["color"], &r1["opacity"]),
            (&json!("#808080"), &json!(1.0))
        );
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_files_mask_and_silkscreen_colors_win() {
        // README.txt, sixteenth batch: mask 17, 85, 204 and silkscreen 255, 255, 0 on both sides.
        let blue = package_of("one-blue-mask-resistor");
        for side in ["top", "bottom"] {
            let mask = overlay_named(&blue.manifest, "blue", &format!("Solder mask {side}"));
            assert_eq!(mask["color"], "#1155cc");
            // Altium's mask opacity for this board (README.txt) is 0.6, raised to the 0.75 floor.
            assert_eq!(mask["opacity"], 0.75);
        }
        // Those two boards have no track and no silkscreen line, so the copper under the mask
        // and the silkscreen are drawn from the same boards with one-track's copper and
        // one-overlay-line's line put on them.
        let read = |name: &str| {
            let path = format!(
                "{}/../altium-pcbdoc/tests/boards/{name}.PcbDoc",
                env!("CARGO_MANIFEST_DIR")
            );
            let bytes = std::fs::read(path).unwrap();
            let format = crate::detect(&bytes, Some("PcbDoc")).unwrap();
            format.read(&bytes).unwrap().board
        };
        let track = read("one-track");
        let line = read("one-overlay-line");
        assert!(!track.copper.is_empty() && !line.graphics.is_empty());
        let mut blue_board = read("one-blue-mask-resistor");
        blue_board.copper = track.copper.clone();
        let (overlays, _) = crate::overlay::overlays(
            &blue_board,
            &[],
            1.6,
            BOARD_PART,
            crate::overlay::Copper::Outer,
        );
        let find = |list: &[Value], name: &str| {
            list.iter()
                .find(|o| o["name"] == name)
                .unwrap_or_else(|| panic!("no {name}"))
                .clone()
        };
        // Copper keeps its own color under any mask.
        assert_eq!(find(&overlays, "Copper top")["color"], "#b87333");
        let mut yellow_board = read("one-yellow-silkscreen-resistor");
        yellow_board.graphics = line.graphics.clone();
        let (overlays, _) = crate::overlay::overlays(
            &yellow_board,
            &[],
            1.6,
            BOARD_PART,
            crate::overlay::Copper::Outer,
        );
        assert_eq!(find(&overlays, "Silkscreen top")["color"], "#ffff00");
        // Silkscreen colors stay at the file's other values on the blue board's side.
        blue_board.graphics = line.graphics;
        let (overlays, _) = crate::overlay::overlays(
            &blue_board,
            &[],
            1.6,
            BOARD_PART,
            crate::overlay::Copper::Outer,
        );
        assert_eq!(find(&overlays, "Silkscreen top")["color"], "#fafafa");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_finish_process_colors_the_bare_pads() {
        // README.txt, seventeenth batch: ENIG on the one board, HASL on the other. The top side
        // of one-resistor holds its two SMD pads; the bottom has none to draw.
        let enig = package_of("one-enig-resistor");
        let hasl = package_of("one-hasl-resistor");
        let gold = overlay_named(&enig.manifest, "enig", "Finish top");
        assert_eq!(gold["color"], "#d6bd78");
        assert_eq!(gold["roughness"], 0.45);
        assert_eq!(gold["metallic"], 0.0);
        let silver = overlay_named(&hasl.manifest, "hasl", "Finish top");
        assert_eq!(silver["color"], "#c9ccd1");
        assert_eq!(silver["roughness"], 0.4);
        assert_eq!(silver["metallic"], 0.0);
        let notes = hasl.manifest["notes"].as_array().unwrap();
        assert!(notes.iter().all(|n| {
            !n["message"]
                .as_str()
                .unwrap_or_default()
                .contains("surface finish")
        }));
    }

    fn finish(process: &str) -> Option<board_model::SurfaceFinish> {
        Some(board_model::SurfaceFinish {
            process: process.into(),
            material: String::new(),
            color: None,
            thickness: None,
        })
    }

    #[test]
    fn an_unknown_finish_is_noted_per_side_and_an_empty_one_is_not() {
        let mut board = Board::default();
        board.appearance.top_finish = finish("Hard Gold");
        board.appearance.bottom_finish = finish("  ");
        let notes = finish_notes(&board);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(notes[0]["severity"], "Info");
        assert_eq!(
            notes[0]["message"],
            "the top surface finish process \"Hard Gold\" is not one we know, so the top pads \
             and the plating are drawn gold"
        );
        // An unknown bottom finish does not touch the plating, which takes the top finish.
        board.appearance.top_finish = finish("ENIG");
        board.appearance.bottom_finish = finish(" Flash Gold ");
        let notes = finish_notes(&board);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(
            notes[0]["message"],
            "the bottom surface finish process \"Flash Gold\" is not one we know, so the bottom \
             pads are drawn gold"
        );
        board.appearance.bottom_finish = finish("HASL");
        assert!(finish_notes(&board).is_empty());
    }

    #[test]
    fn a_fully_transparent_body_keeps_its_opacity_and_is_noted() {
        let mut list = [
            part("R1", 10.0, 10.0, 0.0, Side::Top),
            part("R2", 20.0, 10.0, 0.0, Side::Top),
        ];
        for (p, opacity) in list.iter_mut().zip([0.0, 0.5]) {
            if let Some(m) = p.models.first_mut() {
                m.color = Some(board_model::Color {
                    r: 1,
                    g: 2,
                    b: 3,
                    opacity: Some(opacity),
                });
            }
        }
        let placed = components(&list, &[], 1.6);
        assert_eq!(placed.parts[0]["opacity"], 0.0);
        assert_eq!(placed.parts[1]["opacity"], 0.5);
        let messages: Vec<&str> = placed
            .notes
            .iter()
            .filter_map(|n| n["message"].as_str())
            .collect();
        assert_eq!(
            messages,
            ["R1's 3D body is fully transparent, as the board file says"]
        );
        assert_eq!(placed.notes[0]["severity"], "Info");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_bottom_only_finish_colors_only_the_bottom_pads() {
        // one-bottom-resistor has its pads on the bottom; give that side HASL and the top nothing.
        let path = format!(
            "{}/../altium-pcbdoc/tests/boards/one-bottom-resistor.PcbDoc",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(path).unwrap();
        let mut board = crate::detect(&bytes, Some("PcbDoc"))
            .unwrap()
            .read(&bytes)
            .unwrap()
            .board;
        board.appearance.top_finish = None;
        board.appearance.bottom_finish = finish("HASL");
        let (overlays, _) =
            crate::overlay::overlays(&board, &[], 1.6, BOARD_PART, crate::overlay::Copper::Outer);
        let pads = overlays
            .iter()
            .find(|o| o["name"] == "Finish bottom")
            .unwrap();
        assert_eq!(pads["color"], "#c9ccd1");
        assert_eq!(pads["roughness"], 0.4);
        assert!(overlays.iter().all(|o| o["name"] != "Finish top"));
        // The same board with no finish keeps the gold default.
        board.appearance.bottom_finish = None;
        let (overlays, _) =
            crate::overlay::overlays(&board, &[], 1.6, BOARD_PART, crate::overlay::Copper::Outer);
        let pads = overlays
            .iter()
            .find(|o| o["name"] == "Finish bottom")
            .unwrap();
        assert_eq!(pads["color"], "#d6bd78");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_colored_extruded_body_gives_its_part_color_and_opacity() {
        // README.txt: R1's body is 32, 128, 224 at opacity 0.5.
        let package = package_of("one-colored-body-resistor");
        let r1 = part_named(&package.manifest, "R1");
        assert_eq!(r1["color"], "#2080e0");
        assert_eq!(r1["opacity"], 0.5);
        assert_eq!(r1["metallic"], 0.0);
        assert_eq!(r1["roughness"], 0.6);
        // An embedded STEP model keeps its own colors.
        let step = package_of("one-step-resistor");
        assert!(part_named(&step.manifest, "R1").get("color").is_none());
        assert!(part_named(&step.manifest, "R1").get("opacity").is_none());
    }

    /// The radius of each cylinder in a STEP text, in mm.
    #[cfg(feature = "altium")]
    fn cylinder_radii(step: &str) -> Vec<f64> {
        step.lines()
            .filter(|l| l.contains("CYLINDRICAL_SURFACE("))
            .map(|l| {
                let tail = l.trim_end_matches(");").rsplit(',').next().unwrap();
                tail.parse().unwrap()
            })
            .collect()
    }

    /// The z of every `CARTESIAN_POINT` in a STEP text.
    #[cfg(feature = "altium")]
    fn point_heights(step: &str) -> Vec<f64> {
        step.lines()
            .filter(|l| l.contains("CARTESIAN_POINT("))
            .filter_map(|l| {
                let inner = l.split_once("'',(")?.1.split_once(')')?.0;
                inner.rsplit(',').next()?.parse().ok()
            })
            .collect()
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_via_gets_one_plating_tube_with_the_drills_radius() {
        // one-via: a through via at (25, 15), hole 0.5 mm, in a board 1.6 mm thick. Drill radius
        // 0.25 mm; the plating is 0.025 mm thick, so the inside radius is 0.225 mm.
        let package = package_of("one-via");
        let m = &package.manifest;
        // The file says the via is open: the overlays draw its ring with the drill open, pi * (0.5^2
        // - 0.25^2) = 0.58905 mm2 with one hole, and the board keeps its drill: a 0.25 mm cylinder
        // in board.step.
        let top = overlay_named(m, "one-via", "Copper top");
        assert_eq!(top["areas"][0]["holes"].as_array().unwrap().len(), 1);
        assert!((overlay_area(top) - 0.589).abs() < 0.01);
        let (_, board_step) = package
            .files
            .iter()
            .find(|(name, _)| name == BOARD_FILE)
            .unwrap();
        let radii = cylinder_radii(&String::from_utf8(board_step.clone()).unwrap());
        assert!(radii.iter().any(|r| (r - 0.25).abs() < 1e-3), "{radii:?}");
        let part = part_named(m, "Plating");
        assert_eq!(part["model"], "plating");
        assert_eq!(part["color"], "#d6bd78");
        assert_eq!(part["transform"], json!(IDENTITY));
        assert!(m["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == "plating" && x["file"] == "plating.step"));
        let (_, bytes) = package
            .files
            .iter()
            .find(|(name, _)| name == "plating.step")
            .unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
        let mut radii = cylinder_radii(&text);
        radii.sort_by(f64::total_cmp);
        // Two half cylinders on each of the two circles (to the 0.001 mm of the README).
        let want = [0.225, 0.225, 0.25, 0.25];
        assert!(
            radii.iter().zip(want).all(|(r, w)| (r - w).abs() < 1e-3),
            "{radii:?}"
        );
        // From z 0 up to the board's thickness.
        let zs = point_heights(&text);
        let top = zs.iter().copied().fold(f64::MIN, f64::max);
        let bottom = zs.iter().copied().fold(f64::MAX, f64::min);
        assert!(
            bottom.abs() < 1e-9 && (top - 1.6).abs() < 1e-3,
            "{bottom} {top}"
        );
        let assumed = m["notes"].as_array().unwrap().iter().any(|n| {
            n["severity"] == "Info" && n["message"].as_str().unwrap().contains("0.025 mm thick")
        });
        assert!(assumed, "{}", m["notes"]);
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_plated_pad_is_plated_and_an_unplated_hole_is_not() {
        // one-plated-pad: a 1.0 mm plated hole: radii 0.5 and 0.475.
        let package = package_of("one-plated-pad");
        let (_, bytes) = package
            .files
            .iter()
            .find(|(name, _)| name == "plating.step")
            .unwrap();
        let mut radii = cylinder_radii(&String::from_utf8(bytes.clone()).unwrap());
        radii.sort_by(f64::total_cmp);
        let want = [0.475, 0.475, 0.5, 0.5];
        assert!(
            radii.iter().zip(want).all(|(r, w)| (r - w).abs() < 1e-3),
            "{radii:?}"
        );
        // outline-with-hole: an unplated hole, and one-resistor: no hole at all.
        for board in ["outline-with-hole", "one-resistor"] {
            let package = package_of(board);
            let m = &package.manifest;
            assert!(m["parts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["name"] != "Plating"));
            assert!(m["models"]
                .as_array()
                .unwrap()
                .iter()
                .all(|x| x["id"] != "plating"));
            assert!(package.files.iter().all(|(name, _)| name != "plating.step"));
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn a_through_hole_header_gets_its_step_model_and_four_plated_holes() {
        // one-step-header: J1 at (25, 15) holds header-1x4.step (x -1.27 to 1.27, y -5.08 to
        // 5.08, z -3 to 8.5: the pins reach through the 1.6 mm board and 1.4 mm below it), and
        // its four pads have plated 1.0 mm holes.
        let package = package_of("one-step-header");
        let m = &package.manifest;
        let j1 = part_named(m, "J1");
        assert!(j1.get("color").is_none());
        let (_, step) = package
            .files
            .iter()
            .find(|(name, _)| {
                m["models"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|x| x["id"] == j1["model"] && x["file"] == name.as_str())
            })
            .unwrap();
        let step = String::from_utf8(step.clone()).unwrap();
        assert_eq!(step.matches("MANIFOLD_SOLID_BREP(").count(), 5);
        let (lo, hi) = placed_box(&j1["transform"], [-1.27, -5.08, -3.0], [1.27, 5.08, 8.5]);
        assert!(
            near(lo, [23.73, 9.92, -1.4]) && near(hi, [26.27, 20.08, 10.1]),
            "{lo:?} {hi:?}"
        );
        let (_, plating) = package
            .files
            .iter()
            .find(|(name, _)| name == PLATING_FILE)
            .unwrap();
        let radii = cylinder_radii(&String::from_utf8(plating.clone()).unwrap());
        // Each tube is written as two halves, outside and inside, as on one-plated-pad.
        assert_eq!(radii.len(), 16, "{radii:?}");
        assert!(
            radii
                .iter()
                .all(|r| (r - 0.5).abs() < 1e-3 || (r - 0.475).abs() < 1e-3),
            "{radii:?}"
        );
    }

    #[cfg(feature = "altium")]
    #[test]
    fn inner_copper_layers_are_drawn_only_when_asked_for() {
        // four-layer: a track on Layer 1 from (10, 10) to (20, 10) and one on Layer 2 from
        // (10, 20) to (20, 20), both 0.25 wide, and a via at (30, 15), 0.6 across with a 0.3 hole.
        let path = format!(
            "{}/../altium-pcbdoc/tests/boards/four-layer.PcbDoc",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(&path).unwrap();
        let read = |copper| build(Path::new(&path), &bytes, &[], &[], copper).unwrap();
        let messages = |m: &Value| -> Vec<String> {
            m["notes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n["message"].as_str().unwrap().to_string())
                .collect()
        };
        let inner_overlays = |m: &Value| -> Vec<Value> {
            m["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["side"] == "inner")
                .cloned()
                .collect()
        };
        // By default the inner layers are left out, as before, with the note.
        let outer = read(crate::overlay::Copper::Outer);
        assert!(inner_overlays(&outer.manifest).is_empty());
        assert!(messages(&outer.manifest)
            .iter()
            .any(|m| m.contains("on inner layers are left out")));
        // Asked for, each inner layer is an overlay at its place in the stack.
        let all = read(crate::overlay::Copper::All);
        let m = &all.manifest;
        assert!(!messages(m)
            .iter()
            .any(|m| m.contains("on inner layers are left out")));
        let inner = inner_overlays(m);
        let names: Vec<&str> = inner.iter().map(|o| o["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Copper Layer 1", "Copper Layer 2"]);
        let t = 1.6 + 2.0 * 0.035 + 2.0 * 2.8 * 0.0254;
        let mil = 2.8 * 0.0254;
        for (o, depth, track_y) in [
            (&inner[0], 0.010 + 0.035 + mil, 10.0),
            (&inner[1], 0.010 + 0.035 + mil + 0.035 + 1.510, 20.0),
        ] {
            assert_eq!(o["kind"], "copper");
            assert_eq!(o["color"], crate::colors::COPPER_COLOR);
            let z = o["z"].as_f64().unwrap();
            assert!((z - (t - depth - 0.035)).abs() < 0.001, "{o}");
            assert!((o["thickness"].as_f64().unwrap() - 0.035).abs() < 0.001);
            // The track and the via's ring, the via's hole cut out of the ring.
            let areas = o["areas"].as_array().unwrap();
            assert_eq!(areas.len(), 2, "{o}");
            let ys = |a: &Value| -> (f64, f64) {
                let pts = a["outer"].as_array().unwrap();
                let y: Vec<f64> = pts.iter().map(|p| p[1].as_f64().unwrap()).collect();
                (
                    y.iter().copied().fold(f64::MAX, f64::min),
                    y.iter().copied().fold(f64::MIN, f64::max),
                )
            };
            assert!(areas.iter().any(|a| {
                let (lo, hi) = ys(a);
                (lo - (track_y - 0.125)).abs() < 0.001 && (hi - (track_y + 0.125)).abs() < 0.001
            }));
            assert!(areas
                .iter()
                .any(|a| a["holes"].as_array().is_some_and(|h| h.len() == 1)));
        }
        // The outer copper is the same either way.
        let others = |m: &Value| -> Vec<Value> {
            m["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["side"] != "inner")
                .cloned()
                .collect()
        };
        assert_eq!(others(&outer.manifest), others(m));
    }

    #[cfg(feature = "altium")]
    #[test]
    fn planes_are_drawn_with_their_clearances_and_reliefs_but_no_via_pads() {
        // four-layer-planes: Layer 1 (GND) is one region, Layer 2 is split at x = 25 into a VCC
        // half and a half without a net. Vias at (10, 10) GND, (10, 20) VCC and (35, 20) without
        // a net, and a GND pad at (40, 10).
        let path = format!(
            "{}/../altium-pcbdoc/tests/boards/four-layer-planes.PcbDoc",
            env!("CARGO_MANIFEST_DIR")
        );
        let bytes = std::fs::read(&path).unwrap();
        let read = |copper| build(Path::new(&path), &bytes, &[], &[], copper).unwrap();
        let inner = |m: &Value| -> Vec<Value> {
            m["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["side"] == "inner")
                .cloned()
                .collect()
        };
        assert!(inner(&read(crate::overlay::Copper::Outer).manifest).is_empty());
        let all = read(crate::overlay::Copper::All);
        let planes = inner(&all.manifest);
        let names: Vec<&str> = planes.iter().map(|o| o["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Copper Layer 1", "Copper Layer 2"]);
        let holes = |o: &Value| -> Vec<usize> {
            let mut h: Vec<usize> = o["areas"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a["holes"].as_array().unwrap().len())
                .collect();
            h.sort_unstable();
            h
        };
        // Layer 1 is one piece of copper: two reliefs of four pieces of air each, two clearances,
        // and the holes of the GND via and pad inside their reliefs. No via keeps a ring of its
        // own inside its clearance.
        assert_eq!(holes(&planes[0]), [12], "{}", planes[0]);
        // Layer 2: the VCC half has the VCC via's relief, its hole and the GND via's clearance;
        // the other half only the clearances of the via and the pad on it.
        assert_eq!(holes(&planes[1]), [2, 6], "{}", planes[1]);
    }

    #[test]
    fn no_component_takes_the_plating_part_name() {
        let placed = components(
            &[
                part("Plating", 1.0, 1.0, 0.0, Side::Top),
                part("Board", 2.0, 1.0, 0.0, Side::Top),
            ],
            &[],
            1.6,
        );
        let names: Vec<&str> = placed
            .parts
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["Plating (2)", "Board (2)"]);
    }

    #[test]
    fn components_are_grouped_by_side() {
        let placed = components(
            &[
                part("R1", 1.0, 1.0, 0.0, Side::Top),
                part("R2", 2.0, 1.0, 0.0, Side::Bottom),
            ],
            &[],
            1.6,
        );
        let groups: Vec<(&str, &str)> = placed
            .parts
            .iter()
            .map(|p| (p["name"].as_str().unwrap(), p["group"].as_str().unwrap()))
            .collect();
        assert_eq!(
            groups,
            vec![("R1", "Components top"), ("R2", "Components bottom")]
        );
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn filled_vias_are_solid_over_their_drilled_spans() {
        let bytes = include_bytes!("../../kicad-pcb/tests/boards/k10-via-fill.kicad_pcb");
        let package = build(
            Path::new("k10-via-fill.kicad_pcb"),
            bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
        )
        .unwrap();
        let bytes = &package
            .files
            .iter()
            .find(|(name, _)| name == "plating.step")
            .unwrap()
            .1;
        let text = std::str::from_utf8(bytes).unwrap();
        assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 5);
        let radii = cylinder_radii(text);
        // V1 and V4 stay hollow; V2, V3, and V5 have only the 0.15 mm outer wall.
        assert_eq!(
            radii.iter().filter(|r| (**r - 0.125).abs() < 0.001).count(),
            4
        );
        assert_eq!(
            radii.iter().filter(|r| (**r - 0.15).abs() < 0.001).count(),
            10
        );
        assert!(package
            .manifest
            .to_string()
            .contains("via caps and plugs are not modeled"));
    }

    fn cut(x: f64, radius: f64, plated: bool) -> board_step::CutHole {
        board_step::CutHole {
            at: Point { x, y: 1.0 },
            radius,
            plated,
            plated_count: usize::from(plated),
            span: None,
            also: 0,
            shape: None,
        }
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn castellated_fixture_has_four_partial_tubes_and_clipped_copper() {
        let bytes = include_bytes!("../../kicad-pcb/tests/boards/k10-castellated.kicad_pcb");
        let package = build(
            Path::new("castellated.kicad_pcb"),
            bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
        )
        .unwrap();
        assert!(package.manifest["nets"].is_array());
        let plating = &package
            .files
            .iter()
            .find(|(name, _)| name == "plating.step")
            .unwrap()
            .1;
        assert_eq!(
            std::str::from_utf8(plating)
                .unwrap()
                .matches("MANIFOLD_SOLID_BREP(")
                .count(),
            4
        );
        let notes = package.manifest["notes"].as_array().unwrap();
        assert!(
            !notes.iter().any(|n| n["severity"] == "Dropped"
                && (n["message"].as_str().unwrap().contains("drilled hole")
                    || n["message"].as_str().unwrap().contains("edge-hole plating"))),
            "{notes:?}"
        );
        let ring_area = |ring: &Value| {
            let points = ring.as_array().unwrap();
            points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(a, b)| {
                    a[0].as_f64().unwrap() * b[1].as_f64().unwrap()
                        - b[0].as_f64().unwrap() * a[1].as_f64().unwrap()
                })
                .sum::<f64>()
                / 2.0
        };
        // Integrate each annotated arc instead of treating its interior samples as lines.
        let exact_ring = |ring: &Value, arcs: &Value| {
            let points = ring.as_array().unwrap();
            let mut exact = ring_area(ring);
            let mut sampled_bound = 0.0;
            for arc in arcs.as_array().into_iter().flatten() {
                let from = arc["from"].as_u64().unwrap() as usize;
                let to = arc["to"].as_u64().unwrap() as usize;
                let center = [
                    arc["center"][0].as_f64().unwrap(),
                    arc["center"][1].as_f64().unwrap(),
                ];
                let radius = arc["radius"].as_f64().unwrap();
                let direction = if arc["ccw"].as_bool().unwrap() {
                    1.0
                } else {
                    -1.0
                };
                let relative = |i: usize| {
                    let p = &points[i];
                    let v = [
                        p[0].as_f64().unwrap() - center[0],
                        p[1].as_f64().unwrap() - center[1],
                    ];
                    assert!((v[0].hypot(v[1]) - radius).abs() < 2e-6);
                    v
                };
                let mut i = from;
                let mut sweep = 0.0;
                let mut chord_fan = 0.0;
                let mut max_angle = 0.0_f64;
                loop {
                    let j = (i + 1) % points.len();
                    let (a, b) = (relative(i), relative(j));
                    let cross = a[0] * b[1] - a[1] * b[0];
                    let angle = direction * cross.atan2(a[0] * b[0] + a[1] * b[1]);
                    assert!(angle > 0.0 && angle < std::f64::consts::PI);
                    let sagitta = radius * (1.0 - (angle / 2.0).cos());
                    assert!(sagitta <= 0.02, "interior chord exceeds README tolerance");
                    max_angle = max_angle.max(2.0 * (1.0 - sagitta / radius).acos());
                    sweep += angle;
                    chord_fan += cross / 2.0;
                    i = j;
                    if i == to {
                        break;
                    }
                    assert!(sweep < 2.0 * std::f64::consts::PI);
                }
                exact += direction * radius * radius * sweep / 2.0 - chord_fan;
                // For sagitta h, a chord subtends alpha = 2*acos(1-h/r).
                // Its missing circular segment has area r^2*(alpha-sin(alpha))/2.
                // Since 1-sin(alpha)/alpha increases on (0, pi), the largest
                // sagitta on this arc bounds the sum by r^2*sweep/2 times
                // (1-sin(alpha_max)/alpha_max). Sum absolute errors: convex
                // and concave arc errors can cancel in the shoelace area.
                sampled_bound +=
                    radius * radius * sweep / 2.0 * (1.0 - max_angle.sin() / max_angle);
            }
            (exact, sampled_bound)
        };
        for side in ["top", "bottom"] {
            // README: four half annuli, 4*pi*(0.8^2 - (0.5-0.025)^2)/2.
            // KiCad's STEP keeps full pads outside the board: 1.3017924293 mm2
            // each. Only their on-board halves total 2.6035848586 mm2
            // (export rounding); this expectation checks our clipped policy.
            let overlays = package.manifest["overlays"].as_array().unwrap();
            let (mut sampled, mut exact, mut bound) = (0.0, 0.0, 0.0);
            let areas: Vec<_> = overlays
                .iter()
                .filter(|o| o["name"] == format!("Copper {side}"))
                .flat_map(|o| o["areas"].as_array().unwrap())
                .collect();
            assert_eq!(areas.len(), 4);
            for a in areas {
                for point in a["outer"].as_array().unwrap() {
                    assert!(point[1].as_f64().unwrap() <= -100.0 + 1e-6);
                }
                let holes = a["holes"].as_array().unwrap();
                let (ring_exact, ring_bound) = exact_ring(&a["outer"], &a["outer_arcs"]);
                sampled += ring_area(&a["outer"]);
                exact += ring_exact;
                bound += ring_bound;
                for (i, hole) in holes.iter().enumerate() {
                    let (ring_exact, ring_bound) = exact_ring(hole, &a["holes_arcs"][i]);
                    sampled += ring_area(hole);
                    exact += ring_exact;
                    bound += ring_bound;
                }
            }
            assert!(
                (exact - 0.82875 * std::f64::consts::PI).abs() < 0.001,
                "{side}: exact {exact}"
            );
            // 1e-8 mm2 covers the serialized 1 nm coordinate grid and summation.
            assert!(
                (sampled - exact).abs() <= bound + 1e-8,
                "{side}: sampled {sampled}, exact {exact}, bound {bound}"
            );
        }
    }

    /// A board solid that was cut with exactly these holes, 1.6 mm thick.
    fn solid_with(holes: Vec<board_step::CutHole>) -> board_step::BoardStep {
        board_step::BoardStep {
            text: String::new(),
            notes: Vec::new(),
            stats: board_step::Stats::default(),
            thickness: 1.6,
            holes,
            merged: Vec::new(),
            edge_holes: Vec::new(),
        }
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn board_info_and_dropped_notes_reach_the_manifest() {
        let bytes = br#"(kicad_pcb (version 20241229) (generator "pcbnew")
          (general (thickness 1.6))
          (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
          (footprint "test" (layer "F.Cu") (at 0 0)
            (pad "1" thru_hole circle (at 10 5) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask"))
            (pad "2" thru_hole circle (at 10.8 5) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask"))
            (pad "3" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask")))
          (gr_rect (start 0 0) (end 20 10) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts")))"#;
        let package = build(
            Path::new("notes.kicad_pcb"),
            bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
        )
        .unwrap();
        assert_eq!(package.manifest["connectivity"]["complete"], true);
        assert_eq!(package.manifest["connectivity"]["nets"], json!([]));
        assert_eq!(package.manifest["connectivity"]["isolated"], json!([]));
        assert_eq!(package.manifest["connectivity"]["shorts"], json!([]));
        let notes = package.manifest["notes"].as_array().unwrap();
        assert!(notes.iter().any(|n| {
            n["severity"] == "Info"
                && n["message"]
                    .as_str()
                    .unwrap()
                    .contains("2 overlapping drilled hole(s)")
        }));
        assert!(notes.iter().any(|n| n["severity"] == "Dropped"
            && n["message"].as_str().unwrap().contains("edge-hole plating")));
    }

    #[test]
    fn overlapping_plated_holes_have_one_tube() {
        use board_model::{Board, CopperItem, Outline};
        let via = |x: f64| CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x, y: 5.0 },
            diameter: 1.8,
            drill: 1.0,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: None,
        };
        // Two 1.000 holes 0.8 apart overlap: one opening, one tube round the union, and nothing
        // said about a hole left unplated.
        let board = Board {
            thickness: Some(1.6),
            outline: Outline {
                outer: rect(0.0, 0.0, 20.0, 10.0),
                cutouts: Vec::new(),
            },
            copper: vec![via(9.6), via(10.4)],
            ..Board::default()
        };
        let step = board_step::write(&board, "t").unwrap();
        assert!(step.holes.is_empty());
        assert_eq!(step.merged.len(), 1);
        let p = plating(&board, &step);
        let text = p.text.unwrap();
        assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 1);
        assert!(
            p.notes.iter().all(|n| n["severity"] == "Info"),
            "{:?}",
            p.notes
        );
    }

    #[test]
    fn small_merged_drills_and_other_holes_keep_their_plating() {
        let via = |x, drill| CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x, y: 5.0 },
            diameter: 1.8,
            drill,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: None,
        };
        let board = Board {
            thickness: Some(1.6),
            outline: board_model::Outline {
                outer: rect(0.0, 0.0, 20.0, 10.0),
                cutouts: Vec::new(),
            },
            copper: vec![via(5.0, 0.11), via(5.01, 0.11), via(10.0, 1.0)],
            ..Board::default()
        };
        let mut step = board_step::write(&board, "small").unwrap();
        assert_eq!((step.merged.len(), step.holes.len()), (1, 1));
        let p = plating(&board, &step);
        assert_eq!(p.text.unwrap().matches("MANIFOLD_SOLID_BREP(").count(), 2);
        assert!(p.notes.iter().all(|n| n["severity"] == "Info"));

        // A union whose outline cannot be lined leaves both usable tubes intact.
        step.merged.push(board_step::MergedHole {
            outline: None,
            islands: vec![],
            plated_count: 2,
            circles: vec![
                (Point { x: 15.0, y: 5.0 }, 0.5),
                (
                    Point {
                        x: 15.99999,
                        y: 5.0,
                    },
                    0.5,
                ),
            ],
            plated: true,
            span: None,
            also: 0,
        });
        let p = plating(&board, &step);
        assert_eq!(p.text.unwrap().matches("MANIFOLD_SOLID_BREP(").count(), 2);
        assert!(p.notes.iter().any(|n| {
            n["severity"] == "Dropped"
                && n["message"]
                    .as_str()
                    .unwrap()
                    .starts_with("2 plated drilled")
        }));
    }

    #[test]
    fn holes_too_small_to_line_are_a_note() {
        use board_model::{Board, CopperItem};
        let via = |drill| CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x: 1.0, y: 1.0 },
            diameter: 1.0,
            drill,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: None,
        };
        // A 0.05 mm drill has radius 0.025: nothing left inside the plating.
        let small = Board {
            copper: vec![via(0.1)],
            ..Board::default()
        };
        let p = plating(&small, &solid_with(vec![cut(1.0, 0.025, true)]));
        assert!(p.text.is_none());
        assert_eq!(p.notes.len(), 1);
        assert_eq!(p.notes[0]["severity"], "Dropped");
        // A usable one beside it still gets its tube.
        let both = Board {
            copper: vec![via(0.05), via(0.3)],
            ..Board::default()
        };
        let p = plating(
            &both,
            &solid_with(vec![cut(1.0, 0.025, true), cut(3.0, 0.15, true)]),
        );
        assert!(p.text.is_some());
        assert!(p.notes.iter().any(|n| n["severity"] == "Dropped"));
    }

    #[test]
    fn unlined_contained_drills_are_all_counted() {
        let mut small = cut(1.0, 0.025, true);
        small.also = 2;
        // The outer drill and both contained drills are plated.
        small.plated_count = 3;
        let p = plating(&Board::default(), &solid_with(vec![small]));
        assert!(p.text.is_none());
        assert!(p.notes[0]["message"]
            .as_str()
            .unwrap()
            .starts_with("3 plated drilled"));
    }

    #[test]
    fn a_plated_hole_that_was_not_cut_gets_no_tube() {
        use board_model::{Board, CopperItem, Outline};
        let via = |x: f64, y: f64| CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x, y },
            diameter: 1.0,
            drill: 0.5,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: None,
        };
        // A 20 x 10 board with a 4 x 4 cutout from (8, 3). Via 1 is clear; via 2 touches the
        // board edge (its center is 0.1 from x = 0, less than its 0.25 radius); via 3 is inside
        // the cutout. We cut and plate the first two; the third stays reported.
        let board = Board {
            thickness: Some(1.6),
            outline: Outline {
                outer: rect(0.0, 0.0, 20.0, 10.0),
                cutouts: vec![rect(8.0, 3.0, 12.0, 7.0)],
            },
            copper: vec![via(5.0, 5.0), via(0.1, 5.0), via(10.0, 5.0)],
            ..Board::default()
        };
        let step = board_step::write(&board, "t").unwrap();
        assert_eq!(step.holes.len(), 1);
        let p = plating(&board, &step);
        let text = p.text.unwrap();
        assert_eq!(text.matches("MANIFOLD_SOLID_BREP(").count(), 2);
        let said = p.notes.iter().any(|n| {
            n["severity"] == "Dropped"
                && n["message"]
                    == "1 plated drilled hole(s) were not cut into the board, so have no plating"
        });
        assert!(said, "{:?}", p.notes);
        // An edge-only plated board still gets its partial tube.
        let edge = Board {
            copper: vec![via(0.1, 5.0)],
            ..board
        };
        let step = board_step::write(&edge, "t").unwrap();
        let p = plating(&edge, &step);
        assert_eq!(p.text.unwrap().matches("MANIFOLD_SOLID_BREP(").count(), 1);
        assert!(p.notes.iter().all(|n| n["severity"] != "Dropped"));
    }

    /// The bounding box of an overlay's outer rings: (min x, min y, max x, max y).
    #[cfg(feature = "altium")]
    fn overlay_bounds(o: &Value) -> (f64, f64, f64, f64) {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for a in o["areas"].as_array().unwrap() {
            for q in a["outer"].as_array().unwrap() {
                let (x, y) = (q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
        (x0, y0, x1, y1)
    }

    #[cfg(feature = "altium")]
    #[test]
    fn texts_are_drawn_on_their_silkscreen_where_the_board_puts_them() {
        // README.txt, third batch: stroke texts 2.000 high with a 0.200 pen. Capitals stand on
        // the baseline at the position, so with the pen's 0.1 radius they reach from y - 0.1 up
        // to y + 2.1.
        // Within 1e-3, plus the 0.005 by which thinning (overlay/thin.rs) may pull an outline in.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-3 + 0.005;
        let silk = |board: &str, name: &str| {
            let package = package_of(board);
            let m = &package.manifest;
            let o = m["overlays"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["name"] == name)
                .unwrap_or_else(|| panic!("{board}: no {name}"))
                .clone();
            let degraded = m["notes"].as_array().unwrap().iter().any(|n| {
                n["severity"] == "Degraded"
                    && n["message"]
                        .as_str()
                        .unwrap()
                        .starts_with("1 text(s) are drawn in the Hershey")
            });
            assert!(degraded, "{board}: {}", m["notes"]);
            overlay_bounds(&o)
        };
        // The Default stroke font keeps Altium's grid, so a text starts its ink at the position
        // and its width follows Altium's bounding rectangle (README.txt: one-text x 9.800 to
        // 17.531, one-rotated-text y 14.800 to 20.532, one-bottom-text x 34.468 to 40.200).
        // Altium's rectangle reaches a pen width beyond the strokes, our overlay half a pen.
        let wide = |a: f64, b: f64| (a - b).abs() < 0.4;
        // "TEST" at (10, 10): runs right from x 10.
        let (x0, y0, x1, y1) = silk("one-text", "Silkscreen top");
        assert!(near(y0, 9.9) && near(y1, 12.1), "{y0} {y1}");
        assert!(wide(x0, 10.0) && wide(x1, 17.531), "{x0} {x1}");
        // "ROT" at (25, 15), turned 90 degrees: runs up from y 15, capitals left of x 25.
        let (x0, y0, x1, y1) = silk("one-rotated-text", "Silkscreen top");
        assert!(near(x0, 22.9) && near(x1, 25.1), "{x0} {x1}");
        assert!(near(y0, 14.9) && wide(y1, 20.532), "{y0} {y1}");
        // "BOT" at (40, 10), mirrored on the bottom: runs left from x 40.
        let (x0, y0, x1, y1) = silk("one-bottom-text", "Silkscreen bottom");
        assert!(near(y0, 9.9) && near(y1, 12.1), "{y0} {y1}");
        assert!(near(x1, 40.1) && wide(x0, 34.468), "{x0} {x1}");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_test_boards_copper_and_silkscreen_have_their_readme_areas() {
        let area_of = |board: &str, overlay: &str| {
            let package = package_of(board);
            let list = package.manifest["overlays"].as_array().unwrap().clone();
            let o = list
                .iter()
                .find(|o| o["name"] == overlay)
                .unwrap_or_else(|| {
                    panic!("{board}: no {overlay} in {list:?}");
                });
            overlay_area(o)
        };
        // one-track: 10 long, 0.5 wide, round ends.
        let track = 5.0 + std::f64::consts::PI * 0.0625;
        assert!((area_of("one-track", "Copper top") - track).abs() < 0.01);
        assert!((area_of("one-bottom-track", "Copper bottom") - track).abs() < 0.01);
        // one-resistor: two SMD pads 0.8 x 1.0 on Top Layer.
        assert!((area_of("one-resistor", "Finish top") - 1.6).abs() < 1e-3);
        // one-plated-pad: round 2, hole 1, on both faces.
        let ring = std::f64::consts::PI * 0.75;
        assert!((area_of("one-plated-pad", "Finish bottom") - ring).abs() < 0.02);
        // one-overlay-line: (10, 10) to (20, 10), 0.2 wide.
        let line = 2.0 + std::f64::consts::PI * 0.01;
        assert!((area_of("one-overlay-line", "Silkscreen top") - line).abs() < 0.01);
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_one_resistor_board_gives_r1_as_a_part() {
        let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/one-resistor.PcbDoc");
        let package = build_with_bodies(
            Path::new("one-resistor.PcbDoc"),
            bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
            Bodies::File,
        )
        .unwrap();
        let m = &package.manifest;
        let names: Vec<&str> = m["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Board", "R1"]);
        let r1 = &m["parts"][1];
        assert!(close(apply(&r1["transform"], [0.0; 3]), [25.0, 15.0, 1.6]));
        let files: Vec<&str> = package.files.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(files, ["board.step", "model-1.step"]);
        assert_eq!(
            m["models"][1],
            json!({ "id": "model-1", "file": "model-1.step" })
        );
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_flipped_off_center_body_lands_where_altium_drew_it() {
        // one-bottom-extruded-resistor's README: the outline on the board is (23.8, 14.6),
        // (23.8, 15), (25.4, 15.4), (25.4, 14.6), projecting from the bottom. In R1's own frame
        // that body is (1.6, -0.4), (1.6, 0), (0, 0.4), (0, -0.4) (the same as on the top-side
        // one-offset-extruded-resistor), 0.45 high.
        let bytes =
            include_bytes!("../../altium-pcbdoc/tests/boards/one-bottom-extruded-resistor.PcbDoc");
        let package = build(
            Path::new("one-bottom-extruded-resistor.PcbDoc"),
            bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
        )
        .unwrap();
        let t = &package.manifest["parts"][1]["transform"];
        let on_board = [
            ([1.6, -0.4, 0.0], [23.8, 14.6, 0.0]),
            ([1.6, 0.0, 0.0], [23.8, 15.0, 0.0]),
            ([0.0, 0.4, 0.0], [25.4, 15.4, 0.0]),
            ([0.0, -0.4, 0.45], [25.4, 14.6, -0.45]),
        ];
        for (model, board) in on_board {
            assert!(
                close(apply(t, model), board),
                "{model:?} -> {:?}",
                apply(t, model)
            );
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_one_bottom_resistor_board_hangs_r1_below_the_board() {
        let bytes = include_bytes!("../../altium-pcbdoc/tests/boards/one-bottom-resistor.PcbDoc");
        let package = build(
            Path::new("one-bottom-resistor.PcbDoc"),
            bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
        )
        .unwrap();
        let r1 = &package.manifest["parts"][1];
        assert_eq!(r1["name"], "R1");
        // The README: the box spans x 24.2 to 25.8, y 14.6 to 15.4, 0.45 below the bottom face.
        let t = &r1["transform"];
        let corners = [[-0.8, -0.4, 0.0], [0.8, 0.4, 0.45]].map(|p| apply(t, p));
        let (lo, hi) = (corners[0], corners[1]);
        let span = |k: usize| (lo[k].min(hi[k]), lo[k].max(hi[k]));
        assert!(close(
            [span(0).0, span(1).0, span(2).0],
            [24.2, 14.6, -0.45]
        ));
        assert!(close([span(0).1, span(1).1, span(2).1], [25.8, 15.4, 0.0]));
    }

    /// True when `(x, y)` is inside an overlay area's outer ring and in none of its holes.
    #[cfg(feature = "altium")]
    fn covered(overlay: &Value, x: f64, y: f64) -> bool {
        let inside = |ring: &Value| {
            let pts = ring_points(ring);
            let mut odd = false;
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1) {
                    odd = !odd;
                }
            }
            odd
        };
        overlay["areas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| inside(&a["outer"]) && !a["holes"].as_array().unwrap().iter().any(inside))
    }

    #[cfg(feature = "altium")]
    fn ring_points(ring: &Value) -> Vec<(f64, f64)> {
        ring.as_array()
            .unwrap()
            .iter()
            .map(|q| (q[0].as_f64().unwrap(), q[1].as_f64().unwrap()))
            .collect()
    }

    /// The area of a ring (negative for a clockwise one).
    #[cfg(feature = "altium")]
    fn ring_area(ring: &Value) -> f64 {
        let pts = ring_points(ring);
        (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum::<f64>()
            / 2.0
    }

    #[cfg(feature = "altium")]
    #[test]
    fn the_small_boards_top_pour_has_its_clearances_cut_out() {
        let package = package_of("small-board");
        let copper = overlay_named(&package.manifest, "small-board", "Copper top");
        let areas = copper["areas"].as_array().unwrap();
        let holes: usize = areas
            .iter()
            .map(|a| a["holes"].as_array().unwrap().len())
            .sum();
        assert!(holes > 0, "the pour has no holes");
        // The SIG track (25.8, 15) to (30, 15), 0.25 wide, lies in a clearance gap of the GND
        // pour: its center is copper only because of the track, and the gap shows on both sides.
        assert!(covered(copper, 27.9, 15.0));
        assert!(!covered(copper, 27.9, 15.2));
        assert!(!covered(copper, 27.9, 14.8));
        // Open pour, well away from every net.
        assert!(covered(copper, 45.0, 10.0));
        // The net area is less than the pour's outline (46 x 26) alone.
        let net: f64 = areas
            .iter()
            .map(|a| {
                ring_area(&a["outer"])
                    + a["holes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(ring_area)
                        .sum::<f64>()
            })
            .sum();
        assert!(net < 46.0 * 26.0 - 10.0, "{net}");
    }

    #[test]
    fn a_file_that_is_not_a_board_is_an_error() {
        assert!(build(
            Path::new("notes.txt"),
            b"hello",
            &[],
            &[],
            crate::overlay::Copper::Outer
        )
        .is_err());
    }

    /// A rectangular SMD pad owned by a part, at a board position.
    fn smd_pad(owner: &str, x: f64, y: f64) -> CopperItem {
        CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 0,
            at: Point { x, y },
            shape: board_model::PadShape::Rectangle,
            size_x: 0.9,
            size_y: 1.0,
            rotation_deg: 0.0,
            hole: None,
            plated: false,
            owner: Some(owner.into()),
            tented: [None, None],
            mask_expansion: [None, None],
        }
    }

    /// A family's typical body does not replace a block of the file that is of another size.
    #[test]
    fn a_family_body_does_not_replace_the_files_own_body() {
        let own = part("SW1", 0.0, 0.0, 0.0, Side::Top);
        let mut own = own;
        own.footprint = "sw_tactile".into();
        let board = Board {
            components: vec![own.clone()],
            copper: vec![smd_pad("SW1", -4.0, 0.0), smd_pad("SW1", 4.0, 0.0)],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let placed = |p: &Placement| {
            components_with(
                std::slice::from_ref(p),
                &[],
                1.6,
                &[],
                Some((&recognizer, Bodies::Standard)),
            )
        };
        let kept = placed(&own);
        assert_eq!(kept.parts.len(), 1, "{:?}", kept.parts);
        assert_eq!(kept.parts[0]["model_source"], "board");
        // Without a body of its own the part gets the family's.
        let found = placed(&without_model(own));
        assert!(found.parts.iter().all(|p| p["model_source"] == "standard"));
        assert!(serde_json::Value::from(found.notes)
            .to_string()
            .contains("push button"),);
    }

    /// A family's body takes the place of one plain block that agrees with it, and of a block
    /// that cannot be built.
    #[test]
    fn a_family_body_takes_the_place_of_a_plain_block_that_agrees_with_it() {
        let block = |corners: [(f64, f64); 4]| {
            let mut d = part("D1", 0.0, 0.0, 0.0, Side::Top);
            d.footprint = "sma".into();
            let point = |(x, y): (f64, f64)| Point { x, y };
            let segments = (0..4).map(|i| Segment::Line {
                from: point(corners[i]),
                to: point(corners[(i + 1) % 4]),
            });
            d.models[0].source = ModelSource::Extruded {
                outline: Contour {
                    segments: segments.collect(),
                },
                standoff: 0.0,
                height: 2.4,
            };
            d
        };
        let placed = |d: &Placement| {
            let board = Board {
                components: vec![d.clone()],
                copper: vec![smd_pad("D1", -2.0, 0.0), smd_pad("D1", 2.0, 0.0)],
                ..Board::default()
            };
            components_with(
                std::slice::from_ref(d),
                &[],
                1.6,
                &[],
                Some((&Recognizer::new(&board), Bodies::Standard)),
            )
        };
        let said = |placed: &Placed| serde_json::Value::from(placed.notes.clone()).to_string();
        let body = |placed: &Placed| serde_json::Value::from(placed.parts.clone()).to_string();

        let plain = placed(&block([(-2.2, -1.3), (2.2, -1.3), (2.2, 1.3), (-2.2, 1.3)]));
        assert!(said(&plain).contains("replaced by a standard SMA diode body"));
        assert!(body(&plain).contains("the height is the block's"));

        let crossed = placed(&block([(-2.2, -1.3), (2.2, 1.3), (2.2, -1.3), (-2.2, 1.3)]));
        assert!(
            said(&crossed).contains("could not be built"),
            "{}",
            said(&crossed)
        );
        assert!(body(&crossed).contains("crosses itself"));
        assert!(crossed
            .parts
            .iter()
            .all(|p| p["model_source"] == "standard"));

        let small = placed(&block([(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]));
        assert_eq!(small.parts.len(), 1, "{:?}", small.parts);
        assert_eq!(small.parts[0]["model_source"], "board");
    }

    #[test]
    fn jst_names_generate_manifest_sources_on_both_sides_and_refuse_mismatches() {
        for (family, suffix, pitch) in [("XH", "XH-A", 2.5), ("PH", "PH-K", 2.0)] {
            for (prefix, entry) in [("B", "Vertical"), ("S", "Horizontal")] {
                for side in [Side::Top, Side::Bottom] {
                    let mut p = without_model(part("J1", 12.0, 9.0, 37.0, side));
                    p.footprint = format!(
                        "Connector_JST:JST_{family}_{prefix}6B-{suffix}_1x06_P{pitch:.2}mm_{entry}"
                    );
                    let (sin, cos) = p.rotation_deg.to_radians().sin_cos();
                    let copper = (0..6)
                        .map(|i| {
                            let x = f64::from(i) * pitch;
                            let mut pad = smd_pad("J1", p.at.x + x * cos, p.at.y + x * sin);
                            if let CopperItem::Pad { hole, plated, .. } = &mut pad {
                                *hole = Some(board_model::Hole::Round { diameter: 1.0 });
                                *plated = true;
                            }
                            pad
                        })
                        .collect();
                    let mut board = Board {
                        components: vec![p.clone()],
                        copper,
                        ..Board::default()
                    };
                    let r = Recognizer::new(&board).with_kicad(true);
                    let found = r.recognize(&p).unwrap();
                    assert!(found.package.starts_with(&format!("JST {family} 6-pin")));
                    let placed = components_with(
                        &board.components,
                        &[],
                        1.6,
                        &[],
                        Some((&r, Bodies::Standard)),
                    );
                    assert_eq!(placed.parts.len(), 2);
                    assert!(placed.parts.iter().all(|v| v["model_source"] == "standard"));
                    assert!(placed.parts[0]["notes"].to_string().contains("approximate"));
                    assert_eq!(
                        placed.parts[0]["group"],
                        if side == Side::Top {
                            GROUP_TOP
                        } else {
                            GROUP_BOTTOM
                        }
                    );
                    // Without the KiCad opt-in the name gives a plain header of its family at
                    // most, never the body of one exact part.
                    assert!(Recognizer::new(&board)
                        .recognize(&p)
                        .is_none_or(|found| !found.package.starts_with("JST")));
                    board.copper.pop();
                    let r = Recognizer::new(&board).with_kicad(true);
                    assert!(r.recognize(&p).is_none());
                    let placed = components_with(
                        &board.components,
                        &[],
                        1.6,
                        &[],
                        Some((&r, Bodies::Standard)),
                    );
                    assert!(placed.notes.iter().any(|v| v["message"]
                        .as_str()
                        .unwrap_or_default()
                        .contains("JST standard body refused")));
                }
            }
        }
    }

    fn without_model(mut p: Placement) -> Placement {
        p.models.clear();
        p
    }

    fn names(placed: &Placed) -> Vec<&str> {
        placed
            .parts
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn a_part_with_no_model_gets_the_standard_body_of_its_package() {
        // R1: no model, 0603 pads. R2: a plain extruded body, also 0603 pads. C1: no model, on
        // the bottom, turned 90 degrees (its pads at (10, 5 -/+ 0.8) seen from the top).
        // U1: no model and pads that are no package.
        let board = Board {
            components: vec![
                without_model(part("R1", 0.0, 0.0, 0.0, Side::Top)),
                part("R2", 5.0, 0.0, 0.0, Side::Top),
                without_model(part("C1", 10.0, 5.0, 90.0, Side::Bottom)),
                without_model(part("U1", 20.0, 0.0, 0.0, Side::Top)),
            ],
            copper: vec![
                smd_pad("R1", -0.8, 0.0),
                smd_pad("R1", 0.8, 0.0),
                smd_pad("R2", 4.2, 0.0),
                smd_pad("R2", 5.8, 0.0),
                smd_pad("C1", 10.0, 4.2),
                smd_pad("C1", 10.0, 5.8),
                smd_pad("U1", 20.0, 0.0),
                smd_pad("U1", 23.7, 1.1),
            ],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let all = |bodies| {
            components_with(
                &board.components,
                &[],
                1.6,
                &[],
                Some((&recognizer, bodies)),
            )
        };

        // `file`: R1 and C1 get a body; R2 keeps its extruded one; U1 is dropped as before.
        let placed = all(Bodies::File);
        assert_eq!(names(&placed), ["R1", "R1 leads", "R2", "C1", "C1 leads"]);
        let dropped: Vec<&Value> = placed
            .notes
            .iter()
            .filter(|n| n["severity"] == "Dropped")
            .collect();
        assert_eq!(dropped.len(), 1);
        assert!(dropped[0]["message"].as_str().unwrap().contains("U1"));
        let info: Vec<&str> = placed
            .notes
            .iter()
            .filter(|n| n["severity"] == "Info")
            .map(|n| n["message"].as_str().unwrap())
            .collect();
        assert_eq!(info.len(), 2, "{info:?}");
        assert!(info
            .iter()
            .any(|m| m.contains("0603 chip resistor") && m.contains("R1")));
        assert!(info
            .iter()
            .any(|m| m.contains("0603 chip capacitor") && m.contains("C1")));

        // The body is dark for R1 and tan for the capacitor; the leads are tin on both parts.
        let by_name = |n: &str| placed.parts.iter().find(|p| p["name"] == n).unwrap();
        assert_eq!(by_name("R1")["color"], "#1a1a1a");
        assert_eq!(by_name("C1")["color"], "#b08850");
        assert_eq!(by_name("R1 leads")["color"], "#c8c8cc");
        assert_eq!(by_name("R1")["group"], GROUP_TOP);
        assert_eq!(by_name("C1 leads")["group"], GROUP_BOTTOM);
        assert_eq!(by_name("R1")["transform"], by_name("R1 leads")["transform"]);
        assert_eq!(by_name("R1")["notes"][0]["severity"], "Info");
        // The bottom part's body sits where its pads are, on the board's bottom face.
        let spot = apply(&by_name("C1")["transform"], [0.0, 0.0, 0.0]);
        assert!(close(spot, [10.0, 5.0, 0.0]), "{spot:?}");

        // `standard` also replaces R2's extruded body, with the models R1's body uses.
        let placed = all(Bodies::Standard);
        // U1's pads are no package, so it gets a footprint box in `standard`.
        assert_eq!(
            names(&placed),
            ["R1", "R1 leads", "R2", "R2 leads", "C1", "C1 leads", "U1"]
        );
        let model =
            |n: &str| placed.parts.iter().find(|p| p["name"] == n).unwrap()["model"].clone();
        assert_eq!(model("R1"), model("R2"));
        assert_eq!(model("R1 leads"), model("R2 leads"));
        // R2's plain extruded body was replaced: said apart from the parts with no model.
        let said: Vec<&str> = placed
            .notes
            .iter()
            .filter(|n| n["severity"] == "Info")
            .map(|n| n["message"].as_str().unwrap())
            .collect();
        assert!(
            said.iter().any(|m| m.contains(
                "1 component(s) had a plain extruded body, replaced by a standard 0603 chip \
                 resistor body (--bodies standard): R2"
            )),
            "{said:?}"
        );
        let r2_note = placed.parts.iter().find(|p| p["name"] == "R2").unwrap()["notes"][0]
            ["message"]
            .as_str()
            .unwrap();
        assert!(
            r2_note.contains("replacing the board's plain extruded body"),
            "{r2_note}"
        );
        let r1_note = placed.parts.iter().find(|p| p["name"] == "R1").unwrap()["notes"][0]
            ["message"]
            .as_str()
            .unwrap();
        assert!(r1_note.contains("no usable 3D model"), "{r1_note}");
        assert_ne!(model("R1"), model("C1"), "a capacitor is thicker");
        assert_ne!(model("R1 leads"), model("C1 leads"));
        // A body and its leads for each of two heights, and U1's footprint box.
        assert_eq!(placed.models.len(), 5);
        for (_, file, bytes) in &placed.models {
            assert!(file.ends_with(".step"));
            assert!(bytes.starts_with(b"ISO-10303-21"));
        }
    }

    #[test]
    fn standard_qfn_keeps_its_dot_and_only_lifts_a_top_attached_dot() {
        // Original neutral-model fixture: QFN-24, 4 x 4 mm prism, 0.4 mm white dot.
        // Standard QFN geometry ends at z = 0.85. Exercise unchanged, lifted,
        // detached, and already-higher dots on rotated parts on both board sides.
        for side in [Side::Top, Side::Bottom] {
            for (old_top, base, expected, warning, dx) in [
                (0.9, 0.9, 0.9, false, 0.2),
                (0.6, 0.6, 0.85, false, 0.2),
                (0.6, 0.6005, 0.85, false, 0.2),
                (0.6, 0.65, 0.65, true, 0.2),
                (0.6, 1.1, 1.1, false, 0.2),
                (0.6, 0.6, 0.6, false, 10.0),
            ] {
                let mut p = part("U1", 12.0, 9.0, 90.0, side);
                p.footprint = "QFN-24".into();
                p.models[0].source = ModelSource::Extruded {
                    outline: rect(-2.0, -2.0, 2.0, 2.0),
                    standoff: 0.1,
                    height: old_top - 0.1,
                };
                p.models[0].offset[2] = 0.1;
                let mut dot = p.models[0].clone();
                dot.source = ModelSource::Extruded {
                    outline: Contour {
                        segments: vec![Segment::Arc {
                            center: Point { x: -1.4, y: 1.4 },
                            radius: 0.2,
                            start_deg: 0.0,
                            end_deg: 0.0,
                            clockwise: false,
                        }],
                    },
                    standoff: 0.0,
                    height: 0.05,
                };
                dot.offset = [dx, -0.1, base];
                dot.rotation_deg[2] = 30.0;
                dot.color = Some(board_model::Color {
                    r: 255,
                    g: 255,
                    b: 255,
                    opacity: Some(0.8),
                });
                p.models.push(dot);
                let frame = part_frame(&p, 1.6);
                let mut copper = Vec::new();
                for i in 0..6 {
                    let along = (f64::from(i) - 2.5) * 0.5;
                    for (x, y, w, h) in [
                        (-2.0, along, 0.6, 0.25),
                        (2.0, along, 0.6, 0.25),
                        (along, -2.0, 0.25, 0.6),
                        (along, 2.0, 0.25, 0.6),
                    ] {
                        let at = apply(&json!(frame), [x, y, 0.0]);
                        let mut pad = smd_pad("U1", at[0], at[1]);
                        if let CopperItem::Pad {
                            size_x,
                            size_y,
                            rotation_deg,
                            ..
                        } = &mut pad
                        {
                            *size_x = w;
                            *size_y = h;
                            *rotation_deg = 90.0;
                        }
                        copper.push(pad);
                    }
                }
                let board = Board {
                    components: vec![p],
                    copper,
                    ..Board::default()
                };
                let recognizer = Recognizer::new(&board);
                let run = |mode| {
                    components_with(&board.components, &[], 1.6, &[], Some((&recognizer, mode)))
                };
                let file = run(Bodies::File);
                let standard = run(Bodies::Standard);
                assert_eq!(names(&file), ["U1", "U1 body 2"]);
                assert_eq!(names(&standard), ["U1", "U1 leads", "U1 body 2"]);
                assert_eq!(standard.sources.get("standard"), Some(&1));
                assert_eq!(file.sources.get("board"), Some(&1));
                assert!(standard.missing_models.is_empty());
                let extra = standard.parts.last().unwrap();
                assert_eq!(extra["model_source"], "board");
                assert_eq!(extra["model_source"], file.parts[1]["model_source"]);
                assert_eq!(extra["color"], "#ffffff");
                assert_eq!(extra["opacity"], 0.8);
                assert_eq!(extra["group"], file.parts[1]["group"]);
                let spot = apply(&extra["transform"], [0.0, 0.0, 0.0]);
                let want = apply(&json!(frame), [dx, -0.1, expected]);
                assert!(close(spot, want), "{spot:?} != {want:?}");
                let geometry = |placed: &Placed, part: &Value| {
                    let id = part["model"].as_str().unwrap();
                    let (_, _, bytes) = placed
                        .models
                        .iter()
                        .find(|(model, _, _)| model == id)
                        .unwrap();
                    String::from_utf8(bytes.clone())
                        .unwrap()
                        .replace(id, "same-model")
                };
                assert_eq!(geometry(&standard, extra), geometry(&file, &file.parts[1]));
                assert_eq!(
                    standard.notes.iter().any(|n| n["severity"] == "Degraded"),
                    warning
                );
                if base == expected {
                    assert_eq!(extra["transform"], file.parts[1]["transform"]);
                }
            }
        }
    }

    #[test]
    fn an_extra_body_is_lifted_onto_the_top_of_a_part_of_the_files_height() {
        // Original neutral-model fixture: the QFN-24 above (standard top 0.85 mm) with a height
        // of 1.2 mm from its file: the dot on the old 0.6 mm top goes onto the 1.2 mm top.
        let mut p = part("U1", 12.0, 9.0, 90.0, Side::Top);
        p.footprint = "QFN-24".into();
        p.height = Some(1.2);
        p.models[0].source = ModelSource::Extruded {
            outline: rect(-2.0, -2.0, 2.0, 2.0),
            standoff: 0.1,
            height: 0.5,
        };
        p.models[0].offset[2] = 0.1;
        let mut dot = p.models[0].clone();
        dot.source = ModelSource::Extruded {
            outline: rect(-1.6, 1.2, -1.2, 1.6),
            standoff: 0.0,
            height: 0.05,
        };
        dot.offset = [0.0, 0.0, 0.6];
        p.models.push(dot);
        let frame = part_frame(&p, 1.6);
        let mut copper = Vec::new();
        for i in 0..6 {
            let along = (f64::from(i) - 2.5) * 0.5;
            for (x, y, w, h) in [
                (-2.0, along, 0.6, 0.25),
                (2.0, along, 0.6, 0.25),
                (along, -2.0, 0.25, 0.6),
                (along, 2.0, 0.25, 0.6),
            ] {
                let at = apply(&json!(frame), [x, y, 0.0]);
                let mut pad = smd_pad("U1", at[0], at[1]);
                if let CopperItem::Pad {
                    size_x,
                    size_y,
                    rotation_deg,
                    ..
                } = &mut pad
                {
                    *size_x = w;
                    *size_y = h;
                    *rotation_deg = 90.0;
                }
                copper.push(pad);
            }
        }
        let board = Board {
            components: vec![p],
            copper,
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let placed = components_with(
            &board.components,
            &[],
            1.6,
            &[],
            Some((&recognizer, Bodies::Standard)),
        );
        assert_eq!(names(&placed), ["U1", "U1 leads", "U1 body 2"]);
        let extra = placed.parts.last().unwrap();
        let spot = apply(&extra["transform"], [0.0, 0.0, 0.0]);
        let want = apply(&json!(frame), [0.0, 0.0, 1.2]);
        assert!(close(spot, want), "{spot:?} != {want:?}");
        let body = placed.parts.iter().find(|q| q["name"] == "U1").unwrap();
        assert!(body["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["message"]
                .as_str()
                .unwrap()
                .starts_with("height 1.200 mm")));
    }

    #[test]
    fn a_dot_beside_the_old_body_is_not_treated_as_top_attached() {
        let mut p = part("R1", 0.0, 0.0, 0.0, Side::Top);
        let board = Board {
            components: vec![p.clone()],
            copper: vec![smd_pad("R1", -0.8, 0.0), smd_pad("R1", 0.8, 0.0)],
            ..Board::default()
        };
        let found = Recognizer::new(&board).recognize(&p).unwrap();
        p.models[0].source = ModelSource::Extruded {
            outline: rect(4.0, 4.0, 5.0, 5.0),
            standoff: 0.0,
            height: 0.1,
        };
        let mut extra = p.models[0].clone();
        extra.source = ModelSource::Extruded {
            outline: rect(-0.1, -0.1, 0.1, 0.1),
            standoff: 0.1,
            height: 0.15,
        };
        let mut notes = Vec::new();
        assert_eq!(
            retained_body(&extra, &p.models[0], &found, "extra", &mut notes),
            extra
        );
        assert_eq!(notes[0]["severity"], "Degraded");
    }

    #[test]
    fn tilted_extras_are_kept_without_guessing_top_attachment() {
        let p = part("R1", 0.0, 0.0, 0.0, Side::Top);
        let board = Board {
            components: vec![p.clone()],
            copper: vec![smd_pad("R1", -0.8, 0.0), smd_pad("R1", 0.8, 0.0)],
            ..Board::default()
        };
        let found = Recognizer::new(&board).recognize(&p).unwrap();
        let mut extra = p.models[0].clone();
        extra.rotation_deg[0] = 45.0;
        let mut notes = Vec::new();
        assert_eq!(
            retained_body(&extra, &p.models[0], &found, "extra", &mut notes),
            extra
        );
        assert_eq!(notes[0]["severity"], "Degraded");
    }

    #[test]
    fn a_standard_body_never_replaces_a_step_model_or_takes_a_shared_designator() {
        // A part with an embedded model keeps it in either mode; two parts named R1 cannot be
        // told apart by their pads, so neither gets a body.
        let mut embedded = part("R1", 0.0, 0.0, 0.0, Side::Top);
        embedded.models = vec![ModelRef {
            scale: [1.0; 3],
            opacity: None,
            name: "m".into(),
            source: ModelSource::Embedded { id: "m".into() },
            offset: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
        }];
        let board = Board {
            components: vec![
                embedded,
                without_model(part("R3", 5.0, 0.0, 0.0, Side::Top)),
                without_model(part("R3", 9.0, 0.0, 0.0, Side::Top)),
            ],
            copper: vec![
                smd_pad("R1", -0.8, 0.0),
                smd_pad("R1", 0.8, 0.0),
                smd_pad("R3", 4.2, 0.0),
                smd_pad("R3", 5.8, 0.0),
            ],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let step = EmbeddedModel {
            id: "m".into(),
            name: "m.step".into(),
            step: b"ISO-10303-21;\n".to_vec(),
        };
        let placed = components_with(
            &board.components,
            &[step],
            1.6,
            &[],
            Some((&recognizer, Bodies::Standard)),
        );
        assert_eq!(names(&placed), ["R1"]);
        assert_eq!(placed.models.len(), 1);
        assert!(placed.notes.iter().any(|n| n["severity"] == "Dropped"));
    }

    fn ball(cx: f64, cy: f64, z: f64, radius: f64) -> ModelRef {
        ModelRef {
            scale: [1.0; 3],
            opacity: None,
            name: String::new(),
            source: ModelSource::Sphere {
                center: Point { x: cx, y: cy },
                z,
                radius,
            },
            offset: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
        }
    }

    fn color(r: u8, opacity: f64) -> board_model::Color {
        board_model::Color {
            r,
            g: 0,
            b: 0,
            opacity: Some(opacity),
        }
    }

    fn dropped(placed: &Placed) -> Vec<&str> {
        placed
            .notes
            .iter()
            .filter(|n| n["severity"] == "Dropped")
            .map(|n| n["message"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn every_body_of_a_part_is_its_own_part_with_its_own_color() {
        // R1 at (25, 15) on the top face (z 1.6), three bodies: the extruded one (red, opaque),
        // the same outline moved up by 0.5 (blue, half see-through), and a sphere.
        let mut r1 = part("R1", 25.0, 15.0, 0.0, Side::Top);
        let mut first = r1.models[0].clone();
        first.color = Some(color(255, 1.0));
        let mut second = first.clone();
        second.offset = [0.0, 0.0, 0.5];
        second.color = Some(color(0, 0.5));
        r1.models = vec![first, second, ball(0.5, -0.25, 0.75, 0.3)];
        let placed = components(&[r1], &[], 1.6);
        assert_eq!(names(&placed), ["R1", "R1 body 2", "R1 body 3"]);
        for p in &placed.parts {
            assert_eq!(p["group"], GROUP_TOP);
        }
        assert_eq!(placed.parts[0]["color"], "#ff0000");
        assert_eq!(placed.parts[0]["opacity"], 1.0);
        assert_eq!(placed.parts[1]["color"], "#000000");
        assert_eq!(placed.parts[1]["opacity"], 0.5);
        // Equal outlines share one model file; the sphere is a second one.
        assert_eq!(placed.parts[0]["model"], placed.parts[1]["model"]);
        assert_ne!(placed.parts[0]["model"], placed.parts[2]["model"]);
        assert_eq!(placed.models.len(), 2);
        // The second body is the first, 0.5 higher: (25, 15, 1.6 + 0.5) for its origin.
        assert!(close(
            apply(&placed.parts[1]["transform"], [0.0, 0.0, 0.0]),
            [25.0, 15.0, 2.1]
        ));
        // The sphere's center is in the part's frame: x 25 + 0.5, y 15 - 0.25, z 1.6 + 0.75.
        assert!(close(
            apply(&placed.parts[2]["transform"], [0.0, 0.0, 0.0]),
            [25.5, 14.75, 2.35]
        ));
        assert!(placed.notes.is_empty(), "{:?}", placed.notes);
    }

    #[test]
    fn unknown_body_opacity_defaults_for_siblings_and_free_bodies() {
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        let mut unknown = color(128, 1.0);
        unknown.opacity = None;
        r1.models[0].color = Some(unknown);
        let mut sphere = ball(0.0, 0.0, 1.0, 0.5);
        sphere.color = Some(unknown);
        r1.models.push(sphere.clone());
        let placed = components_with(&[r1], &[], 1.6, &[sphere], None);
        assert_eq!(names(&placed), ["R1", "R1 body 2", "Free body 1"]);
        for body in &placed.parts {
            assert_eq!(body["color"], "#800000");
            assert_eq!(body["opacity"], 1.0);
        }
        assert!(placed.notes.is_empty(), "{:?}", placed.notes);
    }

    #[test]
    fn a_spheres_center_turns_about_the_part_origin_before_its_offset() {
        let mut r1 = part("R1", 10.0, 20.0, 90.0, Side::Top);
        let mut sphere = ball(1.0, 2.0, 3.0, 0.5);
        sphere.rotation_deg = [90.0, 0.0, 90.0];
        sphere.offset = [4.0, 5.0, 6.0];
        r1.models = vec![sphere];
        let placed = components(&[r1], &[], 1.6);
        assert_eq!(names(&placed), ["R1"]);
        // We turn (1, 2, 3) about X by 90 degrees to (1, -3, 2), then about Z
        // to (3, 1, 2). The offset makes (7, 6, 8). The part's 90-degree Z turn
        // makes (-6, 7, 8); its board position (10, 20, 1.6) makes (4, 27, 9.6).
        assert!(close(
            apply(&placed.parts[0]["transform"], [0.0, 0.0, 0.0]),
            [4.0, 27.0, 9.6]
        ));
        assert!(placed.notes.is_empty());
    }

    #[test]
    fn an_overflowing_body_placement_is_failed_without_a_null_transform() {
        let mut r1 = part("R1", f64::MAX, 0.0, 0.0, Side::Top);
        let mut huge = ball(0.0, 0.0, 0.0, 1.0);
        huge.offset = [f64::MAX, 0.0, 0.0];
        r1.models = vec![huge, ball(0.0, 0.0, 0.0, 1.0)];
        let placed = components(&[r1], &[], 1.6);
        // We add two finite MAX offsets for the main body, which overflows.
        // Its sibling still has a finite placement and remains in the package.
        assert_eq!(names(&placed), ["R1 body 2"]);
        assert!(placed.parts[0]["transform"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|row| row.as_array().unwrap())
            .all(|number| number.as_f64().is_some_and(f64::is_finite)));
        let notes = dropped(&placed);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("R1: the body's placement is not finite"));
    }

    #[test]
    fn a_spheres_file_holds_a_ball_of_its_radius_and_equal_ones_share_it() {
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        r1.models = vec![
            ball(0.0, 0.0, 0.3, 0.3),
            ball(1.0, 0.0, 0.3, 0.3),
            ball(2.0, 0.0, 0.3, 0.5),
        ];
        let placed = components(&[r1], &[], 1.6);
        assert_eq!(placed.parts.len(), 3);
        assert_eq!(placed.models.len(), 2, "radius 0.3 once, radius 0.5 once");
        let text = |i: usize| String::from_utf8(placed.models[i].2.clone()).unwrap();
        assert!(text(0).contains("SPHERICAL_SURFACE('',#") && text(0).contains(",0.3);"));
        assert!(text(1).contains(",0.5);"));
        assert_eq!(placed.parts[0]["model"], placed.parts[1]["model"]);
        assert_ne!(placed.parts[0]["model"], placed.parts[2]["model"]);
    }

    #[test]
    fn a_bottom_side_part_carries_its_extra_bodies_with_it() {
        // On the bottom face (z 0) the part's frame is flipped: a body 0.5 up in the part's
        // frame is 0.5 below the board.
        let mut r1 = part("R1", 5.0, 5.0, 0.0, Side::Bottom);
        let mut second = r1.models[0].clone();
        second.offset = [0.0, 0.0, 0.5];
        r1.models.push(second);
        let placed = components(&[r1], &[], 1.6);
        assert_eq!(names(&placed), ["R1", "R1 body 2"]);
        assert_eq!(placed.parts[1]["group"], GROUP_BOTTOM);
        assert!(close(
            apply(&placed.parts[1]["transform"], [0.0, 0.0, 0.0]),
            [5.0, 5.0, -0.5]
        ));
    }

    #[test]
    fn body_names_stay_unique() {
        // A part really named "R1 body 2" is taken first; R1's second body gets "(2)".
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        r1.models.push(r1.models[0].clone());
        let mut clash = part("R1 body 2", 5.0, 0.0, 0.0, Side::Top);
        clash.models.clear();
        let placed = components(&[clash, r1], &[], 1.6);
        // The clash part has no model, but its name is reserved before R1's bodies are named.
        assert_eq!(names(&placed), ["R1", "R1 body 2 (2)"]);
    }

    #[test]
    fn free_bodies_are_parts_of_their_own_in_their_own_group() {
        // Board coordinates, z up from the top face (1.6): a sphere at (5, 6) 1.0 above the top
        // face, and a raised box.
        let mut raised = part("X", 0.0, 0.0, 0.0, Side::Top).models.remove(0);
        raised.offset = [10.0, 20.0, 0.25];
        raised.rotation_deg = [0.0, 0.0, 90.0];
        let free = [ball(5.0, 6.0, 1.0, 0.4), raised];
        let placed = components_with(&[], &[], 1.6, &free, None);
        assert_eq!(names(&placed), ["Free body 1", "Free body 2"]);
        for p in &placed.parts {
            assert_eq!(p["group"], GROUP_FREE);
        }
        assert!(close(
            apply(&placed.parts[0]["transform"], [0.0, 0.0, 0.0]),
            [5.0, 6.0, 2.6]
        ));
        // The box's corner (0.8, 0.4, 0.45), turned a quarter about Z, is at (-0.4, 0.8), then
        // moved by (10, 20, 0.25) and up by the top face.
        assert!(close(
            apply(&placed.parts[1]["transform"], [0.8, 0.4, 0.45]),
            [9.6, 20.8, 2.3]
        ));
    }

    #[test]
    fn a_designator_called_free_body_does_not_clash() {
        let mut p = part("Free body 1", 0.0, 0.0, 0.0, Side::Top);
        p.models.truncate(1);
        let placed = components_with(&[p], &[], 1.6, &[ball(0.0, 0.0, 0.0, 1.0)], None);
        assert_eq!(names(&placed), ["Free body 1", "Free body 1 (2)"]);
    }

    #[test]
    fn spheres_that_are_not_balls_are_dropped_with_a_note() {
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        r1.models = vec![
            ball(0.0, 0.0, 0.0, f64::NAN),
            ball(0.0, 0.0, 0.0, -1.0),
            ball(0.0, 0.0, 0.0, 0.0),
            ball(f64::NAN, 0.0, 0.0, 1.0),
            ball(0.0, 0.0, f64::INFINITY, 1.0),
            ball(0.0, 0.0, 0.0, 1e12),
        ];
        let placed = components_with(&[r1], &[], 1.6, &[ball(0.0, 0.0, 0.0, -2.0)], None);
        assert!(placed.parts.is_empty());
        assert!(placed.models.is_empty());
        let notes = dropped(&placed);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].starts_with("7 component(s) have a 3D model that could not be used"));
        assert!(notes[0].contains("R1 body 6") && notes[0].contains("Free body 1"));
    }

    #[test]
    fn a_huge_number_of_bodies_is_bounded_and_noted() {
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        r1.models = vec![ball(0.0, 0.0, 0.0, 1.0); MAX_BODIES_PER_PART + 44];
        let free = vec![ball(0.0, 0.0, 0.0, 1.0); MAX_FREE_BODIES + 3];
        let placed = components_with(&[r1], &[], 1.6, &free, None);
        let free_parts = placed
            .parts
            .iter()
            .filter(|p| p["group"] == GROUP_FREE)
            .count();
        assert_eq!(free_parts, MAX_FREE_BODIES);
        assert_eq!(placed.parts.len(), MAX_BODIES_PER_PART + MAX_FREE_BODIES);
        // One shared file for all of them.
        assert_eq!(placed.models.len(), 1);
        let notes = dropped(&placed);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes.iter().any(|m| m.contains("R1 (300)")));
        assert!(notes.iter().any(|m| m.starts_with("3 free 3D bod")));
    }

    #[test]
    fn the_total_body_limit_counts_later_parts_and_free_bodies() {
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        r1.models = vec![ball(0.0, 0.0, 0.0, 1.0); 3];
        let mut r2 = part("R2", 0.0, 0.0, 0.0, Side::Top);
        r2.models = vec![ball(0.0, 0.0, 0.0, 1.0); 2];
        let free = vec![ball(0.0, 0.0, 0.0, 1.0); 2];
        let placed = components_with_limit(&[r1, r2], &[], 1.6, &free, None, 2);
        assert_eq!(names(&placed), ["R1", "R1 body 2"]);
        let notes = dropped(&placed);
        // Of seven bodies, two fit: R1 loses one, R2 two, and the free bodies two.
        assert_eq!(
            notes
                .iter()
                .filter(|m| m.contains("bodies left out:"))
                .count(),
            1
        );
        assert!(notes.contains(&"5 bodies left out: the package holds at most 2 bodies"));
        // We still account for R2 when even its main body cannot fit.
        assert!(notes
            .iter()
            .any(|m| m.contains("R2 (main body left out by the package body limit)")));
    }

    #[test]
    fn standard_bodies_only_come_to_a_part_with_no_usable_model() {
        // Two parts with 0603 pads: R1 has a sphere (a usable model), R2 has none. Even with
        // `--bodies standard`, only R2 gets the standard body and leads.
        let mut r1 = part("R1", 0.0, 0.0, 0.0, Side::Top);
        r1.models = vec![ball(0.0, 0.0, 0.5, 0.5)];
        let board = Board {
            components: vec![r1, without_model(part("R2", 5.0, 0.0, 0.0, Side::Top))],
            copper: vec![
                smd_pad("R1", -0.8, 0.0),
                smd_pad("R1", 0.8, 0.0),
                smd_pad("R2", 4.2, 0.0),
                smd_pad("R2", 5.8, 0.0),
            ],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let placed = components_with(
            &board.components,
            &[],
            1.6,
            &[],
            Some((&recognizer, Bodies::Standard)),
        );
        assert_eq!(names(&placed), ["R1", "R2", "R2 leads"]);
    }

    #[test]
    fn body_opacity_fallback_is_noted_and_zero_alone_is_transparent() {
        for opacity in [
            None,
            Some(0.0),
            Some(0.5),
            Some(1.0),
            Some(-0.1),
            Some(1.1),
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ] {
            let mut model = ball(0.0, 0.0, 0.0, 1.0);
            model.color = Some(board_model::Color {
                r: 10,
                g: 20,
                b: 30,
                opacity,
            });
            let mut notes = Vec::new();
            let part = body_part(
                &model,
                "U1",
                "model-1",
                &translation(0.0, 0.0, 0.0),
                GROUP_FREE,
                &mut notes,
            )
            .unwrap_or_else(|_| panic!("a finite body placement must succeed"));
            let invalid = opacity.is_some_and(|o| !o.is_finite() || !(0.0..=1.0).contains(&o));
            if invalid {
                assert_eq!(part["opacity"], 1.0);
                assert_eq!(
                    notes,
                    vec![json!({
                        "severity": "Info",
                        "message": format!("U1's 3D body opacity {} is not between 0 and 1, so it is drawn opaque", opacity.unwrap()),
                    })]
                );
            } else if opacity == Some(0.0) {
                assert_eq!(part["opacity"], 0.0);
                assert_eq!(
                    notes,
                    vec![json!({
                        "severity": "Info",
                        "message": "U1's 3D body is fully transparent, as the board file says",
                    })]
                );
            } else {
                assert_eq!(part["opacity"], opacity.unwrap_or(1.0));
                assert!(notes.is_empty(), "{notes:?}");
            }
        }
    }
}

#[cfg(all(test, feature = "kicad"))]
#[allow(clippy::unwrap_used)]
mod via_ring_tests {
    use super::*;

    /// Our own snippet (CC0-1.0): one via with a wider ring on the back than on the front.
    const SOURCE: &[u8] = br#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no)
            (layer "Edge.Cuts"))
        (via (at 10 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")
            (padstack (mode front_inner_back) (layer "B.Cu" (size 3)))))"#;

    #[test]
    fn a_package_says_that_a_via_has_one_size_in_the_solid() {
        let outcome = kicad_pcb::read_for_step(SOURCE, &kicad_pcb::Variables::default()).unwrap();
        let package = build_outcome(
            outcome,
            &kicad_pcb::KiCad,
            "via",
            crate::overlay::Copper::Outer,
            Bodies::default(),
            Accept { laminate: true },
        )
        .unwrap();
        let said = package.manifest["notes"].as_array().is_some_and(|notes| {
            notes.iter().any(|n| {
                n["message"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("1 via(s) with ring sizes of their own"))
            })
        });
        assert!(said, "{}", package.manifest["notes"]);
    }
}

#[cfg(all(test, feature = "altium"))]
mod outcome_tests {
    use super::*;
    use board_model::InputFormat;

    #[test]
    fn resolved_outcome_build_matches_file_build() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/outline-with-hole.PcbDoc");
        let bytes = std::fs::read(&path).unwrap();
        let expected = build_accepting(
            &path,
            &bytes,
            &[],
            &[],
            crate::overlay::Copper::Outer,
            Bodies::default(),
            Accept { laminate: true },
        )
        .unwrap();
        let outcome = altium_pcbdoc::Altium.read(&bytes).unwrap();
        let name = expected.manifest["name"].as_str().unwrap();
        let actual = build_outcome(
            outcome,
            &altium_pcbdoc::Altium,
            name,
            crate::overlay::Copper::Outer,
            Bodies::default(),
            Accept { laminate: true },
        )
        .unwrap();
        assert_eq!(actual, expected);
    }
}

#[cfg(all(test, feature = "altium"))]
#[allow(clippy::unwrap_used)]
mod base_manifest_regression {
    use super::*;

    #[test]
    fn fitted_board_without_variants_matches_the_main_pipeline() {
        // We retain main's pre-variant pipeline (d9fb6552) as the reference here.
        // The existing one-resistor fixture has R1 fitted and no assembly variants.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/one-resistor.PcbDoc");
        let bytes = std::fs::read(&path).unwrap();
        let format = altium_pcbdoc::Altium;
        let mut outcome = read_board(&format, &path, &bytes, &[], None).unwrap();
        assert!(outcome.board.variants.is_empty());
        assert!(!outcome.board.components.is_empty());
        assert!(outcome.board.components.iter().all(|p| p.fitted));
        let notes = altium_pcbdoc::special_strings::resolve_texts(&mut outcome.board, &[]);
        outcome.notes.extend(notes);
        let notes =
            crate::linked::resolve(&mut outcome, &format, &crate::linked::folders(&path, &[]));
        outcome.notes.extend(notes);
        let name = if outcome.board.name.trim().is_empty() {
            path.file_stem().unwrap().to_str().unwrap().to_string()
        } else {
            outcome.board.name.clone()
        };
        let mut main = build_outcome(
            outcome,
            &format,
            &name,
            crate::overlay::Copper::default(),
            Bodies::default(),
            Accept::default(),
        )
        .unwrap()
        .manifest;
        // The rendering and manifest writer are unchanged apart from this new key.
        main.as_object_mut().unwrap().remove("variants");
        let mut current = build_selected(&path, &bytes, &[], &[], &Selection::default())
            .unwrap()
            .manifest;
        assert_eq!(current["variants"], json!([]));
        current.as_object_mut().unwrap().remove("variants");
        assert_eq!(current, main);
    }
}

#[cfg(all(test, feature = "altium", feature = "kicad"))]
mod model_resolution_tests {
    use super::*;

    /// `--bodies none` on boards with embedded STEP models and plain extruded bodies
    /// (all-features), a linked model that is found (linked-model), a free body (arc-region),
    /// and a missing linked model and parts with no model at all (k10-all-features): only the
    /// board and its plating are parts, board.step is the default one, and no model was used,
    /// missed or noted as missing.
    #[cfg(feature = "kicad")]
    #[test]
    fn footprint_boxes_use_fixture_extents_and_standard_mode_only() {
        use board_model::InputFormat;
        let bytes = include_bytes!("../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb");
        let board = kicad_pcb::KiCad.read(bytes).unwrap().board;
        let recognizer = Recognizer::new(&board);
        let j = board
            .components
            .iter()
            .find(|p| p.designator == "J1")
            .unwrap();
        let solid = recognizer.footprint_box(j).unwrap();
        let step = board_step::solids(&[solid], "box", "box").unwrap();
        let (lo, hi) = crate::standard::tests::extent(&step.text);
        for (actual, expected) in lo.into_iter().zip([-0.8, -0.8, 0.0]) {
            assert!((actual - expected).abs() < 0.001);
        }
        for (actual, expected) in hi.into_iter().zip([0.8, 0.8, 3.0]) {
            assert!((actual - expected).abs() < 0.001);
        }
        for (file, designator) in [
            (
                include_bytes!("../../kicad-pcb/tests/boards/one-resistor.kicad_pcb").as_slice(),
                "R1",
            ),
            (
                include_bytes!("../../kicad-pcb/tests/boards/one-bottom-resistor.kicad_pcb")
                    .as_slice(),
                "R1",
            ),
        ] {
            let board = kicad_pcb::KiCad.read(file).unwrap().board;
            let r = Recognizer::new(&board);
            let p = board
                .components
                .iter()
                .find(|p| p.designator == designator)
                .unwrap();
            let solid = r.footprint_box(p).unwrap();
            let step = board_step::solids(&[solid], "box", "box").unwrap();
            let (lo, hi) = crate::standard::tests::extent(&step.text);
            for (actual, expected) in lo.into_iter().zip([-1.25, -0.475, 0.0]) {
                assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
            }
            for (actual, expected) in hi.into_iter().zip([1.25, 0.475, 1.0]) {
                assert!((actual - expected).abs() < 0.001);
            }
            // Recognized packages keep their detailed standard bodies.
            let standard = components_with(
                &board.components,
                &[],
                1.6,
                &[],
                Some((&r, Bodies::Standard)),
            );
            assert!(!standard
                .parts
                .iter()
                .any(|p| p["notes"].to_string().contains("footprint box")));
            // A neutral-model variation keeps the measured pads and placement, but
            // uses an unknown package with no linked model.
            let mut unknown = board.clone();
            for p in &mut unknown.components {
                p.footprint = "SOD-123".into();
                p.designator = "X1".into();
                p.models.clear();
            }
            for item in &mut unknown.copper {
                match item {
                    CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                        *owner = Some("X1".into())
                    }
                    _ => {}
                }
            }
            let r = Recognizer::new(&unknown);
            let placed = components_with(
                &unknown.components,
                &[],
                1.6,
                &[],
                Some((&r, Bodies::Standard)),
            );
            assert_eq!(placed.parts.len(), 1);
            assert_eq!(placed.parts[0]["name"], "X1");
            assert!(placed.parts[0]["notes"]
                .to_string()
                .contains("footprint box of assumed height 1.000 mm"));
            let from_file =
                components_with(&unknown.components, &[], 1.6, &[], Some((&r, Bodies::File)));
            assert!(from_file.parts.is_empty());
            let text = std::str::from_utf8(&placed.models[0].2).unwrap();
            let (lo, hi) = crate::standard::tests::extent(text);
            for (actual, expected) in lo.into_iter().zip([-1.25, -0.475, 0.0]) {
                assert!((actual - expected).abs() < 0.001);
            }
            for (actual, expected) in hi.into_iter().zip([1.25, 0.475, 1.0]) {
                assert!((actual - expected).abs() < 0.001);
            }
            assert_eq!(
                placed.parts[0]["transform"],
                json!(part_frame(&unknown.components[0], 1.6))
            );
        }
        // Courtyards take precedence over larger silkscreen outlines.
        let mut outlined = board.clone();
        let silk = outlined
            .layers
            .iter()
            .position(|l| l.kind == board_model::LayerKind::Silkscreen)
            .unwrap();
        let mut courtyard = outlined.layers[silk].clone();
        courtyard.purpose = Some(board_model::LayerPurpose::Courtyard);
        let courtyard_index = outlined.layers.len();
        outlined.layers.push(courtyard);
        for (layer, half) in [(silk, 10.0), (courtyard_index, 2.0)] {
            outlined.graphics.push(board_model::Graphic::Line {
                layer,
                owner: Some("J1".into()),
                width: 0.1,
                from: board_model::Point {
                    x: j.at.x - half,
                    y: j.at.y - half,
                },
                to: board_model::Point {
                    x: j.at.x + half,
                    y: j.at.y + half,
                },
            });
        }
        let r = Recognizer::new(&outlined);
        let solid = r.footprint_box(j).unwrap();
        let step = board_step::solids(&[solid], "box", "box").unwrap();
        let (lo, hi) = crate::standard::tests::extent(&step.text);
        let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001);
        assert!(close(lo, [-2.0, -2.0, 0.0]));
        assert!(close(hi, [2.0, 2.0, 3.0]));

        for mode in [Bodies::Standard, Bodies::File] {
            let placed = components_with(
                std::slice::from_ref(j),
                &[],
                1.6,
                &[],
                Some((&recognizer, mode)),
            );
            // J1 has a single pad and a name that tells nothing: it gets no body, and we say so.
            assert!(placed.parts.is_empty(), "{:?}", placed.parts);
            assert_eq!(placed.without_model.len(), 1);
            assert_eq!(placed.without_model[0]["body"], "none");
            let notes = serde_json::Value::from(placed.notes.clone()).to_string();
            assert_eq!(
                notes.contains("has one pad or none"),
                mode == Bodies::Standard,
                "{notes}"
            );
        }
    }

    #[test]
    fn bodies_none_places_no_body_and_reports_no_missing_model(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for board in [
            "altium-pcbdoc/tests/boards/all-features.PcbDoc",
            "altium-pcbdoc/tests/boards/linked-model/one-linked-step-resistor.PcbDoc",
            "altium-pcbdoc/tests/boards/arc-region.PcbDoc",
            "kicad-pcb/tests/boards/k10-all-features.kicad_pcb",
        ] {
            let path = fixtures.join(board);
            let bytes = std::fs::read(&path)?;
            let build = |bodies| {
                build_selected(
                    &path,
                    &bytes,
                    &[],
                    &[],
                    &Selection {
                        bodies,
                        ..Selection::default()
                    },
                )
            };
            let default = build(Bodies::default())?;
            let none = build(Bodies::None)?;
            let names = |p: &Package| -> Vec<String> {
                p.manifest["parts"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| p["name"].as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let fixed = |name: &String| name == BOARD_PART || name == PLATING_PART;
            // The default package has bodies; under `none` only the board and its plating stay.
            assert!(names(&default).iter().any(|n| !fixed(n)), "{board}");
            assert!(
                names(&none).iter().all(fixed),
                "{board}: {:?}",
                names(&none)
            );
            assert!(names(&none).iter().any(|n| n == BOARD_PART));
            let files =
                |p: &Package| -> Vec<String> { p.files.iter().map(|(f, _)| f.clone()).collect() };
            assert!(
                files(&none)
                    .iter()
                    .all(|f| f == BOARD_FILE || f == PLATING_FILE),
                "{board}: {:?}",
                files(&none)
            );
            let step = |p: &Package| {
                p.files
                    .iter()
                    .find(|(f, _)| f == BOARD_FILE)
                    .map(|(_, b)| b.clone())
            };
            assert_eq!(
                step(&none),
                step(&default),
                "{board}: board.step is the board only"
            );
            let m = &none.manifest;
            let sources = m["model_sources"].as_object().ok_or("no model_sources")?;
            assert!(sources.values().all(|n| n == 0), "{board}: {sources:?}");
            assert_eq!(m["missing_models"], json!([]), "{board}");
            let notes: Vec<&str> = m["notes"]
                .as_array()
                .ok_or("no notes")?
                .iter()
                .filter_map(|n| n["message"].as_str())
                .collect();
            for word in [
                "not found",
                "no usable 3D model",
                "not in the package",
                "standard",
            ] {
                assert!(
                    !notes.iter().any(|n| n.contains(word)),
                    "{board}: {word}: {notes:?}"
                );
            }
            assert!(
                notes
                    .iter()
                    .any(|n| n.starts_with("--bodies none: no 3D bodies for ")),
                "{board}: {notes:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn windows_11_kicad_10_0_4_installer_resolves_jst_and_older_variable_names(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let bytes = std::fs::read_to_string(
            fixtures.join("kicad-pcb/tests/boards/one-resistor.kicad_pcb"),
        )?
        .replace(
            "(generator_version \"9.0\")",
            "(generator_version \"10.0\")",
        );
        // We use our CC0 box as the model bytes; only the observed library path is under test.
        let model =
            std::fs::read(fixtures.join("altium-pcbdoc/tests/boards/linked-model/box-1608.step"))?;
        let root =
            std::env::temp_dir().join(format!("de-windows-11-kicad-10-0-4-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let programs = root.join("ProgramFiles");
        let appdata = root.join("APPDATA");
        let stock = programs
            .join("KiCad")
            .join("10.0")
            .join("share")
            .join("kicad")
            .join("3dmodels");
        let shapes = stock.join("Connector_JST.3dshapes");
        let stem = "JST_XH_B4B-XH-A_1x04_P2.50mm_Vertical";
        std::fs::create_dir_all(&shapes)?;
        std::fs::write(shapes.join(format!("{stem}.step")), &model)?;
        std::fs::write(
            shapes.join(format!("{stem}.wrl")),
            b"mesh must never be used",
        )?;
        let config = appdata.join("kicad");
        std::fs::create_dir_all(config.join("10.0"))?;
        std::fs::write(
            config.join("10.0").join("kicad_common.json"),
            br#"{"environment":{"vars":{}}}"#,
        )?;
        let system = crate::linked::SystemPaths {
            env: [
                (
                    "ProgramFiles".into(),
                    programs.to_string_lossy().into_owned(),
                ),
                ("APPDATA".into(), appdata.to_string_lossy().into_owned()),
            ]
            .into_iter()
            .collect(),
            config_roots: vec![config],
            stock_roots: vec![("10.0".into(), stock)],
        };
        for variable in [
            "KICAD7_3DMODEL_DIR",
            "KICAD8_3DMODEL_DIR",
            "KICAD9_3DMODEL_DIR",
            "KICAD10_3DMODEL_DIR",
            "KISYS3DMOD",
        ] {
            let link = format!("${{{variable}}}/Connector_JST.3dshapes/{stem}.wrl");
            let bytes = bytes.replace("\"box-1608.step\"", &format!("\"{link}\""));
            let package = build_selected(
                &root.join("board.kicad_pcb"),
                bytes.as_bytes(),
                &[],
                &[],
                &Selection {
                    system_paths: Some(&system),
                    ..Selection::default()
                },
            )?;
            let manifest = &package.manifest;
            assert_eq!(manifest["kicad_install_found"], true);
            assert!(manifest.get("kicad_version_used").is_none());
            assert_eq!(manifest["model_sources"]["file"], 1);
            let part = manifest["parts"]
                .as_array()
                .ok_or("parts")?
                .iter()
                .find(|p| p["name"] == "R1")
                .ok_or("R1")?;
            assert_eq!(part["model_source"], "file");
            let file = manifest["models"]
                .as_array()
                .ok_or("models")?
                .iter()
                .find(|m| m["id"] == part["model"])
                .and_then(|m| m["file"].as_str())
                .ok_or("model file")?;
            assert!(package
                .files
                .iter()
                .any(|(name, bytes)| name == file && bytes == &model));
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn a_copied_board_reports_installed_project_and_missing_models(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let bytes = std::fs::read_to_string(
            fixtures.join("kicad-pcb/tests/boards/one-resistor.kicad_pcb"),
        )?;
        let model =
            std::fs::read(fixtures.join("altium-pcbdoc/tests/boards/linked-model/box-1608.step"))?;
        let root = std::env::temp_dir().join(format!("de-source-manifest-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root)?;
        let board = root.join("copy.kicad_pcb");
        let mut system = crate::linked::SystemPaths::default();
        for version in ["9.0", "10.0"] {
            let stock = root.join(version).join("3dmodels");
            std::fs::create_dir_all(stock.join("Test.3dshapes"))?;
            std::fs::write(stock.join("Test.3dshapes").join("box-1608.step"), &model)?;
            let config = root.join(".config").join("kicad");
            std::fs::create_dir_all(config.join(version))?;
            std::fs::write(
                config.join(version).join("kicad_common.json"),
                serde_json::to_vec(&json!({"environment": {"vars": {"MYLIB": stock}}}))?,
            )?;
            if system.config_roots.is_empty() {
                system.config_roots.push(config);
            }
            system.stock_roots.push((version.into(), stock));
        }
        let render = |link: &str, system_paths| {
            let bytes = bytes.replace("\"box-1608.step\"", &format!("\"{link}\""));
            build_selected(
                &board,
                bytes.as_bytes(),
                &[],
                &[],
                &Selection {
                    system_paths,
                    ..Selection::default()
                },
            )
            .map(|p| p.manifest)
        };
        for link in [
            "${KICAD9_3DMODEL_DIR}/Test.3dshapes/box-1608.wrl",
            "${MYLIB}/Test.3dshapes/box-1608.wrz",
        ] {
            let manifest = render(link, Some(&system))?;
            assert_eq!(manifest["kicad_install_found"], true);
            assert!(manifest.get("kicad_version_used").is_none());
            assert_eq!(manifest["model_sources"]["file"], 1);
            assert_eq!(manifest["missing_models"], json!([]));
            assert!(manifest["parts"]
                .as_array()
                .ok_or("parts")?
                .iter()
                .any(|p| p["name"] == "R1" && p["model_source"] == "file"));
        }
        let missing = render("box-1608.step", None)?;
        assert_eq!(missing["kicad_install_found"], false);
        assert_eq!(missing["model_sources"]["standard"], 1);
        assert_eq!(
            missing["model_sources"].as_object().ok_or("sources")?.len(),
            8
        );
        assert_eq!(missing["missing_models"][0]["designator"], "R1");
        assert_eq!(missing["missing_models"][0]["fallback"], "standard");
        let project = root.join("packages3D");
        std::fs::create_dir_all(&project)?;
        std::fs::write(project.join("box-1608.step"), &model)?;
        let manifest = render("${MISSING}/box-1608.wrl", None)?;
        assert_eq!(manifest["model_sources"]["project"], 1);
        assert_eq!(manifest["missing_models"], json!([]));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    /// A model the board holds itself (`kicad-embed://`) becomes the part's body, with no search
    /// for a file.
    #[test]
    fn a_kicad_embedded_model_is_placed_as_the_body() -> Result<(), Box<dyn std::error::Error>> {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let text = std::fs::read_to_string(
            fixtures.join("kicad-pcb/tests/boards/one-resistor.kicad_pcb"),
        )?;
        let model =
            std::fs::read(fixtures.join("altium-pcbdoc/tests/boards/linked-model/box-1608.step"))?;
        // A zstd frame of stored blocks, then base64, as KiCad writes embedded files.
        let mut frame = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x58];
        let blocks: Vec<&[u8]> = model.chunks(100_000).collect();
        for (i, block) in blocks.iter().enumerate() {
            let header = (u32::try_from(block.len())? << 3) | u32::from(i + 1 == blocks.len());
            frame.extend_from_slice(&header.to_le_bytes()[..3]);
            frame.extend_from_slice(block);
        }
        let mut data = String::new();
        for c in frame.chunks(3) {
            let n = c
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
            for i in 0..=c.len() {
                data.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
            }
            data.extend(std::iter::repeat_n('=', 2 - (c.len() - 1)));
        }
        let end = text.rfind(')').ok_or("no closing parenthesis")?;
        let bytes = format!(
            "{}(embedded_files (file (name \"box-1608.step\") (type model) (data |{data}|))))\n",
            text.get(..end).ok_or("cut")?
        )
        .replace("\"box-1608.step\"\n", "\"kicad-embed://box-1608.step\"\n");
        assert!(bytes.contains("kicad-embed://box-1608.step"));
        let root = std::env::temp_dir().join(format!("de-embed-model-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(&root)?;
        let package = build_selected(
            &root.join("copy.kicad_pcb"),
            bytes.as_bytes(),
            &[],
            &[],
            &Selection::default(),
        )?;
        let manifest = &package.manifest;
        assert_eq!(manifest["model_sources"]["embedded"], 1);
        assert_eq!(manifest["missing_models"], json!([]));
        let part = manifest["parts"]
            .as_array()
            .ok_or("parts")?
            .iter()
            .find(|p| p["name"] == "R1")
            .ok_or("R1")?;
        assert_eq!(part["model_source"], "embedded");
        let file = manifest["models"]
            .as_array()
            .ok_or("models")?
            .iter()
            .find(|m| m["id"] == part["model"])
            .and_then(|m| m["file"].as_str())
            .ok_or("model file")?;
        assert!(package
            .files
            .iter()
            .any(|(name, bytes)| name == file && bytes == &model));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}

#[cfg(all(test, feature = "tscircuit"))]
mod tscircuit_fidelity_tests {
    use super::*;
    #[test]
    fn generic_bodies_follow_the_viewers_scene_rotation_on_both_sides(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-tsc-viewer-angle-{}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        for (side, sign) in [("top", 1.0), ("bottom", -1.0)] {
            let path = root.join(format!("viewer-{side}.circuit.json"));
            let bytes = serde_json::to_vec(&json!([
                {"type":"pcb_board","width":20,"height":20,"thickness":1.6},
                {"type":"source_component","source_component_id":"s","name":"R1","ftype":"simple_resistor"},
                {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":0,"y":0},"rotation":30,"layer":side},
                {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","footprinter_string":"res0805"}
            ]))?;
            std::fs::write(&path, &bytes)?;
            let package = build(&path, &bytes, &[], &[], crate::overlay::Copper::default())?;
            let part = package.manifest["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == "R1")
                .unwrap();
            let t = &part["transform"];
            assert!((t[0][0].as_f64().unwrap() - sign * 3.0_f64.sqrt() / 2.0).abs() < 1e-12);
            assert!((t[1][0].as_f64().unwrap() + sign * 0.5).abs() < 1e-12);
            assert!((t[2][2].as_f64().unwrap() - sign).abs() < 1e-12);
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn circuit_json_via_drills_cut_the_surface_copper() -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tscircuit-json/tests/boards/traces-vias.circuit.json");
        let bytes = std::fs::read(&path)?;
        let package = build(&path, &bytes, &[], &[], crate::overlay::Copper::default())?;
        let copper = package.manifest["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == "Copper bottom")
            .unwrap();
        let areas = copper["areas"].as_array().unwrap();
        assert_eq!(areas.len(), 1);
        let holes = areas[0]["holes"].as_array().unwrap();
        assert_eq!(holes.len(), 1);
        // traces-vias README: the bottom via is centered at (0,8), drill 0.3 mm.
        let ring_area = |ring: &Value| {
            let points = ring.as_array().unwrap();
            points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .take(points.len())
                .map(|(a, b)| {
                    a[0].as_f64().unwrap() * b[1].as_f64().unwrap()
                        - b[0].as_f64().unwrap() * a[1].as_f64().unwrap()
                })
                .sum::<f64>()
                .abs()
                / 2.0
        };
        let area = ring_area(&areas[0]["outer"]) - ring_area(&holes[0]);
        let exact = std::f64::consts::PI * (0.3_f64.powi(2) - 0.15_f64.powi(2));
        assert!((area - exact).abs() / exact < 0.003, "{area} vs {exact}");
        let ring = holes[0].as_array().unwrap();
        for point in ring {
            let x = point[0].as_f64().unwrap();
            let y = point[1].as_f64().unwrap();
            assert!((x.hypot(y - 8.0) - 0.15).abs() < 0.001);
        }
        Ok(())
    }

    #[test]
    fn linked_step_mesh_and_remote_missing_use_the_shared_fidelity_path(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-tsc-fidelity-{}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tscircuit-json/tests/boards");
        let mut elements: Value =
            serde_json::from_slice(&std::fs::read(fixtures.join("components.circuit.json"))?)?;
        let step = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/linked-model/box-1608.step");
        std::fs::copy(step, root.join("resistor.step"))?;
        for element in elements.as_array_mut().unwrap() {
            if element["type"] == "cad_component" {
                match element["source_component_id"].as_str() {
                    Some("source_component_0") => {
                        element["model_step_url"] = json!("file://resistor.step")
                    }
                    Some("source_component_1") => element["model_obj_url"] = json!("only-mesh.obj"),
                    Some("source_component_2") => {
                        element["model_step_url"] = json!("https://example.invalid/absent.step")
                    }
                    _ => {}
                }
            }
            if element["type"] == "pcb_board" {
                element["solder_mask_color"] = json!("#123456");
                element["silkscreen_color"] = json!("white");
            }
        }
        std::fs::write(root.join("only-mesh.obj"), "v 0 0 0")?;
        let bytes = serde_json::to_vec(&elements)?;
        let path = root.join("fidelity.circuit.json");
        std::fs::write(&path, &bytes)?;
        let package = build(&path, &bytes, &[], &[], crate::overlay::Copper::default())?;
        assert_eq!(package.manifest["name"], "fidelity");
        let parts = package.manifest["parts"].as_array().unwrap();
        assert_eq!(
            parts.iter().find(|p| p["name"] == "R1").unwrap()["model_source"],
            "file"
        );
        assert!(
            parts
                .iter()
                .any(|p| p["name"] == "C1" && p["model_source"] == "standard"),
            "{}",
            package.manifest
        );
        assert!(parts
            .iter()
            .any(|p| p["name"] == "U1" && p["model_source"] == "standard"));
        assert!(package.manifest["missing_models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["designator"] == "U1"));
        assert_eq!(
            package.manifest["source_inputs"].as_array().unwrap().len(),
            1
        );
        assert_eq!(
            package.manifest["circuit_json_source"],
            json!({"mode": "circuit-json", "path": "fidelity.circuit.json"})
        );
        assert!(package.manifest["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["kind"] == "mask" && o["color"] == "#123456"));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}

#[cfg(all(test, feature = "tscircuit"))]
mod tscircuit_look_tests {
    use super::*;
    use crate::download::{Downloader, Limits, Reply, Transport, Why};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    /// One part of a tscircuit board: its source component, placement and CAD component.
    fn component(n: u32, name: &str, ftype: &str, footprint: &str, cad: &str) -> String {
        format!(
            r#"{{"type":"source_component","source_component_id":"s{n}","name":"{name}","ftype":"{ftype}"}},
               {{"type":"pcb_component","pcb_component_id":"p{n}","source_component_id":"s{n}","center":{{"x":{x},"y":0}},"rotation":0,"layer":"top"}},
               {{"type":"cad_component","cad_component_id":"c{n}","pcb_component_id":"p{n}","source_component_id":"s{n}","footprinter_string":"{footprint}",{cad}"position":{{"x":{x},"y":0,"z":0.8}}}}"#,
            x = n * 6
        )
    }

    fn circuit(parts: &[String]) -> Vec<u8> {
        format!(
            r#"[{{"type":"pcb_board","pcb_board_id":"b","center":{{"x":0,"y":0}},"width":60,"height":20,"thickness":1.6,"num_layers":2}},
               {{"type":"pcb_smtpad","pcb_smtpad_id":"a","shape":"rect","x":0,"y":8,"width":2,"height":1,"layer":"top"}},
               {{"type":"pcb_silkscreen_line","pcb_silkscreen_line_id":"l","x1":-5,"y1":-8,"x2":5,"y2":-8,"stroke_width":0.2,"layer":"top"}},
               {}]"#,
            parts.join(",")
        )
        .into_bytes()
    }

    /// The board's file, written to a folder of its own: the package also records its sources.
    fn on_disk(name: &str, bytes: &[u8]) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("de-tsc-look-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{name}.circuit.json"));
        std::fs::write(&path, bytes)?;
        Ok(path)
    }

    fn part<'a>(manifest: &'a Value, name: &str) -> Option<&'a Value> {
        manifest["parts"]
            .as_array()?
            .iter()
            .find(|p| p["name"] == name)
    }

    #[test]
    fn tscircuit_does_not_invent_a_header_from_pads() -> Result<(), Box<dyn std::error::Error>> {
        // Original synthetic board: two 1 mm plated drills, 2.54 mm apart, no CAD
        // body or footprint string. These pads alone used to produce an extra header.
        let bytes = br#"[
            {"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":20,"height":10,"thickness":1.6,"num_layers":2},
            {"type":"source_component","source_component_id":"s","name":"J1","ftype":"simple_chip"},
            {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":0,"y":0},"rotation":0,"layer":"top"},
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"h1","pcb_component_id":"p","shape":"circle","x":0,"y":0,"hole_diameter":1,"outer_diameter":1.8,"layers":["top","bottom"]},
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"h2","pcb_component_id":"p","shape":"circle","x":2.54,"y":0,"hole_diameter":1,"outer_diameter":1.8,"layers":["top","bottom"]}
        ]"#;
        let path = on_disk("no-guessed-header", bytes)?;
        let package = build(&path, bytes, &[], &[], crate::overlay::Copper::default())?;
        assert!(part(&package.manifest, "J1").is_none());
        let notes = package.manifest["notes"].as_array().ok_or("notes")?;
        assert!(notes.iter().any(|n| {
            n["severity"] == "Dropped"
                && n["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("J1") && m.contains("not in the package"))
        }));
        // The same pads still get the ordinary standard fallback on other formats.
        let board = board_model::InputFormat::read(&tscircuit_json::CircuitJson, bytes)?.board;
        assert!(Recognizer::new(&board)
            .recognize(&board.components[0])
            .is_some());
        std::fs::remove_dir_all(path.parent().ok_or("parent")?)?;
        Ok(())
    }

    #[test]
    fn parts_with_no_model_get_the_bodies_tscircuit_draws_and_the_board_its_look(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bytes = circuit(&[
            component(1, "R1", "simple_resistor", "res0603", ""),
            component(2, "D1", "simple_diode", "diode0603", ""),
            component(3, "U1", "simple_chip", "soic8", ""),
            component(4, "J1", "simple_pin_header", "pinrow4_female", ""),
            component(5, "X1", "simple_chip", "bga64", ""),
        ]);
        let path = on_disk("look", &bytes)?;
        let package = build(&path, &bytes, &[], &[], crate::overlay::Copper::default())?;
        let m = &package.manifest;
        // D1 is there (it used to be left out), and each multi-color body is several parts.
        for name in [
            "R1", "R1 leads", "D1", "D1 leads", "U1", "U1 leads", "J1", "J1 pins",
        ] {
            assert!(part(m, name).is_some(), "{name}: {:?}", m["parts"]);
        }
        assert_eq!(part(m, "D1").ok_or("D1")?["color"], "#333333");
        assert_eq!(part(m, "R1 leads").ok_or("leads")?["color"], "#cccccc");
        assert_eq!(part(m, "U1 leads").ok_or("leads")?["color"], "#c4c7ca");
        assert_eq!(part(m, "U1").ok_or("U1")?["model_source"], "standard");
        // The roughness is materials.ts's, the finish as non-metallic as everywhere else.
        assert_eq!(part(m, "U1 leads").ok_or("leads")?["roughness"], 0.55);
        assert_eq!(part(m, "U1 leads").ok_or("leads")?["metallic"], 0.0);
        // Four parts have a generic body; the part with no body of ours is not in the package.
        assert_eq!(m["model_sources"]["standard"], 4);
        let notes = m["notes"].as_array().ok_or("notes")?;
        let said = |needle: &str| {
            notes
                .iter()
                .any(|n| n["message"].as_str().is_some_and(|s| s.contains(needle)))
        };
        assert!(said("tscircuit's generic 0603 chip body"), "{notes:?}");
        assert!(said("X1"), "{notes:?}");
        // The look of tscircuit's own 3D view.
        assert_eq!(m["parts"][0]["color"], "#386f50");
        let overlays = m["overlays"].as_array().ok_or("overlays")?;
        let color = |kind: &str, side: &str| {
            overlays
                .iter()
                .find(|o| o["kind"] == kind && o["side"] == side)
                .map(|o| o["color"].clone())
        };
        assert_eq!(color("mask", "top"), Some(json!("#0f4f30")));
        assert_eq!(color("silkscreen", "top"), Some(json!("#ffffff")));
        let finish = overlays.iter().find(|o| o["name"] == "Finish top");
        assert_eq!(finish.map(|o| o["color"].clone()), Some(json!("#ffe066")));
        let mask = overlays
            .iter()
            .find(|o| o["kind"] == "mask")
            .ok_or("mask")?;
        assert_eq!(mask["opacity"], 1.0);
        Ok(())
    }

    /// A transport that hands the same STEP file to every request and counts them.
    struct Serves {
        step: Vec<u8>,
        asked: Rc<Cell<usize>>,
        fail: bool,
    }

    impl Transport for Serves {
        fn get(&self, _: &str, _: Duration) -> Result<Reply, Why> {
            self.asked.set(self.asked.get() + 1);
            if self.fail {
                return Err(Why::Network("no route to host".into()));
            }
            Ok(Reply {
                status: 200,
                location: None,
                body: Box::new(std::io::Cursor::new(self.step.clone())),
            })
        }
    }

    #[test]
    fn linked_models_are_downloaded_once_cached_and_fall_back_with_a_note(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("de-tsc-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let step = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../altium-pcbdoc/tests/boards/linked-model/box-1608.step"),
        )?;
        let url = r#""model_step_url":"https://models.example.test/m/box.step","#;
        let bytes = circuit(&[
            component(1, "U1", "simple_chip", "soic8", url),
            component(2, "U2", "simple_chip", "soic8", url),
            component(
                3,
                "U3",
                "simple_chip",
                "soic8",
                r#""model_step_url":"http://models.example.test/m/3.unsupported","#,
            ),
        ]);
        let asked = Rc::new(Cell::new(0));
        let make = |network: bool, fail: bool| {
            Downloader::new(
                Box::new(Serves {
                    step: step.clone(),
                    asked: Rc::clone(&asked),
                    fail,
                }),
                Some(dir.clone()),
                network,
                Limits::default(),
            )
        };
        let path = on_disk("dl", &bytes)?;
        let run = |d: &Downloader| {
            build_selected(
                &path,
                &bytes,
                &[],
                &[],
                &Selection {
                    downloads: Some(d),
                    ..Selection::default()
                },
            )
        };
        // The first read downloads once for the two parts that share an address.
        let first = run(&make(true, false))?;
        assert_eq!(asked.get(), 1);
        let m = &first.manifest;
        assert_eq!(m["model_sources"]["file"], 2, "{}", m["model_sources"]);
        assert_eq!(part(m, "U1").ok_or("U1")?["model_source"], "file");
        // The refused HTTP link keeps its generic body without a request.
        assert_eq!(part(m, "U3").ok_or("U3")?["model_source"], "standard");
        let notes = |m: &Value| -> Vec<String> {
            m["notes"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|n| n["message"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        assert!(notes(m)
            .iter()
            .any(|n| n.contains("the address is not https")));
        // Downloads off, the cache still serves; nothing is requested.
        let cached = run(&make(false, false))?;
        assert_eq!(asked.get(), 1);
        assert_eq!(cached.manifest["model_sources"]["file"], 2);
        // No cache and no network: both parts fall back to the generic body, with the note.
        let _ = std::fs::remove_dir_all(&dir);
        let offline = run(&make(false, false))?;
        assert_eq!(asked.get(), 1);
        let m = &offline.manifest;
        assert_eq!(m["model_sources"]["file"], 0);
        assert_eq!(m["model_sources"]["standard"], 3);
        assert!(
            notes(m)
                .iter()
                .any(|n| n.contains("model at models.example.test couldn't be downloaded")),
            "{:?}",
            notes(m)
        );
        // A failed download is the same, and is not remembered.
        let failed = run(&make(true, true))?;
        assert_eq!(asked.get(), 2);
        assert_eq!(failed.manifest["model_sources"]["standard"], 3);
        assert!(!dir.exists() || std::fs::read_dir(&dir)?.next().is_none());
        // No downloader at all (a library caller's default): nothing is requested either.
        let none = build_selected(&path, &bytes, &[], &[], &Selection::default())?;
        assert_eq!(asked.get(), 2);
        assert_eq!(none.manifest["model_sources"]["standard"], 3);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    /// `--bodies none` asks the downloader for nothing, even with the network on, and the
    /// parts get neither a downloaded model nor tscircuit's generic body.
    #[test]
    fn bodies_none_downloads_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("de-tsc-dl-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let url = r#""model_step_url":"https://models.example.test/m/box.step","#;
        let bytes = circuit(&[
            component(1, "U1", "simple_chip", "soic8", url),
            component(2, "U2", "simple_chip", "soic8", ""),
        ]);
        let asked = Rc::new(Cell::new(0));
        let downloader = Downloader::new(
            Box::new(Serves {
                step: Vec::new(),
                asked: Rc::clone(&asked),
                fail: true,
            }),
            Some(dir.clone()),
            true,
            Limits::default(),
        );
        let path = on_disk("dl-none", &bytes)?;
        let built = build_selected(
            &path,
            &bytes,
            &[],
            &[],
            &Selection {
                bodies: Bodies::None,
                downloads: Some(&downloader),
                ..Selection::default()
            },
        )?;
        assert_eq!(asked.get(), 0);
        let m = &built.manifest;
        assert!(part(m, "U1").is_none() && part(m, "U2").is_none());
        assert_eq!(m["missing_models"], json!([]));
        assert!(!m["notes"].to_string().contains("models.example.test"));
        assert!(!dir.exists());
        Ok(())
    }
}

#[cfg(test)]
mod streaming_tests {
    use super::*;

    #[test]
    fn streamed_manifest_keeps_compact_bytes_and_publishes_last(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("de-streaming-{}", std::process::id()));
        let package = Package {
            manifest: json!({"text": "line\n\"escaped\" μ", "coordinates": (0..8192).map(|i| [f64::from(i) / 3.0, -f64::from(i)]).collect::<Vec<_>>(), "empty": [], "optional": null}),
            files: vec![("board.step".into(), b"test solid".to_vec())],
            without_model: Vec::new(),
        };
        let expected = serde_json::to_vec(&package.manifest)?;
        let result = write(&dir, &package).and_then(|()| {
            let bytes = std::fs::read(dir.join(MANIFEST_FILE)).map_err(|e| e.to_string())?;
            assert_eq!(bytes, expected);
            assert_eq!(
                std::fs::read(dir.join("board.step")).map_err(|e| e.to_string())?,
                b"test solid"
            );
            assert!(!dir.join(".manifest.json.partial").exists());
            Ok(())
        });
        std::fs::remove_dir_all(&dir)?;
        result?;
        Ok(())
    }
}

fn read_mapped_board(
    format: &dyn board_model::InputFormat,
    path: &Path,
    bytes: &[u8],
    entry: Option<&str>,
    mapping: &board_model::LayerMap,
) -> Result<board_model::ReadOutcome, String> {
    #[cfg(feature = "gerber")]
    if format.id() == "gerber_x2" {
        return crate::gerber_set::read_with(path, bytes, entry, &|entry, files| {
            gerber::read_set_mapped(entry, files, mapping)
        });
    }
    let _ = (path, entry);
    format
        .read_mapped(bytes, mapping)
        .map_err(|e| e.to_string())
}
