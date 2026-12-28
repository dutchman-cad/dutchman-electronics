//! A Gerber set is a folder, or a ZIP of fab outputs; this gathers its files for
//! [`gerber::read_set`], which knows nothing of files or archives.
//!
//! **A folder:** the job file or layer file `read` was given, and the other fab files beside it.
//! Only regular files directly in that folder are taken: no subfolders, and no symbolic link is
//! followed. Each file's first bytes are looked at; only job, layer, and drill files, test
//! netlists, and placement files are read in full, at most [`gerber::MAX_SET_FILES`] of them and
//! [`MAX_INPUT_BYTES`] together.
//!
//! **A ZIP** (read from memory, nothing is written to disk) has no file the user named, so the
//! entry is picked by content: the one Gerber job file; with none, the layer files of one
//! board, told apart by folder and `.ProjectId`. A plain set, whose files state no
//! `.FileFunction`, gets its roles from their names, as in a folder. Anything else is
//! an error that lists what was found, and `--entry NAME` (a path inside the ZIP, or a file name
//! found once) picks the entry by hand. The set is then the fab files in the entry's folder, as on
//! disk; other folders holding fab files are left out with an Info note naming them. At most
//! [`gerber::MAX_SET_FILES`] entries are looked at, and at most [`MAX_INPUT_BYTES`] are inflated
//! in all, counted while inflating. Entries that are encrypted, compressed other than stored or
//! deflate, or whose names would leave the archive are not read, with a note; an archive whose
//! structure does not hold together (see [`crate::zip`]) or whose fab file fails its CRC-32 is
//! refused.

use std::io::Read;
use std::path::Path;

use board_model::{Note, ReadOutcome, Severity, MAX_INPUT_BYTES};
use gerber::{SetFile, SetFileKind};

use crate::zip::{self, Archive, Fail};

/// How many bytes of each file are looked at to tell whether it belongs to the set.
const HEAD: usize = 4096;

/// The most names an error or note lists.
const MAX_LISTED: usize = 20;
/// The most entries that may turn out larger than the archive says and than the room left. Each is
/// inflated until that room is full, so the files after them are not tried.
const MAX_UNDERSTATED: usize = 4;

/// Reads the set `entry` belongs to; `bytes` are the entry's own, already read. When the bytes
/// are a ZIP, the set is read from it, and `zip_entry` may name its entry.
type SetProcessor<'a> =
    dyn Fn(&str, &[SetFile]) -> Result<ReadOutcome, board_model::ReadError> + 'a;

pub(crate) fn read(
    entry: &Path,
    bytes: &[u8],
    zip_entry: Option<&str>,
) -> Result<ReadOutcome, String> {
    read_with(entry, bytes, zip_entry, &gerber::read_set)
}

pub(crate) fn read_with(
    entry: &Path,
    bytes: &[u8],
    zip_entry: Option<&str>,
    process: &SetProcessor<'_>,
) -> Result<ReadOutcome, String> {
    if crate::is_archive(bytes) {
        return read_zip_with(&shown(entry), bytes, zip_entry, MAX_INPUT_BYTES, process);
    }
    if let Some(name) = zip_entry {
        return Err(format!(
            "--entry {name} picks a file inside a ZIP, but {} is not a ZIP",
            entry.display()
        ));
    }
    read_folder(entry, bytes, process)
}

fn shown(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn read_folder(
    entry: &Path,
    bytes: &[u8],
    process: &SetProcessor<'_>,
) -> Result<ReadOutcome, String> {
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
    let mut outcome = process(&name, &files).map_err(|e| e.to_string())?;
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

/// One file of a ZIP that could be read, with what its first bytes say it is.
struct Found {
    /// Its index in the archive's entries.
    index: usize,
    /// The whole name inside the ZIP.
    path: String,
    kind: Option<SetFileKind>,
    project: Option<String>,
}

impl Found {
    /// The folder part of the name, with its last `/`; empty at the top of the ZIP.
    fn folder(&self) -> &str {
        folder_of(&self.path)
    }

    fn file(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

fn folder_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(at) => path.get(..=at).unwrap_or_default(),
        None => "",
    }
}

/// A folder as a note names it.
fn folder_name(folder: &str) -> String {
    if folder.is_empty() {
        "the top of the ZIP".into()
    } else {
        folder.to_string()
    }
}

/// Names for an error or note, at most [`MAX_LISTED`] and how many more.
fn listed<S: AsRef<str>>(names: &[S]) -> String {
    let mut text: Vec<&str> = names.iter().take(MAX_LISTED).map(AsRef::as_ref).collect();
    let more;
    if names.len() > MAX_LISTED {
        more = format!("{} more", names.len() - MAX_LISTED);
        text.push(&more);
    }
    board_model::english_list(&text, board_model::Conjunction::And)
}

/// Why no entry could be picked.
#[derive(Debug, PartialEq)]
pub(crate) enum NoEntry {
    /// The ZIP does not hold together.
    Broken(String),
    /// It holds no job file and no layer file to enter by: not a Gerber set.
    NotASet(String),
    /// It holds more than one candidate; `--entry` must pick one.
    Choose(String),
}

impl NoEntry {
    fn message(self) -> String {
        match self {
            Self::Broken(m) | Self::NotASet(m) | Self::Choose(m) => m,
        }
    }
}

/// What a look through a ZIP found.
struct Survey<'a> {
    archive: Archive<'a>,
    found: Vec<Found>,
    /// Entries not read, each with the reason.
    refused: Vec<String>,
    /// Bytes inflated so far.
    used: usize,
}

/// Opens a ZIP and looks at the first bytes of every entry it holds.
fn survey<'a>(shown: &str, bytes: &'a [u8], limit: usize) -> Result<Survey<'a>, NoEntry> {
    let archive = if crate::tar::is_tar(bytes) {
        crate::tar::open(bytes, gerber::MAX_SET_FILES, limit)
    } else {
        zip::open(
            bytes,
            gerber::MAX_SET_FILES,
            u64::try_from(limit).unwrap_or(u64::MAX),
        )
    }
    .map_err(|e| {
        let kind = if crate::tar::is_tar(bytes) {
            "tar/gzip archive"
        } else {
            "ZIP"
        };
        NoEntry::Broken(format!("{shown} is not a {kind} that can be read: {e}"))
    })?;
    let mut found = Vec::new();
    let mut refused = Vec::new();
    let mut used = 0usize;
    let mut seen = std::collections::BTreeSet::new();
    for (index, entry) in archive.entries.iter().enumerate() {
        if !seen.insert(entry.name.as_str()) {
            return Err(NoEntry::Broken(format!(
                "{shown} is not a ZIP that can be read: it holds {} twice",
                entry.name
            )));
        }
        if entry.folder {
            continue;
        }
        if let Some(why) = &entry.refused {
            refused.push(format!("{} ({why})", entry.name));
            continue;
        }
        let head = match archive.head(entry, HEAD.min(limit.saturating_sub(used))) {
            Ok(head) => head,
            Err(Fail::Damaged(why)) => {
                refused.push(format!("{} ({why})", entry.name));
                continue;
            }
            Err(Fail::TooLarge) => {
                refused.push(format!("{} (too large)", entry.name));
                continue;
            }
        };
        used = used.saturating_add(head.len());
        let kind = gerber::set_file_kind(&head);
        let project = match kind {
            Some(SetFileKind::Layer { .. }) => gerber::layer_project(&head),
            _ => None,
        };
        found.push(Found {
            index,
            path: entry.name.clone(),
            kind,
            project,
        });
    }
    Ok(Survey {
        archive,
        found,
        refused,
        used,
    })
}

/// Picks the entry of the set in a surveyed ZIP: `wanted` when given, else the one job file,
/// else the one board's layer files. Returns its index in `found`.
fn pick(shown: &str, survey: &Survey<'_>, wanted: Option<&str>) -> Result<usize, NoEntry> {
    let found = &survey.found;
    if let Some(wanted) = wanted {
        let by_path: Vec<usize> = (0..found.len())
            .filter(|i| found.get(*i).is_some_and(|f| f.path == wanted))
            .collect();
        let by_name: Vec<usize> = (0..found.len())
            .filter(|i| found.get(*i).is_some_and(|f| f.file() == wanted))
            .collect();
        return match (by_path.as_slice(), by_name.as_slice()) {
            ([one], _) | ([], [one]) => Ok(*one),
            ([], []) => {
                let not_read = survey
                    .refused
                    .iter()
                    .find(|r| r.starts_with(wanted))
                    .map(|r| format!(" ({r} is not read)"))
                    .unwrap_or_default();
                let all: Vec<&str> = found.iter().map(|f| f.path.as_str()).collect();
                Err(NoEntry::NotASet(format!(
                    "{shown} holds no file {wanted}{not_read}; it holds {}",
                    listed(&all)
                )))
            }
            (_, many) => {
                let paths: Vec<&str> = many
                    .iter()
                    .filter_map(|i| found.get(*i).map(|f| f.path.as_str()))
                    .collect();
                Err(NoEntry::Choose(format!(
                    "{shown} holds {} files named {wanted} ({}); give --entry the path inside \
                     the ZIP",
                    paths.len(),
                    listed(&paths)
                )))
            }
        };
    }
    let jobs: Vec<usize> = (0..found.len())
        .filter(|i| {
            found
                .get(*i)
                .is_some_and(|f| f.kind == Some(SetFileKind::Job))
        })
        .collect();
    match jobs.as_slice() {
        [one] => return Ok(*one),
        [] => {}
        many => {
            let paths: Vec<&str> = many
                .iter()
                .filter_map(|i| found.get(*i).map(|f| f.path.as_str()))
                .collect();
            return Err(NoEntry::Choose(format!(
                "{shown} holds {} Gerber job files ({}); choose one with --entry NAME",
                paths.len(),
                listed(&paths)
            )));
        }
    }
    // No job file: the layer files that can enter a set, one board per folder and
    // `.ProjectId`. In a folder where some files state a `.ProjectId`, those without one are
    // read with whichever board is entered, as `gerber::read_set` does, so they make no board
    // of their own.
    let layers: Vec<usize> = (0..found.len())
        .filter(|i| {
            found
                .get(*i)
                .is_some_and(|f| matches!(f.kind, Some(SetFileKind::Layer { .. })))
        })
        .collect();
    let mut boards: Vec<(String, Option<String>, Vec<usize>)> = Vec::new();
    for &i in &layers {
        let Some(f) = found.get(i) else { continue };
        let folder_has_ids = layers.iter().any(|j| {
            found
                .get(*j)
                .is_some_and(|g| g.folder() == f.folder() && g.project.is_some())
        });
        if folder_has_ids && f.project.is_none() {
            continue;
        }
        let key = (f.folder().to_string(), f.project.clone());
        match boards
            .iter_mut()
            .find(|(d, p, _)| (d, p) == (&key.0, &key.1))
        {
            Some((_, _, files)) => files.push(i),
            None => boards.push((key.0, key.1, vec![i])),
        }
    }
    match boards.as_slice() {
        [(_, _, files)] => files
            .first()
            .copied()
            .ok_or_else(|| NoEntry::NotASet(format!("{shown} holds no Gerber set"))),
        [] => {
            let all: Vec<&str> = found.iter().map(|f| f.path.as_str()).collect();
            let what = if all.is_empty() {
                "no file that can be read".to_string()
            } else {
                listed(&all)
            };
            let refused = if survey.refused.is_empty() {
                String::new()
            } else {
                format!("; not read: {}", listed(&survey.refused))
            };
            Err(NoEntry::NotASet(format!(
                "{shown} is not a Gerber set: it holds no Gerber job file and no Gerber \
                 layer file; it holds {what}{refused}"
            )))
        }
        many => {
            let described: Vec<String> = many
                .iter()
                .map(|(folder, project, files)| {
                    let id = project
                        .as_deref()
                        .map(|p| format!(".ProjectId {p}"))
                        .unwrap_or_else(|| "no .ProjectId".into());
                    let first = files
                        .first()
                        .and_then(|i| found.get(*i))
                        .map(|f| f.path.as_str())
                        .unwrap_or_default();
                    format!(
                        "{} with {id} ({} layer files, such as {first})",
                        folder_name(folder),
                        files.len()
                    )
                })
                .collect();
            Err(NoEntry::Choose(format!(
                "{shown} holds no Gerber job file and the layer files of {} boards: {}; \
                 choose one with --entry NAME",
                many.len(),
                listed(&described)
            )))
        }
    }
}

/// Picks the entry of a ZIP's set, for `detect`: the entry's path inside the ZIP.
pub(crate) fn zip_entry(bytes: &[u8]) -> Result<String, NoEntry> {
    let survey = survey("the ZIP", bytes, MAX_INPUT_BYTES)?;
    let at = pick("the ZIP", &survey, None)?;
    Ok(survey
        .found
        .get(at)
        .map(|f| f.path.clone())
        .unwrap_or_default())
}

/// Reads the set in a ZIP; `limit` is the most bytes inflated in all.
#[cfg(test)]
fn read_zip(
    shown: &str,
    bytes: &[u8],
    wanted: Option<&str>,
    limit: usize,
) -> Result<ReadOutcome, String> {
    read_zip_with(shown, bytes, wanted, limit, &gerber::read_set)
}
fn read_zip_with(
    shown: &str,
    bytes: &[u8],
    wanted: Option<&str>,
    limit: usize,
    process: &SetProcessor<'_>,
) -> Result<ReadOutcome, String> {
    let survey = survey(shown, bytes, limit).map_err(NoEntry::message)?;
    let at = pick(shown, &survey, wanted).map_err(NoEntry::message)?;
    let found = &survey.found;
    let entry = found
        .get(at)
        .ok_or_else(|| format!("{shown} holds no Gerber set"))?;
    let folder = entry.folder();
    // The set: the entry first, then the other fab files of its folder by name, as on disk.
    let mut members: Vec<&Found> = found
        .iter()
        .filter(|f| f.index != entry.index && f.folder() == folder && f.kind.is_some())
        .collect();
    members.sort_by(|a, b| a.file().cmp(b.file()));
    members.insert(0, entry);
    let mut used = survey.used;
    let mut files: Vec<SetFile> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut understated = 0usize;
    for f in members {
        let Some(e) = survey.archive.entries.get(f.index) else {
            continue;
        };
        if understated >= MAX_UNDERSTATED {
            skipped.push(format!(
                "{} (files before it hold more than the archive says)",
                f.path
            ));
            continue;
        }
        let left = limit.saturating_sub(used);
        match survey.archive.read(e, left) {
            Ok(data) => {
                used = used.saturating_add(data.len());
                files.push(SetFile {
                    name: f.file().to_string(),
                    bytes: data,
                });
            }
            Err(Fail::TooLarge) if f.index == entry.index => {
                return Err(format!(
                    "{shown}: {} inflates to more than {limit} bytes",
                    f.path
                ));
            }
            Err(Fail::TooLarge) => {
                if e.size <= u64::try_from(left).unwrap_or(u64::MAX) {
                    understated = understated.saturating_add(1);
                }
                skipped.push(format!(
                    "{} (the set would pass {limit} bytes uncompressed)",
                    f.path
                ));
            }
            Err(Fail::Damaged(why)) => {
                return Err(format!("{shown} is damaged: {}: {why}", f.path));
            }
        }
    }
    let mut outcome = process(entry.file(), &files).map_err(|e| e.to_string())?;
    let mut others: Vec<String> = found
        .iter()
        .filter(|f| f.kind.is_some() && f.folder() != folder)
        .map(|f| folder_name(f.folder()))
        .collect();
    others.dedup();
    others.sort();
    others.dedup();
    if !others.is_empty() {
        outcome.notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "the set was read from {} of {shown}; these folders of it were left out: {}",
                folder_name(folder),
                listed(&others)
            ),
        });
    }
    if !skipped.is_empty() {
        outcome.notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "files beside {} that were not read: {}",
                entry.path,
                listed(&skipped)
            ),
        });
    }
    if !survey.refused.is_empty() {
        outcome.notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "entries of {shown} that were not read: {}",
                listed(&survey.refused)
            ),
        });
    }
    if survey.archive.total > survey.archive.entries.len() {
        outcome.notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{shown} holds {} entries; only the first {} were looked at",
                survey.archive.total,
                survey.archive.entries.len()
            ),
        });
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::write::{zip, zip_with_layout, File};
    use std::path::PathBuf;

    fn board(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../gerber/tests/boards")
            .join(name)
    }

    /// The files of one of the gerber crate's CC0 test sets, by name, folders left out.
    fn files_of(name: &str) -> Vec<(String, Vec<u8>)> {
        let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(board(name))
            .unwrap()
            .flatten()
            .filter(|e| e.file_type().unwrap().is_file())
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        out.sort();
        out
    }

    /// Zip entries for a test set, under `folder` (empty, or ending in `/`).
    fn entries(name: &str, folder: &str, deflate: bool) -> Vec<File> {
        files_of(name)
            .iter()
            .map(|(n, b)| {
                let mut f = File::new(&format!("{folder}{n}"), b);
                f.deflate = deflate;
                f
            })
            .collect()
    }

    /// Reads a set from its folder, entered by `entry` (a file name in that folder).
    fn from_folder(name: &str, entry: &str) -> ReadOutcome {
        let path = board(name).join(entry);
        let bytes = std::fs::read(&path).unwrap();
        read(&path, &bytes, None).unwrap()
    }

    fn from_zip(bytes: &[u8], wanted: Option<&str>) -> Result<ReadOutcome, String> {
        read_zip("fab.zip", bytes, wanted, MAX_INPUT_BYTES)
    }

    fn file_name(path: &str) -> &str {
        path.rsplit('/').next().unwrap()
    }

    #[test]
    fn tar_and_gzip_match_zip_and_folder() {
        let files = files_of("altium-all-features");
        let refs: Vec<_> = files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice(), b'0'))
            .collect();
        let tar = crate::tar::tests::tar(&refs);
        let zip = zip(&entries("altium-all-features", "", true));
        let expected = from_zip(&zip, None).unwrap();
        let entry = zip_entry(&zip).unwrap();
        assert_eq!(expected, from_folder("altium-all-features", &entry));
        for bytes in [tar.clone(), crate::tar::tests::gzip(&tar)] {
            assert!(crate::is_archive(&bytes));
            assert_eq!(crate::module::detect_zip(&bytes)["detection"], "yes");
            assert_eq!(
                read(Path::new("misleading.bin"), &bytes, None).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn a_zip_without_a_job_file_reads_as_its_folder() {
        // Altium writes no job file: the set is entered by its layer files.
        for deflate in [true, false] {
            let bytes = zip(&entries("altium-all-features", "", deflate));
            let entry = zip_entry(&bytes).unwrap();
            let folder = from_folder("altium-all-features", &entry);
            let zipped = from_zip(&bytes, None).unwrap();
            assert!(!zipped.board.copper.is_empty());
            assert_eq!(zipped, folder);
        }
    }

    #[test]
    fn a_zip_of_plain_files_reads_as_its_folder() {
        // KiCad's plain export: no X2 attributes and no job file, roles from the file names.
        let bytes = zip(&entries("kicad-all-features-plain", "fab/", true));
        let entry = zip_entry(&bytes).unwrap();
        let folder = from_folder("kicad-all-features-plain", file_name(&entry));
        let zipped = from_zip(&bytes, None).unwrap();
        assert!(!zipped.board.copper.is_empty());
        assert!(zipped
            .notes
            .iter()
            .any(|n| n.message.contains("role from file name")));
        assert_eq!(zipped, folder);
    }

    #[test]
    fn a_job_file_in_a_top_folder_wins_and_other_folders_are_named() {
        let mut files = entries("kicad-all-features", "Project Outputs/", true);
        // A second folder with an old copy of a layer, and a text at the top.
        let (name, copper) = files_of("kicad-all-features")
            .into_iter()
            .find(|(n, _)| n.ends_with("F_Cu.gtl"))
            .unwrap();
        files.push(File::new(&format!("Old/{name}"), &copper));
        files.push(File::new("notes.txt", b"made by hand"));
        let bytes = zip(&files);
        assert_eq!(
            zip_entry(&bytes).unwrap(),
            "Project Outputs/k10-all-features-job.gbrjob"
        );
        let folder = from_folder("kicad-all-features", "k10-all-features-job.gbrjob");
        let mut zipped = from_zip(&bytes, None).unwrap();
        let note = zipped.notes.pop().unwrap();
        assert_eq!(note.severity, Severity::Info);
        assert_eq!(
            note.message,
            "the set was read from Project Outputs/ of fab.zip; these folders of it were left \
             out: Old/"
        );
        assert_eq!(zipped, folder);
    }

    #[test]
    fn two_job_files_need_an_entry() {
        let mut files = entries("kicad-all-features", "a/", true);
        files.extend(entries("kicad-oval-drills", "b/", true));
        let bytes = zip(&files);
        let e = from_zip(&bytes, None).unwrap_err();
        assert!(e.contains("holds 2 Gerber job files"), "{e}");
        assert!(e.contains("a/k10-all-features-job.gbrjob"), "{e}");
        assert!(e.contains("b/k10-oval-drills-job.gbrjob"), "{e}");
        assert!(e.contains("--entry"), "{e}");
        assert!(matches!(zip_entry(&bytes), Err(NoEntry::Choose(_))));

        let folder = from_folder("kicad-oval-drills", "k10-oval-drills-job.gbrjob");
        for wanted in ["b/k10-oval-drills-job.gbrjob", "k10-oval-drills-job.gbrjob"] {
            let mut zipped = from_zip(&bytes, Some(wanted)).unwrap();
            let note = zipped.notes.pop().unwrap();
            assert!(note.message.ends_with("left out: a/"), "{}", note.message);
            assert_eq!(zipped, folder);
        }
        let e = from_zip(&bytes, Some("nothing.gbr")).unwrap_err();
        assert!(e.contains("holds no file nothing.gbr"), "{e}");
    }

    #[test]
    fn two_boards_without_a_job_file_need_an_entry() {
        let no_job = |name: &str| -> Vec<File> {
            entries(name, "", true)
                .into_iter()
                .filter(|f| !f.name.ends_with(".gbrjob") && f.name != "README.txt")
                .collect()
        };
        let mut files = no_job("kicad-all-features");
        files.extend(no_job("kicad-oval-drills"));
        let bytes = zip(&files);
        let e = from_zip(&bytes, None).unwrap_err();
        assert!(e.contains("the layer files of 2 boards"), "{e}");
        assert!(e.contains(".ProjectId k10-oval-drills"), "{e}");
        let zipped = from_zip(&bytes, Some("k10-oval-drills-F_Cu.gtl")).unwrap();
        assert!(zipped
            .notes
            .iter()
            .any(|n| n.message.contains("their .ProjectId differs")));
        // The same board's files in two folders are two boards too.
        let mut files = entries("altium-all-features", "one/", true);
        files.extend(entries("altium-all-features", "two/", true));
        let e = from_zip(&zip(&files), None).unwrap_err();
        assert!(e.contains("one/ with no .ProjectId"), "{e}");
    }

    #[test]
    fn a_zip_without_a_set_says_what_it_holds() {
        let bytes = zip(&[
            File::new("README.txt", b"read me"),
            File::new("board.pdf", b"%PDF-1.7"),
        ]);
        let e = from_zip(&bytes, None).unwrap_err();
        assert_eq!(
            e,
            "fab.zip is not a Gerber set: it holds no Gerber job file and no Gerber layer \
             file; it holds README.txt and board.pdf"
        );
        let e = from_zip(&zip(&[]), None).unwrap_err();
        assert!(e.contains("it holds no file that can be read"), "{e}");
        let reply = crate::module::detect_zip(&bytes);
        assert_eq!(reply["detection"], "no");
        assert!(reply["message"]
            .as_str()
            .unwrap()
            .contains("is not a Gerber set"));
        let reply = crate::module::detect_zip(&zip(&entries("kicad-all-features", "", true)));
        assert_eq!(reply["detection"], "yes");
        assert_eq!(reply["format"], "gerber_x2");
        assert!(reply.get("message").is_none());
    }

    #[test]
    fn a_deflate_bomb_is_stopped_while_inflating() {
        let mut files = entries("altium-all-features", "", true);
        // A layer file that inflates to 8 MiB while its headers say 100 bytes.
        let mut bomb = b"%TF.FileFunction,Other,Comment*%\n%FSLAX46Y46*%\n%MOMM*%\n".to_vec();
        bomb.resize(8 << 20, b'\n');
        let mut bomb = File::new("zz-bomb.gbr", &bomb);
        bomb.stated_size = Some(100);
        files.push(bomb);
        let bytes = zip(&files);
        assert!(bytes.len() < 1 << 20);
        let set: usize = files_of("altium-all-features")
            .iter()
            .map(|(_, b)| b.len())
            .sum();
        // Room for the set and the first bytes looked at, not for the bomb.
        let limit = set + (1 << 20);
        let entry = zip_entry(&bytes).unwrap();
        let folder = from_folder("altium-all-features", &entry);
        let mut zipped = read_zip("fab.zip", &bytes, None, limit).unwrap();
        let note = zipped.notes.pop().unwrap();
        assert_eq!(note.severity, Severity::Warning);
        assert!(
            note.message.contains("zz-bomb.gbr (the set would pass"),
            "{}",
            note.message
        );
        assert_eq!(zipped, folder);
        let e = read_zip("fab.zip", &bytes, Some("zz-bomb.gbr"), limit).unwrap_err();
        assert!(e.contains("zz-bomb.gbr inflates to more than"), "{e}");
    }

    #[test]
    fn many_bombs_are_not_all_inflated() {
        let mut files = entries("altium-all-features", "", true);
        let mut data = b"%TF.FileFunction,Other,Comment*%\n%FSLAX46Y46*%\n%MOMM*%\n".to_vec();
        data.resize(2 << 20, b'\n');
        for i in 0..8 {
            let mut bomb = File::new(&format!("zz-bomb-{i}.gbr"), &data);
            bomb.stated_size = Some(100);
            files.push(bomb);
        }
        let set: usize = files_of("altium-all-features")
            .iter()
            .map(|(_, b)| b.len())
            .sum();
        let limit = set + (1 << 20);
        let mut read = read_zip("fab.zip", &zip(&files), None, limit).unwrap();
        let note = read.notes.pop().unwrap().message;
        assert_eq!(note.matches("(the set would pass").count(), 4, "{note}");
        assert_eq!(note.matches("(files before it hold").count(), 4, "{note}");
    }

    #[test]
    fn a_small_tar_gz_that_unpacks_past_the_limit_is_refused() {
        let files = files_of("altium-all-features");
        let filler = vec![b'\n'; 8 << 20];
        let mut refs: Vec<_> = files
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice(), b'0'))
            .collect();
        refs.push(("zz-filler.gbr", &filler, b'0'));
        let bytes = crate::tar::tests::gzip(&crate::tar::tests::tar(&refs));
        assert!(bytes.len() < 1 << 20);
        let e = read_zip("fab.tgz", &bytes, None, 4 << 20).unwrap_err();
        assert!(e.contains("inflated size limit"), "{e}");
    }

    #[test]
    fn hostile_names_and_encrypted_entries_are_left_out_with_a_note() {
        let mut files = entries("altium-all-features", "", true);
        let copper = files[4].data.clone();
        files.push(File::new("../evil.gbr", &copper));
        files.push(File::new("/abs.gbr", &copper));
        files.push(File::new("C:/drive.gbr", &copper));
        files.push(File::new("a\\..\\..\\back.gbr", &copper));
        let mut secret = File::new("secret.gbr", &copper);
        secret.flags = 1;
        files.push(secret);
        let bytes = zip(&files);
        let entry = zip_entry(&bytes).unwrap();
        let folder = from_folder("altium-all-features", file_name(&entry));
        let mut zipped = from_zip(&bytes, None).unwrap();
        let note = zipped.notes.pop().unwrap();
        assert_eq!(note.severity, Severity::Warning);
        assert_eq!(
            note.message,
            "entries of fab.zip that were not read: ../evil.gbr (its name leaves the archive \
             (..)), /abs.gbr (its name is an absolute path), C:/drive.gbr (its name holds a drive \
             letter or a colon), a\\..\\..\\back.gbr (its name holds a backslash), and secret.gbr \
             (encrypted)"
        );
        assert_eq!(zipped, folder);
        let e = from_zip(&bytes, Some("secret.gbr")).unwrap_err();
        assert!(e.contains("(secret.gbr (encrypted) is not read)"), "{e}");
    }

    #[test]
    fn a_damaged_or_malformed_zip_is_refused() {
        let files = entries("altium-all-features", "", false);
        let (bytes, layout) = zip_with_layout(&files);
        // One byte of a stored layer file changed: its CRC-32 no longer matches.
        let mut damaged = bytes.clone();
        let at = layout.locals[4] + 30 + files[4].name.len() + 200;
        damaged[at] ^= 0x20;
        let e = from_zip(&damaged, None).unwrap_err();
        assert!(e.starts_with("fab.zip is damaged: "), "{e}");
        assert!(e.contains("CRC-32"), "{e}");
        // Cut off inside the central directory.
        let e = from_zip(&bytes[..layout.central + 100], None).unwrap_err();
        assert!(
            e.starts_with("fab.zip is not a ZIP that can be read"),
            "{e}"
        );
        // The same name twice.
        let twice = zip(&[File::new("a.gbr", b"1"), File::new("a.gbr", b"2")]);
        let e = from_zip(&twice, None).unwrap_err();
        assert!(e.contains("it holds a.gbr twice"), "{e}");
    }

    #[test]
    fn entry_is_only_for_a_zip() {
        let path = board("altium-all-features").join("all-features_Legend_Top.gbr");
        let bytes = std::fs::read(&path).unwrap();
        let e = read(&path, &bytes, Some("x.gbr")).unwrap_err();
        assert!(e.contains("is not a ZIP"), "{e}");
    }

    #[test]
    fn a_zip_goes_to_the_gerber_reader() {
        let bytes = zip(&entries("kicad-all-features", "", true));
        let format = crate::detect(&bytes[..4096], Some("zip")).unwrap();
        assert_eq!(format.id(), "gerber_x2");
    }
}

pub(crate) fn layers(
    path: &Path,
    bytes: &[u8],
    mapping: &board_model::LayerMap,
) -> Result<Vec<board_model::LayerListing>, String> {
    let listed = std::cell::RefCell::new(Vec::new());
    let read = read_with(path, bytes, None, &|entry, files| {
        // Also the drill files that the mapping names, which `read` and `convert` take.
        *listed.borrow_mut() = gerber::set_layers_mapped(files, mapping)?;
        gerber::read_set(entry, files)
    });
    let listed = listed.into_inner();
    match read {
        // A set whose layers cannot be told is refused, but its files are still listed: the
        // list is what a `--layer` mapping is written from.
        Err(e) if listed.is_empty() || !e.contains("cannot tell which layers") => Err(e),
        _ => Ok(listed),
    }
}

/// Reads a set for a design file with the roles that `mapping` gives its files: what the mapping
/// does not name is as without it.
pub(crate) fn read_design_mapped(
    path: &Path,
    bytes: &[u8],
    zip_entry: Option<&str>,
    mapping: &board_model::LayerMap,
) -> Result<ReadOutcome, String> {
    read_with(path, bytes, zip_entry, &|entry, files| {
        gerber::read_set_for_design_mapped(entry, files, mapping)
    })
}

#[cfg(test)]
mod plain_tests {
    use super::*;

    #[test]
    fn gerber_plain_zip_lists_and_maps_file_roles() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../gerber/tests/boards/kicad-all-features-plain");
        let path = dir.join("k10-all-features-F_Cu.gtl");
        let bytes = std::fs::read(&path).expect("fixture");
        let listed = layers(&path, &bytes, &Default::default()).expect("layers");
        let top = listed
            .iter()
            .find(|l| l.name.ends_with("F_Cu.gtl"))
            .expect("top");
        assert_eq!(top.drawn_as.name(), "copper-1");
        assert_eq!(top.role_source.as_deref(), Some("file name"));
        let json = crate::module::layers("gerber_x2", &listed);
        assert!(json["layers"]
            .as_array()
            .expect("array")
            .iter()
            .any(|l| l["role_source"] == "file name"));
        let mut map = board_model::LayerMap::default();
        map.push("k10-all-features-F_Silkscreen.gto=none")
            .expect("map");
        let normal = read(&path, &bytes, None).expect("read");
        let mapped = read_with(&path, &bytes, None, &|entry, files| {
            gerber::read_set_mapped(entry, files, &map)
        })
        .expect("mapped");
        assert!(mapped.board.graphics.len() < normal.board.graphics.len());
    }
}
