//! A Gerber set is a folder: the job file or layer file `read` was given, and the other fab files
//! beside it. This gathers them for [`gerber::read_set`], which knows nothing of files.
//!
//! Only regular files directly in that folder are taken: no subfolders, and no symbolic link is
//! followed. Each file's first bytes are looked at; only job, layer and drill files are read in
//! full, at most [`gerber::MAX_SET_FILES`] of them and [`MAX_INPUT_BYTES`] together.

use std::io::Read;
use std::path::Path;

use board_model::{Note, ReadOutcome, Severity, MAX_INPUT_BYTES};
use gerber::SetFile;

/// How many bytes of each file are looked at to tell whether it belongs to the set.
const HEAD: usize = 4096;

/// Reads the set `entry` belongs to; `bytes` are the entry's own, already read.
pub(crate) fn read(entry: &Path, bytes: &[u8]) -> Result<ReadOutcome, String> {
    let name = entry
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} names no file", entry.display()))?;
    let folder = match entry.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let mut files = vec![SetFile {
        name: name.clone(),
        bytes: bytes.to_vec(),
    }];
    let mut total = bytes.len();
    let mut skipped: Vec<String> = Vec::new();
    let listing = std::fs::read_dir(folder)
        .map_err(|e| format!("cannot list the folder {}: {e}", folder.display()))?;
    let mut entries: Vec<_> = listing.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let other = e.file_name().to_string_lossy().into_owned();
        if other == name {
            continue;
        }
        // `symlink_metadata` does not follow a link: a link is neither a file nor a folder here.
        let Ok(meta) = std::fs::symlink_metadata(e.path()) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let Ok(mut file) = std::fs::File::open(e.path()) else {
            skipped.push(format!("{other} (cannot be opened)"));
            continue;
        };
        let mut head = vec![0u8; HEAD];
        let n = read_up_to(&mut file, &mut head);
        head.truncate(n);
        if !gerber::is_set_file(&head) {
            continue;
        }
        if files.len() >= gerber::MAX_SET_FILES {
            skipped.push(format!(
                "{other} (more than {} files)",
                gerber::MAX_SET_FILES
            ));
            continue;
        }
        let size = usize::try_from(meta.len()).unwrap_or(usize::MAX);
        if total.saturating_add(size) > MAX_INPUT_BYTES {
            skipped.push(format!(
                "{other} (the set would pass {MAX_INPUT_BYTES} bytes)"
            ));
            continue;
        }
        let mut rest = Vec::new();
        let limit = u64::try_from(MAX_INPUT_BYTES - total).unwrap_or(u64::MAX);
        if file.take(limit).read_to_end(&mut rest).is_err() {
            skipped.push(format!("{other} (cannot be read)"));
            continue;
        }
        head.extend(rest);
        total = total.saturating_add(head.len());
        files.push(SetFile {
            name: other,
            bytes: head,
        });
    }
    let mut outcome = gerber::read_set(&name, &files).map_err(|e| e.to_string())?;
    if !skipped.is_empty() {
        outcome.notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "files beside {name} that were not read: {}",
                skipped.join(", ")
            ),
        });
    }
    Ok(outcome)
}

fn read_up_to(file: &mut std::fs::File, buf: &mut [u8]) -> usize {
    let mut n = 0;
    while n < buf.len() {
        match file.read(buf.get_mut(n..).unwrap_or_default()) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    n
}
