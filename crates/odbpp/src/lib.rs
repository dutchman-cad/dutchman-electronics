//! Bounded ODB++ reader derived from our CC0 exports; see docs/odbpp/format-notes.md.
//!
//! An ODB++ job is a tree of small text files, not one file. The caller (the command) finds the
//! tree in a folder or a ZIP, hands us the bytes of the two files that identify a job
//! ([`INFO_PATH`] and [`MATRIX_PATH`]), and we never open files ourselves. This step reads the
//! job's units and version, its steps and its layer matrix, and, through a [`Tree`] the caller
//! provides, the board outline and the physical stack and the copper; everything else is a counted note.

mod attributes;
mod copper;
mod drills;
mod info;
mod mask;
mod matrix;
mod outline;
mod parts;
mod paste;
mod protection;
mod silk;
mod stack;

use board_model::{
    Board, Detection, DrawnAs, InputFormat, LayerCounts, LayerListing, Note, ReadError,
    ReadOutcome, Severity, Side,
};
use std::collections::{BTreeMap, BTreeSet};

pub use info::{JobInfo, Units};
pub use matrix::{Matrix, MatrixLayer, MatrixStep};
pub use outline::signed_area;

/// Where a job keeps its job information, relative to the job's folder.
pub const INFO_PATH: &str = "misc/info";
/// Where a job keeps its step and layer matrix, relative to the job's folder.
pub const MATRIX_PATH: &str = "matrix/matrix";
/// The most bytes of `misc/info` we read.
pub const MAX_INFO_BYTES: usize = 64 * 1024;
/// The most bytes of `matrix/matrix` we read.
pub const MAX_MATRIX_BYTES: usize = 4 * 1024 * 1024;
/// The most bytes of a profile or of a layer's features we read.
pub const MAX_FEATURE_BYTES: usize = 32 * 1024 * 1024;
/// The longest line we accept in either file.
const MAX_LINE_BYTES: usize = 4096;
/// Most archive path entries inspected while locating one job.
const MAX_TREE_ENTRIES: usize = 100_000;
/// The most bytes of a layer's features we look at to learn how many records it declares.
const COUNT_HEAD_BYTES: usize = 2048;
/// The layer of our exports that holds the board's exact outline edges.
const OUTLINE_LAYER: &str = "EDGE.CUTS";

/// The most bytes of net names one read copies onto the objects that carry them.
const MAX_NET_NAME_BYTES: usize = 256 * 1024 * 1024;
/// The same for the names of parts and pins, which far fewer objects carry.
const MAX_PART_NAME_BYTES: usize = 64 * 1024 * 1024;

/// A limit on work or on copied text, spent while the work is done, so that a small file whose
/// records multiply each other is refused early.
struct Budget {
    left: usize,
    /// What to say when nothing is left.
    over: &'static str,
}

impl Budget {
    fn new(most: usize, over: &'static str) -> Self {
        Self { left: most, over }
    }

    fn spend(&mut self, n: usize) -> Result<(), ReadError> {
        self.left = self.left.checked_sub(n).ok_or_else(|| bad(self.over))?;
        Ok(())
    }

    /// A copy of `name`, spending its bytes.
    fn copy(&mut self, name: &str) -> Result<String, ReadError> {
        self.spend(name.len())?;
        Ok(name.to_string())
    }
}

/// The files of a job, found by their path from the job's folder, with `/` between the parts
/// (`steps/pcb/profile`). The caller (a folder, an archive) implements it and bounds what it
/// reads; we never open files ourselves.
pub trait Tree {
    /// The whole file, or `Ok(None)` when the job has none. A file larger than `most` bytes is
    /// [`ReadError::TooLarge`].
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError>;
    /// At most the first `most` bytes of the file; `Ok(None)` when the job has none.
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError>;
}

/// `steps/<step>/layers/<layer>/<file>`, or `None` when the layer's name could not be a folder
/// name (it holds a path separator, a dot-dot or a control character).
fn layer_path(step: &str, layer: &str, file: &str) -> Option<String> {
    let folder = folder_name(layer)?;
    Some(format!("steps/{step}/layers/{folder}/{file}"))
}

/// A name as a folder is named after it: lower case; `None` when it could not be one.
fn folder_name(name: &str) -> Option<String> {
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control);
    ok.then(|| name.to_lowercase())
}

/// Like [`lines`], but borrowing: the trimmed, non-empty lines of a file of at most `most` bytes.
fn text_lines<'a>(bytes: &'a [u8], most: usize, what: &str) -> Result<Vec<&'a str>, ReadError> {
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
            out.push(line);
        }
    }
    Ok(out)
}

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
    find_root_within(names, MAX_TREE_ENTRIES)
}

fn find_root_within<'a>(
    names: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Result<Option<String>, String> {
    let mut unique = BTreeSet::new();
    for (i, name) in names.into_iter().enumerate() {
        if i >= limit || name.len() > MAX_LINE_BYTES {
            return Err("ODB++ tree path count or byte limit exceeded".into());
        }
        unique.insert(name);
    }
    let names = unique;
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
    /// The signal layers in row order: the copper of the stack, top first.
    fn signals(&self) -> Vec<&MatrixLayer> {
        self.matrix
            .layers
            .iter()
            .filter(|l| l.kind == "SIGNAL")
            .collect()
    }

    /// Every matrix layer in row order. Copper, drill, solder mask, silkscreen and outline layers
    /// are drawn as such; the rest (solder paste, components, documents and dielectrics) is
    /// `LeftOut`, and the layer's own words say which.
    pub fn layer_listing(&self) -> Vec<LayerListing> {
        let signals = self.signals();
        let last = signals.len().saturating_sub(1);
        self.matrix
            .layers
            .iter()
            .map(|l| {
                let copper = signals.iter().position(|s| s.row == l.row);
                let outline = l.name == OUTLINE_LAYER && l.kind == "DOCUMENT";
                let is_silk = l.kind == "SILK_SCREEN" && l.context == "BOARD";
                let other = match l.kind.as_str() {
                    "SOLDER_PASTE" => {
                        "its pads are read as paste openings; the package does not draw them"
                    }
                    "COMPONENT" => "its parts are read from the component records",
                    "DIELECTRIC" => "its thickness is read into the stack",
                    _ => "counted and omitted",
                };
                let (drawn_as, side, why) = match copper {
                    Some(k) if signals.len() > 1 => (
                        DrawnAs::Copper(Some(k.saturating_add(1))),
                        match k {
                            0 => Some(Side::Top),
                            k if k == last => Some(Side::Bottom),
                            _ => None,
                        },
                        "its tracks, arcs, pads, and saved pour fill are read",
                    ),
                    Some(_) => (
                        DrawnAs::Copper(None),
                        None,
                        "its tracks, arcs, pads, and saved pour fill are read",
                    ),
                    None if is_silk => {
                        let side = silk::side_of(self, l);
                        (
                            DrawnAs::Silkscreen(side),
                            side,
                            "its lines, arcs, rings, pads, and surfaces are read; text is kept as strokes",
                        )
                    }
                    None if outline => (
                        DrawnAs::Outline,
                        None,
                        "its edges give the board outline's exact arcs",
                    ),
                    None if l.kind == "DRILL" => (
                        DrawnAs::PlatedHoles,
                        None,
                        "its round holes are read with their plating and span",
                    ),
                    None if l.kind == "SOLDER_MASK" => {
                        let side = mask::side_of(l.row, &signals);
                        let why = match side {
                            Some(_) => "its pads are the mask's openings",
                            None => "its side is unknown, so its openings are counted and omitted",
                        };
                        (side.map_or(DrawnAs::LeftOut, DrawnAs::Mask), side, why)
                    }
                    None => (DrawnAs::LeftOut, None, other),
                };
                LayerListing {
                    name: l.name.clone(),
                    drawn_as,
                    side,
                    kind: Some(l.kind.clone()),
                    pair: None,
                    user_name: None,
                    purpose: None,
                    role_source: Some(format!(
                        "matrix row {}, context {}, polarity {}; {why}",
                        l.row, l.context, l.polarity
                    )),
                    counts: LayerCounts::default(),
                }
            })
            .collect()
    }

    /// Like [`Job::layer_listing`], with the counts of what each layer's features file holds,
    /// read through `tree`: tracks, arcs, pads and surfaces of copper, silkscreen, mask, paste,
    /// documents and the outline, and the hits of a drill layer (as pads). A drill layer whose
    /// tools are all unplated is listed as unplated holes. A layer whose file cannot be read
    /// keeps empty counts.
    pub fn layer_listing_counted(&self, tree: &dyn Tree) -> Vec<LayerListing> {
        let step = self
            .matrix
            .steps
            .first()
            .and_then(|s| folder_name(&s.name))
            .unwrap_or_default();
        let mut listing = self.layer_listing();
        for (l, m) in listing.iter_mut().zip(&self.matrix.layers) {
            let found = match m.kind.as_str() {
                "DRILL" => {
                    if drills::all_unplated(tree, &step, &m.name, self.info.units) {
                        l.drawn_as = DrawnAs::UnplatedHoles;
                    }
                    drills::counts(tree, &step, &m.name)
                }
                "DIELECTRIC" | "COMPONENT" => None,
                kind => copper::counts(
                    tree,
                    &step,
                    &m.name,
                    self.info.units,
                    kind == "SILK_SCREEN" || kind == "DOCUMENT",
                    kind == "SOLDER_MASK",
                ),
            };
            l.counts = found.unwrap_or_default();
        }
        listing
    }

    /// Reads the board: the outline, with cutouts and exact arcs, and the physical stack. What
    /// else the job holds (parts, mask) is counted in the notes.
    pub fn read(&self, tree: &dyn Tree) -> Result<ReadOutcome, ReadError> {
        let note = |severity, message: String| Note { severity, message };
        let first = self
            .matrix
            .steps
            .first()
            .ok_or_else(|| bad("the job lists no step"))?;
        let step = folder_name(&first.name)
            .ok_or_else(|| bad("the step's name could not be a folder name"))?;
        let mut notes = Vec::new();
        let mut board = Board {
            name: first.name.clone(),
            ..Board::default()
        };

        let profile_path = format!("steps/{step}/profile");
        let profile = tree
            .file(&profile_path, MAX_FEATURE_BYTES)?
            .ok_or_else(|| bad(format!("the job has no {profile_path}")))?;
        let profile = outline::parse_profile(&profile, self.info.units)?;
        let outline_layer = self
            .matrix
            .layers
            .iter()
            .find(|l| l.name == OUTLINE_LAYER && l.kind == "DOCUMENT");
        let edges = match outline_layer.and_then(|l| layer_path(&step, &l.name, "features")) {
            Some(path) => tree
                .file(&path, MAX_FEATURE_BYTES)?
                .map(|bytes| outline::parse_edges(&bytes, self.info.units))
                .transpose()?,
            None => None,
        };
        let had_edges = edges.is_some();
        let (shape, report) = outline::build(&profile, edges)?;
        board.outline = shape;
        if !had_edges {
            notes.push(note(
                Severity::Warning,
                format!(
                    "ODB++: the job has no {OUTLINE_LAYER} layer; the outline is the profile's \
                     polygon, so any curved edge is made of straight segments"
                ),
            ));
        } else {
            if report.polygons > 0 {
                notes.push(note(
                    Severity::Warning,
                    format!(
                        "ODB++: {} outline contour(s) have no exact edges in {OUTLINE_LAYER}; \
                         the profile's polygon is used, so a curve there is made of straight \
                         segments",
                        report.polygons
                    ),
                ));
            }
            let unused = report
                .unused_edges
                .saturating_add(report.unused_circles)
                .saturating_add(report.dropped);
            if unused > 0 {
                notes.push(note(
                    Severity::Dropped,
                    format!(
                        "ODB++: {unused} record(s) of {OUTLINE_LAYER} are not part of the outline \
                         (open, unmatched, or not understood)"
                    ),
                ));
            }
        }

        let built = stack::read(self, tree, &step);
        board.thickness = Some(built.thickness);
        board.thickness_assumed = built.stack.assumed;
        board.stack = Some(built.stack);
        board.layers = self.board_layers(built.copper, outline_layer);
        notes.extend(built.notes);
        let (owners, part_notes) = parts::read(self, tree, &step, &mut board)?;
        notes.extend(part_notes);
        let (copper_notes, via_pads) = copper::read(self, tree, &step, &mut board, &owners)?;
        notes.extend(copper_notes);
        drills::read(self, tree, &step, &mut board, &via_pads, &mut notes)?;
        protection::read(self, tree, &step, &mut board, &mut notes)?;
        mask::read(self, tree, &step, &mut board, &mut notes)?;
        notes.extend(silk::read(self, tree, &step, &mut board)?);
        // Last, so its layers come after all others.
        notes.extend(paste::read(self, tree, &step, &mut board)?);
        notes.extend(self.not_read(tree, &step, outline_layer.filter(|_| had_edges))?);
        notes.extend(attributes::read(self, tree, &step)?);
        if self.matrix.steps.len() > 1 {
            notes.push(note(
                Severity::Warning,
                format!(
                    "ODB++: the job has {} steps; only the first is read",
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
        Ok(ReadOutcome {
            board,
            notes,
            models: Vec::new(),
            fonts: Vec::new(),
        })
    }

    /// The board's layers: copper top to bottom (as the stack placed it) and the outline layer.
    fn board_layers(
        &self,
        mut copper: Vec<board_model::Layer>,
        outline_layer: Option<&MatrixLayer>,
    ) -> Vec<board_model::Layer> {
        if let Some(l) = outline_layer {
            copper.push(board_model::Layer {
                name: l.name.clone(),
                kind: board_model::LayerKind::Outline,
                side: None,
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            });
        }
        copper
    }

    /// Notes counting what the job holds that is not read yet, by the kind of layer, from each
    /// layer's declared feature count, and the component and net files.
    fn not_read(
        &self,
        tree: &dyn Tree,
        step: &str,
        outline_read: Option<&MatrixLayer>,
    ) -> Result<Vec<Note>, ReadError> {
        let mut counts: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
        let mut unknown = 0usize;
        for l in &self.matrix.layers {
            if protection::recognized(l)
                || l.kind == "DIELECTRIC"
                || l.kind == "DRILL"
                || l.kind == "SIGNAL"
                || l.kind == "SOLDER_MASK"
                || l.kind == "COMPONENT"
                || (l.kind == "SILK_SCREEN" && l.context == "BOARD")
                || (l.kind == "SOLDER_PASTE" && l.context == "BOARD")
                || outline_read.is_some_and(|o| o.row == l.row)
            {
                continue;
            }
            let what = match l.kind.as_str() {
                "SIGNAL" => "copper",
                "SOLDER_MASK" => "solder mask",
                "SOLDER_PASTE" => "solder paste",
                "SILK_SCREEN" => "silkscreen",
                "COMPONENT" => "component",
                "DRILL" => "drill",
                _ => "documentation",
            };
            let declared = layer_path(step, &l.name, "features")
                .map(|p| tree.head(&p, COUNT_HEAD_BYTES))
                .transpose()?
                .flatten()
                .and_then(|head| declared_features(&head));
            match declared {
                Some(0) => {}
                Some(n) => {
                    let e = counts.entry(what).or_default();
                    *e = (e.0.saturating_add(n), e.1.saturating_add(1));
                }
                None => unknown = unknown.saturating_add(1),
            }
        }
        let mut notes: Vec<Note> = counts
            .into_iter()
            .map(|(what, (features, layers))| Note {
                severity: Severity::Dropped,
                message: format!(
                    "ODB++: {features} {what} feature(s) on {layers} layer(s) are omitted (not supported yet)"
                ),
            })
            .collect();
        if unknown > 0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "ODB++: {unknown} layer(s) declare no feature count, so what they hold is not counted"
                ),
            });
        }
        if let Some(bytes) = tree.file(
            &format!("steps/{step}/netlists/cadnet/netlist"),
            MAX_FEATURE_BYTES,
        )? {
            match text_lines(&bytes, MAX_FEATURE_BYTES, "cadnet netlist") {
                Ok(lines) => {
                    let count = lines.iter().filter(|line| !line.starts_with('#')).count();
                    if count > 0 {
                        notes.push(Note {
                            severity: Severity::Dropped,
                            message: format!(
                                "ODB++: {count} cadnet records describing nets are omitted (not supported yet)"
                            ),
                        });
                    }
                }
                Err(_) => notes.push(Note {
                    severity: Severity::Dropped,
                    message: "ODB++: the cadnet netlist cannot be counted and is omitted".into(),
                }),
            }
        }
        Ok(notes)
    }
}

/// The count a features file declares on its `F <n>` line, within its first bytes.
fn declared_features(head: &[u8]) -> Option<usize> {
    let end = head
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i.saturating_add(1));
    let text = std::str::from_utf8(head.get(..end)?).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("F "))
        .and_then(|n| n.trim().parse::<usize>().ok())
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
