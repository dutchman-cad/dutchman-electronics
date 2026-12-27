//! Linked 3D models: a board can link a part to a model file it does not hold
//! ([`ModelSource::External`]). This looks for each linked file in the folders it is given and,
//! when it finds the right one, turns the part's model into an embedded one, as if the board held
//! the file.
//!
//! - Altium keeps the file's bare name and a checksum of it (see
//!   `altium_pcbdoc::model_checksum`): a file is used only when its checksum is the board's.
//! - KiCad keeps a path, often under a path variable (`${KICAD9_3DMODEL_DIR}/x.3dshapes/y.step`),
//!   and no checksum. The file is used by its name alone, as KiCad itself finds it, with an Info
//!   note saying so. Host lookup locations are supplied by the command; a `.wrl` (a mesh) is replaced by a STEP file of the same name next to it; and a model
//!   matched only by bare name and far larger than its part's pads is taken for the wrong file and not used.
//!
//! The reader crates never touch the file system; this is the command's step after reading.

mod box_shape;
pub(crate) mod plain_block;
pub(crate) use box_shape::step_is_box;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use board_model::{
    Board, CopperItem, EmbeddedModel, InputFormat, ModelSource, Note, ReadOutcome, Segment,
    Severity, MAX_INPUT_BYTES,
};

/// How many names a folder may list before the rest is not looked at.
const MAX_ENTRIES: usize = 100_000;
/// How many linked files get a note of their own; the rest are counted.
const MAX_NAMED: usize = 20;
/// The prefix of the ids given to linked files, so they cannot meet an embedded model's id.
const ID_PREFIX: &str = "linked:";
/// A model found by name alone is not used when it is more than this many times the size of its
/// part's pads, in either direction.
const MAX_SIZE_RATIO: f64 = 10.0;
/// The most points read from a STEP file to measure it.
const MAX_POINTS: usize = 2_000_000;

/// The folders a board's linked models are looked for in: the board's own folder and its
/// `Models` folder (Altium's default model search path, `.\Models`), then `extra` in order.
pub fn folders(board: &Path, extra: &[PathBuf]) -> Vec<PathBuf> {
    let dir = board
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut list = vec![dir.to_path_buf(), dir.join("Models")];
    list.extend(extra.iter().cloned());
    list
}

/// All host-specific locations and variables, captured once by the command.
#[derive(Debug, Default)]
pub struct SystemPaths {
    pub env: BTreeMap<String, String>,
    /// Roots containing version folders with kicad_common.json.
    pub config_roots: Vec<PathBuf>,
    /// Observed library roots, with their version when known.
    pub stock_roots: Vec<(String, PathBuf)>,
}

impl SystemPaths {
    pub fn from_system() -> Self {
        let env: BTreeMap<String, String> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        Self::from_env(env)
    }

    fn from_env(env: BTreeMap<String, String>) -> Self {
        let mut paths = Self {
            env,
            ..Self::default()
        };
        if paths
            .env
            .get("DUTCHMAN_ELECTRONICS_KICAD")
            .is_some_and(|v| v == "none")
        {
            return paths;
        }
        let home = paths
            .env
            .get("HOME")
            .or_else(|| paths.env.get("USERPROFILE"))
            .map(PathBuf::from);
        if let Some(home) = home {
            let config = paths
                .env
                .get("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            paths.config_roots.extend([
                config.join("kicad"),
                home.join(".var")
                    .join("app")
                    .join("org.kicad.KiCad")
                    .join("config")
                    .join("kicad"),
                home.join("Library").join("Preferences").join("kicad"),
            ]);
            paths.stock_roots.push((
                String::new(),
                home.join("Applications")
                    .join("KiCad")
                    .join("KiCad.app")
                    .join("Contents")
                    .join("SharedSupport")
                    .join("3dmodels"),
            ));
            for arch in ["x86_64", "aarch64"] {
                paths.stock_roots.push((
                    String::new(),
                    home.join(".local")
                        .join("share")
                        .join("flatpak")
                        .join("runtime")
                        .join("org.kicad.KiCad.Library.Packages3D")
                        .join(arch)
                        .join("stable")
                        .join("active")
                        .join("files")
                        .join("3dmodels"),
                ));
            }
        }
        if let Some(appdata) = paths.env.get("APPDATA") {
            paths
                .config_roots
                .push(PathBuf::from(appdata).join("kicad"));
        }
        if let Some(programs) = paths.env.get("ProgramFiles") {
            for (version, dir) in version_dirs(&PathBuf::from(programs).join("KiCad")) {
                paths
                    .stock_roots
                    .push((version, dir.join("share").join("kicad").join("3dmodels")));
            }
        }
        for base in [
            PathBuf::from("/").join("Applications").join("KiCad"),
            paths
                .env
                .get("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("Applications")
                .join("KiCad"),
        ] {
            for (version, dir) in version_dirs(&base) {
                paths.stock_roots.push((
                    version,
                    dir.join("KiCad.app")
                        .join("Contents")
                        .join("SharedSupport")
                        .join("3dmodels"),
                ));
            }
        }
        paths.stock_roots.extend([
            (
                String::new(),
                PathBuf::from("/")
                    .join("var")
                    .join("lib")
                    .join("flatpak")
                    .join("app")
                    .join("org.kicad.KiCad")
                    .join("current")
                    .join("active")
                    .join("files")
                    .join("share")
                    .join("kicad")
                    .join("3dmodels"),
            ),
            (
                String::new(),
                PathBuf::from("/")
                    .join("usr")
                    .join("share")
                    .join("kicad")
                    .join("3dmodels"),
            ),
            (
                String::new(),
                PathBuf::from("/")
                    .join("Applications")
                    .join("KiCad")
                    .join("KiCad.app")
                    .join("Contents")
                    .join("SharedSupport")
                    .join("3dmodels"),
            ),
        ]);
        for arch in ["x86_64", "aarch64"] {
            paths.stock_roots.push((
                String::new(),
                PathBuf::from("/")
                    .join("var")
                    .join("lib")
                    .join("flatpak")
                    .join("runtime")
                    .join("org.kicad.KiCad.Library.Packages3D")
                    .join(arch)
                    .join("stable")
                    .join("active")
                    .join("files")
                    .join("3dmodels"),
            ));
        }
        paths
    }
}

fn version_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let mut dirs: Vec<_> = child_dirs(root)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?.to_string();
            version_number(&name)?;
            Some((name, p))
        })
        .collect();
    dirs.sort();
    dirs
}

fn version_number(s: &str) -> Option<(u32, u32)> {
    let mut parts = s.split('.');
    Some((
        parts.next()?.parse().ok()?,
        parts.next().unwrap_or("0").parse().ok()?,
    ))
}

fn child_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .take(MAX_ENTRIES)
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

#[derive(Default)]
struct Install {
    version: String,
    vars: BTreeMap<String, String>,
    stocks: Vec<PathBuf>,
}

/// Ordered model lookup for one board. No host paths are read unless supplied explicitly.
pub struct Search {
    board: PathBuf,
    project: PathBuf,
    extra: Vec<PathBuf>,
    env: BTreeMap<String, String>,
    installs: Vec<Install>,
    pub install_found: bool,
    cache: RefCell<BTreeMap<PathBuf, Vec<Listed>>>,
    diagnostics: RefCell<Vec<Note>>,
    entries_left: RefCell<usize>,
}

impl Search {
    pub fn new(
        board: &Path,
        extra: &[PathBuf],
        saved: Option<&str>,
        system: Option<&SystemPaths>,
    ) -> Self {
        let mut installs: BTreeMap<String, Install> = BTreeMap::new();
        if let Some(system) = system {
            let mut budget = 4 * 1024 * 1024;
            for root in &system.config_roots {
                for (version, dir) in version_dirs(root) {
                    let install = installs.entry(version.clone()).or_insert_with(|| Install {
                        version,
                        ..Install::default()
                    });
                    if let Read::Bytes(bytes) =
                        read_within(&dir.join("kicad_common.json"), &mut budget)
                    {
                        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                            if let Some(vars) = value
                                .pointer("/environment/vars")
                                .and_then(|v| v.as_object())
                            {
                                for (key, value) in vars.iter().take(MAX_ENTRIES) {
                                    if let Some(value) = value.as_str() {
                                        install
                                            .vars
                                            .entry(key.clone())
                                            .or_insert_with(|| value.into());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for (version, root) in &system.stock_roots {
                if !root.is_dir() {
                    continue;
                }
                let versions = vec![if version.is_empty() {
                    "unknown".into()
                } else {
                    version.clone()
                }];
                for version in versions {
                    installs
                        .entry(version.clone())
                        .or_insert_with(|| Install {
                            version,
                            ..Install::default()
                        })
                        .stocks
                        .push(root.clone());
                }
            }
        }
        let mut installs: Vec<_> = installs.into_values().collect();
        let saved = saved.and_then(version_number);
        installs.sort_by_key(|i| {
            (
                std::cmp::Reverse(version_number(&i.version) == saved),
                std::cmp::Reverse(version_number(&i.version)),
            )
        });
        let board_folder = board
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let board_folder = board_folder
            .canonicalize()
            .unwrap_or_else(|_| board_folder.to_path_buf());
        let board_folder = PathBuf::from(strip_verbatim(&board_folder.to_string_lossy()));
        let project = project_root(board, &board_folder);
        Self {
            board: board_folder,
            project,
            extra: extra.to_vec(),
            env: system.map(|s| s.env.clone()).unwrap_or_default(),
            install_found: !installs.is_empty(),
            installs,
            cache: RefCell::new(BTreeMap::new()),
            diagnostics: RefCell::new(Vec::new()),
            entries_left: RefCell::new(MAX_ENTRIES * 8),
        }
    }

    fn expand(&self, file: &str, install: Option<&Install>) -> Option<String> {
        // Reject traversal before expansion; variable values may legitimately be absolute.
        if file.split(['/', '\\']).any(|p| p == "..") {
            return None;
        }
        let mut text = file.to_string();
        for _ in 0..16 {
            let Some(start) = text.find("${").or_else(|| text.find("$(")) else {
                return Some(text);
            };
            let rest = text.get(start.saturating_add(2)..)?;
            let end = rest.find(['}', ')'])?;
            let var = rest.get(..end)?;
            let stock = install
                .and_then(|i| i.stocks.first())
                .map(|p| p.to_string_lossy().into_owned());
            let project = self.project.to_string_lossy();
            let value = if var == "KIPRJMOD" {
                Some(project.as_ref())
            } else {
                self.env
                    .get(var)
                    .map(String::as_str)
                    .or_else(|| install.and_then(|i| i.vars.get(var)).map(String::as_str))
                    .or_else(|| {
                        if is_known_variable(var) {
                            stock.as_deref()
                        } else {
                            None
                        }
                    })
            }?;
            text = format!(
                "{}{value}{}",
                text.get(..start)?,
                rest.get(end.saturating_add(1)..)?
            );
            if text.len() > 64 * 1024 {
                return None;
            }
        }
        None
    }

    fn direct(&self, file: &str, install: Option<&Install>, budget: &mut usize) -> Named {
        let Some(expanded) = self.expand(file, install) else {
            return Named::Nothing;
        };
        let normalized = expanded.replace('\\', "/");
        if normalized.split('/').any(|p| p == "..") {
            return Named::NotPlain;
        }
        let path = Path::new(&normalized);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.board.join(path)
        };
        let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|s| s.to_str()))
        else {
            return Named::NotPlain;
        };
        self.cached_model(name, &folder_case(parent), budget, false)
    }

    /// Looks for a link as it is written, and then with its percent escapes decoded.
    fn lookup(&self, file: &str, budget: &mut usize) -> (Named, String) {
        let written = self.lookup_written(file, budget);
        if matches!(written.0, Named::File(..) | Named::OverBudget) {
            return written;
        }
        let Some(decoded) = crate::percent::decoded(file) else {
            return written;
        };
        let found = self.lookup_written(&decoded, budget);
        match found.0 {
            Named::Nothing | Named::NotPlain => written,
            _ => found,
        }
    }

    fn lookup_written(&self, file: &str, budget: &mut usize) -> (Named, String) {
        let local_url;
        let file = if file.starts_with("https://") || file.starts_with("http://") {
            local_url = file
                .split(['?', '#'])
                .next()
                .unwrap_or(file)
                .rsplit('/')
                .next()
                .unwrap_or(file)
                .to_string();
            local_url.as_str()
        } else {
            file
        };
        if file.split(['/', '\\']).any(|p| p == "..") {
            return (Named::NotPlain, "file".into());
        }
        let first = self.installs.first();
        let direct = self.direct(file, first, budget);
        let mut mesh = matches!(direct, Named::Mesh);
        if matches!(direct, Named::File(..) | Named::OverBudget) {
            return (direct, "file".into());
        }
        if link_parts(file).is_none() {
            return (Named::NotPlain, "file".into());
        }
        let project_dirs = child_dirs(&self.project);
        let board_dirs = child_dirs(&self.board);
        let named_dirs = |dirs: &[PathBuf], name: &str| -> Vec<PathBuf> {
            dirs.iter()
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
                .cloned()
                .collect()
        };
        let mut roots = named_dirs(&project_dirs, "3dmodels");
        roots.extend(named_dirs(&project_dirs, "packages3d"));
        roots.extend(named_dirs(&board_dirs, "Models"));
        roots.extend(
            project_dirs
                .iter()
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("3dshapes"))
                })
                .cloned(),
        );
        roots.push(self.board.clone());
        for dir in &roots {
            let result = self.cached_model(file, dir, budget, dir != &self.board);
            mesh |= matches!(result, Named::Mesh);
            if matches!(result, Named::File(..) | Named::OverBudget) {
                return (result, "project".into());
            }
        }
        for install in &self.installs {
            // Config variables are direct locations, not stock-library provenance.
            let result = self.direct(file, Some(install), budget);
            mesh |= matches!(result, Named::Mesh);
            if matches!(result, Named::File(..) | Named::OverBudget) {
                return (result, "file".into());
            }
            for root in &install.stocks {
                let result = self.cached_model(file, root, budget, true);
                mesh |= matches!(result, Named::Mesh);
                if matches!(result, Named::File(..) | Named::OverBudget) {
                    return (result, format!("kicad/{}", install.version));
                }
            }
        }
        for root in &self.extra {
            let result = self.cached_model(file, root, budget, true);
            mesh |= matches!(result, Named::Mesh);
            if matches!(result, Named::File(..) | Named::OverBudget) {
                return (result, "user".into());
            }
        }
        (
            if mesh { Named::Mesh } else { Named::Nothing },
            "user".into(),
        )
    }

    fn cached_model(&self, file: &str, root: &Path, budget: &mut usize, recursive: bool) -> Named {
        let mut cache = self.cache.borrow_mut();
        let files = cache.entry(root.to_path_buf()).or_insert_with(|| {
            walk(
                root,
                &mut self.entries_left.borrow_mut(),
                if root == self.board { 0 } else { 8 },
                &mut self.diagnostics.borrow_mut(),
            )
        });
        let direct_files: Vec<_>;
        let files = if recursive {
            files.as_slice()
        } else {
            direct_files = files
                .iter()
                .filter(|f| f.relative.len() == 1)
                .cloned()
                .collect();
            &direct_files
        };
        listed_model(
            file,
            root,
            budget,
            files,
            &mut self.diagnostics.borrow_mut(),
        )
    }
}

fn strip_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
    }
}

/// The nearest same-stem project, in the board folder or at most two parents above it.
pub(crate) fn project_root(board: &Path, folder: &Path) -> PathBuf {
    let Some(stem) = board.file_stem() else {
        return folder.to_path_buf();
    };
    let mut name = stem.to_os_string();
    name.push(".kicad_pro");
    for dir in folder.ancestors().take(3) {
        if dir.join(&name).is_file() {
            return dir.to_path_buf();
        }
    }
    folder.to_path_buf()
}

/// Source labels are local metadata on resolved model IDs, never format knowledge in the neutral model.
pub fn model_source(model: &board_model::ModelRef) -> &str {
    match &model.source {
        ModelSource::Embedded { id } => id
            .strip_prefix(ID_PREFIX)
            .and_then(|s| s.split(':').next())
            .unwrap_or("embedded"),
        ModelSource::External { .. } => "missing",
        _ => "board",
    }
}

/// The id of the `count`th model file that the person's own model map names.
pub(crate) fn user_model_id(count: usize, name: &str) -> String {
    format!("{ID_PREFIX}user:map-{count}:{name}")
}

/// What was found for one linked file.
enum Lookup {
    Used,
    /// Used by its name alone (the format keeps no checksum): the name of the file found.
    UsedByName(String),
    Located(String, String, usize),
    /// Files of that name were found, but none has the board's checksum.
    Differs,
    NotFound(String),
    /// The board gives no checksum while its format keeps one, so a file could not be told from
    /// another of the same name.
    Unchecked,
    /// Not a plain file name (it names a folder or climbs out of one).
    NotPlain,
    /// Reading it would pass the limit for all linked files together.
    OverBudget,
    /// Only a mesh (`.wrl`) of that name was found, and no STEP file beside it.
    MeshOnly,
}

/// A model found for a link, as given to the parts that use it.
struct Resolved {
    id: String,
    size_check: bool,
    /// The model's size in x and y, when it could be measured.
    size: Option<[f64; 2]>,
}

/// Replaces each linked model whose file is found in `folders` by an embedded one, and returns
/// notes on what was used and what was not.
pub fn resolve(
    outcome: &mut ReadOutcome,
    format: &dyn InputFormat,
    folders: &[PathBuf],
) -> Vec<Note> {
    resolve_with(outcome, format, folders, None)
}

pub fn resolve_with(
    outcome: &mut ReadOutcome,
    format: &dyn InputFormat,
    folders: &[PathBuf],
    context: Option<&Search>,
) -> Vec<Note> {
    // Each linked (file, checksum) once, with how many parts use it.
    let mut linked: BTreeMap<(String, Option<u32>), usize> = BTreeMap::new();
    let all = outcome
        .board
        .components
        .iter()
        .flat_map(|p| p.models.iter())
        .chain(outcome.board.free_models.iter());
    for m in all {
        if let ModelSource::External { file, checksum } = &m.source {
            // A web address is for the downloader, not for a search of folders.
            let lower = file.get(..8).unwrap_or(file).to_ascii_lowercase();
            if lower.starts_with("https://") || lower.starts_with("http://") {
                continue;
            }
            *linked.entry((file.clone(), *checksum)).or_default() += 1;
        }
    }
    // A format that computes checksums computes one for an empty file too.
    let computes = format.model_checksum(&[]).is_some();
    let mut budget = MAX_INPUT_BYTES;
    let mut results = Vec::new();
    let mut found: BTreeMap<(String, Option<u32>), Resolved> = BTreeMap::new();
    for ((file, checksum), parts) in &linked {
        let key = (file.clone(), *checksum);
        let mut add = |name: String, step: Vec<u8>, size_check: bool, source: &str| {
            let id = format!(
                "{ID_PREFIX}{source}:{}:{name}",
                found.len().saturating_add(1)
            );
            let size = size_check.then(|| step_size(&step)).flatten();
            outcome.models.push(EmbeddedModel {
                id: id.clone(),
                name,
                step,
            });
            found.insert(
                key.clone(),
                Resolved {
                    id,
                    size_check,
                    size,
                },
            );
        };
        let lookup = match (*checksum, computes) {
            (Some(_), true) if !is_plain(file) => Lookup::NotPlain,
            (Some(want), true) => match find(file, want, format, folders, &mut budget) {
                Found::File(step, index) => {
                    add(
                        file.clone(),
                        step,
                        false,
                        if index < 2 { "file" } else { "user" },
                    );
                    Lookup::Used
                }
                Found::Differs => Lookup::Differs,
                Found::Nothing => Lookup::NotFound(format!("board/Models/--models folders: {}", folders.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))),
                Found::OverBudget => Lookup::OverBudget,
            },
            (None, false) => match context
                .map(|c| c.lookup(file, &mut budget))
                .unwrap_or_else(|| (by_name(file, folders, &mut budget), "user".into()))
            {
                (Named::File(name, step, choices, weak), source) if context.is_some() => {
                    add(
                        name.clone(),
                        step,
                        weak && source != "file" && !source.starts_with("kicad/"),
                        &source,
                    );
                    Lookup::Located(name, source, choices)
                }
                (Named::File(name, step, _, weak), _) => {
                    add(name.clone(), step, weak, "user");
                    Lookup::UsedByName(name)
                }
                (Named::Mesh, _) => Lookup::MeshOnly,
                (Named::Nothing, _) => Lookup::NotFound(context.map(|c| {
                    format!("linked location; project folders (3dmodels, packages3d, Models, *.3dshapes) and board folder; KiCad libraries found; --models folders; searched roots: {}", c.cache.borrow().keys().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))
                }).unwrap_or_else(|| folders.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))),
                (Named::NotPlain, _) => Lookup::NotPlain,
                (Named::OverBudget, _) => Lookup::OverBudget,
            },
            _ => Lookup::Unchecked,
        };
        results.push((file.clone(), *parts, lookup));
    }

    let pads = pad_sizes(&outcome.board);
    let mut too_large: Vec<(String, String, [f64; 2], [f64; 2])> = Vec::new();
    for p in &mut outcome.board.components {
        for model in &mut p.models {
            let ModelSource::External { file, checksum } = &model.source else {
                continue;
            };
            let Some(r) = found.get(&(file.clone(), *checksum)) else {
                continue;
            };
            if r.size_check {
                if let (Some(size), Some(pad)) = (r.size, pads.get(&p.designator)) {
                    if far_larger(size, *pad) {
                        too_large.push((p.designator.clone(), file.clone(), size, *pad));
                        continue;
                    }
                }
            }
            model.source = ModelSource::Embedded { id: r.id.clone() };
        }
    }
    // We skip the size check for free bodies because they have no pads to compare against.
    for model in &mut outcome.board.free_models {
        let ModelSource::External { file, checksum } = &model.source else {
            continue;
        };
        if let Some(r) = found.get(&(file.clone(), *checksum)) {
            model.source = ModelSource::Embedded { id: r.id.clone() };
        }
    }
    // A model no part uses after all is not handed on.
    let used: BTreeSet<&str> = outcome
        .board
        .components
        .iter()
        .flat_map(|p| p.models.iter())
        .chain(outcome.board.free_models.iter())
        .filter_map(|m| match &m.source {
            ModelSource::Embedded { id } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    outcome
        .models
        .retain(|m| !m.id.starts_with(ID_PREFIX) || used.contains(m.id.as_str()));
    for (_, file, _, _) in &too_large {
        if let Some((_, parts, _)) = results.iter_mut().find(|(f, _, _)| f == file) {
            *parts = parts.saturating_sub(1);
        }
    }
    let mut notes = notes(&results);
    if let Some(context) = context {
        notes.extend(context.diagnostics.borrow_mut().drain(..));
    }
    for (designator, file, size, pad) in too_large.iter().take(MAX_NAMED) {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{designator}'s model file {file} measures {:.1} x {:.1} mm, more than \
                 {MAX_SIZE_RATIO} times its pads ({:.1} x {:.1} mm), so it is taken for the wrong \
                 file and not used",
                size[0], size[1], pad[0], pad[1]
            ),
        });
    }
    if too_large.len() > MAX_NAMED {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "and {} more part(s) whose model file is far larger than their pads, not used",
                too_large.len() - MAX_NAMED
            ),
        });
    }
    notes
}

/// The largest file that [`embed_beside`] takes, which is the largest model the KiCad writer
/// takes: a larger one stays a link.
const MAX_BESIDE: u64 = 32 << 20;

/// For a KiCad board that becomes a KiCad board or a Circuit JSON file: a link that leads
/// somewhere only where the board is (a relative path, one from the project's folder, or an
/// absolute one) and has its STEP file there becomes that file, so that the new board brings it
/// along. We look at the link's own place only, search no folders, and take no file of a KiCad
/// library.
pub fn embed_beside(outcome: &mut ReadOutcome, board: &Path) -> Vec<Note> {
    let folder = board
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let project = project_root(board, folder);
    let mut budget = MAX_INPUT_BYTES;
    // What each link became, so that a file is read once.
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut copied = 0_usize;
    let files = &mut outcome.models;
    let models = outcome
        .board
        .components
        .iter_mut()
        .flat_map(|p| p.models.iter_mut())
        .chain(outcome.board.free_models.iter_mut());
    for model in models {
        let ModelSource::External { file, .. } = &model.source else {
            continue;
        };
        let id = found.entry(file.clone()).or_insert_with(|| {
            let decoded = crate::percent::decoded(file);
            let (name, step) = [Some(file.as_str()), decoded.as_deref()]
                .into_iter()
                .flatten()
                .filter_map(|link| local_path(link, folder, &project))
                .find_map(|path| step_at(&path, &mut budget))?;
            copied = copied.saturating_add(1);
            let id = format!("{ID_PREFIX}file:{copied}:{name}");
            files.push(EmbeddedModel {
                id: id.clone(),
                name,
                step,
            });
            Some(id)
        });
        if let Some(id) = id {
            model.source = ModelSource::Embedded { id: id.clone() };
        }
    }
    let mut notes = Vec::new();
    if copied > 0 {
        info(
            &mut notes,
            format!(
                "{copied} linked 3D model file(s) were found where the board links them; the new \
                 board brings them along"
            ),
        );
    }
    notes
}

/// The folders and the file name of a link that is short, has no control character, is no address
/// with a scheme, and climbs out of no folder (`..`); a backslash separates folders too.
fn plain_parts(link: &str) -> Option<Vec<&str>> {
    if link.len() > 1024 || link.chars().any(char::is_control) || link.contains("://") {
        return None;
    }
    let parts: Vec<&str> = link.split(['/', '\\']).collect();
    (!parts.contains(&"..")).then_some(parts)
}

/// Where a relative link leads below a board file's folder.
pub(crate) enum Beside {
    Found(PathBuf),
    /// Not a relative path, or one that leads out of the folder.
    Refused,
    Missing,
}

/// The file that `link` names below `folder`, for a board whose links must not reach anything
/// else: an absolute path, a drive letter, a network path, a variable, `..`, and a symbolic link
/// that leads out of the folder are all refused.
pub(crate) fn beside(folder: &Path, link: &str) -> Beside {
    if link.starts_with(['/', '\\', '$']) || link.contains(':') {
        return Beside::Refused;
    }
    let Some(parts) = plain_parts(link) else {
        return Beside::Refused;
    };
    let mut path = folder.to_path_buf();
    path.extend(parts.iter().filter(|p| !p.is_empty() && **p != "."));
    let (Ok(root), Ok(real)) = (folder.canonicalize(), path.canonicalize()) else {
        return Beside::Missing;
    };
    if !real.starts_with(root) {
        Beside::Refused
    } else if real.is_file() {
        Beside::Found(real)
    } else {
        Beside::Missing
    }
}

/// Where on this computer a link of the board's own leads: from the project's folder, from the
/// board's folder, or an absolute path. `None` for any other variable, for a link that climbs
/// out of a folder (`..`) or names a network computer, and for a place in a KiCad library.
fn local_path(file: &str, folder: &Path, project: &Path) -> Option<PathBuf> {
    if file.starts_with("//") || file.starts_with("\\") {
        return None;
    }
    plain_parts(file)?;
    let from_project = ["${KIPRJMOD}", "$(KIPRJMOD)"]
        .iter()
        .find_map(|variable| file.strip_prefix(variable));
    let rest = from_project.unwrap_or(file);
    if rest.contains("${") || rest.contains("$(") {
        return None;
    }
    let parts = plain_parts(rest)?;
    let in_library = parts.windows(2).any(|pair| {
        matches!(pair, [parent, child] if child.eq_ignore_ascii_case("3dmodels")
            && ["kicad", "SharedSupport", "files"]
                .iter()
                .any(|name| parent.eq_ignore_ascii_case(name)))
    });
    if in_library {
        return None;
    }
    let below = parts.iter().filter(|p| !p.is_empty() && **p != ".");
    let mut path = match from_project {
        Some(_) => project.to_path_buf(),
        None if Path::new(file).is_absolute() => return Some(PathBuf::from(file)),
        None => folder.to_path_buf(),
    };
    path.extend(below);
    Some(path)
}

/// The STEP file at `path`, or beside it for a link to a mesh, and its name.
pub(crate) fn step_at(path: &Path, budget: &mut usize) -> Option<(String, Vec<u8>)> {
    let name = path.file_name()?.to_str()?;
    let candidates = match stem_of_mesh(name) {
        Some(stem) => vec![
            path.with_file_name(format!("{stem}.step")),
            path.with_file_name(format!("{stem}.stp")),
        ],
        None => vec![path.to_path_buf()],
    };
    candidates.into_iter().find_map(|path| {
        let fits = std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_BESIDE);
        if !fits {
            return None;
        }
        match read_step(&path, budget, &mut Vec::new()) {
            Read::Bytes(bytes) => Some((path.file_name()?.to_str()?.to_string(), bytes)),
            Read::TooBig | Read::Unreadable => None,
        }
    })
}

/// Bake model scales into separate embedded files; never stretch a placement matrix.
/// Failed rewrites are cached too, and the original file remains untouched.
pub(crate) fn embed_scales(outcome: &mut ReadOutcome) {
    let mut cache: BTreeMap<(String, String), Result<String, String>> = BTreeMap::new();
    let mut budget = MAX_INPUT_BYTES;
    let models = &mut outcome.models;
    for model in outcome
        .board
        .components
        .iter_mut()
        .flat_map(|p| &mut p.models)
        .chain(outcome.board.free_models.iter_mut())
    {
        let scale = model.scale;
        if scale.iter().all(|s| *s == 1.0) {
            continue;
        }
        let ModelSource::Embedded { id } = &model.source else {
            continue;
        };
        let key = (
            id.clone(),
            if scale.iter().all(|s| *s == scale[0]) {
                scale[0].to_string()
            } else {
                format!("{}x{}x{}", scale[0], scale[1], scale[2])
            },
        );
        let result = cache.entry(key.clone()).or_insert_with(|| {
            let original = models
                .iter()
                .find(|m| m.id == *id)
                .ok_or("missing STEP model")?;
            let step = crate::step_scale::rewrite_axes(&original.step, scale)?;
            if step.len() > budget {
                return Err("scaled STEP files exceed size limit".into());
            }
            budget -= step.len();
            let new_id = format!("scaled:{id}@x{}", key.1);
            let stem = original
                .name
                .rsplit_once('.')
                .map(|(s, _)| s)
                .unwrap_or(&original.name);
            models.push(EmbeddedModel {
                id: new_id.clone(),
                name: format!("{stem}@x{}.step", key.1),
                step,
            });
            Ok(new_id)
        });
        match result {
            Ok(id) => {
                model.source = ModelSource::Embedded { id: id.clone() };
                model.scale = [1.0; 3];
            }
            Err(why) => {
                outcome.notes.push(Note {
                    severity: Severity::Warning,
                    message: format!(
                        "{} kept unscaled (non-uniform or unsupported scale): {why}",
                        model.name
                    ),
                });
            }
        }
    }
    if outcome
        .board
        .components
        .iter()
        .flat_map(|p| &p.models)
        .chain(outcome.board.free_models.iter())
        .all(|m| m.scale == [1.0; 3])
    {
        outcome.notes.retain(|n| {
            !n.message
                .ends_with("non-uniform 3D model scale(s) require STEP geometry rewriting")
        });
    }
}

enum Found {
    File(Vec<u8>, usize),
    Differs,
    Nothing,
    OverBudget,
}

/// The first file named `file` (any case) in `folders` whose checksum is `want`.
fn find(
    file: &str,
    want: u32,
    format: &dyn InputFormat,
    folders: &[PathBuf],
    budget: &mut usize,
) -> Found {
    let mut differs = false;
    for (index, folder) in folders.iter().enumerate() {
        for path in named(folder, file) {
            let bytes = match read_within(&path, budget) {
                Read::Bytes(bytes) => bytes,
                Read::TooBig => return Found::OverBudget,
                Read::Unreadable => continue,
            };
            if format.model_checksum(&bytes) == Some(want) {
                return Found::File(bytes, index);
            }
            differs = true;
        }
    }
    if differs {
        Found::Differs
    } else {
        Found::Nothing
    }
}

enum Named {
    /// Filename, bytes, candidate count, and whether only the bare name agrees.
    /// Exact paths and stock libraries are additionally trusted by the caller.
    File(String, Vec<u8>, usize, bool),
    Mesh,
    Nothing,
    NotPlain,
    OverBudget,
}

/// Remove the location prefix, retaining every usable trailing folder for project lookup.
fn project_parts(file: &str) -> Option<Vec<&str>> {
    let mut rest = file.trim();
    if let Some(after) = rest.strip_prefix("${").or_else(|| rest.strip_prefix("$(")) {
        let end = after.find(['}', ')'])?;
        rest = after.get(end.saturating_add(1)..)?;
    } else if rest.get(1..2) == Some(":") {
        rest = rest.get(2..)?;
    }
    let parts: Vec<_> = rest
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    (!parts.is_empty() && parts.iter().all(|p| is_plain(p))).then_some(parts)
}

/// At least one trailing parent folder agrees (two path parts with the filename).
fn folder_agreement(file: &str, path: &Path) -> bool {
    let Some(parts) = project_parts(file) else {
        return false;
    };
    let wanted = parts.iter().rev().nth(1);
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|p| p.to_str());
    matches!((wanted, parent), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
}

#[derive(Clone)]
struct Listed {
    path: PathBuf,
    relative: Vec<String>,
}

fn info(notes: &mut Vec<Note>, message: String) {
    notes.push(Note {
        severity: Severity::Info,
        message,
    });
}

fn walk(root: &Path, global: &mut usize, max_depth: usize, notes: &mut Vec<Note>) -> Vec<Listed> {
    walk_limited(root, global, max_depth, MAX_ENTRIES, notes)
}

fn walk_limited(
    root: &Path,
    global: &mut usize,
    max_depth: usize,
    mut local: usize,
    notes: &mut Vec<Note>,
) -> Vec<Listed> {
    let mut files = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = pending.pop() {
        if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
            info(
                notes,
                format!("symlinked folder skipped: {}", dir.display()),
            );
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children = Vec::new();
        for entry in entries {
            if local == 0 || *global == 0 {
                info(
                    notes,
                    format!(
                        "model walk entry budget cut short at {} ({})",
                        root.display(),
                        if *global == 0 {
                            "global cap"
                        } else {
                            "per-root limit"
                        }
                    ),
                );
                files.sort_by(|a: &Listed, b: &Listed| a.path.cmp(&b.path));
                return files;
            }
            local = local.saturating_sub(1);
            *global = global.saturating_sub(1);
            if let Ok(entry) = entry {
                children.push(entry);
            }
        }
        children.sort_by_key(|e| e.path());
        for entry in children {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() && entry.path().is_dir() {
                info(
                    notes,
                    format!("symlinked folder skipped: {}", entry.path().display()),
                );
            } else if kind.is_dir() {
                if depth < max_depth {
                    pending.push((entry.path(), depth.saturating_add(1)));
                } else if max_depth > 0 {
                    info(
                        notes,
                        format!(
                            "model walk depth limit cut short at {}",
                            entry.path().display()
                        ),
                    );
                }
            } else if kind.is_file() {
                let path = entry.path();
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .components()
                    .map(|p| p.as_os_str().to_string_lossy().to_ascii_lowercase())
                    .collect();
                files.push(Listed { path, relative });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

#[cfg(test)]
fn project_model(file: &str, root: &Path, budget: &mut usize, entries_left: &mut usize) -> Named {
    let files = walk(root, entries_left, 8, &mut Vec::new());
    listed_model(file, root, budget, &files, &mut Vec::new())
}

fn listed_model(
    file: &str,
    root: &Path,
    budget: &mut usize,
    listing: &[Listed],
    notes: &mut Vec<Note>,
) -> Named {
    let Some(parts) = project_parts(file) else {
        return Named::NotPlain;
    };
    let Some((name, dirs)) = parts.split_last() else {
        return Named::NotPlain;
    };
    let mesh = stem_of_mesh(name);
    let wanted = match mesh {
        Some(stem) => vec![format!("{stem}.step"), format!("{stem}.stp")],
        None => vec![name.to_string()],
    };
    let files: Vec<_> = listing.iter().map(|f| f.path.clone()).collect();
    // A candidate's relative folders and filename, with platform-independent comparisons.
    let relative = |path: &Path| -> Vec<String> {
        listing
            .binary_search_by(|f| f.path.as_path().cmp(path))
            .ok()
            .and_then(|i| listing.get(i))
            .map(|f| f.relative.clone())
            .unwrap_or_default()
    };
    let matches_name = |path: &Path, want: &str| {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(want))
    };
    let mut read = |path: &Path, choices: usize, weak: bool, budget: &mut usize| match read_step(
        path, budget, notes,
    ) {
        Read::Bytes(bytes) => Some(Named::File(
            path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned(),
            bytes,
            choices,
            weak,
        )),
        Read::TooBig => Some(Named::OverBudget),
        Read::Unreadable => None,
    };
    // Longest suffix first, down to the filename directly under this root.
    for start in 0..parts.len() {
        let suffix = parts.get(start..).unwrap_or_default();
        for want in &wanted {
            let matches: Vec<_> = files
                .iter()
                .filter(|p| {
                    let rel = relative(p);
                    rel.len() == suffix.len()
                        && matches_name(p, want)
                        && rel
                            .iter()
                            .zip(suffix)
                            .take(rel.len().saturating_sub(1))
                            .all(|(a, b)| a.eq_ignore_ascii_case(b))
                })
                .collect();
            for path in &matches {
                if let Some(result) =
                    read(path, matches.len(), !folder_agreement(file, path), budget)
                {
                    return result;
                }
            }
        }
    }
    let score = |path: &Path| {
        let rel = relative(path);
        rel.iter()
            .rev()
            .skip(1)
            .zip(dirs.iter().rev())
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count()
    };
    let mut matches: Vec<_> = files
        .iter()
        .filter(|p| wanted.iter().any(|w| matches_name(p, w)))
        .collect();
    matches.sort_by_key(|p| {
        let rel = relative(p);
        (
            std::cmp::Reverse(score(p)),
            wanted
                .iter()
                .position(|w| matches_name(p, w))
                .unwrap_or(usize::MAX),
            rel.len(),
            rel.join("/").len(),
            rel.join("/").to_ascii_lowercase(),
            rel.join("/"),
        )
    });
    for path in &matches {
        if let Some(result) = read(path, matches.len(), !folder_agreement(file, path), budget) {
            return result;
        }
    }
    if mesh.is_some() && files.iter().any(|p| matches_name(p, name)) {
        Named::Mesh
    } else {
        Named::Nothing
    }
}

/// The first file a KiCad-style link names, by name alone. A `.wrl` link takes a `.step` or
/// `.stp` file of the same name first, since a mesh cannot be used.
/// A name with percent escapes is looked for as it is written first, and then decoded.
fn by_name(file: &str, folders: &[PathBuf], budget: &mut usize) -> Named {
    let written = by_name_with(file, folders, budget, &mut Vec::new());
    if matches!(written, Named::File(..) | Named::OverBudget) {
        return written;
    }
    let decoded = crate::percent::decoded(file);
    let found = decoded.map(|name| by_name_with(&name, folders, budget, &mut Vec::new()));
    match found {
        None | Some(Named::Nothing | Named::NotPlain) => written,
        Some(found) => found,
    }
}
fn by_name_with(
    file: &str,
    folders: &[PathBuf],
    budget: &mut usize,
    notes: &mut Vec<Note>,
) -> Named {
    let Some((dirs, name)) = link_parts(file) else {
        return Named::NotPlain;
    };
    let mesh = stem_of_mesh(name);
    let wanted: Vec<String> = match mesh {
        Some(stem) => vec![format!("{stem}.step"), format!("{stem}.stp")],
        None => vec![name.to_string()],
    };
    for folder in folders {
        for want in &wanted {
            for path in candidates(folder, &dirs, want) {
                match read_step(&path, budget, notes) {
                    Read::Bytes(bytes) => {
                        let found = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| want.clone());
                        return Named::File(found, bytes, 1, !folder_agreement(file, &path));
                    }
                    Read::TooBig => return Named::OverBudget,
                    Read::Unreadable => {}
                }
            }
        }
    }
    if mesh.is_some()
        && folders
            .iter()
            .any(|f| !candidates(f, &dirs, name).is_empty())
    {
        Named::Mesh
    } else {
        Named::Nothing
    }
}

/// The folders under a search folder and the file name a KiCad-style link points to. A link under
/// a known path variable (`${KIPRJMOD}`, `${KICAD9_3DMODEL_DIR}` and the like, or KiCad 5's
/// `${KISYS3DMOD}`), or a relative one, keeps its folders, looked for under each search folder; an
/// absolute link or one under another variable is looked for by its file name only, so nothing
/// is read from where it points. `None` when a part of it climbs out of a folder or is not a
/// plain name.
fn link_parts(file: &str) -> Option<(Vec<&str>, &str)> {
    let mut rest = file.trim();
    let mut keep_dirs = true;
    if let Some(after) = rest.strip_prefix("${").or_else(|| rest.strip_prefix("$(")) {
        let end = after.find(['}', ')'])?;
        keep_dirs = is_known_variable(after.get(..end)?);
        rest = after.get(end.saturating_add(1)..)?;
    } else if rest.starts_with(['/', '\\']) || rest.get(1..2) == Some(":") {
        keep_dirs = false;
    }
    let parts: Vec<&str> = rest
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let (name, dirs) = parts.split_last()?;
    if !is_plain(name) {
        return None;
    }
    if !keep_dirs {
        return Some((Vec::new(), name));
    }
    dirs.iter()
        .all(|d| is_plain(d))
        .then(|| (dirs.to_vec(), *name))
}

fn is_known_variable(name: &str) -> bool {
    name == "KIPRJMOD"
        || name == "KISYS3DMOD"
        || name
            .strip_prefix("KICAD")
            .and_then(|v| v.strip_suffix("_3DMODEL_DIR"))
            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}

/// The stem of a mesh file name (`.wrl` or `.wrz`, any case), or `None`.
pub(crate) fn stem_of_mesh(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case("wrl")
        || ext.eq_ignore_ascii_case("wrz")
        || ext.eq_ignore_ascii_case("stl")
        || ext.eq_ignore_ascii_case("obj")
        || ext.eq_ignore_ascii_case("glb"))
    .then_some(stem)
}

/// The files `name` may be under `folder`: below the link's own folders first, then in `folder`.
fn candidates(folder: &Path, dirs: &[&str], name: &str) -> Vec<PathBuf> {
    let mut list = Vec::new();
    if !dirs.is_empty() {
        let mut sub = folder.to_path_buf();
        sub.extend(dirs);
        list = named(&folder_case(&sub), name);
    }
    for path in named(folder, name) {
        if !list.iter().any(|f| same_file(f, &path)) {
            list.push(path);
        }
    }
    list
}

/// Match directory names without case sensitivity, including on Linux.
fn folder_case(path: &Path) -> PathBuf {
    let mut matched = PathBuf::new();
    for part in path.components() {
        let exact = matched.join(part.as_os_str());
        if exact.is_dir() || !matches!(part, std::path::Component::Normal(_)) {
            matched = exact;
            continue;
        }
        let parent = if matched.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &matched
        };
        matched = child_dirs(parent)
            .into_iter()
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(part.as_os_str()))
            })
            .unwrap_or(exact);
    }
    matched
}

/// The files in `folder` named `file`: the exact name first, then any that differ only in case.
fn named(folder: &Path, file: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let exact = folder.join(file);
    if exact.is_file() {
        found.push(exact.clone());
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return found;
    };
    for entry in entries.take(MAX_ENTRIES).flatten() {
        let path = entry.path();
        let same = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(file));
        // On a file system that ignores case, the exact path is this entry already.
        if same && path.is_file() && !found.iter().any(|f| same_file(f, &path)) {
            found.push(path);
        }
    }
    found.sort_by_key(|p| {
        (
            p != &exact,
            p.to_string_lossy().to_ascii_lowercase(),
            p.clone(),
        )
    });
    found
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// What reading one file gave.
enum Read {
    /// The file, whose size was taken from the budget.
    Bytes(Vec<u8>),
    /// The file is larger than what is left of the budget, which is unchanged.
    TooBig,
    /// The file could not be opened or read.
    Unreadable,
}

pub(crate) fn is_step(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    bytes
        .get(start..)
        .unwrap_or_default()
        .starts_with(b"ISO-10303-21")
}

fn read_step(path: &Path, budget: &mut usize, notes: &mut Vec<Note>) -> Read {
    let read = read_within(path, budget);
    if let Read::Bytes(bytes) = &read {
        if !is_step(bytes) {
            info(
                notes,
                format!("skipped non-STEP model file {}", path.display()),
            );
            return Read::Unreadable;
        }
    }
    read
}

/// Reads a file if it fits in what is left of `budget`, and takes its size from it.
fn read_within(path: &Path, budget: &mut usize) -> Read {
    let Ok(file) = std::fs::File::open(path) else {
        return Read::Unreadable;
    };
    let limit = u64::try_from(*budget).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    if file
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Read::Unreadable;
    }
    if bytes.len() > *budget {
        return Read::TooBig;
    }
    *budget -= bytes.len();
    Read::Bytes(bytes)
}

/// A bare file name: no folder in it, and not `.` or `..`.
fn is_plain(file: &str) -> bool {
    !file.trim().is_empty() && file != "." && file != ".." && !file.contains(['/', '\\', ':', '\0'])
}

/// Split STEP arguments without splitting nested lists or quoted names. The same
/// scanner splits statements at semicolons. Each list is bounded by MAX_POINTS;
/// geometry bounds also have a shared MAX_POINTS budget.
fn step_items(text: &str, separator: u8) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let (mut start, mut depth, mut quoted) = (0usize, 0usize, false);
    for (i, b) in text.bytes().enumerate() {
        if b == b'\'' {
            quoted = !quoted;
        } else if !quoted {
            if b == separator && depth == 0 {
                if items.len() >= MAX_POINTS {
                    return None;
                }
                items.push(text.get(start..i)?.trim());
                start = i.checked_add(1)?;
            } else if b == b'(' {
                depth = depth.checked_add(1)?;
            } else if b == b')' {
                depth = depth.checked_sub(1)?;
            }
        }
    }
    if quoted || depth != 0 || items.len() >= MAX_POINTS {
        return None;
    }
    items.push(text.get(start..)?.trim());
    Some(items)
}

fn step_args<'a>(entity: &'a str, kind: &str) -> Option<Vec<&'a str>> {
    // Complex entities put inherited attributes in separate named components.
    let start = entity.find(kind)?.checked_add(kind.len())?;
    let rest = entity.get(start..)?.trim_start().strip_prefix('(')?;
    let mut depth = 0usize;
    let mut quoted = false;
    for (i, b) in rest.bytes().enumerate() {
        if b == b'\'' {
            quoted = !quoted;
        } else if !quoted {
            match b {
                b'(' => depth = depth.checked_add(1)?,
                b')' if depth == 0 => return step_items(rest.get(..i)?, b','),
                b')' => depth = depth.checked_sub(1)?,
                _ => {}
            }
        }
    }
    None
}

fn step_ref(value: &str) -> Option<u64> {
    value.trim().strip_prefix('#')?.parse().ok()
}

fn step_xyz(entity: &str, kind: &str) -> Option<[f64; 3]> {
    let args = step_args(entity, kind)?;
    let coords = args.get(1)?.strip_prefix('(')?.strip_suffix(')')?;
    let values = step_items(coords, b',')?;
    let point = [
        values.first()?.parse::<f64>().ok()?,
        values.get(1)?.parse::<f64>().ok()?,
        values.get(2)?.parse::<f64>().ok()?,
    ];
    point.iter().all(|v| v.is_finite()).then_some(point)
}

/// The size of a STEP model's [`step_box`].
fn step_bounds(step: &[u8]) -> Option<[f64; 3]> {
    step_box(step).map(|(lo, hi)| {
        let [lx, ly, lz] = lo;
        let [hx, hy, hz] = hi;
        [hx - lx, hy - ly, hz - lz]
    })
}

/// Geometry bounds, in mm, as the least and the greatest corner: vertices, edge circles and
/// B-spline control hulls. Placement origins, unused points, directions and vectors are never
/// bounds. Full circles conservatively bound circular arcs in their own plane.
pub(crate) fn step_box(step: &[u8]) -> Option<([f64; 3], [f64; 3])> {
    let text = String::from_utf8_lossy(step);
    let scale = if text.contains("'INCH'") || text.contains(".INCH.") {
        25.4
    } else {
        1.0
    };
    let mut entities = BTreeMap::new();
    for statement in step_items(&text, b';')? {
        if let Some((id, entity)) = statement.split_once('=') {
            if let Some(id) = step_ref(id) {
                entities.insert(id, entity.trim());
            }
        }
    }
    let entity = |reference: &str| entities.get(&step_ref(reference)?).copied();
    let point = |reference: &str| step_xyz(entity(reference)?, "CARTESIAN_POINT");
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut left = MAX_POINTS;
    let mut grow = |p: [f64; 3]| -> Option<()> {
        left = left.checked_sub(1)?;
        for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
            let v = v * scale;
            if !v.is_finite() {
                return None;
            }
            *l = l.min(v);
            *h = h.max(v);
        }
        Some(())
    };
    for e in entities.values() {
        if let Some(args) = step_args(e, "VERTEX_POINT") {
            if let Some(p) = args.get(1).and_then(|r| point(r)) {
                grow(p)?;
            }
        }
        if let Some(args) = step_args(e, "EDGE_CURVE") {
            let circle = args
                .get(3)
                .and_then(|r| entity(r))
                .and_then(|e| step_args(e, "CIRCLE"));
            if let Some(circle) = circle {
                let placement = entity(circle.get(1)?)?;
                let axes = step_args(placement, "AXIS2_PLACEMENT_3D")?;
                let center = point(axes.get(1)?)?;
                let axis = match axes.get(2).copied() {
                    Some("$") => [0.0, 0.0, 1.0],
                    Some(r) => step_xyz(entity(r)?, "DIRECTION")?,
                    None => return None,
                };
                let norm = axis.iter().fold(0.0_f64, |n, v| n.hypot(*v));
                let radius = circle.get(2)?.parse::<f64>().ok()?;
                if !norm.is_finite() || norm == 0.0 || !radius.is_finite() || radius < 0.0 {
                    return None;
                }
                let reach = axis.map(|v| radius * (1.0 - (v / norm).powi(2)).max(0.0).sqrt());
                let [cx, cy, cz] = center;
                let [rx, ry, rz] = reach;
                grow([cx - rx, cy - ry, cz - rz])?;
                grow([cx + rx, cy + ry, cz + rz])?;
            }
        }
        // Simple WITH_KNOTS/BEZIER entities include name and degree; complex
        // B_SPLINE_CURVE components omit the inherited name.
        for kind in [
            "B_SPLINE_CURVE",
            "B_SPLINE_CURVE_WITH_KNOTS",
            "BEZIER_CURVE",
            "QUASI_UNIFORM_CURVE",
            "UNIFORM_CURVE",
        ] {
            if let Some(args) = step_args(e, kind) {
                let index = if e.starts_with('(') { 1 } else { 2 };
                let controls = args.get(index)?.strip_prefix('(')?.strip_suffix(')')?;
                for r in step_items(controls, b',')? {
                    if let Some(p) = point(r) {
                        grow(p)?;
                    }
                }
                break;
            }
        }
    }
    lo.iter()
        .zip(&hi)
        .all(|(l, h)| (h - l).is_finite() && h >= l)
        .then_some((lo, hi))
}

fn step_size(step: &[u8]) -> Option<[f64; 2]> {
    step_bounds(step).map(|[x, y, _]| [x, y])
}

/// The size in x and y of each component's pads, by designator.
fn pad_sizes(board: &Board) -> BTreeMap<String, [f64; 2]> {
    let mut boxes: BTreeMap<String, ([f64; 2], [f64; 2])> = BTreeMap::new();
    let mut grow = |owner: &str, x: f64, y: f64, r: f64| {
        let b = boxes
            .entry(owner.to_string())
            .or_insert(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]));
        b.0 = [b.0[0].min(x - r), b.0[1].min(y - r)];
        b.1 = [b.1[0].max(x + r), b.1[1].max(y + r)];
    };
    for item in &board.copper {
        match item {
            CopperItem::Pad {
                at,
                size_x,
                size_y,
                owner: Some(owner),
                ..
            } => grow(owner, at.x, at.y, size_x.max(*size_y) / 2.0),
            CopperItem::PolygonPad {
                shapes,
                owner: Some(owner),
                ..
            } => {
                for s in shapes.iter().flat_map(|c| &c.segments) {
                    match s {
                        Segment::Line { from, to } => {
                            grow(owner, from.x, from.y, 0.0);
                            grow(owner, to.x, to.y, 0.0);
                        }
                        Segment::Arc { center, radius, .. } => {
                            grow(owner, center.x, center.y, *radius);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    boxes
        .into_iter()
        .map(|(k, (lo, hi))| (k, [hi[0] - lo[0], hi[1] - lo[1]]))
        .collect()
}

/// A model far larger than its pads: its larger side against theirs, and its smaller side against
/// theirs, so a model turned a quarter turn is measured the same.
fn far_larger(model: [f64; 2], pads: [f64; 2]) -> bool {
    let sorted = |v: [f64; 2]| if v[0] >= v[1] { v } else { [v[1], v[0]] };
    let (m, p) = (sorted(model), sorted(pads));
    m[0] > MAX_SIZE_RATIO * p[0] || m[1] > MAX_SIZE_RATIO * p[1]
}

fn notes(results: &[(String, usize, Lookup)]) -> Vec<Note> {
    let mut notes = Vec::new();
    let mut more = 0usize;
    for (file, parts, lookup) in results {
        let (severity, message) = match lookup {
            Lookup::Located(name, source, choices) => {
                let place = if let Some(version) = source.strip_prefix("kicad/") {
                    format!("your KiCad {version} library")
                } else {
                    match source.as_str() {
                        "file" => "the linked file location".into(),
                        "project" => {
                            "a project model folder (3dmodels, packages3d, Models or .3dshapes)"
                                .into()
                        }
                        _ => "a folder given with --models".into(),
                    }
                };
                let folders = project_parts(file).unwrap_or_default();
                let found = project_parts(name).unwrap_or_default();
                let n = folders.iter().rev().skip(1).zip(found.iter().rev().skip(1))
                    .take_while(|(a,b)| a.eq_ignore_ascii_case(b)).count();
                let matching = if source == "file" { "exact path".into() } else if n > 0 {
                    format!("trailing folders {n}")
                } else { "name only".into() };
                let choice = if *choices > 1 {
                    format!(
                        "; chosen among {choices} files by trailing folders, shortest path, then sorted path"
                    )
                } else {
                    String::new()
                };
                (
                    Severity::Info,
                    format!(
                        "{parts} part(s) link to the model file {file}; {name} was found in {place} ({matching}) and is used{choice}"
                    ),
                )
            }
            Lookup::Used => (
                Severity::Info,
                format!(
                    "{parts} part(s) link to the model file {file}, which was found with the \
                     board's checksum and is used"
                ),
            ),
            Lookup::UsedByName(found) => (
                Severity::Info,
                format!(
                    "{parts} part(s) link to the model file {file}; {found} was found by its name \
                     only (the board keeps no checksum to check it by) and is used"
                ),
            ),
            Lookup::Differs => (
                Severity::Warning,
                format!(
                    "{parts} part(s) link to the model file {file}; a file of that name was found, \
                     but its checksum is not the board's, so it is not the file the board was \
                     linked to and is not used"
                ),
            ),
            Lookup::NotFound(searched) => (
                Severity::Warning,
                format!(
                    "{parts} part(s) link to the model file {file}, which was not found; searched {searched}"
                ),
            ),
            Lookup::Unchecked => (
                Severity::Warning,
                format!(
                    "{parts} part(s) link to the model file {file}, but the board gives no \
                     checksum to tell it from another file of that name, so none is used"
                ),
            ),
            Lookup::NotPlain => (
                Severity::Warning,
                format!(
                    "{parts} part(s) link to the model \"{file}\", which is not a plain file \
                     name, so it is not looked for"
                ),
            ),
            Lookup::OverBudget => (
                Severity::Warning,
                format!(
                    "{parts} part(s) link to the model file {file}, which was not read: the \
                     linked models together would pass {MAX_INPUT_BYTES} bytes"
                ),
            ),
            Lookup::MeshOnly => (
                Severity::Warning,
                format!(
                    "{parts} part(s) link to the model file {file}, a mesh, and no STEP file of \
                     that name (.step or .stp) was found beside it; a mesh cannot be used"
                ),
            ),
        };
        if *parts == 0 {
            continue;
        }
        if notes.len() < MAX_NAMED {
            notes.push(Note { severity, message });
        } else {
            more = more.saturating_add(1);
        }
    }
    if more > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!("and {more} more linked model file(s), not named one by one"),
        });
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::{Board, Detection, ModelRef, Placement, Point, ReadError, Side};

    #[test]
    fn disabling_discovery_keeps_process_variables() {
        let system = SystemPaths::from_env(BTreeMap::from([
            ("DUTCHMAN_ELECTRONICS_KICAD".into(), "none".into()),
            ("MY_MODELS".into(), "/my/models".into()),
        ]));
        assert!(system.config_roots.is_empty());
        assert!(system.stock_roots.is_empty());
        let search = Search::new(Path::new("board.kicad_pcb"), &[], None, Some(&system));
        assert_eq!(
            search.expand("${MY_MODELS}/part.step", None).as_deref(),
            Some("/my/models/part.step")
        );
    }

    #[test]
    fn windows_roots_expand_without_verbatim_prefixes() {
        assert_eq!(strip_verbatim(r"\\?\C:\work\board"), r"C:\work\board");
        assert_eq!(strip_verbatim(r"\\?\UNC\server\share"), r"\\server\share");
        assert_eq!(strip_verbatim("/work"), "/work");
        let mut search = Search::new(Path::new("board.kicad_pcb"), &[], None, None);
        search.project = PathBuf::from(strip_verbatim(r"\\?\C:\work"));
        assert_eq!(
            search.expand("${KIPRJMOD}/part.step", None).as_deref(),
            Some(r"C:\work/part.step")
        );
        assert!(link_parts("${é}/part.step").is_some());
    }

    #[test]
    fn junk_falls_through_board_folder_stock_suffixes_and_meshes_are_reported(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = temp("review-fallbacks")?;
        let stock = root.join("stock");
        let shapes = stock.join("Connector_JST.3dshapes");
        std::fs::create_dir_all(&shapes)?;
        std::fs::write(root.join("part.step"), b"junk")?;
        std::fs::write(
            shapes.join("part.step"),
            b"\xef\xbb\xbf \nISO-10303-21;stock",
        )?;
        std::fs::write(root.join("local.step"), b"ISO-10303-21;local")?;
        std::fs::write(root.join("mesh.stl"), b"mesh")?;
        let config = root.join("config");
        for version in ["9.0", "10.0"] {
            std::fs::create_dir_all(config.join(version))?;
        }
        let system = SystemPaths {
            config_roots: vec![config],
            stock_roots: vec![(String::new(), stock.clone())],
            ..SystemPaths::default()
        };
        let search = Search::new(
            &root.join("board.kicad_pcb"),
            &[],
            Some("9.0"),
            Some(&system),
        );
        assert_eq!(
            search
                .installs
                .iter()
                .filter(|i| !i.stocks.is_empty())
                .map(|i| i.version.as_str())
                .collect::<Vec<_>>(),
            ["unknown"]
        );
        for link in [
            "/old/Connector_JST.3dshapes/part.step",
            "${UNKNOWN}/Connector_JST.3dshapes/part.step",
            "part.step",
        ] {
            let (found, source) = search.lookup(link, &mut { MAX_INPUT_BYTES });
            assert!(matches!(found, Named::File(..)), "{link}");
            assert_eq!(source, "kicad/unknown");
        }
        let (found, source) = search.lookup("${UNKNOWN}/local.step", &mut { MAX_INPUT_BYTES });
        assert!(matches!(found, Named::File(..)));
        assert_eq!(source, "project");
        assert!(matches!(
            search.lookup("mesh.stl", &mut { MAX_INPUT_BYTES }).0,
            Named::Mesh
        ));
        assert!(search
            .diagnostics
            .borrow()
            .iter()
            .any(|n| n.message.contains("skipped non-STEP") && n.message.contains("part.step")));
        let count = search.cache.borrow().len();
        std::fs::write(shapes.join("later.step"), b"ISO-10303-21;")?;
        assert!(matches!(
            search
                .lookup("${UNKNOWN}/later.step", &mut { MAX_INPUT_BYTES })
                .0,
            Named::Nothing
        ));
        assert_eq!(search.cache.borrow().len(), count);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn walks_report_limits_and_case_ties_are_stable() -> Result<(), Box<dyn std::error::Error>> {
        let root = temp("review-walk")?;
        let mut deep = root.clone();
        for _ in 0..10 {
            deep = deep.join("nested");
        }
        std::fs::create_dir_all(&deep)?;
        std::fs::write(root.join("X.STEP"), b"ISO-10303-21;upper")?;
        std::fs::write(root.join("x.Step"), b"ISO-10303-21;mixed")?;
        let mut notes = Vec::new();
        walk(&root, &mut 1, 8, &mut notes);
        assert!(notes.iter().any(|n| n.message.contains("global cap")));
        notes.clear();
        let mut global = MAX_ENTRIES;
        walk_limited(&root, &mut global, 8, 1, &mut notes);
        assert!(notes.iter().any(|n| n.message.contains("per-root limit")));
        let other = root.join("other");
        std::fs::create_dir_all(&other)?;
        std::fs::write(other.join("other.step"), b"ISO-10303-21;")?;
        assert_eq!(walk(&other, &mut global, 8, &mut notes).len(), 1);
        notes.clear();
        let listing = walk(&root, &mut { MAX_ENTRIES }, 8, &mut notes);
        assert!(notes.iter().any(|n| n.message.contains("depth limit")));
        let found = listed_model(
            "x.step",
            &root,
            &mut { MAX_INPUT_BYTES },
            &listing,
            &mut notes,
        );
        assert!(matches!(found, Named::File(_, _, _, true)));
        if tells_case_apart(&root)? {
            assert_eq!(
                named(&root, "x.step"),
                vec![root.join("X.STEP"), root.join("x.Step")]
            );
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&deep, root.join("linked"))?;
            notes.clear();
            walk(&root, &mut { MAX_ENTRIES }, 8, &mut notes);
            assert!(notes
                .iter()
                .any(|n| n.message.contains("symlinked folder skipped")));
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn located_notes_are_single_and_describe_the_match() {
        for (name, source, expected) in [
            ("part.step", "file", "exact path"),
            ("JST.3dshapes/part.step", "project", "trailing folders 1"),
            ("part.step", "user", "name only"),
        ] {
            let notes = notes(&[(
                "${UNKNOWN}/JST.3dshapes/part.step".into(),
                1,
                Lookup::Located(name.into(), source.into(), 1),
            )]);
            assert_eq!(notes.len(), 1);
            assert!(notes[0].message.contains(expected));
        }
    }
    #[test]
    fn fake_host_layouts_resolve_both_versions_and_custom_variables(
    ) -> Result<(), Box<dyn std::error::Error>> {
        for layout in ["windows", "macos", "linux", "flatpak", "flatpak-app"] {
            let root = temp(&format!("host-{layout}"))?;
            let home = root.join("home");
            let config = match layout {
                "windows" => root.join("APPDATA").join("kicad"),
                "macos" => home.join("Library").join("Preferences").join("kicad"),
                "linux" => home.join(".config").join("kicad"),
                _ => home
                    .join(".var")
                    .join("app")
                    .join("org.kicad.KiCad")
                    .join("config")
                    .join("kicad"),
            };
            let mut system = SystemPaths {
                config_roots: vec![config.clone()],
                ..SystemPaths::default()
            };
            for version in ["9.0", "10.0"] {
                let stock = match layout {
                    "windows" => root
                        .join("ProgramFiles")
                        .join("KiCad")
                        .join(version)
                        .join("share")
                        .join("kicad")
                        .join("3dmodels"),
                    "macos" => root
                        .join("Applications")
                        .join("KiCad")
                        .join("KiCad.app")
                        .join("Contents")
                        .join("SharedSupport")
                        .join("3dmodels"),
                    "linux" => root
                        .join("usr")
                        .join("share")
                        .join("kicad")
                        .join("3dmodels"),
                    "flatpak-app" => root
                        .join("var")
                        .join("lib")
                        .join("flatpak")
                        .join("app")
                        .join("org.kicad.KiCad")
                        .join("current")
                        .join("active")
                        .join("files")
                        .join("share")
                        .join("kicad")
                        .join("3dmodels"),
                    _ => root
                        .join("var")
                        .join("lib")
                        .join("flatpak")
                        .join("runtime")
                        .join("org.kicad.KiCad.Library.Packages3D")
                        .join("x86_64")
                        .join("stable")
                        .join("active")
                        .join("files")
                        .join("3dmodels"),
                };
                std::fs::create_dir_all(stock.join("Test.3dshapes"))?;
                std::fs::write(
                    stock.join("Test.3dshapes").join("part.step"),
                    b"ISO-10303-21;solid",
                )?;
                let custom = root.join(format!("custom-{version}"));
                std::fs::create_dir_all(&custom)?;
                std::fs::write(custom.join("custom.stp"), format!("ISO-10303-21;{version}"))?;
                std::fs::create_dir_all(config.join(version))?;
                std::fs::write(
                    config.join(version).join("kicad_common.json"),
                    serde_json::to_vec(
                        &serde_json::json!({"environment": {"vars": {"MYLIB": custom}}}),
                    )?,
                )?;
                system.stock_roots.push((version.into(), stock));
            }
            for (saved, variable) in [
                ("9.0", "KICAD9_3DMODEL_DIR"),
                ("10.0", "KICAD10_3DMODEL_DIR"),
            ] {
                let search = Search::new(
                    &root.join("board.kicad_pcb"),
                    &[],
                    Some(saved),
                    Some(&system),
                );
                assert!(search.install_found);
                for link in [
                    format!("${{{variable}}}/Test.3dshapes/part.wrl"),
                    "$(MYLIB)/custom.wrz".into(),
                ] {
                    let (result, source) = search.lookup(&link, &mut { MAX_INPUT_BYTES });
                    assert!(matches!(result, Named::File(..)), "{layout}: {link}");
                    assert_eq!(source, "file");
                }
            }
            if layout == "windows" {
                // Exercise discovery from Windows variables, then the command's resolver.
                let relative = "Connector_JST.3dshapes/part.step";
                let stock = root
                    .join("ProgramFiles")
                    .join("KiCad")
                    .join("10.0")
                    .join("share")
                    .join("kicad")
                    .join("3dmodels");
                let custom = root.join("custom-models");
                let override_dir = root.join("environment-models");
                for (dir, label) in [
                    (&stock, "stock"),
                    (&custom, "config"),
                    (&override_dir, "env"),
                ] {
                    let path = dir.join(relative);
                    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
                    std::fs::write(path, format!("ISO-10303-21;{label}"))?;
                }
                let mut env = BTreeMap::from([
                    (
                        "ProgramFiles".into(),
                        root.join("ProgramFiles").to_string_lossy().into_owned(),
                    ),
                    (
                        "APPDATA".into(),
                        root.join("APPDATA").to_string_lossy().into_owned(),
                    ),
                ]);
                for (vars, process_override, expected) in [
                    (serde_json::json!({}), false, "stock"),
                    (
                        serde_json::json!({"KICAD10_3DMODEL_DIR": custom}),
                        false,
                        "config",
                    ),
                    (
                        serde_json::json!({"KICAD10_3DMODEL_DIR": custom}),
                        true,
                        "env",
                    ),
                ] {
                    std::fs::write(
                        config.join("10.0").join("kicad_common.json"),
                        serde_json::to_vec(&serde_json::json!({"environment": {"vars": vars}}))?,
                    )?;
                    if process_override {
                        env.insert(
                            "KICAD10_3DMODEL_DIR".into(),
                            override_dir.to_string_lossy().into_owned(),
                        );
                    }
                    let system = SystemPaths::from_env(env.clone());
                    assert!(system.config_roots.contains(&config));
                    assert!(system.stock_roots.contains(&("10.0".into(), stock.clone())));
                    let search = Search::new(
                        &root.join("board.kicad_pcb"),
                        &[],
                        Some("10.0"),
                        Some(&system),
                    );
                    let mut out = outcome(vec![part(
                        "J1",
                        &format!("${{KICAD10_3DMODEL_DIR}}/{relative}"),
                        None,
                    )]);
                    resolve_with(&mut out, &NoChecksum, &[], Some(&search));
                    assert_eq!(out.models.len(), 1);
                    assert_eq!(
                        out.models[0].step,
                        format!("ISO-10303-21;{expected}").as_bytes()
                    );
                    assert!(matches!(
                        out.board.components[0].models[0].source,
                        ModelSource::Embedded { .. }
                    ));
                }
                #[cfg(feature = "kicad")]
                {
                    let mut out = kicad_pcb::KiCad.read(include_bytes!(
                        "../../kicad-pcb/tests/boards/k10-windows-stock.kicad_pcb"
                    ))?;
                    assert_eq!(out.board.components.len(), 3);
                    for component in &out.board.components {
                        for model in &component.models {
                            let ModelSource::External { file, .. } = &model.source else {
                                return Err("fixture must link external stock models".into());
                            };
                            let relative = file
                                .strip_prefix("${KICAD10_3DMODEL_DIR}/")
                                .ok_or("fixture must use KiCad 10's model variable")?;
                            let path = stock.join(relative);
                            std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
                            std::fs::write(path, b"ISO-10303-21;fixture stock")?;
                        }
                    }
                    env.remove("KICAD10_3DMODEL_DIR");
                    std::fs::write(config.join("10.0").join("kicad_common.json"), b"{}")?;
                    let system = SystemPaths::from_env(env);
                    let search = Search::new(
                        &root.join("board.kicad_pcb"),
                        &[],
                        Some("10.0"),
                        Some(&system),
                    );
                    resolve_with(&mut out, &kicad_pcb::KiCad, &[], Some(&search));
                    assert_eq!(out.models.len(), 3);
                    assert!(out.board.components.iter().all(|p| p.models.len() == 1
                        && matches!(p.models[0].source, ModelSource::Embedded { .. })));
                }
            }
            std::fs::remove_dir_all(root)?;
        }
        Ok(())
    }

    #[test]
    fn project_suffixes_rank_nested_duplicates_and_report_choices(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = temp("suffixes")?;
        let packages = root.join("packages3d");
        let paths = [
            "vendor/x/Connector_JST.3dshapes/part.STEP",
            "other/Other.3dshapes/part.step",
            "z/Connector_JST.3dshapes/part.step",
        ];
        for (i, path) in paths.iter().enumerate() {
            let path = packages.join(path);
            std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
            std::fs::write(path, format!("ISO-10303-21;body {i}"))?;
        }
        let lookup = |link: &str| {
            project_model(link, &packages, &mut { MAX_INPUT_BYTES }, &mut {
                MAX_ENTRIES
            })
        };
        for link in [
            "${UNKNOWN}/Connector_JST.3dshapes/part.wrl",
            "/old/models/Connector_JST.3dshapes/part.wrz",
            "C:\\old\\Connector_JST.3dshapes\\part.wrl",
        ] {
            let Named::File(name, bytes, choices, _) = lookup(link) else {
                panic!("model missing: {link}");
            };
            assert_eq!(bytes, b"ISO-10303-21;body 2");
            assert_eq!(choices, 3);
            let notes = notes(&[(
                link.into(),
                1,
                Lookup::Located(name, "project".into(), choices),
            )]);
            assert!(notes
                .iter()
                .any(|n| n.message.contains("chosen among 3 files")));
        }
        // An exact suffix beats the recursive candidates, then the flat filename does.
        let exact = packages.join("Connector_JST.3dshapes");
        std::fs::create_dir_all(&exact)?;
        std::fs::write(exact.join("part.stp"), b"ISO-10303-21;suffix")?;
        std::fs::write(packages.join("part.step"), b"ISO-10303-21;flat")?;
        assert!(
            matches!(lookup("${VAR}/old/Connector_JST.3dshapes/part.wrl"), Named::File(_, bytes, 1, _) if bytes == b"ISO-10303-21;suffix")
        );
        std::fs::write(exact.join("part.STEP"), b"ISO-10303-21;step preferred")?;
        assert!(
            matches!(lookup("${VAR}/Connector_JST.3dshapes/part.wrz"), Named::File(_, bytes, 1, _) if bytes == b"ISO-10303-21;step preferred")
        );
        std::fs::remove_dir_all(exact)?;
        assert!(
            matches!(lookup("${VAR}/Connector_JST.3dshapes/part.wrl"), Named::File(_, bytes, 1, _) if bytes == b"ISO-10303-21;flat")
        );
        std::fs::remove_file(packages.join("part.step"))?;
        // No matching trailing folder: shortest path, then sorted path, regardless of creation order.
        assert!(
            matches!(lookup("${VAR}/none/part.wrl"), Named::File(name, _, 3, _) if name.starts_with("other"))
        );
        std::fs::create_dir_all(packages.join("a").join("Connector_JST.3dshapes"))?;
        std::fs::write(
            packages
                .join("a")
                .join("Connector_JST.3dshapes")
                .join("part.step"),
            b"ISO-10303-21;sorted",
        )?;
        assert!(
            matches!(lookup("${VAR}/Connector_JST.3dshapes/part.wrl"), Named::File(_, bytes, 4, _) if bytes == b"ISO-10303-21;sorted")
        );
        assert!(matches!(
            project_model("part.step", &packages, &mut { MAX_INPUT_BYTES }, &mut 1),
            Named::Nothing
        ));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn only_a_link_to_a_file_beside_the_board_becomes_that_file(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = Path::new("board");
        let project = Path::new("project");
        for link in [
            "${KICAD10_3DMODEL_DIR}/a.step",
            "${MY_LIB}/a.step",
            "${KIPRJMOD}/../a.step",
            "../a.step",
            "//computer/share/a.step",
            "/usr/share/kicad/3dmodels/a.step",
            "kicad-embed://a.step",
            "a\nb.step",
        ] {
            assert_eq!(local_path(link, dir, project), None, "{link:?}");
        }
        assert_eq!(
            local_path("${KIPRJMOD}/shapes/a.step", dir, project),
            Some(project.join("shapes").join("a.step"))
        );
        assert_eq!(
            local_path("shapes\\a.step", dir, project),
            Some(dir.join("shapes").join("a.step"))
        );

        let folder = std::env::temp_dir().join(format!(
            "dutchman-electronics-beside-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(folder.join("shapes"))?;
        std::fs::write(folder.join("shapes").join("a.step"), b"ISO-10303-21;")?;
        std::fs::write(folder.join("shapes").join("text.step"), b"not a model")?;
        std::fs::write(folder.join("shapes").join("a b.step"), b"ISO-10303-21;b")?;
        std::fs::write(folder.join("shapes").join("c%20d.step"), b"ISO-10303-21;c")?;
        std::fs::write(
            folder.join("shapes").join("c d.step"),
            b"ISO-10303-21;wrong",
        )?;
        let link = |file: &str| format!("(model \"{file}\")");
        let text = format!(
            "(kicad_pcb (version 20240108) (footprint \"t:a\" (layer \"F.Cu\") (at 1 1) \
             (property \"Reference\" \"U1\") {} {} {} {} {} {} {}))",
            link("${KIPRJMOD}/shapes/a.step"),
            link("shapes/a.wrl"),
            link("shapes/text.step"),
            link("shapes/gone.step"),
            // A name with escapes, a file whose own name has them, and one that tries to climb.
            link("${KIPRJMOD}/shapes/a%20b.wrl"),
            link("shapes/c%20d.step"),
            link("shapes/%2e%2e/shapes/a.step"),
        );
        let mut outcome = kicad_pcb::KiCad.read(text.as_bytes())?;
        let notes = embed_beside(&mut outcome, &folder.join("a.kicad_pcb"));
        std::fs::remove_dir_all(&folder)?;
        let held: Vec<bool> = outcome
            .board
            .components
            .iter()
            .flat_map(|p| &p.models)
            .map(|m| matches!(m.source, ModelSource::Embedded { .. }))
            .collect();
        assert_eq!(held, [true, true, false, false, true, true, false]);
        assert_eq!(outcome.models.len(), 4);
        assert_eq!(outcome.models[2].name, "a b.step");
        assert_eq!(outcome.models[3].step, b"ISO-10303-21;c");
        assert_eq!(notes.len(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn project_walk_does_not_follow_symlinked_directories() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = temp("walk-symlinks")?;
        let packages = root.join("packages3d");
        let outside = root.join("outside");
        std::fs::create_dir_all(&packages)?;
        std::fs::create_dir_all(&outside)?;
        std::fs::write(outside.join("part.step"), b"outside")?;
        std::os::unix::fs::symlink(&outside, packages.join("linked"))?;
        std::os::unix::fs::symlink(&packages, root.join("linked-root"))?;
        for folder in [packages, root.join("linked-root")] {
            assert!(matches!(
                project_model("part.step", &folder, &mut { MAX_INPUT_BYTES }, &mut {
                    MAX_ENTRIES
                }),
                Named::Nothing
            ));
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn project_walk_stops_at_eight_folders() -> Result<(), Box<dyn std::error::Error>> {
        let root = temp("walk-depth")?;
        let mut nested = root.clone();
        for _ in 0..8 {
            nested.push("nested");
        }
        std::fs::create_dir_all(nested.join("ninth"))?;
        std::fs::write(nested.join("inside.STEP"), b"ISO-10303-21;inside")?;
        std::fs::write(nested.join("ninth").join("outside.step"), b"outside")?;
        assert!(matches!(
            project_model("inside.step", &root, &mut { MAX_INPUT_BYTES }, &mut {
                MAX_ENTRIES
            }),
            Named::File(..)
        ));
        assert!(matches!(
            project_model("outside.step", &root, &mut { MAX_INPUT_BYTES }, &mut {
                MAX_ENTRIES
            }),
            Named::Nothing
        ));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn project_roots_use_the_nearest_same_stem_file_within_two_parents(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = temp("project-roots")?;
        let folder = root.join("one").join("two").join("three");
        std::fs::create_dir_all(&folder)?;
        let board = folder.join("board.kicad_pcb");
        std::fs::write(root.join("board.kicad_pro"), b"{}")?;
        std::fs::write(folder.join("other.kicad_pro"), b"{}")?;
        assert_eq!(project_root(&board, &folder), folder);
        for dir in [
            root.join("one"),
            root.join("one").join("two"),
            folder.clone(),
        ] {
            std::fs::write(dir.join("board.kicad_pro"), b"{}")?;
            assert_eq!(project_root(&board, &folder), dir);
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn project_models_follow_folder_order_and_kiprjmod_uses_the_project_root(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let root = temp("project-model-order")?;
        let board_dir = root.join("boards").join("pcb");
        std::fs::create_dir_all(&board_dir)?;
        std::fs::write(root.join("board.kicad_pro"), b"{}")?;
        let board = board_dir.join("board.kicad_pcb");
        let dirs = [
            root.join("3DModels").join("Parts.3DSHAPES"),
            root.join("Packages3D").join("Parts.3dshapes"),
            board_dir.join("Models"),
            root.join("Parts.3dshapes"),
        ];
        for (i, dir) in dirs.iter().enumerate() {
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join("part.step"), format!("ISO-10303-21;model {i}"))?;
        }
        let mut system = SystemPaths::default();
        system
            .env
            .insert("KIPRJMOD".into(), board_dir.to_string_lossy().into_owned());
        let search = Search::new(&board, &[], None, Some(&system));
        // Windows canonical paths carry a verbatim prefix; compare canonical forms.
        assert_eq!(search.project.canonicalize()?, root.canonicalize()?);
        let (direct, source) = search
            .lookup("${KIPRJMOD}/3dmodels/parts.3dshapes/part.wrl", &mut {
                MAX_INPUT_BYTES
            });
        assert_eq!(source, "file");
        assert!(matches!(direct, Named::File(_, bytes, _, _) if bytes == b"ISO-10303-21;model 0"));
        for (i, dir) in dirs.iter().enumerate() {
            let (result, source) =
                search.lookup("${UNSET}/parts.3dshapes/part.wrl", &mut { MAX_INPUT_BYTES });
            assert_eq!(source, "project");
            assert!(
                matches!(result, Named::File(_, bytes, _, _) if bytes == format!("ISO-10303-21;model {i}").as_bytes())
            );
            std::fs::remove_dir_all(dir)?;
        }
        assert!(matches!(
            search.lookup("part.step", &mut { MAX_INPUT_BYTES }).0,
            Named::Nothing
        ));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn lookup_order_and_mesh_replacement_are_reproducible() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = temp("ordered")?;
        let board = root.join("board.kicad_pcb");
        let user = root.join("user");
        let project = root.join("packages3D");
        let stock = root.join("stock");
        for dir in [&user, &project, &stock] {
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join("part.step"), b"ISO-10303-21;solid")?;
        }
        let system = SystemPaths {
            stock_roots: vec![("9.0".into(), stock.clone())],
            ..SystemPaths::default()
        };
        let lookup = |link: &str, system: Option<&SystemPaths>| {
            let search = Search::new(&board, std::slice::from_ref(&user), Some("9.0"), system);
            let (result, source) = search.lookup(link, &mut { MAX_INPUT_BYTES });
            assert!(matches!(result, Named::File(..)), "{link}");
            source
        };
        assert_eq!(lookup("${MISSING}/part.wrl", Some(&system)), "project");
        std::fs::remove_dir_all(project)?;
        assert_eq!(lookup("${MISSING}/part.wrl", Some(&system)), "kicad/9.0");
        assert_eq!(lookup("${MISSING}/part.wrl", None), "user");
        std::fs::write(root.join("part.step"), b"ISO-10303-21;solid")?;
        assert_eq!(lookup("${KIPRJMOD}/part.wrl", Some(&system)), "file");
        assert_eq!(
            lookup(root.join("part.wrl").to_str().ok_or("path")?, Some(&system)),
            "file"
        );
        let search = Search::new(&board, &[], None, None);
        assert!(!search.install_found);
        assert!(matches!(
            search.lookup("absent.step", &mut { MAX_INPUT_BYTES }).0,
            Named::Nothing
        ));
        assert!(matches!(
            search
                .lookup("${KIPRJMOD}/../part.step", &mut { MAX_INPUT_BYTES })
                .0,
            Named::NotPlain
        ));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    /// A format whose checksum is the file's length.
    struct Lengths;

    impl InputFormat for Lengths {
        fn id(&self) -> &'static str {
            "lengths"
        }
        fn name(&self) -> &'static str {
            "test"
        }
        fn extensions(&self) -> &'static [&'static str] {
            &[]
        }
        fn detect(&self, _: &[u8], _: Option<&str>) -> Detection {
            Detection::No
        }
        fn read(&self, _: &[u8]) -> Result<ReadOutcome, ReadError> {
            Err(ReadError::NotYet("test".into()))
        }
        fn model_checksum(&self, file: &[u8]) -> Option<u32> {
            u32::try_from(file.len()).ok()
        }
    }

    /// A format that keeps no checksum.
    struct NoChecksum;

    impl InputFormat for NoChecksum {
        fn id(&self) -> &'static str {
            "none"
        }
        fn name(&self) -> &'static str {
            "test"
        }
        fn extensions(&self) -> &'static [&'static str] {
            &[]
        }
        fn detect(&self, _: &[u8], _: Option<&str>) -> Detection {
            Detection::No
        }
        fn read(&self, _: &[u8]) -> Result<ReadOutcome, ReadError> {
            Err(ReadError::NotYet("test".into()))
        }
    }

    fn part(designator: &str, file: &str, checksum: Option<u32>) -> Placement {
        Placement {
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            designator: designator.into(),
            footprint: String::new(),
            at: Point::default(),
            rotation_deg: 0.0,
            side: Side::Top,
            models: vec![ModelRef {
                scale: [1.0; 3],
                opacity: None,
                name: file.into(),
                source: ModelSource::External {
                    file: file.into(),
                    checksum,
                },
                offset: [0.0; 3],
                rotation_deg: [0.0; 3],
                color: None,
            }],
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    fn outcome(parts: Vec<Placement>) -> ReadOutcome {
        ReadOutcome {
            board: Board {
                components: parts,
                ..Board::default()
            },
            notes: Vec::new(),
            models: Vec::new(),
            fonts: Vec::new(),
        }
    }

    fn temp(name: &str) -> Result<PathBuf, std::io::Error> {
        let dir = std::env::temp_dir().join(format!("de-linked-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn source(out: &ReadOutcome, i: usize) -> Option<&ModelSource> {
        out.board
            .components
            .get(i)?
            .models
            .first()
            .map(|m| &m.source)
    }

    #[test]
    fn a_file_with_the_boards_checksum_becomes_an_embedded_model(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("used")?;
        std::fs::create_dir_all(dir.join("Models"))?;
        std::fs::write(dir.join("Models").join("box.step"), b"12345")?;
        let mut out = outcome(vec![
            part("R1", "box.step", Some(5)),
            part("R2", "box.step", Some(5)),
        ]);
        let notes = resolve(&mut out, &Lengths, &folders(&dir.join("b.PcbDoc"), &[]));
        std::fs::remove_dir_all(&dir).ok();
        let [m] = out.models.as_slice() else {
            return Err(format!("{:?}", out.models).into());
        };
        assert_eq!(
            (m.name.as_str(), m.step.as_slice()),
            ("box.step", &b"12345"[..])
        );
        let want = ModelSource::Embedded { id: m.id.clone() };
        assert_eq!(source(&out, 0), Some(&want));
        assert_eq!(source(&out, 1), Some(&want));
        assert!(m.id.starts_with(ID_PREFIX));
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].severity, Severity::Info);
        assert!(notes[0]
            .message
            .starts_with("2 part(s) link to the model file box.step"));
        Ok(())
    }

    #[test]
    fn a_file_of_the_same_name_with_another_checksum_is_not_used(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("differs")?;
        let extra = temp("differs-extra")?;
        std::fs::write(dir.join("box.step"), b"1234")?;
        let mut out = outcome(vec![part("R1", "box.step", Some(5))]);
        let notes = resolve(&mut out, &Lengths, &folders(&dir.join("b.PcbDoc"), &[]));
        assert!(out.models.is_empty());
        assert!(matches!(
            source(&out, 0),
            Some(ModelSource::External { .. })
        ));
        assert!(notes[0].message.contains("its checksum is not the board's"));
        // The right file in a folder given later is found after the wrong one.
        std::fs::write(extra.join("BOX.STEP"), b"abcde")?;
        let notes = resolve(
            &mut out,
            &Lengths,
            &folders(&dir.join("b.PcbDoc"), std::slice::from_ref(&extra)),
        );
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&extra).ok();
        assert_eq!(out.models.len(), 1, "{notes:?}");
        assert_eq!(out.models[0].step, b"abcde");
        Ok(())
    }

    #[test]
    fn missing_unchecked_and_unplain_links_are_named_and_left_alone(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("missing")?;
        std::fs::write(dir.join("loose.step"), b"12345")?;
        let mut out = outcome(vec![
            part("R1", "gone.step", Some(5)),
            part("R2", "loose.step", None),
            part("R3", "../loose.step", Some(5)),
            part("R4", "sub\\loose.step", Some(5)),
        ]);
        let notes = resolve(&mut out, &Lengths, &folders(&dir.join("b.PcbDoc"), &[]));
        assert!(out.models.is_empty());
        let text: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(text.len(), 4, "{text:?}");
        assert!(text
            .iter()
            .any(|t| t.contains("gone.step, which was not found")));
        assert!(text
            .iter()
            .any(|t| t.contains("loose.step, but the board gives no checksum")));
        assert_eq!(
            text.iter()
                .filter(|t| t.contains("not a plain file name"))
                .count(),
            2
        );
        // A format with no checksum uses nothing, even with a checksum on the board.
        let mut out = outcome(vec![part("R1", "loose.step", Some(5))]);
        let notes = resolve(&mut out, &NoChecksum, &folders(&dir.join("b.PcbDoc"), &[]));
        std::fs::remove_dir_all(&dir).ok();
        assert!(out.models.is_empty());
        assert!(notes[0].message.contains("gives no checksum"));
        Ok(())
    }

    #[test]
    fn notes_stop_naming_files_after_twenty() {
        let mut out = outcome(
            (0..25)
                .map(|i| part(&format!("R{i}"), &format!("m{i:02}.step"), Some(1)))
                .collect(),
        );
        let notes = resolve(&mut out, &Lengths, &[]);
        assert_eq!(notes.len(), MAX_NAMED + 1);
        assert_eq!(
            notes[MAX_NAMED].message,
            "and 5 more linked model file(s), not named one by one"
        );
    }

    #[test]
    fn a_file_over_the_budget_is_not_read() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("budget")?;
        std::fs::write(dir.join("big.step"), b"123456")?;
        let mut budget = 5;
        assert!(matches!(
            read_within(&dir.join("big.step"), &mut budget),
            Read::TooBig
        ));
        assert_eq!(budget, 5);
        let mut budget = 6;
        assert!(
            matches!(read_within(&dir.join("big.step"), &mut budget), Read::Bytes(b) if b == b"123456")
        );
        assert_eq!(budget, 0);
        // A file that used the budget up exactly does not make a missing one look too big.
        assert!(matches!(
            read_within(&dir.join("gone.step"), &mut budget),
            Read::Unreadable
        ));
        let found = find(
            "gone.step",
            6,
            &Lengths,
            std::slice::from_ref(&dir),
            &mut budget,
        );
        assert!(matches!(found, Found::Nothing));
        let mut budget = 0;
        let found = find(
            "big.step",
            6,
            &Lengths,
            std::slice::from_ref(&dir),
            &mut budget,
        );
        std::fs::remove_dir_all(&dir).ok();
        assert!(matches!(found, Found::OverBudget));
        Ok(())
    }

    /// Whether `dir`'s file system tells names apart by case.
    fn tells_case_apart(dir: &Path) -> Result<bool, std::io::Error> {
        std::fs::write(dir.join("case-probe.txt"), b"x")?;
        let apart = !dir.join("CASE-PROBE.TXT").exists();
        std::fs::remove_file(dir.join("case-probe.txt"))?;
        Ok(apart)
    }

    #[test]
    fn names_match_in_any_case_and_one_file_is_listed_once(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("case")?;
        std::fs::write(dir.join("Box.STEP"), b"12345")?;
        // Found under another case, and listed once even where the exact name opens it too.
        let found = named(&dir, "box.step");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(same_file(&found[0], &dir.join("Box.STEP")), "{found:?}");
        if tells_case_apart(&dir)? {
            // Where case tells files apart, both are found, the exact name first.
            std::fs::write(dir.join("box.step"), b"1234")?;
            let found = named(&dir, "box.step");
            assert_eq!(found.len(), 2, "{found:?}");
            assert_eq!(found[0], dir.join("box.step"));
            // The checksum picks the right one of the two.
            let mut out = outcome(vec![part("R1", "box.step", Some(5))]);
            resolve(&mut out, &Lengths, std::slice::from_ref(&dir));
            assert_eq!(out.models.len(), 1);
            assert_eq!(out.models[0].step, b"12345");
        }
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }

    #[test]
    fn a_kicad_link_is_used_by_its_name_under_its_path_variable(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("kicad")?;
        let lib = temp("kicad-lib")?;
        std::fs::create_dir_all(lib.join("Resistor_SMD.3dshapes"))?;
        std::fs::write(
            lib.join("Resistor_SMD.3dshapes").join("R.step"),
            b"ISO-10303-21;res",
        )?;
        std::fs::create_dir_all(dir.join("models"))?;
        std::fs::write(dir.join("models").join("own.step"), b"ISO-10303-21;own")?;
        std::fs::write(dir.join("loose.step"), b"ISO-10303-21;loose")?;
        let mut out = outcome(vec![
            part(
                "R1",
                "${KICAD9_3DMODEL_DIR}/Resistor_SMD.3dshapes/R.step",
                None,
            ),
            part("R2", "${KIPRJMOD}/models/own.step", None),
            // An absolute path and an unknown variable: looked for by the name only.
            part("R3", "/usr/share/kicad/3dmodels/loose.step", None),
            part("R4", "${MYLIB}/x/loose.step", None),
            part("R5", "${KIPRJMOD}/../secret.step", None),
        ]);
        let notes = resolve(
            &mut out,
            &NoChecksum,
            &folders(&dir.join("b.kicad_pcb"), std::slice::from_ref(&lib)),
        );
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&lib).ok();
        let steps: Vec<&[u8]> = out.models.iter().map(|m| m.step.as_slice()).collect();
        // In the order of the links' text: ${KICAD9..., ${KIPRJMOD}/models..., ${MYLIB}..., /usr...
        assert_eq!(
            steps,
            [
                &b"ISO-10303-21;res"[..],
                b"ISO-10303-21;own",
                b"ISO-10303-21;loose",
                b"ISO-10303-21;loose"
            ],
            "{notes:?}"
        );
        for i in 0..4 {
            assert!(
                matches!(source(&out, i), Some(ModelSource::Embedded { .. })),
                "{i}: {:?}",
                source(&out, i)
            );
        }
        assert!(matches!(
            source(&out, 4),
            Some(ModelSource::External { .. })
        ));
        let by_name = notes
            .iter()
            .filter(|n| n.severity == Severity::Info && n.message.contains("by its name only"))
            .count();
        assert_eq!(by_name, 4, "{notes:?}");
        assert!(notes.iter().any(|n| {
            n.message
                .contains("secret.step\", which is not a plain file name")
        }));
        Ok(())
    }

    #[test]
    fn a_mesh_link_takes_a_step_file_of_its_name_or_is_noted(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("mesh")?;
        std::fs::write(dir.join("C.wrl"), b"mesh")?;
        std::fs::write(dir.join("C.step"), b"ISO-10303-21;solid")?;
        std::fs::write(dir.join("L.wrl"), b"mesh")?;
        let mut out = outcome(vec![
            part("C1", "${KISYS3DMOD}/C.wrl", None),
            part("L1", "${KISYS3DMOD}/L.wrl", None),
        ]);
        let notes = resolve(&mut out, &NoChecksum, std::slice::from_ref(&dir));
        std::fs::remove_dir_all(&dir).ok();
        let [m] = out.models.as_slice() else {
            return Err(format!("{:?}", out.models).into());
        };
        assert_eq!(
            (m.name.as_str(), m.step.as_slice()),
            ("C.step", &b"ISO-10303-21;solid"[..])
        );
        assert!(matches!(
            source(&out, 1),
            Some(ModelSource::External { .. })
        ));
        assert!(
            notes.iter().any(|n| n.severity == Severity::Warning
                && n.message.contains("L.wrl, a mesh, and no STEP file")),
            "{notes:?}"
        );
        Ok(())
    }

    // Original hand-written geometry for these tests, released under CC0 1.0.
    // Radius 4 mm, height 10 mm; the unrelated placement is 1000 mm away.
    fn cylinder_step() -> &'static [u8] {
        b"ISO-10303-21;
DATA;
#1=CARTESIAN_POINT('',(0.,0.,0.));
#2=CARTESIAN_POINT('',(0.,0.,10.));
#3=DIRECTION('',(0.,0.,1.));
#4=DIRECTION('',(1.,0.,0.));
#5=AXIS2_PLACEMENT_3D('',#1,#3,#4);
#6=AXIS2_PLACEMENT_3D('',#2,#3,#4);
#7=CIRCLE('',#5,4.);
#8=CIRCLE('',#6,4.);
#9=CARTESIAN_POINT('',(4.,0.,0.));
#10=CARTESIAN_POINT('',(4.,0.,10.));
#11=VERTEX_POINT('',#9);
#12=VERTEX_POINT('',#10);
#13=EDGE_CURVE('',#11,#11,#7,.T.);
#14=EDGE_CURVE('',#12,#12,#8,.T.);
#15=CARTESIAN_POINT('',(1000.,1000.,1000.));
#16=AXIS2_PLACEMENT_3D('',#15,#3,#4);
#17=CIRCLE('',#16,1000.);
#18=VECTOR('',#4,1000.);
ENDSEC;
END-ISO-10303-21;"
    }

    #[test]
    fn cylinder_bounds_ignore_unrelated_placements_and_circles() {
        assert_eq!(step_bounds(cylinder_step()), Some([8.0, 8.0, 10.0]));
        // A circle in the YZ plane has no X extent, even with a non-unit axis.
        let tilted = String::from_utf8_lossy(cylinder_step()).replace("(0.,0.,1.)", "(2.,0.,0.)");
        assert_eq!(step_bounds(tilted.as_bytes()), Some([4.0, 8.0, 18.0]));
    }

    #[test]
    fn spline_control_hulls_bound_simple_and_complex_curves() {
        let points = "#1=CARTESIAN_POINT('',(-2.,0.,0.));
#2=CARTESIAN_POINT('',(3.,4.,5.));
#3=CARTESIAN_POINT('',(999.,999.,999.));";
        for curve in [
            "#4=B_SPLINE_CURVE_WITH_KNOTS('',1,(#1,#2),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.);",
            "#4=(BOUNDED_CURVE() B_SPLINE_CURVE(1,(#1,#2),.UNSPECIFIED.,.F.,.F.) B_SPLINE_CURVE_WITH_KNOTS((2,2),(0.,1.),.UNSPECIFIED.) CURVE() REPRESENTATION_ITEM(''));",
        ] {
            assert_eq!(
                step_bounds(format!("{points}{curve}").as_bytes()),
                Some([5.0, 4.0, 5.0])
            );
        }
        assert_eq!(step_size(points.as_bytes()), None);
        assert_eq!(step_size(b"#1=VERTEX_POINT('',#999);"), None);
    }

    #[test]
    fn radial_capacitor_and_trusted_large_models_are_kept() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = temp("radial-capacitor")?;
        let shape = dir.join("packages3d").join("Capacitor_THT.3dshapes");
        std::fs::create_dir_all(&shape)?;
        let name = "CP_Radial_D8.0mm_P3.50mm.step";
        std::fs::write(shape.join(name), cylinder_step())?;
        std::fs::write(dir.join(name), cylinder_step())?;
        let stock = dir.join("stock");
        std::fs::create_dir_all(&stock)?;
        std::fs::write(stock.join(name), cylinder_step())?;
        let system = SystemPaths {
            stock_roots: vec![("9.0".into(), stock)],
            ..SystemPaths::default()
        };
        let search = Search::new(
            &dir.join("board.kicad_pcb"),
            &[],
            Some("9.0"),
            Some(&system),
        );
        for (link, diameter) in [
            (format!("${{VAR}}/Capacitor_THT.3dshapes/{name}"), 1.6),
            (format!("${{VAR}}/{name}"), 1.6),
            (format!("${{VAR}}/Capacitor_THT.3dshapes/{name}"), 0.1),
            (format!("${{KIPRJMOD}}/{name}"), 0.1),
            (format!("${{KICAD9_3DMODEL_DIR}}/{name}"), 0.1),
        ] {
            let mut out = outcome(vec![part("C1", &link, None)]);
            // Actual radial capacitor: two 1.6 mm pads on 3.5 mm pitch.
            // Tiny pads additionally prove that trusted matches bypass the check.
            out.board.copper = [0.0, 3.5]
                .into_iter()
                .map(|x| CopperItem::Pad {
                    number: None,
                    net: None,
                    inner: Vec::new(),
                    bottom: None,
                    layer: 0,
                    at: Point { x, y: 0.0 },
                    shape: board_model::PadShape::Round,
                    size_x: diameter,
                    size_y: diameter,
                    rotation_deg: 0.0,
                    hole: None,
                    plated: true,
                    owner: Some("C1".into()),
                    tented: [None, None],
                    mask_expansion: [None, None],
                })
                .collect();
            let notes = resolve_with(&mut out, &NoChecksum, &[], Some(&search));
            assert!(
                matches!(source(&out, 0), Some(ModelSource::Embedded { .. })),
                "{link}: {notes:?}"
            );
            assert!(
                !notes.iter().any(|n| n.message.contains("measures")),
                "{notes:?}"
            );
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_model_far_larger_than_its_pads_is_not_used() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("large")?;
        let points = |s: f64| {
            format!(
                "ISO-10303-21;\nDATA;\n#1=CARTESIAN_POINT('',(0.,0.,0.));\n\
                 #2=CARTESIAN_POINT('',({s},{s},1.));\n#3=VERTEX_POINT('',#1);\n#4=VERTEX_POINT('',#2);\nENDSEC;\nEND-ISO-10303-21;\n"
            )
        };
        std::fs::write(dir.join("big.step"), points(40.0))?;
        std::fs::write(dir.join("fits.step"), points(2.0))?;
        let pad = |owner: &str, x: f64| CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 0,
            at: Point { x, y: 0.0 },
            shape: board_model::PadShape::Rectangle,
            size_x: 1.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            hole: None,
            plated: false,
            owner: Some(owner.into()),
            tented: [None, None],
            mask_expansion: [None, None],
        };
        let mut out = outcome(vec![
            part("R1", "${OTHER}/big.step", None),
            part("R2", "${OTHER}/fits.step", None),
        ]);
        // Each part's pads span 2 x 1 mm: big.step (40 x 40) is more than 10 times that.
        out.board.copper = vec![
            pad("R1", 0.0),
            pad("R1", 1.0),
            pad("R2", 0.0),
            pad("R2", 1.0),
        ];
        let notes = resolve(&mut out, &NoChecksum, std::slice::from_ref(&dir));
        std::fs::remove_dir_all(&dir).ok();
        assert!(matches!(
            source(&out, 0),
            Some(ModelSource::External { .. })
        ));
        assert!(matches!(
            source(&out, 1),
            Some(ModelSource::Embedded { .. })
        ));
        // Only the model a part uses is handed on.
        assert_eq!(out.models.len(), 1);
        assert_eq!(out.models[0].name, "fits.step");
        assert!(
            notes.iter().any(|n| n.severity == Severity::Warning
                && n.message
                    .starts_with("R1's model file ${OTHER}/big.step measures 40.0 x 40.0 mm")),
            "{notes:?}"
        );
        assert!(
            notes.iter().all(|n| !n.message.contains("big.step;")),
            "no part uses big.step: {notes:?}"
        );
        Ok(())
    }

    #[test]
    fn known_path_variables_keep_their_folders_and_others_do_not() {
        assert_eq!(
            link_parts("${KICAD10_3DMODEL_DIR}/a.3dshapes/b.step"),
            Some((vec!["a.3dshapes"], "b.step"))
        );
        assert_eq!(
            link_parts("$(KIPRJMOD)\\m\\b.step"),
            Some((vec!["m"], "b.step"))
        );
        assert_eq!(link_parts("${OTHER}/a/b.step"), Some((vec![], "b.step")));
        assert_eq!(link_parts("C:/lib/a/b.step"), Some((vec![], "b.step")));
        assert_eq!(link_parts("sub/b.step"), Some((vec!["sub"], "b.step")));
        assert_eq!(link_parts("${KIPRJMOD}/../b.step"), None);
        assert_eq!(link_parts("${KIPRJMOD}/"), None);
        assert!(!is_known_variable("KICAD_3DMODEL_DIR"));
        assert!(far_larger([30.0, 30.0], [2.0, 1.0]));
        assert!(!far_larger([1.0, 15.0], [2.0, 1.0]));
    }

    #[test]
    fn the_folders_are_the_boards_its_models_folder_and_the_given_ones() {
        let list = folders(Path::new("a/b.PcbDoc"), &[PathBuf::from("lib")]);
        assert_eq!(
            list,
            vec![
                PathBuf::from("a"),
                PathBuf::from("a").join("Models"),
                PathBuf::from("lib")
            ]
        );
        let list = folders(Path::new("b.PcbDoc"), &[]);
        assert_eq!(
            list,
            vec![PathBuf::from("."), PathBuf::from(".").join("Models")]
        );
    }
}
