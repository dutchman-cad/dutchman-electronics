//! Finds an ODB++ job in a folder or a ZIP and reads the two files that identify it
//! (`matrix/matrix`, `misc/info`). The `odbpp` crate parses them; this module only looks at
//! the file system and the archive, with every size bounded. A job's other files are not
//! opened at this step. A `.tgz` is not read.
use std::io::Read;
use std::path::{Path, PathBuf};

/// The most entries of a folder looked at when searching for a job one level down.
const MAX_CHILDREN: usize = 1024;
/// The most ZIP entries looked at.
const MAX_ZIP_ENTRIES: usize = 100_000;

/// The bytes of the two files that identify a job.
pub(crate) struct Files {
    pub info: Vec<u8>,
    pub matrix: Vec<u8>,
}

/// True when `dir/rel` is a regular file reached without a symbolic link.
fn is_plain_file(dir: &Path, rel: &str) -> bool {
    let mut at = dir.to_path_buf();
    for part in rel.split('/') {
        at.push(part);
        if !std::fs::symlink_metadata(&at).is_ok_and(|m| !m.is_symlink()) {
            return false;
        }
    }
    std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_file())
}

fn holds_job(dir: &Path) -> bool {
    is_plain_file(dir, odbpp::MATRIX_PATH) && is_plain_file(dir, odbpp::INFO_PATH)
}

/// The job's folder: `path` itself, or its one subfolder that holds a job. `Ok(None)` when
/// there is none.
pub(crate) fn locate_dir(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.is_dir() {
        return Ok(None);
    }
    if holds_job(path) {
        return Ok(Some(path.to_path_buf()));
    }
    let entries =
        std::fs::read_dir(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut found = Vec::new();
    for entry in entries.take(MAX_CHILDREN).flatten() {
        let child = entry.path();
        let is_folder = std::fs::symlink_metadata(&child).is_ok_and(|m| m.is_dir());
        if is_folder && holds_job(&child) {
            found.push(child);
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.pop()),
        n => Err(format!(
            "{} holds {n} ODB++ jobs; give one job's folder",
            path.display()
        )),
    }
}

fn read_bounded(path: &Path, most: usize) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(limit).read_to_end(&mut bytes))
        .map_err(|e| format!("cannot read {shown}: {e}"))?;
    if bytes.len() > most {
        return Err(format!("{shown} is larger than {most} bytes"));
    }
    Ok(bytes)
}

/// The identifying files of the job in a folder.
pub(crate) fn from_dir(path: &Path) -> Result<Option<Files>, String> {
    let Some(root) = locate_dir(path)? else {
        return Ok(None);
    };
    Ok(Some(Files {
        info: read_bounded(&root.join(odbpp::INFO_PATH), odbpp::MAX_INFO_BYTES)?,
        matrix: read_bounded(&root.join(odbpp::MATRIX_PATH), odbpp::MAX_MATRIX_BYTES)?,
    }))
}

/// The readable entries of a ZIP and the job's prefix in it, if it holds one.
fn zip_job(bytes: &[u8]) -> Result<Option<(crate::zip::Archive<'_>, String)>, String> {
    let limit = u64::try_from(odbpp::MAX_MATRIX_BYTES).unwrap_or(u64::MAX);
    let archive = crate::zip::open(bytes, MAX_ZIP_ENTRIES, limit)?;
    if archive.total > archive.entries.len() {
        return Err(format!("the ZIP holds more than {MAX_ZIP_ENTRIES} entries"));
    }
    let names = archive
        .entries
        .iter()
        .filter(|e| !e.folder && e.refused.is_none())
        .map(|e| e.name.as_str());
    let prefix = odbpp::find_root(names)?;
    Ok(prefix.map(|p| (archive, p)))
}

/// True when the ZIP holds a job (`Ok`), or says why it holds several. A ZIP that is not
/// well formed holds none as far as this format is concerned: the Gerber reader reports it.
pub(crate) fn zip_holds_job(bytes: &[u8]) -> Result<bool, String> {
    match zip_job(bytes) {
        Ok(found) => Ok(found.is_some()),
        Err(message) if message.starts_with("it holds") => Err(message),
        Err(_) => Ok(false),
    }
}

/// The identifying files of the job in a ZIP.
pub(crate) fn from_zip(bytes: &[u8]) -> Result<Option<Files>, String> {
    let Some((archive, prefix)) = zip_job(bytes)? else {
        return Ok(None);
    };
    let get = |rel: &str, most: usize| -> Result<Vec<u8>, String> {
        let name = format!("{prefix}{rel}");
        let entry = archive
            .entries
            .iter()
            .find(|e| e.name == name && !e.folder && e.refused.is_none())
            .ok_or_else(|| format!("the ZIP has no {name}"))?;
        archive
            .read(entry, most)
            .map_err(|e| format!("{name}: {e:?}"))
    };
    Ok(Some(Files {
        info: get(odbpp::INFO_PATH, odbpp::MAX_INFO_BYTES)?,
        matrix: get(odbpp::MATRIX_PATH, odbpp::MAX_MATRIX_BYTES)?,
    }))
}

/// The job a path holds: a folder, or a ZIP file. `Ok(None)` when it is neither.
pub(crate) fn from_path(path: &Path) -> Result<Option<Files>, String> {
    if path.is_dir() {
        return from_dir(path);
    }
    let mut head = Vec::new();
    let opened = std::fs::File::open(path).and_then(|f| f.take(4).read_to_end(&mut head));
    if opened.is_err() || !crate::zip::is_zip(&head) {
        return Ok(None);
    }
    let bytes = crate::package::read_file(path)?;
    from_zip(&bytes)
}

/// The layer matrix of the job a path holds, as `layers` lists it; `Ok(None)` when the path
/// holds no job (a plain folder is then refused like any other file that is not a board).
pub(crate) fn layers_of(path: &Path) -> Result<Option<Vec<board_model::LayerListing>>, String> {
    let Some(files) = from_path(path)? else {
        return Ok(None);
    };
    let job = odbpp::read_job(&files.info, &files.matrix)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(job.layer_listing()))
}

/// Why `read` cannot open `path`, when it holds an ODB++ job.
pub(crate) fn not_readable(path: &Path) -> Option<String> {
    matches!(from_path(path), Ok(Some(_))).then(|| {
        format!(
            "{} is an ODB++ job: reading its board is not supported yet; `layers` lists its layers",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::write::{zip, File};

    const INFO: &[u8] = b"UNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\n";
    const MATRIX: &[u8] = b"STEP {\nCOL=1\nNAME=PCB\n}\nLAYER {\nROW=1\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME=F.CU\nPOLARITY=POSITIVE\n}\n";

    fn job_zip(prefix: &str) -> Vec<u8> {
        zip(&[
            File::new(&format!("{prefix}misc/info"), INFO),
            File::new(&format!("{prefix}matrix/matrix"), MATRIX),
            File::new(&format!("{prefix}steps/pcb/profile"), b"not read"),
        ])
    }

    #[test]
    fn a_zip_holds_a_job_at_its_top_or_one_folder_down() -> Result<(), String> {
        for prefix in ["", "job/"] {
            let bytes = job_zip(prefix);
            assert_eq!(zip_holds_job(&bytes), Ok(true));
            let files = from_zip(&bytes)?.ok_or("no job")?;
            assert_eq!(files.info, INFO);
            assert_eq!(files.matrix, MATRIX);
        }
        Ok(())
    }

    #[test]
    fn a_zip_without_a_job_or_with_two_is_not_one_job() {
        let none = zip(&[File::new("a.gbr", b"G04*")]);
        assert_eq!(zip_holds_job(&none), Ok(false));
        assert!(from_zip(&none).is_ok_and(|f| f.is_none()));
        let deep = job_zip("a/b/");
        assert_eq!(zip_holds_job(&deep), Ok(false));
        let mut two = job_zip("a/");
        two.clear();
        let two = zip(&[
            File::new("a/misc/info", INFO),
            File::new("a/matrix/matrix", MATRIX),
            File::new("b/misc/info", INFO),
            File::new("b/matrix/matrix", MATRIX),
        ]);
        assert!(zip_holds_job(&two).is_err());
        assert_eq!(zip_holds_job(b"PK not really"), Ok(false));
    }

    #[test]
    fn a_matrix_larger_than_the_limit_is_refused() {
        let big = vec![b'#'; odbpp::MAX_MATRIX_BYTES + 1];
        let bytes = zip(&[
            File::new("misc/info", INFO),
            File::new("matrix/matrix", &big),
        ]);
        // The entry is refused by the archive, so the ZIP holds no readable job.
        assert_eq!(zip_holds_job(&bytes), Ok(false));
    }

    #[test]
    fn an_unsafe_name_is_never_a_job_file() {
        let bytes = zip(&[
            File::new("../misc/info", INFO),
            File::new("../matrix/matrix", MATRIX),
        ]);
        assert_eq!(zip_holds_job(&bytes), Ok(false));
    }
}
