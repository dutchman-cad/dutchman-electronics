//! Puts several finished files in place so that all of them arrive or none, and a file that was
//! there before is never lost.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The most names tried for the copy of a file that is being replaced.
const MOST_NAMES: u32 = 100;

/// Why the files were not put in place.
#[derive(Debug)]
pub struct Unplaced {
    /// The file that failed, counted from 0.
    pub at: usize,
    pub error: io::Error,
    /// Files that could not be put back: the destination, and where its old content is now.
    pub stranded: Vec<(PathBuf, PathBuf)>,
}

impl Unplaced {
    /// Where the old content of each stranded file is, to end an error message with. Empty when
    /// every file is as it was.
    pub fn stranded_words(&self) -> String {
        self.stranded
            .iter()
            .map(|(was, now)| format!("; what {} held is now in {}", was.display(), now.display()))
            .collect()
    }
}

/// The old content of a destination, kept until every new file is in place.
struct Kept {
    at: PathBuf,
    /// The file was renamed away. Otherwise `at` is a second name of it, and it is still in place.
    moved: bool,
}

/// Puts each staged file (the first path) at its destination (the second) with `place`, in
/// order. With `replace`, what a destination held is kept under another name in the same folder
/// until all are placed; on a failure it goes back, and new files are removed.
pub fn put_in_place(
    files: &[(&Path, &Path)],
    replace: bool,
    mut place: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), Unplaced> {
    // For each destination reached: what it held, and whether the new file is there.
    let mut done: Vec<(&Path, Option<Kept>, bool)> = Vec::new();
    let mut failed = None;
    for (at, &(staged, target)) in files.iter().enumerate() {
        let kept = match replace.then(|| keep(target)).transpose() {
            Ok(kept) => kept.flatten(),
            Err(error) => {
                failed = Some((at, error));
                break;
            }
        };
        let placed = place(staged, target);
        done.push((target, kept, placed.is_ok()));
        if let Err(error) = placed {
            failed = Some((at, error));
            break;
        }
    }
    let Some((at, error)) = failed else {
        for kept in done.into_iter().filter_map(|(_, kept, _)| kept) {
            // Every new file is in place; a copy that stays behind loses nothing.
            let _ = fs::remove_file(kept.at);
        }
        return Ok(());
    };
    let mut stranded = Vec::new();
    for (target, kept, placed) in done.into_iter().rev() {
        match kept {
            Some(kept) if placed || kept.moved => {
                if fs::rename(&kept.at, target).is_err() {
                    stranded.push((target.to_path_buf(), kept.at));
                }
            }
            // Still in place: only its second name goes.
            Some(kept) => {
                let _ = fs::remove_file(kept.at);
            }
            None if placed => {
                let _ = fs::remove_file(target);
            }
            None => {}
        }
    }
    Err(Unplaced {
        at,
        error,
        stranded,
    })
}

/// Keeps what `target` holds under a free name beside it; `None` when there is nothing.
fn keep(target: &Path) -> io::Result<Option<Kept>> {
    let Ok(found) = fs::symlink_metadata(target) else {
        return Ok(None);
    };
    if found.is_dir() {
        return Err(io::Error::other("it is a folder, not a file"));
    }
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::other("not a file name"))?;
    for n in 0..MOST_NAMES {
        let mut other = std::ffi::OsString::from(".");
        other.push(name);
        other.push(format!(".{}.{n}.old", std::process::id()));
        let at = target.with_file_name(other);
        if fs::symlink_metadata(&at).is_ok() {
            continue;
        }
        // A second name leaves the file where it is until the new one takes its place. A
        // symbolic link is moved instead: some systems would link what it points at.
        if found.is_file() {
            match fs::hard_link(target, &at) {
                Ok(()) => return Ok(Some(Kept { at, moved: false })),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => {}
            }
        }
        // Takes the name first, so that the rename replaces nothing of the user's.
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&at)
        {
            Ok(taken) => drop(taken),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        if let Err(e) = fs::rename(target, &at) {
            let _ = fs::remove_file(&at);
            return Err(e);
        }
        return Ok(Some(Kept { at, moved: true }));
    }
    Err(io::Error::other("no free name to keep the old file under"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_failure_puts_every_old_file_back_and_removes_the_new_ones() {
        let dir = std::env::temp_dir().join(format!("board-core-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let [old, new, last] = ["old", "new", "last"].map(|n| dir.join(n));
        let staged = ["a", "b", "c"].map(|n| dir.join(n));
        fs::write(&old, b"mine").unwrap();
        fs::write(&last, b"mine too").unwrap();
        for path in &staged {
            fs::write(path, b"theirs").unwrap();
        }
        let files = [
            (staged[0].as_path(), old.as_path()),
            (staged[1].as_path(), new.as_path()),
            (staged[2].as_path(), last.as_path()),
        ];
        // The last one fails, as a locked file does.
        let failed = put_in_place(&files, true, |from, to| {
            if to == last {
                return Err(io::Error::other("busy"));
            }
            fs::rename(from, to)
        })
        .unwrap_err();
        assert_eq!((failed.at, failed.stranded.len()), (2, 0));
        assert_eq!(fs::read(&old).unwrap(), b"mine");
        assert_eq!(fs::read(&last).unwrap(), b"mine too");
        assert!(!new.exists());
        // The three originals' folder holds the two old files and the unplaced staged one.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);

        for path in &staged {
            fs::write(path, b"theirs").unwrap();
        }
        put_in_place(&files, true, |from, to| fs::rename(from, to)).unwrap();
        assert_eq!(fs::read(&old).unwrap(), b"theirs");
        assert_eq!(fs::read(&last).unwrap(), b"theirs");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        fs::remove_dir_all(&dir).unwrap();
    }
}
