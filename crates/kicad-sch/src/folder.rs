//! Reads a schematic from disk: the first file, the sheet files in its folder, and the project
//! file beside it.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use board_model::{Note, ReadError, Severity, MAX_INPUT_BYTES};

use crate::design::Project;
use crate::model::Schematic;
use crate::read_schematic;

/// The most bytes of a project file.
const MAX_PROJECT_BYTES: usize = 16 << 20;

/// Reads a file, refusing one that is not an ordinary file or is bigger than `limit`.
fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let about = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !about.is_file() {
        return Err("it is not a file".into());
    }
    let most = u64::try_from(limit).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    // One byte more than allowed tells a file that is too large, even while it grows.
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(most.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("it is too large".into());
    }
    Ok(bytes)
}

/// Reads the schematic at `path` with the sheets below it. Only files inside its own folder are
/// opened; a link that leads out of the folder counts as outside.
pub fn read_path(path: &Path) -> Result<Schematic, ReadError> {
    let shown = path.display();
    let unreadable = |why: String| ReadError::Invalid(format!("{shown} cannot be read: {why}"));
    let bytes = read_limited(path, MAX_INPUT_BYTES).map_err(unreadable)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| unreadable("its name is not plain text".into()))?;
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let folder = folder
        .canonicalize()
        .map_err(|e| unreadable(e.to_string()))?;

    let project_file = folder.join(name).with_extension("kicad_pro");
    let mut broken_project = false;
    let project = if project_file.is_file() {
        let read = read_limited(&project_file, MAX_PROJECT_BYTES).ok();
        let stem = project_file.file_stem().and_then(|s| s.to_str());
        let project = read
            .zip(stem)
            .and_then(|(bytes, stem)| Project::parse(stem, &bytes));
        broken_project = project.is_none();
        project
    } else {
        None
    };

    let mut open = |sheet: &str| -> Result<Vec<u8>, String> {
        // `sheet` is a checked path with `/` between its parts, whatever the system uses.
        let mut file = folder.clone();
        file.extend(sheet.split('/'));
        let file = file.canonicalize().map_err(|e| e.to_string())?;
        if !file.starts_with(&folder) {
            return Err("it is outside the schematic's folder".into());
        }
        read_limited(&file, MAX_INPUT_BYTES)
    };
    let mut schematic = read_schematic(name, &bytes, project.as_ref(), &mut open)?;
    if broken_project {
        schematic.notes.push(Note {
            severity: Severity::Dropped,
            message: "the text variables of the project file beside the schematic are omitted: \
                      the file could not be read"
                .into(),
        });
    }
    Ok(schematic)
}
