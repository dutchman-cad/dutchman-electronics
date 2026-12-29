//! Finds an ODB++ job in a folder, a ZIP or a tar (plain or gzip-compressed) and reads the two
//! files that identify it (`matrix/matrix`, `misc/info`). The `odbpp` crate parses them; this module only looks at
//! the file system and the archive, with every size bounded. Besides those two, `read` hands the
//! `odbpp` crate the job's files one at a time, by path from the job's folder, as a `Tree`.
use std::io::Read;
use std::path::{Path, PathBuf};

use board_model::{LayerMap, MAX_INPUT_BYTES};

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

/// The readable entries of a ZIP or tar archive and the job's prefix in it, if it holds one.
/// `limit` bounds each ZIP entry; a tar is inflated whole, within [`MAX_INPUT_BYTES`], and its
/// entries are bounded when read. `Ok(None)` when the bytes are neither kind of archive.
fn archive_job(
    bytes: &[u8],
    limit: usize,
) -> Result<Option<(crate::zip::Archive<'_>, String)>, String> {
    let archive = if crate::zip::is_zip(bytes) {
        let limit = u64::try_from(limit).unwrap_or(u64::MAX);
        crate::zip::open(bytes, MAX_ZIP_ENTRIES, limit)?
    } else if crate::tar::is_tar(bytes) {
        let archive = crate::tar::open(bytes, MAX_ZIP_ENTRIES, MAX_INPUT_BYTES)?;
        // A tar may name a file twice; which one a reader takes is not ours to guess.
        let mut seen = std::collections::BTreeSet::new();
        for entry in archive.entries.iter().filter(|e| !e.folder) {
            if !seen.insert(entry.name.as_str()) {
                return Err(format!("the archive holds {} twice", entry.name));
            }
        }
        archive
    } else {
        return Ok(None);
    };
    if archive.total > archive.entries.len() {
        return Err(format!(
            "the archive holds more than {MAX_ZIP_ENTRIES} entries"
        ));
    }
    let names = archive
        .entries
        .iter()
        .filter(|e| !e.folder && e.refused.is_none())
        .map(|e| e.name.as_str());
    let prefix = odbpp::find_root(names)?;
    Ok(prefix.map(|p| (archive, p)))
}

/// True when the archive holds a job (`Ok`), or says why it holds several. An archive that is not
/// well formed holds none as far as this format is concerned: the Gerber reader reports it.
pub(crate) fn archive_holds_job(bytes: &[u8]) -> Result<bool, String> {
    match archive_job(bytes, odbpp::MAX_MATRIX_BYTES) {
        Ok(found) => Ok(found.is_some()),
        Err(message) if message.starts_with("it holds") => Err(message),
        Err(_) => Ok(false),
    }
}

/// The identifying files of the job in a ZIP or tar archive.
pub(crate) fn from_archive(bytes: &[u8]) -> Result<Option<Files>, String> {
    let Some((archive, prefix)) = archive_job(bytes, odbpp::MAX_MATRIX_BYTES)? else {
        return Ok(None);
    };
    let get = |rel: &str, most: usize| -> Result<Vec<u8>, String> {
        let name = format!("{prefix}{rel}");
        let entry = archive
            .entries
            .iter()
            .find(|e| e.name == name && !e.folder && e.refused.is_none())
            .ok_or_else(|| format!("the archive has no {name}"))?;
        archive
            .read(entry, most)
            .map_err(|e| format!("{name}: {e:?}"))
    };
    Ok(Some(Files {
        info: get(odbpp::INFO_PATH, odbpp::MAX_INFO_BYTES)?,
        matrix: get(odbpp::MATRIX_PATH, odbpp::MAX_MATRIX_BYTES)?,
    }))
}

/// True when the file at `path` starts like a ZIP, a tar or a gzip file.
fn is_archive_file(path: &Path) -> bool {
    let mut head = Vec::new();
    let opened = std::fs::File::open(path).and_then(|f| f.take(512).read_to_end(&mut head));
    opened.is_ok() && crate::is_archive(&head)
}

/// The job a path holds: a folder, or a ZIP or tar file. `Ok(None)` when it is neither.
pub(crate) fn from_path(path: &Path) -> Result<Option<Files>, String> {
    if path.is_dir() {
        return from_dir(path);
    }
    if !is_archive_file(path) {
        return Ok(None);
    }
    let bytes = crate::package::read_file(path)?;
    from_archive(&bytes)
}

/// The layer matrix of the job a path holds, as `layers` lists it, with the counts of each copper
/// layer's features; `Ok(None)` when the path holds no job (a plain folder is then refused like
/// any other file that is not a board). With a mapping, each layer is listed with the role it gets.
pub(crate) fn layers_of(
    path: &Path,
    map: &LayerMap,
) -> Result<Option<Vec<board_model::LayerListing>>, String> {
    let Some(files) = from_path(path)? else {
        return Ok(None);
    };
    let job = odbpp::read_job(&files.info, &files.matrix)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // The counts need the layers' files; without them the listing has none.
    let mut listed = with_tree(path, |tree| Ok(job.layer_listing_counted(tree)))?
        .unwrap_or_else(|| job.layer_listing());
    if !map.0.is_empty() {
        job.map_listing(&mut listed, map)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(Some(listed))
}

/// True when `path` is an ODB++ job: a folder, a ZIP or a tar that holds one.
pub(crate) fn is_job(path: &Path) -> bool {
    matches!(from_path(path), Ok(Some(_)))
}

/// A job folder as the files `odbpp` asks for: only plain files reached without a symbolic link,
/// by paths of plain parts. All files read whole may hold [`MAX_INPUT_BYTES`] together, as those of
/// an archive may (see [`ArchiveTree`]): thousands of layers of the largest size would not fit
/// into any memory.
struct DirTree {
    root: PathBuf,
    /// The bytes the files not read yet may hold.
    left: std::cell::Cell<usize>,
    /// The files read, by their path from the folder.
    seen: std::cell::RefCell<std::collections::BTreeSet<String>>,
}

impl DirTree {
    fn new(root: PathBuf, most: usize) -> Self {
        Self {
            root,
            left: std::cell::Cell::new(most),
            seen: std::cell::RefCell::default(),
        }
    }

    fn plain(&self, rel: &str) -> Option<PathBuf> {
        let safe = rel
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != ".." && !p.contains(['\\', ':']));
        (safe && is_plain_file(&self.root, rel)).then(|| self.root.join(rel))
    }
}

fn io_error(path: &str, e: &str) -> board_model::ReadError {
    board_model::ReadError::Invalid(format!("cannot read {path}: {e}"))
}

impl odbpp::Tree for DirTree {
    fn file(&self, rel: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        let Some(path) = self.plain(rel) else {
            return Ok(None);
        };
        let first = !self.seen.borrow().contains(rel);
        let left = self.left.get();
        let limit = if first { most.min(left) } else { most };
        let bytes = read_bounded(&path, limit).map_err(|e| match e.contains("is larger than") {
            true if limit < most => io_error(rel, "the files of the job are too large together"),
            true => board_model::ReadError::TooLarge { bytes: most },
            false => io_error(rel, &e),
        })?;
        if first {
            self.left.set(left.saturating_sub(bytes.len()));
            self.seen.borrow_mut().insert(rel.to_string());
        }
        Ok(Some(bytes))
    }

    fn head(&self, rel: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        let Some(path) = self.plain(rel) else {
            return Ok(None);
        };
        let limit = u64::try_from(most).unwrap_or(u64::MAX);
        let mut bytes = Vec::new();
        std::fs::File::open(&path)
            .and_then(|f| f.take(limit).read_to_end(&mut bytes))
            .map_err(|e| io_error(rel, &e.to_string()))?;
        Ok(Some(bytes))
    }
}

/// A job in a ZIP or tar as the files `odbpp` asks for. An entry the archive refused (too large,
/// encrypted) is an error for a whole file and absent for a head.
///
/// All entries read whole may inflate to [`MAX_INPUT_BYTES`] together, as a tar may: a ZIP of
/// small entries that each inflate to the limit of one would otherwise keep the reader busy for
/// minutes. An entry read again is not counted again; the reader asks for a file a few times.
struct ArchiveTree<'a> {
    archive: &'a crate::zip::Archive<'a>,
    prefix: String,
    /// Each file entry by its name; the first of a name.
    names: std::collections::BTreeMap<&'a str, &'a crate::zip::Entry>,
    /// The bytes the entries not read yet may inflate to.
    left: std::cell::Cell<usize>,
    /// The entries read, by where their data begins in the archive.
    seen: std::cell::RefCell<std::collections::BTreeSet<usize>>,
}

impl<'a> ArchiveTree<'a> {
    fn new(archive: &'a crate::zip::Archive<'a>, prefix: String, most: usize) -> Self {
        let mut names = std::collections::BTreeMap::new();
        for entry in archive.entries.iter().filter(|e| !e.folder) {
            names.entry(entry.name.as_str()).or_insert(entry);
        }
        Self {
            archive,
            prefix,
            names,
            left: std::cell::Cell::new(most),
            seen: std::cell::RefCell::default(),
        }
    }

    fn entry(&self, rel: &str) -> Option<&'a crate::zip::Entry> {
        let name = format!("{}{rel}", self.prefix);
        self.names.get(name.as_str()).copied()
    }
}

impl odbpp::Tree for ArchiveTree<'_> {
    fn file(&self, rel: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        let Some(entry) = self.entry(rel) else {
            return Ok(None);
        };
        if let Some(why) = &entry.refused {
            return Err(io_error(rel, why));
        }
        let first = !self.seen.borrow().contains(&entry.data.start);
        let left = self.left.get();
        let limit = if first { most.min(left) } else { most };
        let read = self.archive.read(entry, limit);
        if first {
            // An entry that cannot be read may have been inflated up to the limit.
            let used = read.as_ref().map_or(limit, Vec::len);
            self.left.set(left.saturating_sub(used));
            if read.is_ok() {
                self.seen.borrow_mut().insert(entry.data.start);
            }
        }
        read.map(Some).map_err(|e| match e {
            crate::zip::Fail::TooLarge if limit < most => {
                io_error(rel, "the archive's files are too large together")
            }
            crate::zip::Fail::TooLarge => board_model::ReadError::TooLarge { bytes: most },
            crate::zip::Fail::Damaged(why) => io_error(rel, &why),
        })
    }

    fn head(&self, rel: &str, most: usize) -> Result<Option<Vec<u8>>, board_model::ReadError> {
        let Some(entry) = self.entry(rel).filter(|e| e.refused.is_none()) else {
            return Ok(None);
        };
        self.archive
            .head(entry, most)
            .map(Some)
            .map_err(|e| match e {
                crate::zip::Fail::TooLarge => board_model::ReadError::TooLarge { bytes: most },
                crate::zip::Fail::Damaged(why) => io_error(rel, &why),
            })
    }
}

/// The job in `tree`, from its two identifying files, naming `path` in an error.
fn read_job(tree: &dyn odbpp::Tree, path: &Path) -> Result<odbpp::Job, String> {
    let shown = path.display();
    let get = |rel: &str, most: usize| {
        tree.file(rel, most)
            .map_err(|e| format!("{shown}: {e}"))?
            .ok_or_else(|| format!("{shown} has no {rel}"))
    };
    let info = get(odbpp::INFO_PATH, odbpp::MAX_INFO_BYTES)?;
    let matrix = get(odbpp::MATRIX_PATH, odbpp::MAX_MATRIX_BYTES)?;
    odbpp::read_job(&info, &matrix).map_err(|e| format!("{shown}: {e}"))
}

/// Runs `f` on the files of the job a path holds (a folder, a ZIP or a tar); `Ok(None)` when the path
/// holds none.
fn with_tree<T>(
    path: &Path,
    f: impl FnOnce(&dyn odbpp::Tree) -> Result<T, String>,
) -> Result<Option<T>, String> {
    if path.is_dir() {
        let Some(root) = locate_dir(path)? else {
            return Ok(None);
        };
        return f(&DirTree::new(root, MAX_INPUT_BYTES)).map(Some);
    }
    if !is_archive_file(path) {
        return Ok(None);
    }
    let bytes = crate::package::read_file(path)?;
    let Some((archive, prefix)) = archive_job(&bytes, odbpp::MAX_FEATURE_BYTES)? else {
        return Ok(None);
    };
    f(&ArchiveTree::new(&archive, prefix, MAX_INPUT_BYTES)).map(Some)
}

/// Reads an archived job without touching the file system.
pub(crate) fn read_archive(bytes: &[u8]) -> Result<Option<board_model::ReadOutcome>, String> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!("archive is larger than {MAX_INPUT_BYTES} bytes"));
    }
    let Some((archive, prefix)) = archive_job(bytes, odbpp::MAX_FEATURE_BYTES)? else {
        return Ok(None);
    };
    let tree = ArchiveTree::new(&archive, prefix, MAX_INPUT_BYTES);
    read_job(&tree, Path::new("archive"))?
        .read(&tree)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// What a read of a job is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum For {
    /// A package or a picture: the finished board.
    Package,
    /// A conversion, which also keeps the documentation and the package outlines.
    Design,
}

/// The board of the ODB++ job a path holds (a folder, a ZIP or a tar), with the roles that `map`
/// gives its layers; `Ok(None)` when it holds none.
pub(crate) fn read(
    path: &Path,
    map: &LayerMap,
    what_for: For,
) -> Result<Option<board_model::ReadOutcome>, String> {
    with_tree(path, |tree| {
        let job = read_job(tree, path)?;
        match what_for {
            For::Package => job.read_mapped(tree, map),
            For::Design => job.read_for_design(tree, map),
        }
        .map_err(|e| format!("{}: {e}", path.display()))
    })
}

/// Takes the solder paste out of a job's board, for a package: it draws paste only on a layer that
/// `map` names. A conversion keeps the paste. The reader adds its paste layers last, so no other
/// layer index changes. A note counts the openings left out.
pub(crate) fn without_paste(
    mut outcome: board_model::ReadOutcome,
    map: &LayerMap,
) -> board_model::ReadOutcome {
    use board_model::{Graphic, Layer, LayerKind};
    let board = &mut outcome.board;
    let unasked = |l: &Layer| l.kind == LayerKind::Paste && !map.names(l);
    let mut first = board.layers.len();
    while board.layers.get(first.wrapping_sub(1)).is_some_and(unasked) {
        first = first.saturating_sub(1);
    }
    board.layers.truncate(first);
    // One before a layer that the mapping names keeps its place, with nothing on it.
    let empty: Vec<bool> = board.layers.iter().map(unasked).collect();
    let before = board.graphics.len();
    board.graphics.retain(|g| {
        let (Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }
        | Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }) = g;
        empty.get(*layer).is_some_and(|empty| !empty)
    });
    let dropped = before.saturating_sub(board.graphics.len());
    if dropped > 0 {
        outcome.notes.push(board_model::Note {
            severity: board_model::Severity::Dropped,
            message: format!("ODB++: {dropped} solder paste opening(s) are not drawn"),
        });
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::write::{zip, File};

    const INFO: &[u8] = b"UNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\n";
    const MATRIX: &[u8] = b"STEP {\nCOL=1\nNAME=PCB\n}\nLAYER {\nROW=1\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME=F.CU\nPOLARITY=POSITIVE\n}\n";

    #[test]
    fn public_archive_reader_reads_tar_and_gzip_without_files() -> Result<(), String> {
        let profile =
            include_bytes!("../../odbpp/tests/boards/k10-empty-outline/steps/pcb/profile");
        for prefix in ["", "job/"] {
            let tar = crate::tar::tests::tar(&[
                (&format!("{prefix}misc/info"), INFO, b'0'),
                (&format!("{prefix}matrix/matrix"), MATRIX, b'0'),
                (&format!("{prefix}steps/pcb/profile"), profile, b'0'),
            ]);
            for bytes in [tar.clone(), crate::tar::tests::gzip(&tar)] {
                let outcome = crate::read_odbpp_archive(&bytes)?.ok_or("no job")?;
                assert!(
                    (odbpp::signed_area(&outcome.board.outline.outer).abs() - 1500.0).abs() < 0.001
                );
            }
        }
        assert!(crate::read_odbpp_archive(b"not an archive")?.is_none());
        let mut damaged = crate::tar::tests::gzip(&job_tar(""));
        damaged.pop();
        assert!(crate::read_odbpp_archive(&damaged).is_err());
        Ok(())
    }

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
            assert_eq!(archive_holds_job(&bytes), Ok(true));
            let files = from_archive(&bytes)?.ok_or("no job")?;
            assert_eq!(files.info, INFO);
            assert_eq!(files.matrix, MATRIX);
        }
        Ok(())
    }

    #[test]
    fn a_zip_without_a_job_or_with_two_is_not_one_job() {
        let none = zip(&[File::new("a.gbr", b"G04*")]);
        assert_eq!(archive_holds_job(&none), Ok(false));
        assert!(from_archive(&none).is_ok_and(|f| f.is_none()));
        let deep = job_zip("a/b/");
        assert_eq!(archive_holds_job(&deep), Ok(false));
        let mut two = job_zip("a/");
        two.clear();
        let two = zip(&[
            File::new("a/misc/info", INFO),
            File::new("a/matrix/matrix", MATRIX),
            File::new("b/misc/info", INFO),
            File::new("b/matrix/matrix", MATRIX),
        ]);
        assert!(archive_holds_job(&two).is_err());
        assert_eq!(archive_holds_job(b"PK not really"), Ok(false));
    }

    #[test]
    fn a_matrix_larger_than_the_limit_is_refused() {
        let big = vec![b'#'; odbpp::MAX_MATRIX_BYTES + 1];
        let bytes = zip(&[
            File::new("misc/info", INFO),
            File::new("matrix/matrix", &big),
        ]);
        // The entry is refused by the archive, so the ZIP holds no readable job.
        assert_eq!(archive_holds_job(&bytes), Ok(false));
    }

    #[test]
    fn an_unsafe_name_is_never_a_job_file() {
        let bytes = zip(&[
            File::new("../misc/info", INFO),
            File::new("../matrix/matrix", MATRIX),
        ]);
        assert_eq!(archive_holds_job(&bytes), Ok(false));
    }

    fn job_tar(prefix: &str) -> Vec<u8> {
        crate::tar::tests::tar(&[
            (&format!("{prefix}misc/info"), INFO, b'0'),
            (&format!("{prefix}matrix/matrix"), MATRIX, b'0'),
            (&format!("{prefix}steps/pcb/profile"), b"not read", b'0'),
        ])
    }

    #[test]
    fn a_tar_or_tgz_holds_a_job_at_its_top_or_one_folder_down() -> Result<(), String> {
        for prefix in ["", "job/"] {
            let tar = job_tar(prefix);
            for bytes in [tar.clone(), crate::tar::tests::gzip(&tar)] {
                assert_eq!(archive_holds_job(&bytes), Ok(true));
                let files = from_archive(&bytes)?.ok_or("no job")?;
                assert_eq!(files.info, INFO);
                assert_eq!(files.matrix, MATRIX);
            }
        }
        Ok(())
    }

    #[test]
    fn a_tar_without_a_job_or_with_two_is_not_one_job() {
        let none = crate::tar::tests::tar(&[("a.gbr", b"G04*", b'0')]);
        assert_eq!(archive_holds_job(&none), Ok(false));
        assert!(from_archive(&none).is_ok_and(|f| f.is_none()));
        assert_eq!(archive_holds_job(&job_tar("a/b/")), Ok(false));
        let two = crate::tar::tests::tar(&[
            ("a/misc/info", INFO, b'0'),
            ("a/matrix/matrix", MATRIX, b'0'),
            ("b/misc/info", INFO, b'0'),
            ("b/matrix/matrix", MATRIX, b'0'),
        ]);
        assert!(archive_holds_job(&two).is_err());
    }

    #[test]
    fn a_hostile_tar_holds_no_job() {
        for name in ["../matrix/matrix", "/matrix/matrix"] {
            let bytes = crate::tar::tests::tar(&[("misc/info", INFO, b'0'), (name, MATRIX, b'0')]);
            assert_eq!(archive_holds_job(&bytes), Ok(false), "{name}");
            assert!(from_archive(&bytes).is_err(), "{name}");
        }
        let twice = crate::tar::tests::tar(&[
            ("misc/info", INFO, b'0'),
            ("matrix/matrix", MATRIX, b'0'),
            ("matrix/matrix", b"STEP {\n}\n", b'0'),
        ]);
        assert_eq!(archive_holds_job(&twice), Ok(false));
        assert!(from_archive(&twice).is_err());
        let tgz = crate::tar::tests::gzip(&job_tar(""));
        let cut = tgz.get(..tgz.len() / 2).unwrap_or_default();
        assert_eq!(archive_holds_job(cut), Ok(false));
        assert!(from_archive(cut).is_err());
        let link =
            crate::tar::tests::tar(&[("misc/info", INFO, b'0'), ("matrix/matrix", MATRIX, b'2')]);
        assert_eq!(archive_holds_job(&link), Ok(false));
    }

    #[test]
    fn the_files_of_a_folder_are_bounded_together() -> Result<(), String> {
        use odbpp::Tree;
        let name = format!("odb-folder-together-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        for (name, size) in [("a", 60), ("b", 40), ("c", 1)] {
            std::fs::write(root.join(name), vec![b'#'; size]).map_err(|e| e.to_string())?;
        }
        let size = |tree: &DirTree, name: &str| {
            let read = tree.file(name, 1000).map_err(|e| e.to_string());
            read.map(|bytes| bytes.map(|b| b.len()))
        };
        // Each file counts once, however often it is read.
        let enough = DirTree::new(root.clone(), 101);
        let read: Vec<_> = ["a", "b", "a", "b", "c", "d"]
            .map(|name| size(&enough, name))
            .to_vec();
        let short = DirTree::new(root.clone(), 99);
        let part: Vec<_> = ["a", "b", "a", "c"].map(|name| size(&short, name)).to_vec();
        let own = enough.file("a", 59);
        std::fs::remove_dir_all(&root).map_err(|e| e.to_string())?;
        let sizes = [Some(60), Some(40), Some(60), Some(40), Some(1), None];
        assert_eq!(read, sizes.map(Ok).to_vec());
        // A file past the limit is refused, and takes nothing from the ones after it.
        assert!(
            matches!(&part[1], Err(e) if e.contains("too large together")),
            "{part:?}"
        );
        assert_eq!(
            (&part[0], &part[2], &part[3]),
            (&Ok(Some(60)), &Ok(Some(60)), &Ok(Some(1)))
        );
        // A file over its own limit says so.
        assert!(matches!(own, Err(board_model::ReadError::TooLarge { .. })));
        Ok(())
    }

    #[test]
    fn the_files_of_a_zip_are_bounded_together() -> Result<(), String> {
        use odbpp::Tree;
        let bytes = zip(&[
            File::new("job/a", &[b'#'; 60]),
            File::new("job/b", &[b'#'; 40]),
            File::new("job/c", b"#"),
            File::new("job/c", b"not the first"),
        ]);
        let archive = crate::zip::open(&bytes, MAX_ZIP_ENTRIES, 1000)?;
        let tree = |most| ArchiveTree::new(&archive, "job/".into(), most);
        let size = |tree: &ArchiveTree, name: &str| {
            let read = tree.file(name, 1000).map_err(|e| e.to_string());
            read.map(|bytes| bytes.map(|b| b.len()))
        };
        // Each file counts once, however often it is read.
        let enough = tree(101);
        for _ in 0..3 {
            assert_eq!(size(&enough, "a"), Ok(Some(60)));
            assert_eq!(size(&enough, "b"), Ok(Some(40)));
            assert_eq!(size(&enough, "c"), Ok(Some(1)));
        }
        assert_eq!(size(&enough, "d"), Ok(None));
        let short = tree(99);
        assert_eq!(size(&short, "a"), Ok(Some(60)));
        let refused = size(&short, "b");
        assert!(
            matches!(&refused, Err(e) if e.contains("too large together")),
            "{refused:?}"
        );
        // Nothing is left now, and what was read already still is.
        assert!(size(&short, "c").is_err());
        assert_eq!(size(&short, "a"), Ok(Some(60)));
        // A file over its own limit says so.
        let own = tree(1000).file("a", 59);
        assert!(matches!(own, Err(board_model::ReadError::TooLarge { .. })));
        Ok(())
    }
}
