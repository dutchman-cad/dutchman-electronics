//! Finds a LibrePCB project (a folder, one of its files, or a `.lppz` archive) and hands the
//! `librepcb` crate its files one at a time, by path from the project's folder, with every size
//! bounded.
use std::cell::Cell;
use std::io::Read;
use std::path::{Path, PathBuf};

use board_model::{LayerListing, Note, ReadError, ReadOutcome, Severity, MAX_INPUT_BYTES};

/// The most ZIP entries looked at.
const MAX_ZIP_ENTRIES: usize = 100_000;

/// True when `dir/rel` is a regular file reached without a symbolic link below `dir`.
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

/// A project's folder, and its board when the path names one.
struct Place {
    root: PathBuf,
    board: Option<String>,
}

/// The project that a folder or one of its files stands for: the folder itself, its `.lpp` file,
/// or the `board.lp` of one of its boards. `None` for any other path.
fn locate(path: &Path) -> Option<Place> {
    let holds = |root: &Path| is_plain_file(root, librepcb::VERSION_PATH);
    if path.is_dir() {
        return holds(path).then(|| Place {
            root: path.to_path_buf(),
            board: None,
        });
    }
    // The folder of a bare file name is written as an empty path.
    let folder = |p: &Path| match p.parent() {
        Some(up) if up.as_os_str().is_empty() => Some(PathBuf::from(".")),
        up => up.map(Path::to_path_buf),
    };
    if crate::extension_of(path).as_deref() == Some("lpp") {
        let root = folder(path)?;
        return holds(&root).then_some(Place { root, board: None });
    }
    if path.file_name()? != "board.lp" {
        return None;
    }
    // From inside its folder a board's path may be too short to show the project.
    let whole = path.canonicalize().ok()?;
    let own = whole.parent()?;
    let boards = own.parent().filter(|b| b.ends_with("boards"))?;
    let root = boards.parent()?;
    let name = own.file_name()?.to_str()?;
    holds(root).then(|| Place {
        root: root.to_path_buf(),
        board: Some(format!("boards/{name}/board.lp")),
    })
}

/// The project's folder for a path that [`locate`] knows.
pub(crate) fn root_of(path: &Path) -> Option<PathBuf> {
    locate(path).map(|p| p.root)
}

fn unreadable(rel: &str, why: &str) -> ReadError {
    ReadError::Invalid(format!("cannot read {rel}: {why}"))
}

/// What all files read from one project may add up to. A project's reader asks for a file at most
/// twice.
struct Left(Cell<usize>);

impl Left {
    fn new() -> Self {
        Self(Cell::new(MAX_INPUT_BYTES))
    }

    fn take(&self, rel: &str, n: usize) -> Result<(), ReadError> {
        let left = self
            .0
            .get()
            .checked_sub(n)
            .ok_or_else(|| unreadable(rel, "the project's files are too large together"))?;
        self.0.set(left);
        Ok(())
    }
}

/// A project folder: only plain files reached without a symbolic link, by paths of plain parts.
struct Folder {
    root: PathBuf,
    left: Left,
}

impl librepcb::Tree for Folder {
    fn file(&self, rel: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        let safe = rel
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != ".." && !p.contains(['\\', ':']));
        if !safe || !is_plain_file(&self.root, rel) {
            return Ok(None);
        }
        let most = most.min(self.left.0.get());
        let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
        let mut bytes = Vec::new();
        std::fs::File::open(self.root.join(rel))
            .and_then(|f| f.take(limit).read_to_end(&mut bytes))
            .map_err(|e| unreadable(rel, &e.to_string()))?;
        if bytes.len() > most {
            return Err(ReadError::TooLarge { bytes: bytes.len() });
        }
        self.left.take(rel, bytes.len())?;
        Ok(Some(bytes))
    }
}

/// A project in a `.lppz` archive, with its files at the root of the ZIP.
struct Zipped<'a> {
    archive: crate::zip::Archive<'a>,
    left: Left,
}

impl librepcb::Tree for Zipped<'_> {
    fn file(&self, rel: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        let entry = self
            .archive
            .entries
            .iter()
            .find(|e| !e.folder && e.name == rel);
        let Some(entry) = entry else {
            return Ok(None);
        };
        if let Some(why) = &entry.refused {
            return Err(unreadable(rel, why));
        }
        let most = most.min(self.left.0.get());
        match self.archive.read(entry, most) {
            Ok(bytes) => {
                self.left.take(rel, bytes.len())?;
                Ok(Some(bytes))
            }
            Err(crate::zip::Fail::TooLarge) => Err(ReadError::TooLarge { bytes: most }),
            Err(crate::zip::Fail::Damaged(why)) => Err(unreadable(rel, &why)),
        }
    }
}

/// The project in the bytes of a ZIP; `Ok(None)` when they hold none. An archive that is not well
/// formed holds none as far as this format is concerned: the Gerber reader reports it.
fn zipped(bytes: &[u8]) -> Result<Option<Zipped<'_>>, String> {
    if !crate::zip::is_zip(bytes) {
        return Ok(None);
    }
    let limit = u64::try_from(librepcb::MAX_FILE_BYTES).unwrap_or(u64::MAX);
    let Ok(archive) = crate::zip::open(bytes, MAX_ZIP_ENTRIES, limit) else {
        return Ok(None);
    };
    let holds = archive
        .entries
        .iter()
        .any(|e| !e.folder && e.name == librepcb::VERSION_PATH);
    if !holds {
        return Ok(None);
    }
    if archive.total > archive.entries.len() {
        return Err(format!(
            "the archive holds more than {MAX_ZIP_ENTRIES} entries"
        ));
    }
    Ok(Some(Zipped {
        archive,
        left: Left::new(),
    }))
}

/// True when the bytes of an archive hold a project.
pub(crate) fn archive_holds_project(bytes: &[u8]) -> bool {
    !matches!(zipped(bytes), Ok(None))
}

/// Runs `f` on the files of the project that a path holds, with the board to read: the one that
/// `board` names, or else the one that the path does. `Ok(None)` when the path holds no project.
fn with_project<T>(
    path: &Path,
    board: Option<&str>,
    f: impl FnOnce(&dyn librepcb::Tree, Option<&str>) -> Result<T, ReadError>,
) -> Result<Option<T>, String> {
    let named = |e: ReadError| format!("{}: {e}", path.display());
    if let Some(place) = locate(path) {
        let tree = Folder {
            root: place.root,
            left: Left::new(),
        };
        return f(&tree, board.or(place.board.as_deref()))
            .map(Some)
            .map_err(named);
    }
    if path.is_dir() || !starts_as_zip(path) {
        return Ok(None);
    }
    let bytes = crate::package::read_file(path)?;
    let Some(tree) = zipped(&bytes)? else {
        return Ok(None);
    };
    f(&tree, board).map(Some).map_err(named)
}

fn starts_as_zip(path: &Path) -> bool {
    let mut head = Vec::new();
    let opened = std::fs::File::open(path).and_then(|f| f.take(512).read_to_end(&mut head));
    opened.is_ok() && crate::zip::is_zip(&head)
}

/// True when `path` is a LibrePCB project.
pub(crate) fn is_project(path: &Path) -> bool {
    matches!(with_project(path, None, |_, _| Ok(())), Ok(Some(())))
}

/// The board of the project that a path holds; `Ok(None)` when it holds none.
pub(crate) fn read(path: &Path, board: Option<&str>) -> Result<Option<ReadOutcome>, String> {
    with_project(path, board, librepcb::read_project)
}

/// The selected board's name, separate from the project's name.
pub(crate) fn board_name(path: &Path, board: Option<&str>) -> Result<Option<String>, String> {
    with_project(path, board, librepcb::board_name)
}

/// The layers of that board, as `layers` lists them.
pub(crate) fn layers_of(
    path: &Path,
    board: Option<&str>,
) -> Result<Option<Vec<LayerListing>>, String> {
    with_project(path, board, librepcb::layers)
}

/// Reads an archived project without touching the file system.
pub(crate) fn read_archive(
    bytes: &[u8],
    board: Option<&str>,
) -> Result<Option<ReadOutcome>, String> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!("archive is larger than {MAX_INPUT_BYTES} bytes"));
    }
    let Some(tree) = zipped(bytes)? else {
        return Ok(None);
    };
    librepcb::read_project(&tree, board)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Takes the drawings on solder paste out of a board, for a package: it does not draw the paste
/// of pads either. A conversion keeps them.
pub(crate) fn without_paste(mut outcome: ReadOutcome) -> ReadOutcome {
    use board_model::{Graphic, LayerKind};
    let board = &mut outcome.board;
    let paste: Vec<bool> = board
        .layers
        .iter()
        .map(|l| l.kind == LayerKind::Paste)
        .collect();
    let is_paste = |layer: usize| paste.get(layer).copied().unwrap_or(false);
    let before = board.graphics.len().saturating_add(board.texts.len());
    board.graphics.retain(|g| {
        let (Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }
        | Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }) = g;
        !is_paste(*layer)
    });
    board.texts.retain(|t| !is_paste(t.layer));
    let after = board.graphics.len().saturating_add(board.texts.len());
    let dropped = before.saturating_sub(after);
    if dropped > 0 {
        outcome.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("LibrePCB: {dropped} drawing(s) on solder paste are omitted"),
        });
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::write::{zip, File};

    /// A test project of the reader's own crate.
    fn board(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../librepcb/tests/boards")
            .join(name)
    }

    /// The files of a project folder, by their path in it.
    fn files(root: &Path, below: &str, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(root.join(below)).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let rel = if below.is_empty() {
                name
            } else {
                format!("{below}/{name}")
            };
            if entry.path().is_dir() {
                files(root, &rel, out);
            } else {
                out.push((rel, std::fs::read(entry.path()).unwrap()));
            }
        }
    }

    #[test]
    fn every_path_to_a_project_gives_its_board() {
        let root = board("version-2");
        let by_folder = read(&root, None).unwrap().unwrap();
        for path in ["version-2.lpp", "boards/main/board.lp"] {
            let one = read(&root.join(path), None).unwrap().unwrap();
            assert_eq!(one.board, by_folder.board, "{path}");
        }
        for path in ["circuit/circuit.lp", "README.txt", "boards"] {
            assert!(read(&root.join(path), None).unwrap().is_none(), "{path}");
        }
        assert!(is_project(&root) && !is_project(&root.join("boards")));
        assert_eq!(root_of(&root), Some(root));
    }

    #[test]
    fn an_archive_is_the_same_project() {
        let root = board("version-2");
        let mut held = Vec::new();
        files(&root, "", &mut held);
        let entries: Vec<File> = held.iter().map(|(n, b)| File::new(n, b)).collect();
        let bytes = zip(&entries);
        assert!(archive_holds_project(&bytes));
        let zipped = read_archive(&bytes, None).unwrap().unwrap();
        assert_eq!(zipped.board, read(&root, None).unwrap().unwrap().board);
        // A ZIP without the version file is someone else's.
        let other = zip(&[File::new("top.gbr", b"%FSLAX46Y46*%")]);
        assert!(!archive_holds_project(&other));
        assert!(read_archive(&other, None).unwrap().is_none());
    }

    #[test]
    fn a_project_with_two_boards_asks_which() {
        let root = board("version-1");
        let e = read(&root, None).unwrap_err();
        assert!(e.contains("--board") && e.contains("second"), "{e}");
        assert!(read(&root, Some("second")).unwrap().is_some());
        let e = read(&root, Some("third")).unwrap_err();
        assert!(e.contains("third"), "{e}");
        // The board's own file says which.
        let own = root.join("boards/second/board.lp");
        assert!(read(&own, None).unwrap().is_some());
    }
}
