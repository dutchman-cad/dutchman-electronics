//! Bounded LibrePCB project reader, worked out from published projects; see
//! `docs/librepcb/sources.md` for the files and `docs/librepcb/plan.md` for each record's proof.
//!
//! A LibrePCB project is a tree of small text files, not one file: a folder, or the same files in
//! a ZIP archive (`.lppz`). The caller (the command) finds the tree and hands us its files through
//! a [`Tree`]; we never open files ourselves.

mod board;
mod circuit;
mod geometry;
mod layers;
mod library;
mod notes;
mod rules;
mod sexpr;
mod texts;

use board_model::{
    copper_number, source_shorts::printable, Board, CopperItem, Detection, DrawnAs, Graphic,
    InputFormat, LayerCounts, LayerKind, LayerListing, PartFields, ReadError, ReadOutcome,
};
use sexpr::parse;
use std::collections::BTreeSet;

/// The file that tells a project's version, relative to the project's folder.
pub const VERSION_PATH: &str = ".librepcb-project";
/// The file that lists a project's boards, relative to the project's folder.
pub const BOARDS_PATH: &str = "boards/boards.lp";
/// The most bytes of one file of a project we read.
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
/// The most bytes of the version file.
const MAX_VERSION_BYTES: usize = 1024;
/// The most boards of one project.
const MAX_BOARDS: usize = 256;

/// The files of a project, found by their path from the project's folder, with `/` between the
/// parts (`circuit/circuit.lp`). The caller (a folder, an archive) implements it and bounds what
/// it reads in all.
pub trait Tree {
    /// The whole file, or `Ok(None)` when the project has none. A file larger than `most` bytes
    /// is [`ReadError::TooLarge`].
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError>;
}

/// The file versions that the published projects show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    V0_1,
    V1,
    V2,
}

fn bad(s: impl ToString) -> ReadError {
    ReadError::Invalid(s.to_string())
}

/// A limit on work or on copied text, spent while the work is done, so that a small project whose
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
}

/// Reads the bytes of [`VERSION_PATH`]. A version that no published project shows is refused: we
/// could not say what its records mean.
pub fn version(bytes: &[u8]) -> Result<Version, ReadError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| bad(format!("{VERSION_PATH} is not text")))?
        .trim();
    // The newest project writes the version behind a word.
    match text.strip_prefix("LIBREPCB-PROJECT").unwrap_or(text) {
        "0.1" => Ok(Version::V0_1),
        "1" => Ok(Version::V1),
        "2" => Ok(Version::V2),
        other => Err(ReadError::NotYet(format!(
            "LibrePCB file version \"{}\" (we read 0.1, 1, and 2)",
            printable(other)
        ))),
    }
}

/// The boards of a project, by their files.
pub fn board_paths(tree: &dyn Tree) -> Result<Vec<String>, ReadError> {
    let bytes = needed(tree, BOARDS_PATH)?;
    let root = parse(&bytes, "librepcb_boards", BOARDS_PATH)?;
    let mut out = Vec::new();
    for b in root.all("board") {
        let path = b.word(0).ok_or_else(|| bad("a board has no file"))?;
        if out.len() >= MAX_BOARDS {
            return Err(bad("the project has too many boards"));
        }
        if folder_of(path).is_none() {
            return Err(bad("a board's file lies outside the project's boards"));
        }
        out.push(path.to_string());
    }
    if out.is_empty() {
        return Err(bad("the project has no board"));
    }
    Ok(out)
}

/// The folder's name in `boards/<name>/board.lp`; `None` for any other path.
fn folder_of(path: &str) -> Option<&str> {
    let name = path.strip_prefix("boards/")?.strip_suffix("/board.lp")?;
    let plain = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control);
    plain.then_some(name)
}

fn needed(tree: &dyn Tree, path: &str) -> Result<Vec<u8>, ReadError> {
    tree.file(path, MAX_FILE_BYTES)?
        .ok_or_else(|| bad(format!("the project has no {path}")))
}

/// The board that `wanted` names: by the name that LibrePCB shows, by its folder, or by its file.
/// Without a name, the project must have one board.
fn choose(tree: &dyn Tree, wanted: Option<&str>) -> Result<Vec<u8>, ReadError> {
    let paths = board_paths(tree)?;
    if let ([only], None) = (paths.as_slice(), wanted) {
        return needed(tree, only);
    }
    let mut names = Vec::new();
    for path in &paths {
        if wanted.is_some_and(|w| w == path || folder_of(path) == Some(w)) {
            return needed(tree, path);
        }
    }
    for path in &paths {
        let bytes = needed(tree, path)?;
        let name = parse(&bytes, "librepcb_board", path)?
            .get("name")
            .unwrap_or_default()
            .to_string();
        if wanted == Some(name.as_str()) {
            return Ok(bytes);
        }
        names.push(printable(&name));
    }
    let listed = names.join(", ");
    Err(bad(match wanted {
        Some(w) => format!("the project has no board {}; it has {listed}", printable(w)),
        None => format!(
            "the project has {} boards ({listed}); choose one with --board NAME",
            names.len()
        ),
    }))
}

/// The selected board's own name, separate from the project's name.
pub fn board_name(tree: &dyn Tree, wanted: Option<&str>) -> Result<String, ReadError> {
    let bytes = choose(tree, wanted)?;
    let root = parse(&bytes, "librepcb_board", "board.lp")?;
    root.get("name")
        .map(circuit::short)
        .transpose()
        .map(|n| n.unwrap_or_default())
}

/// Reads one board of a project. `wanted` names it when the project has more than one.
pub fn read_project(tree: &dyn Tree, wanted: Option<&str>) -> Result<ReadOutcome, ReadError> {
    let line = tree
        .file(VERSION_PATH, MAX_VERSION_BYTES)?
        .ok_or_else(|| bad(format!("the project has no {VERSION_PATH}")))?;
    let version = version(&line)?;
    let bytes = choose(tree, wanted)?;
    let mut tally = notes::Tally::default();
    let mut fields = PartFields::default();
    let circuit = circuit::read(
        &needed(tree, "circuit/circuit.lp")?,
        &mut tally,
        &mut fields,
    )?;
    let (mut name, mut revision) = (None, None);
    if let Some(bytes) = tree.file("project/metadata.lp", MAX_FILE_BYTES)? {
        let root = parse(&bytes, "librepcb_project_metadata", "metadata.lp")?;
        tally.others(&root, &["name", "author", "version", "created"]);
        tally.dropped(
            root.all("author")
                .count()
                .saturating_add(root.all("created").count()),
            "fact(s) about the project (author and date): omitted",
        );
        name = root.get("name").map(circuit::short).transpose()?;
        revision = root.get("version").map(circuit::short).transpose()?;
    }
    let project = board::Project {
        version,
        name,
        revision,
        circuit: &circuit,
    };
    let mut out = board::read(&bytes, tree, &project, tally)?;
    out.notes.extend(fields.notes());
    Ok(out)
}

/// Every layer that the board uses, as [`read_project`] reads it.
pub fn layers(tree: &dyn Tree, wanted: Option<&str>) -> Result<Vec<LayerListing>, ReadError> {
    let board = read_project(tree, wanted)?.board;
    let counts = counts(&board);
    Ok(board
        .layers
        .iter()
        .zip(counts)
        .enumerate()
        .map(|(i, (layer, counts))| LayerListing {
            name: layer.name.clone(),
            drawn_as: match layer.kind {
                LayerKind::Copper | LayerKind::Plane if board.is_all_copper(i) => {
                    DrawnAs::AllCopper
                }
                LayerKind::Copper | LayerKind::Plane => {
                    DrawnAs::Copper(copper_number(&board.layers, i))
                }
                LayerKind::Silkscreen => DrawnAs::Silkscreen(layer.side),
                LayerKind::SolderMask
                | LayerKind::Paste
                | LayerKind::Outline
                | LayerKind::Other => DrawnAs::LeftOut,
            },
            side: layer.side,
            kind: None,
            pair: None,
            user_name: None,
            purpose: layer.purpose.clone(),
            role_source: None,
            counts,
        })
        .collect())
}

/// How many objects of the board lie on each of its layers.
fn counts(board: &Board) -> Vec<LayerCounts> {
    let mut out = vec![LayerCounts::default(); board.layers.len()];
    let copper: BTreeSet<usize> = (0..board.layers.len())
        .filter(|i| {
            board
                .layers
                .get(*i)
                .is_some_and(|l| l.kind == LayerKind::Copper && l.position.is_some())
        })
        .collect();
    let last = copper.last().copied().unwrap_or_default();
    let mut add = |layer: usize, one: fn(&mut LayerCounts)| {
        if let Some(counts) = out.get_mut(layer) {
            one(counts);
        }
    };
    for item in &board.copper {
        match item {
            CopperItem::Track { layer, .. } => add(*layer, |c| c.lines = c.lines.saturating_add(1)),
            CopperItem::TrackArc { layer, .. } => {
                add(*layer, |c| c.arcs = c.arcs.saturating_add(1))
            }
            CopperItem::Region { layer, .. } => {
                add(*layer, |c| c.areas = c.areas.saturating_add(1))
            }
            CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. } => {
                add(*layer, |c| c.pads = c.pads.saturating_add(1));
            }
            CopperItem::Via { layers, .. } => {
                let (from, to) = layers.unwrap_or((0, last));
                for layer in copper.range(from..=to.max(from)) {
                    add(*layer, |c| c.vias = c.vias.saturating_add(1));
                }
            }
        }
    }
    for graphic in &board.graphics {
        match graphic {
            Graphic::Line { layer, .. } | Graphic::Path { layer, .. } => {
                add(*layer, |c| c.lines = c.lines.saturating_add(1));
            }
            Graphic::Arc { layer, .. } => add(*layer, |c| c.arcs = c.arcs.saturating_add(1)),
            Graphic::Area { layer, .. } => add(*layer, |c| c.areas = c.areas.saturating_add(1)),
        }
    }
    for text in &board.texts {
        add(text.layer, |c| c.texts = c.texts.saturating_add(1));
    }
    for pour in &board.pours {
        for layer in &pour.layers {
            add(*layer, |c| c.areas = c.areas.saturating_add(1));
        }
    }
    out
}

/// The format as the command lists it. One file is never a whole board, so [`InputFormat::read`]
/// always refuses; the command reads a project with [`read_project`].
pub struct LibrePcb;

impl InputFormat for LibrePcb {
    fn id(&self) -> &'static str {
        "librepcb"
    }

    fn name(&self) -> &'static str {
        "LibrePCB project"
    }

    /// None: a project is a folder or an archive, which the command tells by what it holds.
    fn extensions(&self) -> &'static [&'static str] {
        &[]
    }

    fn detect(&self, _head: &[u8], _extension: Option<&str>) -> Detection {
        Detection::No
    }

    fn read(&self, _bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        Err(ReadError::NotYet(
            "one file of a LibrePCB project; give the project's folder, its .lpp file, or a .lppz archive"
                .into(),
        ))
    }
}
