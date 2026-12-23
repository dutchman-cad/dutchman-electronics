//! The STEP files that a writer puts into a folder beside its board: each different file of the
//! document once, under a name that is safe on every platform, within fixed limits.
use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use dutchman_board_core::{Budget, Refusal};

use crate::{Document, Id, ResourceData};

/// The folder of the model files, beside the board.
pub const MODEL_FOLDER: &str = "3dmodels";

/// A STEP file that a written board links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// From the folder of the board, with `/` between its two names. The file name is safe on
    /// every platform.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// The largest model file that we write, and the most bytes of all of them.
const MAX_MODEL: u64 = 32 << 20;
const MAX_TOTAL: u64 = 128 << 20;
/// The most different files.
const MAX_FILES: usize = 4096;
/// The longest part of a file name that comes from the source, in bytes.
const MAX_STEM: usize = 100;
/// How much of a file's digest its name carries, so that two different files do not take the
/// same name, also from two boards in one folder.
const DIGEST: usize = 12;

/// Why a resource gets no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoModelFile {
    /// The document has no resource of that ID.
    Missing,
    /// The document only links to the file.
    Linked,
    /// The file has more bytes than one file may have.
    TooLarge { size: u64, most: u64 },
    /// The files already are as many, or as large in all, as a board takes.
    Full { files: usize, bytes: u64 },
    /// The stored bytes cannot be decoded.
    Damaged,
    /// The file is not a STEP file.
    NotStep,
}

/// The model files of one board.
#[derive(Default)]
pub struct ModelFiles {
    /// The file name of each different file, by its digest.
    names: BTreeMap<String, String>,
    /// The names that are taken, in small letters.
    taken: BTreeSet<String>,
    /// Why the data of a resource is no file, so that it is decoded once however many parts name
    /// it.
    refused: BTreeMap<Id, NoModelFile>,
    files: Vec<ModelFile>,
    total: u64,
}

impl ModelFiles {
    /// The name of a resource's file in [`MODEL_FOLDER`], keeping the file the first time. The
    /// files count against `max_output_bytes` together with the `output` bytes of the board.
    /// The inner error says why there is no file.
    pub fn name_of(
        &mut self,
        document: &Document,
        id: &Id,
        budget: &Budget,
        output: u64,
    ) -> Result<Result<String, NoModelFile>, Refusal> {
        let Some(resource) = document.resources.get(id) else {
            return Ok(Err(NoModelFile::Missing));
        };
        if let Some(name) = self.names.get(&resource.sha256) {
            return Ok(Ok(name.clone()));
        }
        if let Some(why) = self.refused.get(id) {
            return Ok(Err(*why));
        }
        let ResourceData::Embedded { base64 } = &resource.data else {
            return Ok(Err(NoModelFile::Linked));
        };
        let size = resource.byte_length;
        if size > MAX_MODEL {
            return Ok(Err(NoModelFile::TooLarge {
                size,
                most: MAX_MODEL,
            }));
        }
        if self.total.saturating_add(size) > MAX_TOTAL || self.files.len() >= MAX_FILES {
            return Ok(Err(NoModelFile::Full {
                files: MAX_FILES,
                bytes: MAX_TOTAL,
            }));
        }
        let bytes = match base64::engine::general_purpose::STANDARD.decode(base64) {
            Ok(bytes) if is_step(&bytes) => bytes,
            refused => {
                let why = if refused.is_ok() {
                    NoModelFile::NotStep
                } else {
                    NoModelFile::Damaged
                };
                self.refused.insert(id.clone(), why);
                return Ok(Err(why));
            }
        };
        budget.check(
            "max_output_bytes",
            budget.max_output_bytes,
            output.saturating_add(self.total).saturating_add(size),
        )?;
        let original = resource.original_name.as_deref().unwrap_or(id);
        let name = self.name(original, &resource.sha256);
        self.total = self.total.saturating_add(size);
        self.files.push(ModelFile {
            path: format!("{MODEL_FOLDER}/{name}"),
            bytes,
        });
        self.names.insert(resource.sha256.clone(), name.clone());
        Ok(Ok(name))
    }

    /// The files, in the order they were first asked for.
    pub fn into_files(self) -> Vec<ModelFile> {
        self.files
    }

    /// A file name for every platform from the source's name and the file's digest. Nothing of a
    /// folder in the source's name stays, and no character that a file system or a link could
    /// take for something else. With a dot only before the ending, and the digest before it, the
    /// name is never one that Windows keeps for a device.
    fn name(&mut self, original: &str, digest: &str) -> String {
        let last = original.rsplit(['/', '\\']).next().unwrap_or(original);
        let lower = last.to_ascii_lowercase();
        let (stem, ending) = [".step", ".stp"]
            .iter()
            .find_map(|ending| {
                let at = lower.strip_suffix(*ending)?.len();
                Some((last.get(..at)?, *ending))
            })
            .unwrap_or((last, ".step"));
        let mut safe = String::new();
        for c in stem.trim().chars() {
            if safe.len().saturating_add(c.len_utf8()) > MAX_STEM {
                break;
            }
            let plain = c.is_alphanumeric() || " -_()+,=".contains(c);
            safe.push(if plain { c } else { '_' });
        }
        if safe.is_empty() {
            safe.push_str("model");
        }
        let short: String = digest.chars().take(DIGEST).collect();
        // A file that we wrote before keeps its name, so that a board converted again links the
        // same file.
        let before = safe.strip_suffix(&format!("-{short}")).map(str::len);
        if let Some(length) = before.filter(|length| *length > 0) {
            safe.truncate(length);
        }
        let mut name = format!("{safe}-{short}{ending}");
        let mut number = 1_usize;
        while !self.taken.insert(name.to_lowercase()) {
            number = number.saturating_add(1);
            name = format!("{safe}-{short}-{number}{ending}");
        }
        name
    }
}

/// STEP files start with `ISO-10303-21`, after an optional byte order mark and white space.
fn is_step(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes.trim_ascii_start().starts_with(b"ISO-10303-21")
}
