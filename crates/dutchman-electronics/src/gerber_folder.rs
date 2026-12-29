//! Pick a regular layer or job file when a command is given a Gerber folder. Gathering and
//! board selection stay in the existing set reader; in particular, duplicate roles are not
//! resolved by choosing an entry.

use std::io::Read;
use std::path::{Path, PathBuf};

pub(crate) fn entry(folder: &Path) -> Result<PathBuf, String> {
    let entries =
        std::fs::read_dir(folder).map_err(|e| format!("cannot list {}: {e}", folder.display()))?;
    let mut layers = Vec::new();
    let mut jobs = Vec::new();
    // Also bound folders full of unrelated files. We do not descend into subfolders or follow
    // symbolic links to choose a file.
    const MAX_ENTRIES: usize = 10_000;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(format!(
                "{} holds more than {MAX_ENTRIES} entries; give a Gerber file's path",
                folder.display()
            ));
        }
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", folder.display()))?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let mut head = Vec::new();
        let file = std::fs::File::open(entry.path()).map_err(|e| e.to_string())?;
        file.take(4096)
            .read_to_end(&mut head)
            .map_err(|e| e.to_string())?;
        match gerber::set_file_kind(&head) {
            Some(gerber::SetFileKind::Job) => jobs.push(entry.path()),
            Some(gerber::SetFileKind::Layer { .. }) => layers.push(entry.path()),
            _ => {}
        }
        if jobs.len().saturating_add(layers.len()) > gerber::MAX_SET_FILES {
            return Err(format!(
                "more than {} Gerber files in {}",
                gerber::MAX_SET_FILES,
                folder.display()
            ));
        }
    }
    if jobs.len() > 1 {
        return Err(format!(
            "{} holds more than one Gerber job file; give one file's path",
            folder.display()
        ));
    }
    layers.sort();
    jobs.pop()
        .or_else(|| layers.into_iter().next())
        .ok_or_else(|| {
            format!(
                "cannot read {}: the folder holds no Gerber job or layer file",
                folder.display()
            )
        })
}
