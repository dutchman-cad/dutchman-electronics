//! Bounded ODB++ reader derived from our CC0 exports; see docs/odbpp/format-notes.md.
//!
//! An ODB++ job is a tree of small text files, not one file. The caller (the command) finds the
//! tree in a folder or a ZIP, hands us the bytes of the two files that identify a job
//! ([`INFO_PATH`] and [`MATRIX_PATH`]), and we never open files ourselves. This step reads the
//! job's units and version, its steps and its layer matrix; everything else is a counted note.

mod info;
mod matrix;

use board_model::{
    Board, Detection, DrawnAs, InputFormat, LayerCounts, LayerListing, Note, ReadError,
    ReadOutcome, Severity,
};
use std::collections::BTreeSet;

pub use info::{JobInfo, Units};
pub use matrix::{Matrix, MatrixLayer, MatrixStep};

/// Where a job keeps its job information, relative to the job's folder.
pub const INFO_PATH: &str = "misc/info";
/// Where a job keeps its step and layer matrix, relative to the job's folder.
pub const MATRIX_PATH: &str = "matrix/matrix";
/// The most bytes of `misc/info` we read.
pub const MAX_INFO_BYTES: usize = 64 * 1024;
/// The most bytes of `matrix/matrix` we read.
pub const MAX_MATRIX_BYTES: usize = 4 * 1024 * 1024;
/// The longest line we accept in either file.
const MAX_LINE_BYTES: usize = 4096;

fn bad(s: impl ToString) -> ReadError {
    ReadError::Invalid(s.to_string())
}

/// Splits text into trimmed lines, refusing over-long ones. Both files are plain text with one
/// `KEY=VALUE` or one brace per line.
fn lines(bytes: &[u8], most: usize, what: &str) -> Result<Vec<String>, ReadError> {
    if bytes.len() > most {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| bad(format!("{what} is not UTF-8")))?;
    let mut out = Vec::new();
    for line in text.split('\n') {
        if line.len() > MAX_LINE_BYTES {
            return Err(bad(format!(
                "{what} has a line longer than {MAX_LINE_BYTES} bytes"
            )));
        }
        let line = line.trim();
        if !line.is_empty() {
            out.push(line.to_string());
        }
    }
    Ok(out)
}

/// Splits `KEY=VALUE` at the first `=` (a layer name may hold more of them).
fn key_value(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once('=')?;
    let k = k.trim();
    (!k.is_empty()).then_some((k, v.trim()))
}

/// Finds the job's folder among the paths of a tree (a ZIP's entries, always with `/`): the
/// root itself, or its one top-level directory, whichever holds both [`MATRIX_PATH`] and
/// [`INFO_PATH`]. Returns the prefix to put before those paths: empty, or the directory with a
/// trailing `/`. `Ok(None)` when no folder holds a job; an error when several do.
pub fn find_root<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<Option<String>, String> {
    let names: BTreeSet<&str> = names.into_iter().collect();
    let mut found = Vec::new();
    for name in &names {
        let prefix = if *name == MATRIX_PATH {
            String::new()
        } else if let Some(dir) = name.strip_suffix("/matrix/matrix") {
            if dir.is_empty() || dir.contains('/') {
                continue;
            }
            format!("{dir}/")
        } else {
            continue;
        };
        if names.contains(format!("{prefix}{INFO_PATH}").as_str()) {
            found.push(prefix);
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.into_iter().next()),
        n => Err(format!("it holds {n} ODB++ jobs; give one job's folder")),
    }
}

/// A job's identifying files, read.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub info: JobInfo,
    pub matrix: Matrix,
}

/// Reads the bytes of `misc/info` and `matrix/matrix`.
pub fn read_job(info: &[u8], matrix: &[u8]) -> Result<Job, ReadError> {
    Ok(Job {
        info: info::parse(info)?,
        matrix: matrix::parse(matrix)?,
    })
}

impl Job {
    /// Every matrix layer in row order. Nothing is drawn yet, so each is `LeftOut` and says why.
    pub fn layer_listing(&self) -> Vec<LayerListing> {
        self.matrix
            .layers
            .iter()
            .map(|l| LayerListing {
                name: l.name.clone(),
                drawn_as: DrawnAs::LeftOut,
                side: None,
                kind: Some(l.kind.clone()),
                pair: None,
                user_name: None,
                purpose: None,
                role_source: Some(format!(
                    "matrix row {}, context {}, polarity {}; not read yet",
                    l.row, l.context, l.polarity
                )),
                counts: LayerCounts::default(),
            })
            .collect()
    }

    /// The board this step knows: its name (the first step's) and notes on everything not read.
    pub fn outcome(&self) -> ReadOutcome {
        let note = |severity, message: String| Note { severity, message };
        let mut notes = vec![note(
            Severity::Dropped,
            "ODB++: the outline, copper, drills, parts, silkscreen and mask are not read yet; \
             only the job information and the layer matrix are"
                .into(),
        )];
        if self.matrix.steps.len() > 1 {
            notes.push(note(
                Severity::Warning,
                format!(
                    "ODB++: the job has {} steps; only the first is named",
                    self.matrix.steps.len()
                ),
            ));
        }
        let negative = self
            .matrix
            .layers
            .iter()
            .filter(|l| l.polarity != "POSITIVE")
            .count();
        if negative > 0 {
            notes.push(note(
                Severity::Warning,
                format!("ODB++: {negative} layer(s) are not of positive polarity"),
            ));
        }
        let unknown = self
            .info
            .unknown_keys
            .saturating_add(self.matrix.unknown_keys)
            .saturating_add(self.matrix.unknown_blocks);
        if unknown > 0 {
            notes.push(note(
                Severity::Info,
                format!("ODB++: {unknown} key(s) or block(s) of the job information and matrix are not understood"),
            ));
        }
        let name = self
            .matrix
            .steps
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_default();
        ReadOutcome {
            board: Board {
                name,
                ..Board::default()
            },
            notes,
            models: Vec::new(),
            fonts: Vec::new(),
        }
    }
}

/// The ODB++ job format. A job is a tree of files, so it is never recognized or read from one
/// file's bytes: the command finds the tree and calls [`read_job`].
#[derive(Debug, Default)]
pub struct Odbpp;

impl InputFormat for Odbpp {
    fn id(&self) -> &'static str {
        "odbpp"
    }
    fn name(&self) -> &'static str {
        "ODB++ job (folder or ZIP of an uncompressed export)"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &[]
    }
    fn detect(&self, _: &[u8], _: Option<&str>) -> Detection {
        Detection::No
    }
    fn read(&self, _: &[u8]) -> Result<ReadOutcome, ReadError> {
        Err(ReadError::NotYet(
            "ODB++ jobs are read from a folder or ZIP, not from one file".into(),
        ))
    }
}

#[cfg(test)]
mod tests;
