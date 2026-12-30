//! A set of fab files (one board's Gerber layers, drill files and job file) made into one
//! [`Board`].

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};

use board_model::{
    Appearance, Board, Color, Contour, CopperItem, Graphic, Hole, Layer, LayerKind, MaskOpening,
    Note, Outline, Point, ReadError, ReadOutcome, Segment, Severity, Side, Stack, StackPosition,
    SurfaceFinish,
};

use crate::component;
use crate::design;
use crate::drill::{self, DrillFile, PlatingSource};
use crate::job::{self, Job};
use crate::lands;
use crate::layer::{self, LayerFile, Object, Path, RectangleFlash};
use crate::net_index;
use crate::netlist::{self, Netlist};
use crate::placement::{self, PlacementFile};
use crate::region_net::Corners;
use crate::shape::{self, Area, Bounds};
use crate::SetFile;

/// The most dark-against-clear box comparisons one layer gets before all its objects go
/// through the boolean operations together.
const MAX_OVERLAP_CHECKS: usize = 50_000_000;
/// Profile segment ends closer than this (mm) are joined.
const JOIN: f64 = 1e-3;
/// The widest gap (mm) between two path ends of a profile that the pen is taken to cover: ends
/// closer than a round pen is wide have overlapping strokes, so the drawn line looks closed there.
/// The cap keeps a very wide pen from closing an opening that was meant.
const PEN_GAP: f64 = 0.2;
/// Two closed paths that stay this close (mm) to one another all the way are one path drawn
/// twice, for example once with arcs and once with short lines.
const SAME_PATH: f64 = 0.05;
/// The most comparisons of corners and edges that naming the nets of a set's copper areas gets. A
/// board of 100,000 copper objects needs far fewer: an area looks only at what is near it.
const MAX_REGION_NET_CHECKS: usize = 2_000_000_000;
/// The bytes of net, part, and pin names that the copper of a set may copy. A file gives a name once
/// for all the objects after it, so a megabyte could ask for a hundred times as much.
const MAX_COPIED_NAMES: usize = board_model::MAX_INPUT_BYTES;
/// The most flashes, and the most colors, of one kind that get a note of their own.
const MAX_NAMED: usize = 20;
/// Copper thickness when the job file gives none, in mm.
const DEFAULT_COPPER: f64 = 0.035;
/// Board thickness when the job file gives none, in mm (as board-step assumes).
const DEFAULT_THICKNESS: f64 = 1.6;
/// The coordinate step taken for a file that states none (coordinates with a decimal point), in
/// mm, when matching an X2 drill file's square flashes to the drill files' holes.
const UNSTATED_STEP: f64 = 0.001;
/// The most flash-against-hole comparisons a set gets when looking for square holes.
const MAX_SQUARE_CHECKS: usize = 10_000_000;
/// The most comparisons joining the profile's lines and arcs, and finding paths drawn twice, get.
/// A grid finds the candidates, so only ends that lie on one another are compared.
const MAX_PROFILE_CHECKS: usize = 20_000_000;
/// The most comparisons of points with lines that telling two profile paths of one size apart gets.
const MAX_COURSE_CHECKS: usize = 200_000_000;

/// What a layer file is for, from its `.FileFunction`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Role {
    Copper {
        number: u32,
        plane: bool,
    },
    Mask(Side),
    Legend(Side),
    Profile,
    /// A Gerber X3 component layer (`Component,L<p>,(Top|Bot)`, Layer Format 5.6.3): the parts on
    /// the given side of copper layer `layer`.
    Component {
        layer: u32,
        side: Side,
    },
    /// An X2 drill or rout file, `Plated` or `NonPlated`: read only for its square flashes, which
    /// tell a square hole from the round tool the drill files give it.
    Drill {
        plated: bool,
    },
    /// A role this reader does not use (paste, drill maps, drawings...), by its name.
    Unused(String),
}

impl Role {
    pub(crate) fn key(&self) -> Option<String> {
        match self {
            Role::Copper { number, .. } => Some(format!("copper layer L{number}")),
            Role::Mask(s) => Some(format!("{} solder mask", side_name(*s))),
            Role::Legend(s) => Some(format!("{} legend", side_name(*s))),
            Role::Profile => Some("profile".into()),
            Role::Component { layer, side } => {
                Some(format!("{} component layer L{layer}", side_name(*side)))
            }
            Role::Drill { .. } | Role::Unused(_) => None,
        }
    }
}

fn side_name(s: Side) -> &'static str {
    match s {
        Side::Top => "top",
        Side::Bottom => "bottom",
    }
}

fn side_of(field: Option<&String>) -> Option<Side> {
    match field.map(|f| f.to_ascii_lowercase()).as_deref() {
        Some("top") => Some(Side::Top),
        Some("bot") => Some(Side::Bottom),
        _ => None,
    }
}

/// The role a `.FileFunction` gives. Names are compared without regard to case, and the job
/// file's `SolderMask` and `SolderPaste` are read as `Soldermask` and `Paste`
/// (docs/gerber-sources.md).
pub(crate) fn role(function: &[String]) -> Option<Role> {
    let first = function.first()?.to_ascii_lowercase();
    Some(match first.as_str() {
        "copper" => {
            let number = function
                .get(1)
                .and_then(|l| l.strip_prefix(['L', 'l']))
                .and_then(|n| n.parse().ok())
                .filter(|n| *n >= 1)?;
            let plane = function
                .get(3)
                .is_some_and(|t| t.eq_ignore_ascii_case("plane"));
            Role::Copper { number, plane }
        }
        "soldermask" => Role::Mask(side_of(function.get(1))?),
        "legend" => Role::Legend(side_of(function.get(1))?),
        "profile" => Role::Profile,
        "component" => Role::Component {
            layer: function
                .get(1)
                .and_then(|l| l.strip_prefix(['L', 'l']))
                .and_then(|n| n.parse().ok())
                .filter(|n| *n >= 1)?,
            side: side_of(function.get(2))?,
        },
        "paste" | "solderpaste" => Role::Unused("paste".into()),
        "plated" => Role::Drill { plated: true },
        "nonplated" => Role::Drill { plated: false },
        other => Role::Unused(other.into()),
    })
}

/// A drill file's plating from its name, when the file itself does not say: KiCad 10.0.8 writes
/// `<board>-PTH.drl` and `<board>-NPTH.drl` when asked for separate plated and unplated files
/// (`kicad-all-features-separate-drills`). Only those two endings, in any case.
pub(crate) fn drill_name_plating(name: &str) -> Option<bool> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem = stem.to_ascii_lowercase();
    if stem.ends_with("-npth") {
        Some(false)
    } else if stem.ends_with("-pth") {
        Some(true)
    } else {
        None
    }
}

/// Altium's copper position, observed alongside X2 roles in our own exports.
pub(crate) fn comment_function(file: &LayerFile, name: &str) -> Option<Vec<String>> {
    if !file.altium {
        return None;
    }
    let n = file.physical_order?;
    let plane = file
        .polarity
        .as_deref()
        .is_some_and(|p| p.eq_ignore_ascii_case("negative"))
        || name.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.to_ascii_lowercase()
                .strip_prefix("gp")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        });
    Some(vec![
        "Copper".into(),
        format!("L{n}"),
        "Inr".into(),
        if plane { "Plane" } else { "Signal" }.into(),
    ])
}

/// Where a layer file's role comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoleSource {
    /// The file's own `.FileFunction`, or the job file.
    Stated,
    /// Altium's copper position comment.
    Comment,
    FileName,
}

/// The file function of a layer file, from the first source that has one: the file itself, its
/// entry in the job file, Altium's own copper position (which beats a file-name guess), its name.
/// The names of drawings count only for a `design` read, which keeps them.
pub(crate) fn function_of(
    file: &LayerFile,
    name: &str,
    job: Option<&job::JobFile>,
    design: bool,
) -> Option<(Vec<String>, RoleSource)> {
    file.function
        .clone()
        .or_else(|| job.map(|f| f.function.clone()))
        .map(|f| (f, RoleSource::Stated))
        .or_else(|| comment_function(file, name).map(|f| (f, RoleSource::Comment)))
        .or_else(|| {
            filename_function(name)
                .or_else(|| design::name_function(name).filter(|_| design))
                .map(|f| (f, RoleSource::FileName))
        })
}

/// Whether a file of another board, by the `.ProjectId` both state.
pub(crate) fn another_board(mine: Option<&String>, theirs: Option<&String>) -> bool {
    mine.zip(theirs).is_some_and(|(m, t)| m.trim() != t.trim())
}

/// The part of `name` that says which board it belongs to, when it shares one with `other`: the
/// text both start with, in any case, as far as it ends at a separator in both (`board-` of
/// `board-PTH.drl` and `board-F_Cu.gtl`, nothing of `plated.drl` and `power.gtl`).
fn shared_name(name: &str, other: &str) -> usize {
    let separator = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let same = |(a, b): &(char, char)| a.to_lowercase().eq(b.to_lowercase());
    let pairs: Vec<(char, char)> = name.chars().zip(other.chars()).take_while(same).collect();
    let next = |s: &str| s.chars().nth(pairs.len());
    if separator(next(name)) && separator(next(other)) {
        return pairs.len();
    }
    pairs
        .iter()
        .rposition(|(c, _)| !c.is_alphanumeric())
        .map_or(0, |i| i.saturating_add(1))
}

/// The name part that all of a board's files share, 0 for a single file: that tells nothing.
fn common_name<'a>(mut names: impl Iterator<Item = &'a str>) -> usize {
    let Some(first) = names.next() else {
        return 0;
    };
    names.map(|n| shared_name(first, n)).min().unwrap_or(0)
}

/// Whose drill file `name` is, by the names of this board's and the other boards' layer files:
/// `Some(true)` this board's, `Some(false)` another's, `None` when the names do not say.
fn drill_board_by_name(name: &str, mine: &[&str], others: &[String]) -> Option<bool> {
    let shared = |n: &str| shared_name(name, n);
    let own = mine.iter().map(|n| shared(n)).max().unwrap_or(0);
    let other = others.iter().map(|n| shared(n)).max().unwrap_or(0);
    if own != other {
        return Some(own > other);
    }
    if own == 0 {
        return None;
    }
    // `board-PTH.drl` beside `board-` and `board-v2-` files: it carries the first one's name
    // whole, and only a part of the second one's.
    let own_whole = common_name(mine.iter().copied()) == own;
    let other_whole = common_name(others.iter().map(String::as_str)) == own;
    (own_whole != other_whole).then_some(own_whole)
}

enum Kind {
    Layer(Box<LayerFile>),
    Drill(DrillFile),
    Netlist(Netlist),
    Placement(PlacementFile),
}

struct Read {
    name: String,
    kind: Kind,
}

/// What a set file looks like from its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Looks {
    Job,
    Layer,
    Drill,
    /// A test netlist (IPC-D-356).
    Netlist,
    /// A placement file.
    Placement,
    Other,
}

pub(crate) fn looks(head: &[u8]) -> Looks {
    if job::looks_like_job(head) {
        return Looks::Job;
    }
    if drill::looks_like_drill(head) {
        return Looks::Drill;
    }
    if netlist::looks_like_netlist(head) {
        return Looks::Netlist;
    }
    if placement::looks_like_placement(head) {
        return Looks::Placement;
    }
    // A layer file is commands from its first byte: an extended command or a word command
    // (a comment, most often). A text that only quotes some, such as a README, is not one.
    let text = String::from_utf8_lossy(head);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    // A file may open with any command: an extended command (`%`), or a G code such as a
    // comment (`G04`) or a draw mode (`G75*`).
    let g_code = text.as_bytes().get(..4).is_some_and(
        |b| matches!(b, [b'G', d1, d2, b'*' | b' '] if d1.is_ascii_digit() && d2.is_ascii_digit()),
    );
    let starts = text.starts_with('%') || text.starts_with("G04") || g_code;
    if starts
        && ["%FS", "%MO", "%TF.", "%AD"]
            .iter()
            .any(|k| text.contains(k))
    {
        return Looks::Layer;
    }
    if drill::looks_like_drill_without_header(head) {
        return Looks::Drill;
    }
    Looks::Other
}

/// The X2 file function a layer file states in its first bytes, if any.
pub(crate) fn states_function(head: &[u8]) -> bool {
    String::from_utf8_lossy(head).contains("%TF.FileFunction")
}

#[derive(Default)]
pub(crate) struct Notes(Vec<Note>);

impl Notes {
    /// The notes so far, for tests.
    #[cfg(test)]
    pub(crate) fn list(&self) -> &[Note] {
        &self.0
    }

    pub(crate) fn add(&mut self, severity: Severity, message: String) {
        if !self.0.iter().any(|n| n.message == message) {
            self.0.push(Note { severity, message });
        }
    }
}

fn names(list: &[String]) -> String {
    list.join(", ")
}

/// The number of the bottom copper layer, by the inner layers that these file names tell.
pub(crate) fn bottom_by_name<'a>(names: impl Iterator<Item = &'a str>) -> u32 {
    names
        .filter_map(filename_function)
        .filter_map(|f| {
            f.get(1)
                .and_then(|n| n.strip_prefix('L'))
                .and_then(|n| n.parse::<u32>().ok())
        })
        .max()
        .unwrap_or(1)
        .saturating_add(1)
}

/// What the user says of the files.
#[derive(Debug, Default)]
pub(crate) struct Given<'a> {
    /// The drill files that are this board's.
    pub drills: BTreeSet<&'a str>,
    /// The drawing files that a layer mapping moves to another role after a design read, and
    /// whether each is drawn as the openings of a solder mask (see [`crate::design_mapping`]). One
    /// that a design leaves out is drawn all the same.
    pub drawn: BTreeMap<&'a str, bool>,
}

/// Reads one board's fab files. `entry` is the file the user gave (a job file or an X2
/// Gerber), one of `files`.
/// `design` adds what only a design file keeps (see [`crate::read_set_for_design`]).
pub(crate) fn read_set(
    entry: &str,
    files: &[SetFile],
    design: bool,
    given: &Given<'_>,
) -> Result<ReadOutcome, ReadError> {
    let mut notes = Notes(Vec::new());
    let entry_file = files
        .iter()
        .find(|f| f.name == entry)
        .ok_or_else(|| ReadError::Invalid(format!("{entry} is not among the files")))?;
    let head = entry_file.bytes.get(..65536).unwrap_or(&entry_file.bytes);
    let entry_looks = looks(head);
    let entry_ok = matches!(entry_looks, Looks::Job | Looks::Layer);
    if !entry_ok {
        return Err(ReadError::Invalid(format!(
            "{entry} is neither a Gerber job file nor a Gerber layer file with a .FileFunction"
        )));
    }

    // The job file: the entry when it is one, else the only one in the folder.
    let mut jobs: Vec<(&str, Job)> = Vec::new();
    for f in files {
        if looks(f.bytes.get(..65536).unwrap_or(&f.bytes)) != Looks::Job {
            continue;
        }
        match job::read(&f.bytes) {
            Ok(j) => jobs.push((f.name.as_str(), j)),
            Err(e) if f.name == entry => {
                return Err(ReadError::Invalid(format!("{}: {e}", f.name)));
            }
            Err(e) => notes.add(Severity::Warning, format!("{} was omitted: {e}", f.name)),
        }
    }
    let job: Option<(&str, &Job)> = match (entry_looks, jobs.as_slice()) {
        (Looks::Job, _) => jobs.iter().find(|(n, _)| *n == entry),
        (_, [one]) => Some(one),
        (_, []) => None,
        (_, many) => {
            let list: Vec<String> = many.iter().map(|(n, _)| n.to_string()).collect();
            notes.add(
                Severity::Warning,
                format!(
                    "the folder has {} job files ({}); none was used",
                    many.len(),
                    names(&list)
                ),
            );
            None
        }
    }
    .map(|(n, j)| (*n, j));
    let job_function = |name: &str| -> Option<&job::JobFile> {
        job.and_then(|(_, j)| j.files.iter().find(|f| f.path.eq_ignore_ascii_case(name)))
    };
    let entry_project: Option<String> = match (entry_looks, job) {
        (Looks::Job, Some((_, j))) => j.project.clone(),
        _ => {
            layer::attributes(&entry_file.bytes)
                .map_err(|e| ReadError::Invalid(format!("{entry}: {e}")))?
                .project
        }
    }
    .or_else(|| job.and_then(|(_, j)| j.project.clone()));

    // Read every layer and drill file, by its content. A layer file's attributes come first: one
    // the board does not use is not drawn, so it costs neither time nor memory.
    let mut set_budget = layer::SetBudget::default();
    let mut set_holes = 0usize;
    // Each file with its place among `files`. A design read's paste and drawing files are read
    // after all others, so that they never use up the set's limits before a copper file.
    let mut kinds: Vec<(usize, &str, Result<Kind, String>)> = Vec::new();
    let mut later: Vec<(usize, &SetFile)> = Vec::new();
    for (at, f) in files.iter().enumerate() {
        let kind = match looks(f.bytes.get(..65536).unwrap_or(&f.bytes)) {
            Looks::Layer => layer::attributes(&f.bytes)
                .and_then(|own| {
                    if another_board(entry_project.as_ref(), own.project.as_ref()) {
                        return Ok(Some(own));
                    }
                    let function =
                        function_of(&own, &f.name, job_function(&f.name), design).map(|(f, _)| f);
                    // A design file keeps some layers that the solid of a board does not use.
                    let kept = function.as_deref().and_then(design::meaning).is_some()
                        || given.drawn.contains_key(f.name.as_str())
                            && function
                                .as_deref()
                                .is_none_or(|f| matches!(role(f), None | Some(Role::Unused(_))));
                    if design && kept {
                        return Ok(None);
                    }
                    if function
                        .as_deref()
                        .is_none_or(|f| matches!(role(f), Some(Role::Unused(_))))
                    {
                        return Ok(Some(own));
                    }
                    let profile = function
                        .as_deref()
                        .is_some_and(|f| matches!(role(f), Some(Role::Profile)));
                    if profile {
                        return layer::read_profile_in_set(&f.bytes, &mut set_budget).map(Some);
                    }
                    layer::read_in_set(&f.bytes, &mut set_budget).map(Some)
                })
                .map(|l| l.map(|l| Kind::Layer(Box::new(l)))),
            Looks::Drill => drill::read(&f.bytes).and_then(|d| {
                set_holes = drill::in_set(set_holes, d.holes.len())?;
                Ok(Some(Kind::Drill(d)))
            }),
            Looks::Netlist => netlist::read(&f.bytes).map(|n| Some(Kind::Netlist(n))),
            Looks::Placement => placement::read(&f.bytes).map(|p| Some(Kind::Placement(p))),
            Looks::Job | Looks::Other => continue,
        };
        match kind.transpose() {
            Some(kind) => kinds.push((at, f.name.as_str(), kind)),
            None => later.push((at, f)),
        }
    }
    for (at, f) in later {
        let kind = layer::read_in_set(&f.bytes, &mut set_budget).map(|l| Kind::Layer(Box::new(l)));
        kinds.push((at, f.name.as_str(), kind));
    }
    kinds.sort_by_key(|(at, _, _)| *at);
    let mut read: Vec<Read> = Vec::new();
    // Layer files that could not be read and whose names do not tell their role: each could be
    // the outline.
    let mut unread: Vec<String> = Vec::new();
    // Whether a file that its name or the job file calls the outline could not be read.
    let mut profile_unread = false;
    for (at, name, kind) in kinds {
        match kind {
            Ok(kind) => read.push(Read {
                name: name.to_string(),
                kind,
            }),
            Err(e) if name == entry => {
                return Err(ReadError::Invalid(format!("{name}: {e}")));
            }
            Err(e) => {
                let layer = files.get(at).is_some_and(|f| {
                    matches!(
                        looks(f.bytes.get(..65536).unwrap_or(&f.bytes)),
                        Looks::Layer
                    )
                });
                if layer && filename_function(name).is_none() && job_function(name).is_none() {
                    unread.push(name.to_string());
                }
                let called = job_function(name)
                    .map(|f| f.function.clone())
                    .or_else(|| filename_function(name));
                profile_unread |= called.is_some_and(|f| matches!(role(&f), Some(Role::Profile)));
                notes.add(Severity::Warning, format!("{name} was omitted: {e}"));
            }
        }
    }

    // Roles of the layer files, keeping only this board's (by .ProjectId).
    let mut other_boards: Vec<String> = Vec::new();
    let mut no_role: Vec<String> = Vec::new();
    let mut named = Vec::new();
    let mut commented = Vec::new();
    // Files whose role came from their name: they state no polarity either.
    let mut named_files: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let bottom = bottom_by_name(read.iter().map(|r| r.name.as_str()));
    // Whether a file that a mapping draws on a solder mask shows the openings: mask artwork does,
    // unless it says otherwise (docs/gerber-sources.md).
    let shows_openings = |name: &str, file: &LayerFile| {
        file.polarity
            .clone()
            .or_else(|| job_function(name).and_then(|f| f.polarity.clone()))
            .is_none_or(|p| p.eq_ignore_ascii_case("negative"))
    };
    let mut unused: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // A drawing without a role that turns out to be the outline.
    let mut found: Option<(String, LayerFile, usize)>;
    // Whether it is, so that only its edge is read.
    let mut edge_alone = false;
    // A keep-out file (`.gko`) that is taken as the outline.
    let mut keep_out: Option<(String, LayerFile)>;
    let mut by_role: BTreeMap<String, (Role, &str, &mut LayerFile)> = BTreeMap::new();
    let mut drills: Vec<(&str, &DrillFile)> = Vec::new();
    let mut netlists: Vec<(&str, &Netlist)> = Vec::new();
    let mut placements: Vec<(&str, &PlacementFile)> = Vec::new();
    let mut x2_drills: Vec<(&str, bool, &LayerFile)> = Vec::new();
    let mut extras: Vec<design::Extra<'_>> = Vec::new();
    for r in &mut read {
        match &mut r.kind {
            Kind::Layer(l) => {
                if another_board(entry_project.as_ref(), l.project.as_ref()) {
                    other_boards.push(r.name.clone());
                    continue;
                }
                let function = function_of(l, &r.name, job_function(&r.name), design).map(
                    |(mut function, source)| {
                        match source {
                            RoleSource::Stated => {}
                            RoleSource::Comment => commented.push(r.name.clone()),
                            RoleSource::FileName => {
                                if let Some(n) =
                                    function.get_mut(1).filter(|n| n.as_str() == "Lbottom")
                                {
                                    *n = format!("L{bottom}");
                                }
                                named.push(format!("{} as {}", r.name, function.join(" ")));
                                named_files.insert(r.name.clone());
                            }
                        }
                        function
                    },
                );
                let own = function.as_deref().and_then(role);
                let moved = given.drawn.get(r.name.as_str()).copied();
                let left_out = matches!(own, None | Some(Role::Unused(_)));
                if moved.is_some() && left_out {
                    let meaning = function.as_deref().and_then(design::meaning);
                    let negative = if moved == Some(true) {
                        !shows_openings(&r.name, l)
                    } else {
                        l.polarity
                            .clone()
                            .or_else(|| job_function(&r.name).and_then(|f| f.polarity.clone()))
                            .is_some_and(|p| p.eq_ignore_ascii_case("negative"))
                    };
                    extras.push(design::Extra {
                        meaning: meaning.unwrap_or(design::Meaning {
                            kind: LayerKind::Other,
                            side: None,
                            purpose: None,
                            work: None,
                        }),
                        name: r.name.as_str(),
                        file: l.as_mut(),
                        negative,
                        moves: true,
                    });
                    continue;
                }
                let Some(role) = own else {
                    no_role.push(r.name.clone());
                    continue;
                };
                if let Role::Drill { plated } = role {
                    x2_drills.push((r.name.as_str(), plated, &**l));
                    continue;
                }
                let kept = function.as_deref().filter(|_| design);
                if let Some(meaning) = kept.and_then(design::meaning) {
                    let negative = l
                        .polarity
                        .clone()
                        .or_else(|| job_function(&r.name).and_then(|f| f.polarity.clone()))
                        .is_some_and(|p| p.eq_ignore_ascii_case("negative"));
                    if extras
                        .iter()
                        .any(|e| e.name == r.name && e.file.objects == l.objects)
                    {
                        notes.add(
                            Severity::Info,
                            format!("{} is in the set twice; the second was omitted", r.name),
                        );
                        continue;
                    }
                    extras.push(design::Extra {
                        meaning,
                        name: r.name.as_str(),
                        file: l.as_mut(),
                        negative,
                        moves: false,
                    });
                    continue;
                }
                let Some(key) = role.key() else {
                    if let Role::Unused(what) = &role {
                        unused.entry(what.clone()).or_default().push(r.name.clone());
                    }
                    continue;
                };
                if let Some((_, other, _)) = by_role.get(&key) {
                    return Err(ReadError::Invalid(format!(
                        "{} are both the {key}; run layers to list the files, then choose \
                         their roles with --layer FILE=ROLE or --layer-map FILE, or put each \
                         board's files in a folder of their own",
                        board_model::english_list(
                            &[*other, r.name.as_str()],
                            board_model::Conjunction::And
                        )
                    )));
                }
                by_role.insert(key, (role, r.name.as_str(), l.as_mut()));
            }
            Kind::Drill(d) => drills.push((r.name.as_str(), d)),
            Kind::Netlist(n) => netlists.push((r.name.as_str(), n)),
            Kind::Placement(p) => placements.push((r.name.as_str(), p)),
        }
    }
    // A drill file is this board's when it or the job file says so. Beside another board's files,
    // its name has to tell (`board-PTH.drl` beside `board-F_Cu.gtl`).
    let mut other_drills: Vec<String> = Vec::new();
    let mut unsure_drills: Vec<String> = Vec::new();
    let mine: Vec<&str> = by_role.values().map(|(_, name, _)| *name).collect();
    drills.retain(|(name, file)| {
        if another_board(entry_project.as_ref(), file.project.as_ref()) {
            other_boards.push(name.to_string());
            return false;
        }
        let stated = entry_project.is_some() && file.project.is_some();
        if stated
            || given.drills.contains(name)
            || job_function(name).is_some()
            || other_boards.is_empty()
        {
            return true;
        }
        match drill_board_by_name(name, &mine, &other_boards) {
            Some(true) => true,
            Some(false) => {
                other_drills.push(name.to_string());
                false
            }
            None => {
                unsure_drills.push(name.to_string());
                true
            }
        }
    });
    if !other_drills.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "omitted as drill files of another board (they are named like its layer files, \
                 which state another .ProjectId): {}",
                names(&other_drills)
            ),
        );
    }
    if !unsure_drills.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "the folder also holds another board's files, and nothing says which board these \
                 drill files are for, so their holes were read into this one: {}",
                names(&unsure_drills)
            ),
        );
    }
    // The keep-out layer, which many programs use for the outline. Its name alone counts only when
    // no file is known to be the outline, and when there is one such file.
    keep_out = None;
    if !by_role.contains_key("profile") && !profile_unread {
        let mut named_so = no_role.iter().filter(|name| is_keep_out_name(name));
        let one = match (named_so.next(), named_so.next()) {
            (Some(name), None) => files.iter().find(|f| f.name == *name),
            _ => None,
        };
        if let Some(f) = one {
            no_role.retain(|other| *other != f.name);
            match layer::read_profile_in_set(&f.bytes, &mut set_budget) {
                Ok(file) if profile(&file, "", &mut Notes::default()).is_some() => {
                    keep_out = Some((f.name.clone(), file));
                }
                // It must not stand in the way of a drawing that runs around the copper.
                Ok(file) => {
                    for w in &file.warnings {
                        notes.add(Severity::Warning, format!("{}: {w}", f.name));
                    }
                    profile(&file, &f.name, &mut notes);
                    notes.add(
                        Severity::Warning,
                        format!("{} was not taken for the board outline", f.name),
                    );
                }
                Err(e) => notes.add(Severity::Warning, format!("{} was omitted: {e}", f.name)),
            }
        }
    }
    if let Some((name, file)) = &mut keep_out {
        notes.add(
            Severity::Warning,
            format!(
                "we read {name} as the board outline: no file says that it is the outline, and \
                 we took it for its name alone (.gko, the keep-out layer, which many programs use \
                 for the outline), with the closed paths inside it as cutouts; to change this, \
                 give another file the role with --layer FILE=outline, or leave this one out with \
                 --layer {name}=none"
            ),
        );
        by_role.insert("profile".into(), (Role::Profile, name.as_str(), file));
    }
    // Old sets name their outline in many ways. When no file is known to be it, a drawing that runs
    // around all copper of the board can be nothing else.
    if !by_role.contains_key("profile") {
        let copper = by_role
            .values()
            .filter(|(role, _, _)| matches!(role, Role::Copper { .. }))
            .filter_map(|(_, _, file)| copper_box(file))
            .reduce(Bounds::join);
        // Of a file without a role we have read the attributes alone, so draw it now.
        // A known drawing stays a drawing even when this read does not keep its layer.
        let mut around = Vec::new();
        for f in files.iter().filter(|f| {
            copper.is_some()
                && no_role.contains(&f.name)
                && design::name_function(&f.name).is_none()
        }) {
            let file = match layer::read_in_set(&f.bytes, &mut set_budget) {
                Ok(file) => file,
                Err(e) => {
                    notes.add(Severity::Warning, format!("{} was omitted: {e}", f.name));
                    unread.push(f.name.clone());
                    continue;
                }
            };
            let inside = copper.and_then(|copper| runs_around(&file, &copper));
            if let Some(inside) = inside {
                around.push((f.name.clone(), file, inside));
            }
        }
        let mut around = around.into_iter();
        found = match (around.next(), around.next()) {
            // A file that we could not read could have the same right to it.
            (Some((name, ..)), None) if !unread.is_empty() => {
                notes.add(
                    Severity::Warning,
                    format!(
                        "{name} was not taken for the board outline, although its lines run \
                         around all of the copper: we could not read {}, which could be the \
                         outline too",
                        names(&unread)
                    ),
                );
                None
            }
            (Some(one), None) => Some(one),
            _ => None,
        };
        if let Some((name, file, inside)) = &mut found {
            // Part outlines and letters of a drawing are no holes in the board.
            let not_read = match inside {
                0 => String::new(),
                _ => format!("; {inside} closed path(s) inside it were not read as cutouts"),
            };
            notes.add(
                Severity::Warning,
                format!(
                    "we read {name} as the board outline: no file says that it is the outline, \
                     and the lines of this one alone run around all of the copper{not_read}"
                ),
            );
            edge_alone = true;
            no_role.retain(|other| other != name);
            by_role.insert("profile".into(), (Role::Profile, name.as_str(), file));
        }
    }
    let has_copper = by_role
        .values()
        .any(|(role, _, _)| matches!(role, Role::Copper { .. }));
    if !has_copper && !no_role.is_empty() {
        return Err(ReadError::Invalid(format!(
            "cannot tell which layers these files are: {}; rename the copper files to end in \
             .gtl (top), .g1, .g2 (inner, from the top), and .gbl (bottom), the masks to .gts \
             and .gbs, the legends to .gto and .gbo, and the outline to .gm1, or give each file \
             its role with --layer FILE=copper-1 (and so on)",
            names(&no_role)
        )));
    }
    if !commented.is_empty() {
        notes.add(
            Severity::Warning,
            format!("role from layer comment: {}", names(&commented)),
        );
    }
    if !named.is_empty() {
        notes.add(
            Severity::Warning,
            format!("role from file name, no X2 attribute: {}", names(&named)),
        );
    }
    if !other_boards.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "omitted as files of another board (their .ProjectId differs): {}",
                names(&other_boards)
            ),
        );
    }
    if !no_role.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "omitted, because neither they nor the job file say what they are for: {}",
                names(&no_role)
            ),
        );
    }
    if !x2_drills.is_empty() {
        let list: Vec<String> = x2_drills.iter().map(|(n, _, _)| n.to_string()).collect();
        notes.add(
            Severity::Info,
            format!(
                "read only for their square holes (drill files in Gerber form): {}",
                names(&list)
            ),
        );
    }
    for (what, list) in &unused {
        notes.add(
            Severity::Info,
            format!(
                "omitted ({what}, not part of the board model): {}",
                names(list)
            ),
        );
    }

    // Report the explicit net names retained on copper geometry.
    let nets: BTreeSet<&str> = by_role
        .values()
        .filter(|(role, _, _)| matches!(role, Role::Copper { .. }))
        .flat_map(|(_, _, file)| file.nets.iter().map(String::as_str))
        .collect();
    if !nets.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "{} net name(s) on the copper layers (.N attributes): one net per copper area or pad is kept \
                 from draws, flashes, and regions; missing, N/C, or multiple names are unspecified",
                nets.len()
            ),
        );
    }

    // What the job file says that the board model has no place for.
    if let Some((_, j)) = job {
        if j.design_rules > 0 {
            notes.add(
                Severity::Info,
                format!(
                    "the job file's {} design rule entr(ies) (DesignRules: spacing and minimum \
                     line width) are not kept",
                    j.design_rules
                ),
            );
        }
        if !j.flags.is_empty() {
            notes.add(
                Severity::Info,
                format!(
                    "the job file marks the board {}; this is not kept",
                    names(&j.flags)
                ),
            );
        }
        if !j.via_protection.is_empty() {
            notes.add(
                Severity::Info,
                format!(
                    "the job file gives the board's vias protection of IPC-4761 type {}, without \
                     saying which vias; this is not kept",
                    names(&j.via_protection)
                ),
            );
        }
        if !j.material_properties.is_empty() {
            notes.add(
                Severity::Info,
                format!(
                    "the job file's stack-up gives {} for its materials; not kept",
                    names(&j.material_properties)
                ),
            );
        }
    }

    // The job file's list against the folder.
    if let Some((_, j)) = job {
        let present = |p: &str| files.iter().any(|f| f.name.eq_ignore_ascii_case(p));
        let missing: Vec<String> = j
            .files
            .iter()
            .filter(|f| !present(&f.path))
            .map(|f| f.path.clone())
            .collect();
        if !missing.is_empty() {
            notes.add(
                Severity::Warning,
                format!(
                    "the job file names files that are not in the folder: {}",
                    names(&missing)
                ),
            );
        }
        let unnamed: Vec<String> = by_role
            .values()
            .map(|(_, name, _)| name.to_string())
            .filter(|n| !j.files.iter().any(|f| f.path.eq_ignore_ascii_case(n)))
            .collect();
        if !unnamed.is_empty() {
            notes.add(
                Severity::Info,
                format!(
                    "read although the job file does not name them: {}",
                    names(&unnamed)
                ),
            );
        }
    }

    let mut board = Board {
        name: job
            .and_then(|(_, j)| j.name.clone())
            .or_else(|| {
                entry_project
                    .as_deref()
                    .and_then(|p| p.split(',').next())
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| stem(entry)),
        ..Board::default()
    };

    // Copper layers in L order, then the drills' all-copper layer, legend, mask and profile.
    let highest = by_role
        .values()
        .filter_map(|(r, _, _)| match r {
            Role::Copper { number, .. } => Some(*number),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    // Without the job file's layer count, the component layers also say how many copper layers
    // there are at least: the bottom one's parts sit on the bottom copper layer, whose file may
    // be missing.
    let highest_component = by_role
        .values()
        .filter_map(|(r, _, _)| match r {
            Role::Component { layer, .. } => Some(*layer),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let count = match job.and_then(|(_, j)| j.layer_number) {
        Some(n) => n.max(highest),
        None => highest.max(highest_component),
    };
    if count > 1000 {
        return Err(ReadError::Invalid(format!("{count} copper layers")));
    }
    let mut copper_index: BTreeMap<u32, usize> = BTreeMap::new();
    let mut missing_copper = Vec::new();
    for n in 1..=count {
        let found = by_role.get(&format!("copper layer L{n}"));
        let plane = matches!(found, Some((Role::Copper { plane: true, .. }, _, _)));
        if found.is_none() {
            missing_copper.push(format!("L{n}"));
        }
        copper_index.insert(n, board.layers.len());
        board.layers.push(Layer {
            name: if n > 1 && n < count {
                format!("In{}.Cu", n - 1)
            } else {
                found.map_or_else(
                    || format!("L{n} (no file)"),
                    |(_, name, _)| name.to_string(),
                )
            },
            kind: if plane {
                LayerKind::Plane
            } else {
                LayerKind::Copper
            },
            side: if n == 1 {
                Some(Side::Top)
            } else if n == count {
                Some(Side::Bottom)
            } else {
                None
            },
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
    }
    if !missing_copper.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "no file for copper layer(s) {}; they are left empty",
                missing_copper.join(", ")
            ),
        );
    }
    let drills_layer = board.layers.len();
    board.layers.push(Layer {
        name: "drills (all copper layers)".into(),
        kind: LayerKind::Copper,
        side: None,
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
    stack(&mut board, count, job.map(|(_, j)| j), &mut notes);
    board.appearance = appearance(job.map(|(_, j)| j), &mut notes);

    // The profile first: negative layers need it.
    if let Some((_, name, file)) = by_role.get_mut("profile") {
        let name: &str = name;
        for w in &file.warnings {
            notes.add(Severity::Warning, format!("{name}: {w}"));
        }
        if file.crossed {
            notes.add(
                Severity::Warning,
                format!(
                    "{name}: the board's edge follows the contour as it is drawn, so check the \
                     outline where it crosses itself"
                ),
            );
        }
        let outline = profile(file, name, &mut notes);
        // Nothing else comes from the objects of the profile.
        file.objects = Vec::new();
        if let Some(mut o) = outline {
            if edge_alone {
                o.cutouts.clear();
            }
            board.outline = o;
        }
        board.layers.push(Layer {
            name: name.to_string(),
            kind: LayerKind::Outline,
            side: None,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
    } else {
        notes.add(
            Severity::Warning,
            "the set has no profile (.FileFunction Profile): the board has no outline".into(),
        );
    }
    let board_area = (!board.outline.outer.segments.is_empty()).then(|| Area {
        outer: board.outline.outer.clone(),
        holes: board.outline.cutouts.clone(),
    });

    // The parts of the component layers, before the copper: their pads are taken from it.
    let mut tally = component::Tally::default();
    let mut owners: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
    // By their keys: the layers give up their objects before the parts are drawn.
    let mut component_keys: Vec<(String, Side)> = Vec::new();
    for (key, (role, name, file)) in &by_role {
        let Role::Component { layer, side } = role else {
            continue;
        };
        for w in &file.warnings {
            notes.add(Severity::Warning, format!("{name}: {w}"));
        }
        for i in &file.infos {
            notes.add(Severity::Info, format!("{name}: {i}"));
        }
        let outer = match side {
            Side::Top => *layer == 1,
            Side::Bottom => *layer == count,
        };
        if !outer {
            notes.add(
                Severity::Dropped,
                format!(
                    "{name}: its parts sit on the {} of copper layer L{layer}, inside the board \
                     (embedded components), which the board model cannot place; omitted",
                    side_name(*side)
                ),
            );
            continue;
        }
        let parts = component::read(name, *side, file, &mut tally, design);
        if tally.copied > component::MAX_COPIED_VALUES {
            return Err(ReadError::Invalid(format!(
                "the attributes of the parts take more than {} bytes together",
                component::MAX_COPIED_VALUES
            )));
        }
        component_keys.push((key.clone(), *side));
        owners
            .entry(*layer)
            .or_default()
            .extend(parts.iter().map(|p| p.designator.clone()));
        board.components.extend(parts);
    }
    component::notes(&tally, &board.components, design, &mut notes);
    let mut refused_pads: Vec<String> = Vec::new();
    let mut pad_checks_over: Vec<String> = Vec::new();

    let copied = by_role
        .values()
        .filter(|(role, _, _)| matches!(role, Role::Copper { .. }))
        .fold(0usize, |n, (_, _, file)| n.saturating_add(name_bytes(file)));
    if copied > MAX_COPIED_NAMES {
        return Err(too_many_names());
    }

    let is_negative = |role: &Role, name: &str, file: &LayerFile| {
        file.polarity
            .clone()
            .or_else(|| job_function(name).and_then(|f| f.polarity.clone()))
            .map_or(
                // A solder mask file known only by its name draws the openings, as mask
                // artwork does (docs/gerber-sources.md); other roles draw what is there.
                matches!(role, Role::Mask(_)) && named_files.contains(name),
                |p| p.eq_ignore_ascii_case("negative"),
            )
    };
    // The mask openings come before the copper: a flash under one is a pad. A mask that cannot
    // be drawn gives none here, and the loop below says why.
    let mut top_openings = Vec::new();
    let mut bottom_openings = Vec::new();
    for (role, name, file) in by_role.values() {
        let Role::Mask(side) = role else {
            continue;
        };
        let polarity =
            file.polarity.is_some() || job_function(name).is_some_and(|f| f.polarity.is_some());
        if !polarity && !named_files.contains(*name) {
            notes.add(
                Severity::Warning,
                format!(
                    "{name} states no polarity (.FilePolarity): it was read as positive, so what \
                     it draws is solder mask and the rest of the board is open"
                ),
            );
        }
        let want_image = is_negative(role, name, file);
        if let Ok(Some(areas)) = areas_of(&file.objects, want_image, board_area.as_ref()) {
            match side {
                Side::Top => top_openings = areas,
                Side::Bottom => bottom_openings = areas,
            }
        }
    }
    let drilled: Vec<Point> = drills
        .iter()
        .flat_map(|(_, d)| &d.holes)
        .flat_map(|h| {
            let to = h.to.unwrap_or(h.at);
            let middle = Point {
                x: (h.at.x + to.x) / 2.0,
                y: (h.at.y + to.y) / 2.0,
            };
            [h.at, to, middle]
        })
        .collect();
    let has_component_layers = by_role
        .values()
        .any(|(role, _, _)| matches!(role, Role::Component { .. }));
    let netlist = fitting_netlist(&netlists, &netlist::drilled(&drills), &mut notes);
    // The part and pin of a test point say whose a pad is only when the Gerber files do not.
    let states_parts = has_component_layers
        || by_role.values().any(|(role, _, file)| {
            matches!(role, Role::Copper { .. })
                && !(file.pads.is_empty() && file.other_pads.is_empty())
        });
    let mut made: BTreeMap<String, (Side, Bounds)> = BTreeMap::new();
    let mut bare_pads = 0usize;
    let mut covered_pads = 0usize;
    let mut bare_over: Vec<String> = Vec::new();

    // The holes, before the copper: a hole with flashed lands takes them from the copper, as a
    // through-hole pad or a via's ring. Their notes follow the copper's.
    let mut hole_notes = Notes::default();
    holes(
        &mut board,
        &drills,
        &x2_drills,
        job.map(|(_, j)| j),
        &copper_index,
        count,
        drills_layer,
        &mut hole_notes,
    );
    let mut drilled_items = std::mem::take(&mut board.copper);
    let mut layer_lands: BTreeMap<u32, Vec<lands::Land<'_>>> = BTreeMap::new();
    let mut lands_over: Vec<String> = Vec::new();
    for (role, name, file) in by_role.values() {
        // A plane takes no lands: its copper stays as its file draws it.
        let Role::Copper {
            number,
            plane: false,
        } = role
        else {
            continue;
        };
        if is_negative(role, name, file) {
            continue;
        }
        match lands::lands(file) {
            Some(found) => {
                layer_lands.insert(*number, found);
            }
            None => lands_over.push(name.to_string()),
        }
    }
    let mut openings = top_openings.clone();
    openings.extend(bottom_openings.iter().cloned());
    // Excellon rounds to its own step: a hole and its lands may be two steps apart.
    let tolerance = drills
        .iter()
        .filter_map(|(_, d)| d.resolution)
        .fold(UNSTATED_STEP, f64::max)
        * 2.0;
    let joined = lands::Join {
        lands: &layer_lands,
        openings: component::Exposure::new(&openings, Vec::new()),
        copper_index: &copper_index,
        layers: &board.layers,
        count,
        drills_layer,
        tolerance,
    }
    .join(&mut drilled_items);
    drop(layer_lands);
    let none_taken = BTreeSet::new();
    let mut region_checks_left = MAX_REGION_NET_CHECKS;
    let mut unnamed_areas = 0usize;
    let mut legends = design::Legends::default();

    // Each layer lets go of its objects as soon as they are on the board: together they take more
    // memory than the board itself.
    for (key, (role, name, file)) in &mut by_role {
        let (role, name): (&Role, &str) = (role, name);
        let negative = is_negative(role, name, file);
        // What the layer has where the image is dark: copper, legend ink, or (for the mask)
        // openings, which are where a negative mask image is dark.
        let want_image = match role {
            Role::Mask(_) => negative,
            Role::Legend(_) if given.drawn.get(name) == Some(&true) => shows_openings(name, file),
            Role::Copper { .. } | Role::Legend(_) => !negative,
            Role::Profile | Role::Component { .. } | Role::Drill { .. } | Role::Unused(_) => {
                continue;
            }
        };
        // A copper layer's pads become pads of their own: those of the component layers'
        // parts; without component layers, those whose `.P` names a part on an outer layer; and
        // the flashes without a `.P` that a mask opening lies over.
        let mut pads: BTreeMap<usize, CopperItem> = BTreeMap::new();
        let through = match role {
            Role::Copper { number, .. } => joined.taken.get(number),
            _ => None,
        }
        .unwrap_or(&none_taken);
        if let (Role::Copper { number, .. }, true) = (role, want_image) {
            if let Some(&layer) = copper_index.get(number) {
                let side = match *number {
                    1 => Some(Side::Top),
                    n if n == count => Some(Side::Bottom),
                    _ => None,
                };
                let named: BTreeSet<String>;
                let parts = if has_component_layers {
                    owners.get(number)
                } else if side.is_some() {
                    named = file.pads.iter().map(|p| p.refdes.to_string()).collect();
                    Some(&named)
                } else {
                    None
                };
                if let Some(parts) = parts {
                    let taken = component::pads(file, layer, parts, through);
                    refused_pads.extend(taken.refused);
                    if taken.over_limit {
                        pad_checks_over.push(name.to_string());
                    }
                    pads = taken.pads;
                }
                if let (false, Some(side)) = (has_component_layers, side) {
                    for pad in pads.values() {
                        let CopperItem::PolygonPad {
                            at,
                            owner: Some(owner),
                            ..
                        } = pad
                        else {
                            continue;
                        };
                        let here = Bounds { min: *at, max: *at };
                        made.entry(owner.clone())
                            .and_modify(|(first, b)| {
                                if *first == side {
                                    *b = b.join(here);
                                }
                            })
                            .or_insert((side, here));
                    }
                }
                if let Some(side) = side {
                    let mut openings = match side {
                        Side::Top => top_openings.clone(),
                        Side::Bottom => bottom_openings.clone(),
                    };
                    // A board of one copper layer has both masks over it.
                    if count == 1 {
                        openings.extend(bottom_openings.iter().cloned());
                    }
                    let exposure = component::Exposure::new(&openings, drilled.clone());
                    let listed: &dyn Fn(Point) -> bool =
                        &|at| netlist.as_ref().is_some_and(|n| n.surface_pad(at, *number));
                    let listed = (netlist.is_some() && !states_parts).then_some(listed);
                    match component::exposed(file, layer, &exposure, listed) {
                        Some((bare, covered)) => {
                            let open = bare.len().saturating_sub(covered);
                            bare_pads = bare_pads.saturating_add(open);
                            covered_pads = covered_pads.saturating_add(covered);
                            pads.extend(bare);
                        }
                        None => bare_over.push(name.to_string()),
                    }
                }
            }
        }
        let objects: Vec<&Object> = file
            .objects
            .iter()
            .enumerate()
            .filter(|(i, _)| !pads.contains_key(i) && !through.contains(i))
            .map(|(_, o)| o)
            .collect();
        // A design file has the lines of a silkscreen, which are drawn once the parts are known.
        let areas = if design && want_image && matches!(role, Role::Legend(_)) {
            let read = legends.read(board.layers.len(), &objects);
            read.map(|()| Some(Vec::new()))
        } else {
            areas_of(&objects, want_image, board_area.as_ref())
        };
        let areas = match areas {
            Ok(Some(a)) => a,
            Ok(None) => {
                notes.add(
                    Severity::Dropped,
                    format!("{name} ({key}) was omitted: it is drawn as what is not there, and the set has no profile to take it from"),
                );
                continue;
            }
            Err(_) => {
                notes.add(
                    Severity::Dropped,
                    format!("{name} ({key}) was omitted: its dark and clear objects could not be combined"),
                );
                continue;
            }
        };
        for w in &file.warnings {
            notes.add(Severity::Warning, format!("{name}: {w}"));
        }
        for i in &file.infos {
            notes.add(Severity::Info, format!("{name}: {i}"));
        }
        match role {
            Role::Copper { number, .. } => {
                let Some(&layer) = copper_index.get(number) else {
                    continue;
                };
                let corners = Corners::new(&objects);
                for a in areas {
                    let net = corners
                        .as_ref()
                        .and_then(|c| c.net(&a, &mut region_checks_left));
                    if corners.is_some() && net.is_none() && region_checks_left == 0 {
                        unnamed_areas = unnamed_areas.saturating_add(1);
                    }
                    board.copper.push(CopperItem::Region {
                        layer,
                        contour: a.outer,
                        holes: a.holes,
                        net,
                    });
                }
                board.copper.extend(pads.into_values());
                // The flashes stay: a hole takes its net from the one it lies in.
                file.objects.retain(names_holes);
                file.objects.shrink_to_fit();
            }
            Role::Legend(side) => {
                let layer = board.layers.len();
                board.layers.push(Layer {
                    name: name.to_string(),
                    kind: LayerKind::Silkscreen,
                    side: Some(*side),
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                });
                for a in areas {
                    board.graphics.push(Graphic::Area {
                        layer,
                        contour: a.outer,
                        holes: a.holes,
                        owner: None,
                    });
                }
                file.objects = Vec::new();
            }
            Role::Mask(side) => {
                board.layers.push(Layer {
                    name: name.to_string(),
                    kind: LayerKind::SolderMask,
                    side: Some(*side),
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                });
                for a in areas {
                    board.mask_openings.push(MaskOpening {
                        side: *side,
                        contour: a.outer,
                        holes: a.holes,
                    });
                }
                file.objects = Vec::new();
            }
            Role::Profile | Role::Component { .. } | Role::Drill { .. } | Role::Unused(_) => {}
        }
    }

    if unnamed_areas > 0 {
        notes.add(
            Severity::Dropped,
            format!(
                "more than {MAX_REGION_NET_CHECKS} comparisons for the nets of copper areas (.N): \
                 the nets of {unnamed_areas} area(s) were omitted"
            ),
        );
    }
    component::pad_notes(&refused_pads, &pad_checks_over, &mut notes);
    // A through-hole pad keeps its part only when the part keeps all its pads, and, with
    // component layers, when one of them lists the part.
    let refused: BTreeSet<&str> = refused_pads.iter().map(String::as_str).collect();
    let listed_parts: BTreeSet<&str> = owners.values().flatten().map(String::as_str).collect();
    for item in &mut drilled_items {
        let CopperItem::PolygonPad {
            at, shapes, owner, ..
        } = item
        else {
            continue;
        };
        let Some(part) = owner.as_deref() else {
            continue;
        };
        if refused.contains(part) || (has_component_layers && !listed_parts.contains(part)) {
            *owner = None;
        } else if !has_component_layers && !shapes.is_empty() {
            let here = Bounds { min: *at, max: *at };
            made.entry(part.to_string())
                .and_modify(|(_, b)| *b = b.join(here))
                .or_insert((Side::Top, here));
        }
    }
    if !lands_over.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "more than {} checks of flashes against clear objects on copper layer file(s) \
                 {}: finding the lands of holes there was omitted, and they stay plain copper",
                component::MAX_PAD_CHECKS,
                names(&lands_over)
            ),
        );
    }
    if joined.over_limit {
        notes.add(
            Severity::Warning,
            format!(
                "more than {} checks for the lands of holes: finding through-hole pads and via \
                 rings for the remaining holes was omitted, and their lands stay plain copper",
                component::MAX_PAD_CHECKS
            ),
        );
    }
    if bare_pads > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{bare_pads} flash(es) under a solder mask opening, with no .P attribute and no \
                 hole, became pads of no part"
            ),
        );
    }
    if covered_pads > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{covered_pads} flash(es) without a solder mask opening became pads, because the \
                 test netlist has a pad exactly there"
            ),
        );
    }
    if !bare_over.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "more than {} checks for pads on copper layer file(s) {}: finding the pads of no \
                 part there was omitted, and their flashes stay plain copper",
                component::MAX_PAD_CHECKS,
                names(&bare_over)
            ),
        );
    }
    if !made.is_empty() {
        let parts = component::from_pads(&made);
        notes.add(
            Severity::Info,
            format!(
                "no component layer: {} part(s) were made from the .P attributes of the copper \
                 layers, each at the middle of its pads at rotation 0, with no footprint name or \
                 value",
                parts.len()
            ),
        );
        board.components.extend(parts);
    }

    for note in hole_notes.0 {
        notes.add(note.severity, note.message);
    }
    board.copper.append(&mut drilled_items);

    let net_index = net_index::NetIndex::new(
        by_role
            .values()
            .filter(|(role, _, _)| matches!(role, Role::Copper { .. }))
            .flat_map(|(_, _, file)| {
                file.objects
                    .iter()
                    .filter(|o| names_holes(o))
                    .flat_map(|o| o.areas.iter().map(move |a| (a, o.net.as_ref())))
            }),
    );
    let mut net_checks_left = MAX_OVERLAP_CHECKS;
    let mut copied_nets = 0usize;
    for item in &mut board.copper {
        let (at, net) = match item {
            CopperItem::Via { at, net, .. } => (at, net),
            CopperItem::PolygonPad {
                at,
                net,
                shapes,
                hole: Some(_),
                ..
            } if shapes.is_empty() => (at, net),
            _ => continue,
        };
        if net.is_some() {
            continue;
        }
        let hit = net_index.at(*at, &mut net_checks_left);
        if !hit.ambiguous {
            copied_nets = copied_nets.saturating_add(hit.net.map_or(0, str::len));
            if copied_nets > MAX_COPIED_NAMES {
                return Err(too_many_names());
            }
            *net = hit.net.map(str::to_string);
        }
        if net_checks_left == 0 {
            break;
        }
    }
    if net_checks_left == 0 {
        notes.add(Severity::Dropped, "drill net matching exceeded its comparison limit; remaining drill net names left unspecified".into());
    }

    let stated_nets = by_role
        .values()
        .any(|(role, _, file)| matches!(role, Role::Copper { .. }) && file.net_attributes);
    if count > 0 && (!stated_nets || netlist.is_some()) {
        match board_model::connectivity::islands(&board) {
            Ok(islands) => {
                let mut given = BTreeMap::new();
                let mut from = None;
                if let Some(fitted) = &netlist {
                    let copper = netlist::Copper {
                        board: &board,
                        islands: &islands,
                        index: &copper_index,
                        count,
                    };
                    let matched = copper.matched(&fitted.list);
                    if fitted.is_elsewhere(&matched) {
                        notes.add(
                            Severity::Warning,
                            format!(
                                "{} was omitted: most points of this test netlist lie on no \
                                 copper of the set, and it has no drilled point that could show \
                                 another origin",
                                fitted.name
                            ),
                        );
                    } else {
                        netlist::notes(fitted, &matched, &mut notes);
                        if !states_parts {
                            netlist_parts(&mut board, fitted, &matched, &mut notes);
                        }
                        if stated_nets {
                            netlist::fill_stated(
                                &mut board.copper,
                                &islands,
                                fitted,
                                &matched,
                                &mut notes,
                            );
                        }
                        given = matched.names;
                        from = Some(fitted.name);
                    }
                }
                if !stated_nets {
                    name_nets(&mut board.copper, &islands, &given, from, &mut notes)?;
                }
            }
            Err(e) => notes.add(
                Severity::Warning,
                format!("nets from copper that touches were omitted: {e}"),
            ),
        }
    }

    // After the nets, which say whose the pads are.
    let moved = netlist.as_ref().and_then(|n| match n.origin {
        netlist::Origin::Moved(by) => Some(by),
        netlist::Origin::Same | netlist::Origin::Other => None,
    });
    let layers = has_component_layers;
    placement::apply(&mut board, &placements, layers, moved, &mut notes);

    if board
        .copper
        .iter()
        .any(|item| matches!(item, CopperItem::Via { .. }))
    {
        notes.add(Severity::Info, "Via filling, capping, plugging, and covering are unavailable in the read Gerber layers and drills".into());
    }
    let read_names: Vec<String> = by_role
        .values()
        .map(|(_, n, _)| n.to_string())
        .chain(drills.iter().map(|(n, _)| n.to_string()))
        .chain(netlist.iter().map(|n| n.name.to_string()))
        .chain(placements.iter().map(|(n, _)| n.to_string()))
        .chain(extras.iter().map(|e| e.name.to_string()))
        .collect();
    let component_files: Vec<(&str, Side, &LayerFile)> = component_keys
        .iter()
        .filter_map(|(key, side)| {
            let (_, name, file) = by_role.get(key)?;
            Some((*name, *side, &**file))
        })
        .collect();
    design::add(
        &mut board,
        legends,
        &mut extras,
        board_area.as_ref(),
        &mut notes,
    );
    if design {
        design::add_components(&mut board, &component_files, &mut notes);
    }
    // These lists grew item by item, which leaves room for up to as many items again.
    board.copper.shrink_to_fit();
    board.graphics.shrink_to_fit();
    board.mask_openings.shrink_to_fit();
    notes.add(
        Severity::Info,
        format!("read the Gerber set: {}", names(&read_names)),
    );
    Ok(ReadOutcome {
        board,
        notes: notes.0,
        models: Vec::new(),
        fonts: Vec::new(),
    })
}

/// The one test netlist of the set whose holes are the set's. Copies of one file count once; of
/// several different ones none is used, since nothing says which holds.
fn fitting_netlist<'a>(
    netlists: &[(&'a str, &Netlist)],
    holes: &[(Point, f64)],
    notes: &mut Notes,
) -> Option<netlist::Fitted<'a>> {
    let mut fitting: Vec<netlist::Fitted<'a>> = Vec::new();
    let mut again: Vec<String> = Vec::new();
    let mut seen: Vec<&Netlist> = Vec::new();
    for &(name, list) in netlists {
        if seen.contains(&list) {
            again.push(name.to_string());
            continue;
        }
        seen.push(list);
        match netlist::Fitted::new(name, list, holes) {
            Some(fitted) => fitting.push(fitted),
            None => notes.add(
                Severity::Warning,
                format!(
                    "{name} was omitted: most of the drilled points of this test netlist are not \
                     holes of the set, also when its origin is moved, so it is not this board's \
                     or not of this state of it"
                ),
            ),
        }
    }
    if !again.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "omitted as copies of a test netlist that was read: {}",
                names(&again)
            ),
        );
    }
    if fitting.len() > 1 {
        let list: Vec<String> = fitting.iter().map(|f| f.name.to_string()).collect();
        notes.add(
            Severity::Warning,
            format!(
                "omitted: {} are different test netlists that fit the set, and nothing says which \
                 one holds; keep one of them",
                names(&list)
            ),
        );
        return None;
    }
    fitting.pop()
}

/// Gives pads to the parts a test netlist names, and makes those parts: each at the middle of its
/// pads, on the side of its surface pads.
fn netlist_parts(
    board: &mut Board,
    fitted: &netlist::Fitted<'_>,
    matched: &netlist::Matched,
    notes: &mut Notes,
) {
    let parts = netlist::parts(board, &fitted.list, matched);
    netlist::part_notes(fitted.name, &parts, notes);
    let mut made: BTreeMap<String, (Side, Bounds)> = BTreeMap::new();
    let mut sides: BTreeMap<String, Side> = BTreeMap::new();
    for (i, part, pin) in &parts.pads {
        let layers = &board.layers;
        let Some(CopperItem::PolygonPad {
            at,
            layer,
            hole,
            number,
            owner,
            ..
        }) = board.copper.get_mut(*i)
        else {
            continue;
        };
        *owner = Some(part.to_string());
        *number = Some(pin.to_string());
        let side = layers.get(*layer).and_then(|l| l.side);
        if let Some(side) = side.filter(|_| hole.is_none()) {
            sides.entry(part.to_string()).or_insert(side);
        }
        let here = Bounds { min: *at, max: *at };
        made.entry(part.to_string())
            .and_modify(|(_, b)| *b = b.join(here))
            .or_insert((Side::Top, here));
    }
    for (part, (side, _)) in &mut made {
        if let Some(known) = sides.get(part) {
            *side = *known;
        }
    }
    if made.is_empty() {
        return;
    }
    let parts = component::from_pads(&made);
    notes.add(
        Severity::Info,
        format!(
            "{} part(s) were made from the test netlist {}, each at the middle of its pads at \
             rotation 0, with no footprint name or value; one without a surface pad is put on top",
            parts.len(),
            fitted.name
        ),
    );
    board.components.extend(parts);
}

/// Names the nets of a set whose copper states none: each island of touching copper (plated
/// holes join the layers). `given` has the names that the test netlist `from` gives, by island;
/// `None` there is copper in no net. Every other island that has a pad, via, or hole is a net of
/// its own, `Net-1` and on. Copper that none of those touch, such as lettering, keeps no net.
fn name_nets(
    copper: &mut [CopperItem],
    islands: &[Vec<usize>],
    given: &BTreeMap<usize, Option<std::sync::Arc<str>>>,
    from: Option<&str>,
    notes: &mut Notes,
) -> Result<(), ReadError> {
    let taken: BTreeSet<&str> = given.values().filter_map(Option::as_deref).collect();
    let mut number = 0usize;
    let mut count = 0usize;
    let mut listed = 0usize;
    let mut in_none = 0usize;
    let mut copied = 0usize;
    for (k, island) in islands.iter().enumerate() {
        let name = match given.get(&k) {
            Some(Some(name)) => {
                listed = listed.saturating_add(1);
                name.to_string()
            }
            Some(None) => {
                in_none = in_none.saturating_add(1);
                continue;
            }
            None => {
                let terminal = island.iter().any(|&i| {
                    copper
                        .get(i)
                        .is_some_and(|c| !matches!(c, CopperItem::Region { .. }))
                });
                if !terminal {
                    continue;
                }
                count = count.saturating_add(1);
                // At most as many names are taken as there are islands, so this ends.
                loop {
                    number = number.saturating_add(1);
                    let name = format!("Net-{number}");
                    if !taken.contains(name.as_str()) || number == usize::MAX {
                        break name;
                    }
                }
            }
        };
        // A test netlist gives a long name once; each object of its island gets a copy.
        copied = copied.saturating_add(name.len().saturating_mul(island.len()));
        if copied > MAX_COPIED_NAMES {
            return Err(too_many_names());
        }
        for i in island {
            if let Some(net) = copper.get_mut(*i).map(netlist::net_of) {
                *net = Some(name.clone());
            }
        }
    }
    if let Some(from) = from {
        notes.add(
            Severity::Info,
            format!(
                "the net names are those of the test netlist {from} (IPC-D-356): {} name(s) on \
                 {listed} connected copper area(s); {in_none} more area(s) are in no net, as it \
                 says",
                taken.len()
            ),
        );
        if count > 0 {
            notes.add(
                Severity::Warning,
                format!(
                    "{count} net(s) with no test point in {from} got made-up names, Net-1 and on"
                ),
            );
        }
    } else if count > 0 {
        notes.add(
            Severity::Info,
            format!(
                "the copper layers have no .N net attributes: {count} net(s), named Net-1 and on, \
                 were made from copper that touches, joined through plated holes"
            ),
        );
    }
    Ok(())
}

/// The bytes of names that the board copies from a copper layer's objects, at most: the net of each
/// of an object's areas, and the part and pin of each pad.
fn name_bytes(file: &LayerFile) -> usize {
    let nets = file.objects.iter().fold(0usize, |n, o| {
        let net = o.net.as_ref().map_or(0, |net| net.len());
        n.saturating_add(net.saturating_mul(o.areas.len()))
    });
    file.pads.iter().fold(nets, |n, p| {
        let pin = p.pin.as_ref().and_then(|fields| fields.get(1));
        n.saturating_add(p.refdes.len())
            .saturating_add(pin.map_or(0, String::len))
    })
}

fn too_many_names() -> ReadError {
    ReadError::Invalid(format!(
        "the names of nets, parts, and pins take more than {MAX_COPIED_NAMES} bytes on the copper \
         objects that carry them"
    ))
}

/// Whether a hole in this object may take its net: a dark flash.
fn names_holes(object: &Object) -> bool {
    object.dark && object.path.is_none()
}

fn stem(name: &str) -> String {
    name.rsplit_once('.').map_or(name, |(s, _)| s).to_string()
}

/// The areas of a layer: its image (dark objects less the clear ones after them) when
/// `want_image`, else the board's area less the image. `Ok(None)` when that needs the board's
/// area and there is none.
pub(crate) fn areas_of<O: Borrow<Object>>(
    objects: &[O],
    want_image: bool,
    board_area: Option<&Area>,
) -> Result<Option<Vec<Area>>, shape::BooleanFailed> {
    let image = image(objects)?;
    if want_image {
        return Ok(Some(image));
    }
    let Some(board_area) = board_area else {
        return Ok(None);
    };
    let cuts: Vec<&Area> = image.iter().collect();
    shape::subtract(std::slice::from_ref(board_area), &cuts).map(Some)
}

fn bounds_of(object: &Object) -> Option<Bounds> {
    let areas = object.areas.iter();
    areas.filter_map(Area::bounds).reduce(Bounds::join)
}

/// Whether each object is a dark one that no later clear object can touch, so that what it draws
/// is there whole. Past the limit on checks, no object of a layer with clear ones is.
pub(crate) fn uncut<O: Borrow<Object>>(objects: &[O]) -> Vec<bool> {
    let objects: Vec<&Object> = objects.iter().map(Borrow::<Object>::borrow).collect();
    let clear: Vec<(usize, Bounds)> = objects
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.dark)
        .filter_map(|(i, o)| bounds_of(o).map(|b| (i, b)))
        .collect();
    let dark = objects.iter().filter(|o| o.dark).count();
    let check_all = dark.saturating_mul(clear.len()) <= MAX_OVERLAP_CHECKS;
    let touched = |i: usize, o: &Object| {
        !clear.is_empty()
            && (!check_all
                || bounds_of(o)
                    .is_some_and(|b| clear.iter().any(|(j, cb)| *j > i && cb.overlaps(&b))))
    };
    objects
        .iter()
        .enumerate()
        .map(|(i, o)| o.dark && !touched(i, o))
        .collect()
}

/// The image of a layer's objects. A dark object that no later clear object can touch is kept
/// with its exact arcs; the others, and the clear ones, go through the boolean operations.
pub(crate) fn image<O: Borrow<Object>>(objects: &[O]) -> Result<Vec<Area>, shape::BooleanFailed> {
    let objects: Vec<&Object> = objects.iter().map(Borrow::<Object>::borrow).collect();
    let no_clear = !objects.iter().any(|o| !o.dark && bounds_of(o).is_some());
    // Bound preprocessing separately from the writer's drawing budget. If union
    // would require too much tessellation, retain exact areas for the writer to
    // charge and report, rather than allocating an unbounded polygon union.
    let union_points = if no_clear && objects.len() > 1000 {
        objects
            .iter()
            .flat_map(|o| &o.areas)
            .fold(0usize, |n, area| {
                std::iter::once(&area.outer)
                    .chain(&area.holes)
                    .fold(n, |n, c| n.saturating_add(shape::flattened_points(c)))
            })
    } else {
        usize::MAX
    };
    if no_clear && objects.len() > 1000 && union_points <= 2_000_000 {
        // Dense plotted curves share round ends. Union before the writer charges its
        // drawing budget, rather than charging every overlapping stadium separately.
        // Parser object/segment limits still bound this operation.
        let draws: Vec<_> = objects
            .iter()
            .filter(|o| o.dark)
            .flat_map(|o| o.areas.iter().map(|a| (true, a)))
            .collect();
        return shape::render(&draws);
    }
    if no_clear {
        return Ok(objects
            .iter()
            .flat_map(|o| o.areas.iter().cloned())
            .collect());
    }
    let mut exact: Vec<Area> = Vec::new();
    let mut involved: Vec<(bool, &Area)> = Vec::new();
    for (o, whole) in objects.iter().zip(uncut(&objects)) {
        if whole {
            exact.extend(o.areas.iter().cloned());
        } else {
            involved.extend(o.areas.iter().map(|a| (o.dark, a)));
        }
    }
    exact.extend(shape::render(&involved)?);
    Ok(exact)
}

/// A grid cell of points, wide enough that two points [`JOIN`] apart lie in neighboring cells.
#[allow(clippy::cast_possible_truncation)]
fn join_cell(p: Point) -> (i64, i64) {
    let cell = |v: f64| (v / (2.0 * JOIN)).floor() as i64;
    (cell(p.x), cell(p.y))
}

/// The cell of `p` and those around it.
fn join_cells(p: Point) -> impl Iterator<Item = (i64, i64)> {
    let (x, y) = join_cell(p);
    (-1..=1).flat_map(move |dx| {
        (-1..=1).map(move |dy: i64| (x.saturating_add(dx), y.saturating_add(dy)))
    })
}

/// The paths a profile's lines and arcs make.
#[derive(Debug, Default)]
struct Joined {
    closed: Vec<Contour>,
    /// Chains that do not close. Several may make one path ([`Bridged::left_open`]).
    open: Vec<Chain>,
    /// Lines and arcs not joined, because the comparisons ran out.
    skipped: usize,
    checks: usize,
}

/// A path that does not close, and which of the segments are its first and last.
#[derive(Debug)]
struct Chain {
    segments: Vec<Segment>,
    first: usize,
    last: usize,
}

/// Joins `segments` end to end into closed paths, with at most about `limit` comparisons.
fn join_segments(segments: &[Segment], limit: usize) -> Joined {
    let ends: Vec<(Point, Point)> = segments.iter().map(shape::ends).collect();
    let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (id, (a, b)) in ends.iter().enumerate() {
        let (first, second) = (join_cell(*a), join_cell(*b));
        cells.entry(first).or_default().push(id);
        if second != first {
            cells.entry(second).or_default().push(id);
        }
    }
    // The segments not used yet, and where each one stands among them.
    let mut free: Vec<usize> = (0..segments.len()).collect();
    let mut place: Vec<Option<usize>> = free.iter().copied().map(Some).collect();
    let mut out = Joined::default();
    while let Some(first) = free.pop() {
        if let Some(p) = place.get_mut(first) {
            *p = None;
        }
        let Some((segment, start)) = segments.get(first).zip(ends.get(first).map(|e| e.0)) else {
            continue;
        };
        let mut chain = vec![segment.clone()];
        let mut last = first;
        let mut end = shape::ends(segment).1;
        loop {
            if shape::dist(end, start) <= JOIN && chain.len() > 1 {
                break;
            }
            // Of several that go on from here, the one that stands first.
            let mut next: Option<(usize, usize, bool)> = None;
            for cell in join_cells(end) {
                let Some(list) = cells.get_mut(&cell) else {
                    continue;
                };
                out.checks = out.checks.saturating_add(list.len());
                list.retain(|id| place.get(*id).copied().flatten().is_some());
                for &id in list.iter() {
                    let (Some((a, b)), Some(at)) = (ends.get(id), place.get(id).copied().flatten())
                    else {
                        continue;
                    };
                    let forward = shape::dist(*a, end) <= JOIN;
                    if (forward || shape::dist(*b, end) <= JOIN)
                        && next.is_none_or(|(best, _, _)| at < best)
                    {
                        next = Some((at, id, forward));
                    }
                }
            }
            if out.checks > limit {
                out.skipped = free.len().saturating_add(chain.len());
                return out;
            }
            let Some((at, id, forward)) = next else { break };
            free.swap_remove(at);
            if let Some(p) = place.get_mut(id) {
                *p = None;
            }
            if let Some(p) = free.get(at).and_then(|moved| place.get_mut(*moved)) {
                *p = Some(at);
            }
            let Some(segment) = segments.get(id) else {
                break;
            };
            let segment = if forward {
                segment.clone()
            } else {
                shape::reversed(segment)
            };
            end = shape::ends(&segment).1;
            chain.push(segment);
            last = id;
        }
        if shape::dist(end, start) <= JOIN {
            out.closed.push(Contour { segments: chain });
        } else {
            out.open.push(Chain {
                segments: chain,
                first,
                last,
            });
        }
    }
    out
}

/// A grid cell of path ends, so that two ends [`PEN_GAP`] apart lie in neighboring cells.
#[allow(clippy::cast_possible_truncation)]
fn gap_cell(p: Point) -> (i64, i64) {
    let cell = |v: f64| (v / PEN_GAP).floor() as i64;
    (cell(p.x), cell(p.y))
}

/// The other ends near an end of a path.
#[derive(Clone, Copy, Debug)]
enum Near {
    None,
    One(usize),
    Several,
}

/// The ends near end `id` at `p` that `is_near` takes, or `None` when the comparisons ran out.
fn near_end(
    cells: &BTreeMap<(i64, i64), Vec<usize>>,
    id: usize,
    p: Point,
    checks: &mut usize,
    limit: usize,
    is_near: impl Fn(usize) -> bool,
) -> Option<Near> {
    let (x, y) = gap_cell(p);
    let mut found = Near::None;
    for dx in -1..=1i64 {
        for dy in -1..=1i64 {
            let cell = (x.saturating_add(dx), y.saturating_add(dy));
            for &other in cells.get(&cell).into_iter().flatten() {
                *checks = checks.saturating_add(1);
                if *checks > limit {
                    return None;
                }
                if other != id && is_near(other) {
                    if matches!(found, Near::One(_)) {
                        return Some(Near::Several);
                    }
                    found = Near::One(other);
                }
            }
        }
    }
    Some(found)
}

/// What closing the gaps of open paths gave.
#[derive(Debug, Default)]
struct Bridged {
    closed: Vec<Contour>,
    /// The open paths that are now parts of closed ones.
    used: usize,
    /// How many paths are still open. Chains that go on from each other count as one.
    left_open: usize,
    gaps: usize,
    largest: f64,
    /// The comparisons ran out, so no gap was closed.
    gave_up: bool,
}

/// Closes paths across gaps that the pen covers, with at most about `limit` comparisons. Two
/// loose ends are joined when they are no farther apart than the narrower of their pens (at most
/// [`PEN_GAP`]), and each of them has no other loose end within that reach. An end is loose when no
/// other end lies on it: the first pass can leave one open path in several chains, and these go
/// together where exactly two ends meet. `pens` has the pen width of each segment that the chains
/// were made of; no gap is closed at an end without one.
fn bridge_gaps(chains: &[Chain], pens: &[Option<f64>], limit: usize) -> Bridged {
    let mut out = Bridged {
        left_open: chains.len(),
        ..Bridged::default()
    };
    // End 2n is where chain n starts, end 2n + 1 where it ends.
    let end = |segment: Option<&Segment>, id: usize, at_end: bool| {
        let (a, b) = shape::ends(segment?);
        let reach = pens.get(id).copied().flatten().map(|w| w.min(PEN_GAP));
        Some((if at_end { b } else { a }, reach))
    };
    let ends: Vec<Option<(Point, Option<f64>)>> = chains
        .iter()
        .flat_map(|c| {
            [
                end(c.segments.first(), c.first, false),
                end(c.segments.last(), c.last, true),
            ]
        })
        .collect();
    let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (id, e) in ends.iter().enumerate() {
        if let Some((p, _)) = e {
            cells.entry(gap_cell(*p)).or_default().push(id);
        }
    }
    let mut checks = 0usize;
    // The ends that lie on each end.
    let mut met: Vec<Near> = Vec::with_capacity(ends.len());
    for (id, e) in ends.iter().enumerate() {
        let near = e.map_or(Some(Near::None), |(p, _)| {
            near_end(&cells, id, p, &mut checks, limit, |other| {
                ends.get(other)
                    .copied()
                    .flatten()
                    .is_some_and(|(q, _)| shape::dist(p, q) <= JOIN)
            })
        });
        let Some(near) = near else {
            out.gave_up = true;
            return out;
        };
        met.push(near);
    }
    // The one end that each end goes on to, when there is exactly one.
    let mut only: Vec<Option<usize>> = Vec::with_capacity(ends.len());
    for (id, e) in ends.iter().enumerate() {
        let near = match (met.get(id), e) {
            (Some(Near::None), Some((p, Some(reach)))) => {
                near_end(&cells, id, *p, &mut checks, limit, |other| {
                    let loose = matches!(met.get(other), Some(Near::None));
                    loose
                        && ends.get(other).copied().flatten().is_some_and(|(q, r)| {
                            r.is_some_and(|r| shape::dist(*p, q) <= reach.min(r))
                        })
                })
            }
            (near, _) => near.copied(),
        };
        let Some(near) = near else {
            out.gave_up = true;
            return out;
        };
        only.push(match near {
            Near::One(other) => Some(other),
            _ => None,
        });
    }
    let partner = |id: usize| {
        let other = only.get(id).copied().flatten()?;
        (only.get(other).copied().flatten() == Some(id)).then_some(other)
    };
    let mut used = vec![false; chains.len()];
    // The chains that a closed path has now, and later those that are counted.
    let mut done = vec![false; chains.len()];
    for start in 0..chains.len() {
        if used.get(start) != Some(&false) {
            continue;
        }
        // The chains of a ring in order, each with whether it runs backwards in it.
        let mut ring = vec![(start, false)];
        let mut exit = 2 * start + 1;
        let round = loop {
            if let Some(u) = used.get_mut(exit / 2) {
                *u = true;
            }
            let Some(next) = partner(exit) else {
                break false;
            };
            if next == 2 * start {
                break true;
            }
            if used.get(next / 2) != Some(&false) {
                break false;
            }
            ring.push((next / 2, next % 2 == 1));
            exit = next ^ 1;
        };
        if round {
            let before = out.used;
            close_ring(chains, &ring, &mut out);
            if out.used > before {
                for (chain, _) in ring {
                    if let Some(d) = done.get_mut(chain) {
                        *d = true;
                    }
                }
            }
        }
    }
    // The end of the one chain that goes on where this end is.
    let next = |id: usize| match met.get(id) {
        Some(Near::One(other)) => Some(*other),
        _ => None,
    };
    out.left_open = 0;
    for start in 0..chains.len() {
        if done.get(start) != Some(&false) {
            continue;
        }
        out.left_open = out.left_open.saturating_add(1);
        for mut exit in [2 * start, 2 * start + 1] {
            if let Some(d) = done.get_mut(start) {
                *d = true;
            }
            while let Some(other) = next(exit).filter(|o| next(*o) == Some(exit)) {
                match done.get_mut(other / 2) {
                    Some(d) if !*d => *d = true,
                    _ => break,
                }
                exit = other ^ 1;
            }
        }
    }
    out
}

/// Where line `a` ends and line `b` starts when they run past their common corner: the point in
/// which they cross.
fn corner(a: (Point, Point), b: (Point, Point)) -> Option<Point> {
    let (u, v) = (
        (a.1.x - a.0.x, a.1.y - a.0.y),
        (b.1.x - b.0.x, b.1.y - b.0.y),
    );
    let cross = u.0 * v.1 - u.1 * v.0;
    // Nearly parallel lines have no usable corner.
    if cross.abs() <= 1e-3 * u.0.hypot(u.1) * v.0.hypot(v.1) {
        return None;
    }
    let w = (b.0.x - a.0.x, b.0.y - a.0.y);
    let (s, t) = (
        (w.0 * v.1 - w.1 * v.0) / cross,
        (w.0 * u.1 - w.1 * u.0) / cross,
    );
    ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)).then_some(Point {
        x: a.0.x + s * u.0,
        y: a.0.y + s * u.1,
    })
}

/// Whether `p` lies on the line between `from` and `to`, away from both of its ends.
fn lies_on(p: Point, from: Point, to: Point) -> bool {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    let (px, py) = (p.x - from.x, p.y - from.y);
    let along = (px * dx + py * dy) / length;
    let beside = (px * dy - py * dx) / length;
    // A line without length gives values that are not numbers, and so no match.
    along > JOIN && along < length - JOIN && beside.abs() <= JOIN
}

/// Makes `before` end where `after` starts, by cutting back a line that runs past the other's end.
/// A straight piece back along such a line would make the outline touch itself. Returns `false`,
/// and changes nothing, when neither runs past the other.
fn cut_back(before: &mut Segment, after: &mut Segment) -> bool {
    let (end, start) = (shape::ends(before).1, shape::ends(after).0);
    if let (Segment::Line { from: a, to: b }, Segment::Line { from: c, to: d }) =
        (&*before, &*after)
    {
        if let Some(p) = corner((*a, *b), (*c, *d)) {
            // Only near the gap: lines that cross elsewhere are another shape.
            if shape::dist(p, end) <= PEN_GAP && shape::dist(p, start) <= PEN_GAP {
                (*before, *after) = (
                    Segment::Line { from: *a, to: p },
                    Segment::Line { from: p, to: *d },
                );
                return true;
            }
        }
    }
    if let Segment::Line { from, to } = before {
        if lies_on(start, *from, *to) {
            *to = start;
            return true;
        }
    }
    if let Segment::Line { from, to } = after {
        if lies_on(end, *from, *to) {
            *from = end;
            return true;
        }
    }
    false
}

/// Adds to `out` the contour of a ring of chains. Across each gap goes a straight line, or a line
/// that runs past the other end is cut back to it. A ring that encloses nothing is left open.
fn close_ring(chains: &[Chain], ring: &[(usize, bool)], out: &mut Bridged) {
    let mut segments: Vec<Segment> = Vec::new();
    let (mut gaps, mut largest) = (0usize, 0.0f64);
    let mut bridge = |before: &mut Segment, after: &mut Segment| {
        let (from, to) = (shape::ends(before).1, shape::ends(after).0);
        let gap = shape::dist(from, to);
        if gap <= JOIN {
            return None;
        }
        gaps = gaps.saturating_add(1);
        largest = largest.max(gap);
        (!cut_back(before, after)).then_some(Segment::Line { from, to })
    };
    for &(n, backwards) in ring {
        let Some(chain) = chains.get(n) else {
            return;
        };
        let mut part: Vec<Segment> = if backwards {
            chain.segments.iter().rev().map(shape::reversed).collect()
        } else {
            chain.segments.clone()
        };
        if let (Some(before), Some(after)) = (segments.last_mut(), part.first_mut()) {
            let piece = bridge(before, after);
            segments.extend(piece);
        }
        segments.extend(part);
    }
    // The last gap, back to the start.
    let piece = match segments.as_mut_slice() {
        [first, .., last] => bridge(last, first),
        // One arc that nearly closes has no other line to be cut back to.
        [only] => bridge(&mut only.clone(), only),
        [] => None,
    };
    segments.extend(piece);
    let contour = Contour { segments };
    if shape::contour_area(&contour).abs() <= 1e-12 {
        return;
    }
    out.closed.push(contour);
    out.used = out.used.saturating_add(ring.len());
    out.gaps = out.gaps.saturating_add(gaps);
    out.largest = out.largest.max(largest);
}

/// Whether a file read as the profile has a closed path.
pub(crate) fn gives_outline(bytes: &[u8]) -> bool {
    layer::read_profile_in_set(bytes, &mut layer::SetBudget::default())
        .is_ok_and(|file| profile(&file, "", &mut Notes::default()).is_some())
}

/// The box around everything a copper layer draws.
fn copper_box(file: &LayerFile) -> Option<Bounds> {
    file.objects
        .iter()
        .flat_map(|o| &o.areas)
        .filter_map(shape::Area::bounds)
        .reduce(Bounds::join)
}

/// Whether a file is drawn with lines and arcs alone, and the largest path they close runs around
/// this copper closely enough to be the edge of its board, not the frame of a drawing sheet.
/// The number of closed paths inside the edge when the drawing runs around the copper, `None`
/// when it does not.
fn runs_around(file: &LayerFile, copper: &Bounds) -> Option<usize> {
    /// How far copper may reach over the edge, such as contacts and half holes, in mm.
    const OVER: f64 = 1.0;
    /// The most times larger than the copper's box that the edge's may be.
    const LARGER: f64 = 4.0;
    let lines = |o: &Object| matches!(o.path, Some(Path::Stroke(_)));
    if file.objects.is_empty() || !file.objects.iter().all(lines) {
        return None;
    }
    let size = |b: &Bounds| (b.max.x - b.min.x) * (b.max.y - b.min.y);
    let outline = profile(file, "", &mut Notes::default())?;
    let edge = shape::contour_extent(&outline.outer)?;
    (edge.contains(copper, OVER) && size(&edge) <= LARGER * size(copper).max(1.0))
        .then_some(outline.cutouts.len())
}

/// The board outline from the profile: the closed paths its draws and regions trace, the
/// largest the outer edge, those inside it cutouts.
fn profile(file: &LayerFile, name: &str, notes: &mut Notes) -> Option<Outline> {
    let mut closed: Vec<Contour> = Vec::new();
    let mut open: Vec<Segment> = Vec::new();
    // The pen width of each of the open segments.
    let mut pens: Vec<Option<f64>> = Vec::new();
    let mut cancelled = 0usize;
    for o in &file.objects {
        match &o.path {
            // Its lobes run both ways and add up to no area, so it is the edge of nothing.
            Some(Path::Region(Some(c))) if shape::contour_area(c).abs() <= 1e-12 => {
                cancelled = cancelled.saturating_add(1);
            }
            Some(Path::Region(Some(c))) => closed.push(c.clone()),
            // A file that was not read as a profile has only what its regions fill.
            Some(Path::Region(None)) => closed.extend(o.areas.iter().map(|a| a.outer.clone())),
            Some(Path::Stroke(s)) => {
                let (a, b) = shape::ends(s);
                if matches!(s, Segment::Arc { .. }) && shape::dist(a, b) <= shape::SAME {
                    closed.push(Contour {
                        segments: vec![s.clone()],
                    });
                } else {
                    open.push(s.clone());
                    pens.push(o.pen);
                }
            }
            None => {}
        }
    }
    let joined = join_segments(&open, MAX_PROFILE_CHECKS);
    closed.extend(joined.closed);
    let bridged = bridge_gaps(&joined.open, &pens, MAX_PROFILE_CHECKS);
    closed.extend(bridged.closed);
    let left_open = bridged.left_open;
    if bridged.gaps > 0 {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: closed {} gap(s) of the profile that the width of the pen covers, the \
                 largest {:.3} mm, each with a straight line or by cutting back a line that \
                 runs past the corner",
                bridged.gaps, bridged.largest
            ),
        );
    }
    if bridged.gave_up {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: more than {MAX_PROFILE_CHECKS} comparisons to find gaps of the profile; \
                 the gaps were left open"
            ),
        );
    }
    if joined.skipped > 0 {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: more than {MAX_PROFILE_CHECKS} comparisons to join the profile's lines \
                 and arcs; the {} left were omitted",
                joined.skipped
            ),
        );
    }
    if cancelled > 0 {
        notes.add(
            Severity::Dropped,
            format!(
                "{name}: {cancelled} region(s) of the profile that cross themselves into equal \
                 parts were omitted: they are no edge of a board"
            ),
        );
    }
    if left_open > 0 {
        notes.add(
            Severity::Warning,
            format!("{name}: {left_open} path(s) of the profile do not close; they were omitted"),
        );
    }
    // The same contour drawn twice (as a region and as draws) counts once. Two shapes of one size
    // in one box are both kept.
    let mut contours: Vec<(Contour, f64, Bounds)> = Vec::new();
    let mut corners: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    let (mut checks, mut work, mut assumed) = (0usize, 0usize, 0usize);
    for c in closed {
        let area = shape::contour_area(&c).abs();
        let Some(b) = shape::contour_extent(&c) else {
            continue;
        };
        if area <= 1e-12 {
            continue;
        }
        let points = shape::flattened_points(&c);
        // Two courses this close to one another differ by no more area than this.
        let slack = (2.0 * SAME_PATH * (b.max.x - b.min.x + b.max.y - b.min.y))
            .min(0.05 * area)
            .max(1e-3 * area.max(1e-9));
        let twin = join_cells(b.min)
            .filter_map(|cell| corners.get(&cell))
            .flatten()
            .filter_map(|&i| contours.get(i))
            .any(|(other, a, ob)| {
                checks = checks.saturating_add(1);
                if checks > MAX_PROFILE_CHECKS
                    || (a - area).abs() > slack
                    || shape::dist(ob.min, b.min) > JOIN
                    || shape::dist(ob.max, b.max) > JOIN
                {
                    return false;
                }
                let cost = points.saturating_mul(shape::flattened_points(other));
                work = work.saturating_add(cost.saturating_mul(2));
                if work > MAX_COURSE_CHECKS {
                    assumed = assumed.saturating_add(1);
                    return true;
                }
                shape::same_course(other, &c, SAME_PATH)
            });
        if !twin {
            corners
                .entry(join_cell(b.min))
                .or_default()
                .push(contours.len());
            contours.push((c, area, b));
        }
    }
    if checks > MAX_PROFILE_CHECKS {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: more than {MAX_PROFILE_CHECKS} comparisons to find paths of the profile \
                 drawn twice; the check of the others was omitted, so such a path may count twice"
            ),
        );
    }
    if assumed > 0 {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: {assumed} path(s) of the size and in the box of another one were omitted \
                 as the same path drawn twice, without comparing the two (more than \
                 {MAX_COURSE_CHECKS} comparisons)"
            ),
        );
    }
    let biggest = contours
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
        .map(|(i, _)| i)?;
    let (outer, _, ob) = contours.swap_remove(biggest);
    let mut cutouts = Vec::new();
    let (mut outside, mut again) = (0usize, 0usize);
    let edge_points = shape::flattened_points(&outer);
    for (c, _, b) in contours {
        // A path along the whole edge is the edge once more: as a cutout it would leave no board.
        if shape::dist(ob.min, b.min) <= 2.0 * SAME_PATH
            && shape::dist(ob.max, b.max) <= 2.0 * SAME_PATH
        {
            let cost = edge_points.saturating_mul(shape::flattened_points(&c));
            work = work.saturating_add(cost.saturating_mul(2));
            if work > MAX_COURSE_CHECKS || shape::same_course(&outer, &c, SAME_PATH) {
                again = again.saturating_add(1);
                continue;
            }
        }
        if ob.contains(&b, JOIN) {
            cutouts.push(c);
        } else {
            outside += 1;
        }
    }
    if again > 0 {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: {again} closed path(s) along the whole edge of the board were omitted as \
                 the edge drawn again"
            ),
        );
    }
    if outside > 0 {
        notes.add(
            Severity::Dropped,
            format!("{name}: {outside} closed path(s) outside the board's edge were omitted"),
        );
    }
    Some(Outline { outer, cutouts })
}

/// Places the copper layers in the board's thickness: from the job file's material stack-up
/// when it lists every copper layer with its thickness, else spread evenly.
fn stack(board: &mut Board, count: u32, job: Option<&Job>, notes: &mut Notes) {
    let stackup = job.map(|j| j.stackup.as_slice()).unwrap_or_default();
    let coppers: Vec<f64> = stackup
        .iter()
        .filter(|m| m.kind.eq_ignore_ascii_case("copper"))
        .filter_map(|m| m.thickness)
        .collect();
    // Every copper entry has a thickness, and there is one for each layer.
    let listed = stackup
        .iter()
        .filter(|m| m.kind.eq_ignore_ascii_case("copper"))
        .count();
    let complete = count >= 1
        && coppers.len() == count as usize
        && listed == coppers.len()
        && stackup
            .iter()
            .filter(|m| m.kind.eq_ignore_ascii_case("dielectric"))
            .all(|m| m.thickness.is_some());
    let copper_layers: Vec<usize> = (0..board.layers.len())
        .filter(|&i| {
            board
                .layers
                .get(i)
                .is_some_and(|l| matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
                && i < count as usize
        })
        .collect();
    if complete {
        // Built upward from the bottom copper's upper face, as the KiCad reader does.
        let first_copper = stackup
            .iter()
            .position(|m| m.kind.eq_ignore_ascii_case("copper"))
            .unwrap_or(0);
        let last_copper = stackup
            .iter()
            .rposition(|m| m.kind.eq_ignore_ascii_case("copper"))
            .unwrap_or(0);
        let mut mask = [0.0; 2];
        let mut total = 0.0;
        let mut body = 0.0;
        let mut seen_copper = count as usize;
        let mut z_of: Vec<(f64, f64)> = vec![(0.0, 0.0); count as usize];
        for (i, m) in stackup.iter().enumerate().rev() {
            let t = m.thickness.unwrap_or(0.0);
            total += t;
            let kind = m.kind.to_ascii_lowercase();
            if kind == "copper" {
                seen_copper = seen_copper.saturating_sub(1);
                if let Some(slot) = z_of.get_mut(seen_copper) {
                    *slot = (body, t);
                }
                if i != first_copper && i != last_copper {
                    body += t;
                }
            } else if kind == "dielectric" {
                body += t;
            } else if kind == "soldermask" {
                if i < first_copper {
                    mask[0] = t;
                } else if i > last_copper {
                    mask[1] = t;
                }
            }
        }
        let top = coppers.first().copied().unwrap_or(0.0);
        let bottom = coppers.last().copied().unwrap_or(0.0);
        for (k, &index) in copper_layers.iter().enumerate() {
            let (z, t) = if k == 0 {
                (body, top)
            } else if k + 1 == count as usize {
                (-bottom, bottom)
            } else {
                z_of.get(k).copied().unwrap_or((0.0, 0.0))
            };
            if let Some(l) = board.layers.get_mut(index) {
                l.position = Some(StackPosition {
                    depth: body - z - t,
                    thickness: t,
                });
            }
        }
        if let Some(given) = job.and_then(|j| j.thickness) {
            if (given - total).abs() > 0.001 {
                notes.add(
                    Severity::Warning,
                    format!("the job file's stack-up adds up to {total:.3} mm but its BoardThickness is {given:.3} mm; the stack-up was used"),
                );
            }
        }
        board.thickness = Some(total);
        board.stack = Some(Stack {
            body_top: body,
            copper: [top, bottom],
            mask,
            part_plane: [body + top, -bottom],
            assumed: false,
        });
        return;
    }
    let thickness = job.and_then(|j| j.thickness);
    board.thickness = thickness;
    let t = thickness.unwrap_or(DEFAULT_THICKNESS);
    let last = copper_layers.len().saturating_sub(1);
    for (k, &index) in copper_layers.iter().enumerate() {
        let depth = if last == 0 {
            0.0
        } else {
            // `k` and `last` are small.
            (t - DEFAULT_COPPER) * k as f64 / last as f64
        };
        if let Some(l) = board.layers.get_mut(index) {
            l.position = Some(StackPosition {
                depth,
                thickness: DEFAULT_COPPER,
            });
        }
    }
    notes.add(
        Severity::Info,
        format!(
            "{}; copper layers are placed evenly through the board, {DEFAULT_COPPER} mm thick",
            match (job.is_some(), thickness) {
                (_, Some(t)) =>
                    format!("the board is {t} mm thick (job file), with no complete stack-up"),
                (true, None) =>
                    format!("the job file gives no thickness: {DEFAULT_THICKNESS} mm assumed"),
                (false, None) =>
                    format!("no job file: the board is taken as {DEFAULT_THICKNESS} mm thick"),
            }
        ),
    );
}

fn appearance(job: Option<&Job>, notes: &mut Notes) -> Appearance {
    let mut a = Appearance::default();
    let Some(job) = job else {
        return a;
    };
    let first_copper = job
        .stackup
        .iter()
        .position(|m| m.kind.eq_ignore_ascii_case("copper"));
    let (mut unnamed, mut worded) = (0usize, 0usize);
    for (i, m) in job.stackup.iter().enumerate() {
        let top = first_copper.is_none_or(|c| i < c);
        let Some((r, g, b)) = m.color.as_deref().and_then(job::color) else {
            if m.color.is_some() {
                unnamed = unnamed.saturating_add(1);
            }
            if m.color.is_some() && unnamed <= MAX_NAMED {
                notes.add(
                    Severity::Info,
                    format!(
                        "the job file's color {} is not one the Job Format names; omitted",
                        m.color.as_deref().unwrap_or("")
                    ),
                );
            }
            continue;
        };
        let c = Some(Color {
            r,
            g,
            b,
            opacity: None,
        });
        let text = m.color.as_deref().unwrap_or("");
        if text.contains(',') {
            worded = worded.saturating_add(1);
        }
        if text.contains(',') && worded <= MAX_NAMED {
            notes.add(
                Severity::Info,
                format!("the words after the comma in the job file's color {text} are omitted"),
            );
        }
        // A name is what the file states; the Job Format gives it no value.
        let name = job::color_name(text).map(str::to_string);
        let only = name.is_some();
        let words = &mut a.color_words;
        let (slot, word, color) = match (m.kind.to_ascii_lowercase().as_str(), top) {
            ("soldermask", true) => (0, &mut words.top_solder_mask, &mut a.top_solder_mask),
            ("soldermask", false) => (1, &mut words.bottom_solder_mask, &mut a.bottom_solder_mask),
            ("legend", true) => (2, &mut words.top_silkscreen, &mut a.top_silkscreen),
            ("legend", false) => (3, &mut words.bottom_silkscreen, &mut a.bottom_silkscreen),
            _ => continue,
        };
        *word = name;
        *color = c;
        if let Some(flag) = words.names_only.get_mut(slot) {
            *flag = only;
        }
    }
    let more = unnamed
        .saturating_sub(MAX_NAMED)
        .saturating_add(worded.saturating_sub(MAX_NAMED));
    if more > 0 {
        notes.add(
            Severity::Info,
            format!("{more} more color(s) of the job file, or words in them, are omitted"),
        );
    }
    if let Some(f) = &job.finish {
        // The Job Format's own names; "None" is bare copper.
        let process = match f.as_str() {
            "None" => "Bare copper",
            "HT_OSP" => "OSP",
            other => other,
        };
        let finish = Some(SurfaceFinish {
            process: process.into(),
            material: f.clone(),
            color: None,
            thickness: None,
        });
        a.finish_names = [Some(f.clone()), Some(f.clone())];
        a.top_finish = finish.clone();
        a.bottom_finish = finish;
    }
    a
}

#[allow(clippy::too_many_arguments)]
fn holes(
    board: &mut Board,
    drills: &[(&str, &DrillFile)],
    x2_drills: &[(&str, bool, &LayerFile)],
    job: Option<&Job>,
    copper_index: &BTreeMap<u32, usize>,
    count: u32,
    drills_layer: usize,
    notes: &mut Notes,
) {
    let mut from_comment = Vec::new();
    let mut squares = SquareFlashes::new(drills, x2_drills);
    for (name, file) in drills {
        for w in &file.warnings {
            notes.add(Severity::Warning, format!("{name}: {w}"));
        }
        for i in &file.infos {
            notes.add(Severity::Info, format!("{name}: {i}"));
        }
        let job_function = job.and_then(|j| {
            j.files
                .iter()
                .find(|f| f.path.eq_ignore_ascii_case(name))
                .map(|f| f.function.clone())
        });
        let file_with_job;
        let file = if file.function.is_none() && job_function.is_some() {
            file_with_job = DrillFile {
                function: job_function,
                ..(*file).clone()
            };
            &file_with_job
        } else {
            *file
        };
        let from_name = (file.plating().is_none() && !file.mixed())
            .then(|| drill_name_plating(name))
            .flatten();
        if let Some(plated) = from_name {
            notes.add(
                Severity::Warning,
                format!(
                    "{name}: the drill file does not say whether its holes are plated; its name says {}",
                    if plated { "plated (-PTH)" } else { "unplated (-NPTH)" }
                ),
            );
        }
        let plating = file
            .plating()
            .or(from_name.map(|p| (p, PlatingSource::FileName)));
        if plating.is_none() && !file.mixed() {
            notes.add(
                Severity::Warning,
                format!("{name}: the drill file does not say whether its holes are plated, so they are read as unplated; map with --layer \"{name}=plated-holes\" if they are plated"),
            );
        };
        if plating.is_some_and(|(_, source)| source == PlatingSource::TypeComment) {
            from_comment.push(name.to_string());
        }
        let span = file.span().and_then(|(a, b)| {
            let (a, b) = (a.min(b), a.max(b));
            if a == 1 && b == count {
                return None;
            }
            match (copper_index.get(&a), copper_index.get(&b)) {
                (Some(&x), Some(&y)) => Some((x, y)),
                _ => {
                    notes.add(
                        Severity::Warning,
                        format!("{name}: its layers L{a} to L{b} are not all in the set; its holes were read as through the board"),
                    );
                    None
                }
            }
        });
        let mut unsaid = false;
        for h in &file.holes {
            let Some(plated) = (if file.mixed() {
                h.plated
            } else {
                Some(plating.is_some_and(|p| p.0))
            }) else {
                unsaid = true;
                continue;
            };
            let slot = h.to.filter(|to| shape::dist(h.at, *to) > shape::SAME);
            let (at, hole) = match slot {
                Some(to) => {
                    let at = Point {
                        x: (h.at.x + to.x) / 2.0,
                        y: (h.at.y + to.y) / 2.0,
                    };
                    let length = shape::dist(h.at, to) + h.diameter;
                    (
                        at,
                        Hole::slot(h.diameter, length, shape::angle_deg(h.at, to)).0,
                    )
                }
                None => (
                    h.at,
                    squares.hole(h.at, h.diameter, plated, file.resolution),
                ),
            };
            // A round plated drill is a via when its tool says so, or when it stops short of
            // a face (it needs the via's span); every other drill is a hole-only pad. The
            // two have different plated bores, as in a KiCad board's vias and pads.
            if plated && hole.is_round() && (h.via || span.is_some()) {
                // A drill is an open hole: its copper ring and any mask opening are drawn by the
                // layer files. Keep automatic openings off: a tented blind via must not
                // acquire an opening that the mask image never drew.
                board.copper.push(CopperItem::Via {
                    protection: Default::default(),
                    net: None,
                    at,
                    diameter: h.diameter,
                    drill: h.diameter,
                    tented: [Some(true); 2],
                    mask_expansion: [Some(0.0); 2],
                    layers: span,
                });
            } else {
                board.copper.push(CopperItem::PolygonPad {
                    number: None,
                    net: None,
                    inner: Vec::new(),
                    layer: drills_layer,
                    at,
                    shapes: Vec::new(),
                    bottom: None,
                    hole: Some(hole),
                    plated,
                    owner: None,
                    tented: [Some(true); 2],
                    mask_expansion: [None; 2],
                });
            }
        }
        if unsaid {
            notes.add(
                Severity::Warning,
                format!("{name}: a hole was omitted: its tool does not say whether it is plated"),
            );
        }
    }
    if !from_comment.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "plating taken from the ;TYPE= comment Altium writes: {}",
                names(&from_comment)
            ),
        );
    }
    squares.notes(!drills.is_empty() && x2_drills.is_empty(), notes);
}

/// The rectangle flashes of a set's X2 drill files, found by position. A drill file's round
/// hole is square where an X2 drill file of the same plating flashes a square at its center,
/// as wide as the round tool, within the coarser of the two files' coordinate steps.
struct SquareFlashes<'a> {
    flashes: Vec<(&'a str, bool, RectangleFlash, f64)>,
    matched: Vec<bool>,
    /// Flash indices by grid cell of `cell` mm.
    grid: BTreeMap<(i64, i64), Vec<usize>>,
    cell: f64,
    checks: usize,
}

impl<'a> SquareFlashes<'a> {
    fn new(drills: &[(&str, &DrillFile)], x2_drills: &[(&'a str, bool, &'a LayerFile)]) -> Self {
        let flashes: Vec<_> = x2_drills
            .iter()
            .flat_map(|(name, plated, file)| {
                let step = file.resolution.unwrap_or(UNSTATED_STEP);
                file.rectangles
                    .iter()
                    .map(move |f| (*name, *plated, *f, step))
            })
            .collect();
        let cell = flashes
            .iter()
            .map(|f| f.3)
            .chain(
                drills
                    .iter()
                    .map(|(_, d)| d.resolution.unwrap_or(UNSTATED_STEP)),
            )
            .fold(UNSTATED_STEP, f64::max)
            * 2.0;
        let mut grid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for (i, f) in flashes.iter().enumerate() {
            grid.entry(Self::key(f.2.at, cell)).or_default().push(i);
        }
        SquareFlashes {
            matched: vec![false; flashes.len()],
            flashes,
            grid,
            cell,
            checks: 0,
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn key(at: Point, cell: f64) -> (i64, i64) {
        ((at.x / cell).floor() as i64, (at.y / cell).floor() as i64)
    }

    /// The hole a drill file's round hole is: square where a flash says so, else round.
    fn hole(&mut self, at: Point, diameter: f64, plated: bool, step: Option<f64>) -> Hole {
        let round = Hole::Round { diameter };
        if self.flashes.is_empty() {
            return round;
        }
        let step = step.unwrap_or(UNSTATED_STEP);
        let (cx, cy) = Self::key(at, self.cell);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(list) = self.grid.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &i in list {
                    self.checks += 1;
                    if self.checks > MAX_SQUARE_CHECKS {
                        return round;
                    }
                    let Some(&(_, flash_plated, f, flash_step)) = self.flashes.get(i) else {
                        continue;
                    };
                    let within = step.max(flash_step) + 1e-9;
                    if flash_plated == plated
                        && shape::dist(f.at, at) <= within
                        && (f.x - diameter).abs() <= within
                        && (f.y - diameter).abs() <= within
                    {
                        if let Some(m) = self.matched.get_mut(i) {
                            *m = true;
                        }
                        return Hole::Square {
                            side: diameter,
                            rotation_deg: f.rotation_deg.rem_euclid(90.0),
                        };
                    }
                }
            }
        }
        round
    }

    /// Notes for the flashes that made no hole square, and for a set without X2 drill files.
    fn notes(&self, no_x2_drill_file: bool, notes: &mut Notes) {
        if no_x2_drill_file {
            notes.add(
                Severity::Info,
                "the set has no drill file in Gerber form: the holes are as the drill files give \
                 them, so a square hole is read as a round one"
                    .into(),
            );
        }
        if self.checks > MAX_SQUARE_CHECKS {
            notes.add(
                Severity::Warning,
                format!(
                    "more than {MAX_SQUARE_CHECKS} comparisons of square flashes with holes: \
                     the remaining holes were read as round"
                ),
            );
            return;
        }
        let unmatched = || {
            let all = self.flashes.iter().zip(&self.matched);
            all.filter(|(_, matched)| !**matched)
                .map(|(flash, _)| flash)
        };
        let more = unmatched().skip(MAX_NAMED).count();
        if more > 0 {
            notes.add(
                Severity::Info,
                format!(
                    "{more} more rectangle(s) of the drill files in Gerber form match no round hole \
                     of the same size either; holes there stay round"
                ),
            );
        }
        for (name, plated, f, _) in unmatched().take(MAX_NAMED) {
            let kind = if *plated { "plated" } else { "non-plated" };
            notes.add(
                Severity::Info,
                format!(
                    "{name}: the {:.4} x {:.4} mm rectangle at ({:.4}, {:.4}) mm matches no {kind} \
                     round hole of the drill files there of the same size; a hole there stays round",
                    f.x, f.y, f.at.x, f.at.y
                ),
            );
        }
    }
}

/// Filename conventions observed only in our CC0 KiCad 10.0.8 export.
pub(crate) fn filename_function(name: &str) -> Option<Vec<String>> {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    // Observed X2 names in our CC0 Altium all-features export. A drill image's span is the
    // board's, which a name cannot give; the reader takes only its plating.
    let altium = [
        ("_legend_top", "Legend,Top"),
        ("_legend_bot", "Legend,Bot"),
        ("_soldermask_top", "Soldermask,Top"),
        ("_soldermask_bot", "Soldermask,Bot"),
        ("_paste_top", "Paste,Top"),
        ("_paste_bot", "Paste,Bot"),
        ("_profile", "Profile,NP"),
        ("_pth_drill", "Plated,PTH,Drill"),
        ("_npth_drill", "NonPlated,NPTH,Drill"),
    ];
    let fields = if let Some((_, function)) = altium
        .iter()
        .find(|(suffix, _)| ext == "gbr" && stem.ends_with(suffix))
    {
        (*function).to_string()
    } else if stem.ends_with("-f_cu") || ext == "gtl" {
        "Copper,L1,Top".into()
    } else if stem.ends_with("-b_cu") || ext == "gbl" {
        "Copper,Lbottom,Bot".into()
    } else if let Some(n) = stem
        .rsplit_once("-in")
        .and_then(|(_, t)| t.strip_suffix("_cu"))
        .or_else(|| ext.strip_prefix('g'))
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| *n > 0 && *n < 64)
    {
        format!("Copper,L{},Inr", n.saturating_add(1))
    } else {
        let rules = [
            ("-f_mask", "gts", "Soldermask,Top"),
            ("-b_mask", "gbs", "Soldermask,Bot"),
            ("-f_silkscreen", "gto", "Legend,Top"),
            ("-b_silkscreen", "gbo", "Legend,Bot"),
            ("-f_paste", "gtp", "Paste,Top"),
            ("-b_paste", "gbp", "Paste,Bot"),
            ("-edge_cuts", "gm1", "Profile"),
        ];
        rules
            .iter()
            .find(|(suffix, extension, _)| stem.ends_with(suffix) || ext == *extension)?
            .2
            .to_string()
    };
    Some(fields.split(',').map(str::to_string).collect())
}

/// Whether a file is named as the keep-out layer (`.gko`, any case). The name is no statement that
/// it is the outline: see where it is used.
pub(crate) fn is_keep_out_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("gko"))
}

#[cfg(test)]
mod crosscheck_tests {
    use super::*;

    #[test]
    fn region_net_keeps_edge_corners_and_excludes_holes_and_distant_corners() {
        // Original hand-written CC0 geometry: a 10 mm square centered at (0, 0),
        // with a 2 mm square hole centered at (0, 0).
        let area = Area {
            outer: shape::rectangle(shape::pt(0.0, 0.0), 10.0, 10.0),
            holes: vec![shape::rectangle(shape::pt(0.0, 0.0), 2.0, 2.0)],
        };
        // As the reader stores a region: the same contour as its path and its area.
        let region = |corner: Point, net: &str| {
            let contour = Contour {
                segments: vec![Segment::Line {
                    from: corner,
                    to: shape::pt(corner.x + 1.0, corner.y),
                }],
            };
            Object {
                dark: true,
                areas: vec![Area::solid(contour.clone())],
                path: Some(Path::Region(Some(contour))),
                net: Some(net.into()),
                pen: None,
                part: None,
            }
        };
        let region_net = |area: &Area, objects: &[Object]| {
            let mut left = MAX_REGION_NET_CHECKS;
            Corners::new(objects).and_then(|c| c.net(area, &mut left))
        };
        let excluded = [
            region(shape::pt(0.0, 0.0), "HOLE"),
            region(shape::pt(100.0, 0.0), "DISTANT"),
            region(shape::pt(5.0 + 2e-6, 0.0), "OUTSIDE"),
        ];
        assert_eq!(region_net(&area, &excluded), None);
        for corner in [
            shape::pt(5.0, 0.0),
            shape::pt(5.0 + 0.5e-6, 0.0),
            shape::pt(1.0, 0.0),
        ] {
            let mut objects = excluded.to_vec();
            objects.push(region(corner, "GND"));
            assert_eq!(region_net(&area, &objects).as_deref(), Some("GND"));
            objects.push(region(shape::pt(3.0, 0.0), "OTHER"));
            assert_eq!(region_net(&area, &objects), None);
        }
    }

    // Original hand-written CC0 geometry: separate 1 mm lines, 2 mm apart.
    #[test]
    fn joining_the_profile_compares_only_ends_that_meet() {
        let line = |x: f64, y: f64, to: Point| Segment::Line {
            from: shape::pt(x, y),
            to,
        };
        let apart: Vec<Segment> = (0..5000)
            .map(|i| {
                let (x, y) = (f64::from(i % 100) * 2.0, f64::from(i / 100) * 2.0);
                line(x, y, shape::pt(x + 1.0, y))
            })
            .collect();
        let joined = join_segments(&apart, MAX_PROFILE_CHECKS);
        assert_eq!((joined.open.len(), joined.skipped), (5000, 0));
        assert!(joined.checks <= 4 * apart.len(), "{}", joined.checks);
        // A square whose sides run in any direction and order closes.
        let c = [(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)].map(|(x, y)| shape::pt(x, y));
        let square = [
            line(0.0, 0.0, c[1]),
            line(5.0, 5.0, c[1]),
            line(0.0, 5.0, c[0]),
            line(0.0, 5.0, c[2]),
        ];
        let joined = join_segments(&square, MAX_PROFILE_CHECKS);
        assert_eq!((joined.closed.len(), joined.open.len()), (1, 0));
        assert_eq!(shape::contour_area(&joined.closed[0]).abs(), 25.0);
        // Many lines from one point stop at the limit, and the rest is counted.
        let star: Vec<Segment> = (0..1000)
            .map(|i| line(1.0, f64::from(i), shape::pt(0.0, 0.0)))
            .collect();
        let joined = join_segments(&star, 2000);
        assert!(joined.skipped > 0 && joined.checks < 4000);
        let starts = joined.open.len() + joined.skipped;
        assert!(starts <= star.len() && starts > 900, "{joined:?}");
    }

    #[test]
    fn oversized_union_keeps_exact_areas_for_the_writer_budget() {
        let objects = vec![
            Object {
                dark: true,
                path: None,
                net: None,
                pen: None,
                part: None,
                areas: vec![Area::solid(shape::circle(Point::default(), 1_000_000.0))],
            };
            1001
        ];
        let kept = image(&objects).expect("exact fallback");
        assert_eq!(kept.len(), objects.len());
        assert_eq!(kept[0], objects[0].areas[0]);
    }

    #[test]
    fn dense_overlapping_strokes_are_charged_after_union() {
        // Original hand-written CC0 geometry: 1001 overlapping 0.1 mm-wide
        // strokes along x=0..10.01, y=0. The union has only two round caps.
        let objects: Vec<_> = (0..1001)
            .map(|i| Object {
                dark: true,
                path: None,
                net: None,
                pen: None,
                part: None,
                areas: vec![Area::solid(shape::stadium(
                    Point {
                        x: f64::from(i) * 0.01,
                        y: 0.0,
                    },
                    Point {
                        x: f64::from(i + 1) * 0.01,
                        y: 0.0,
                    },
                    0.05,
                ))],
            })
            .collect();
        let before: usize = objects
            .iter()
            .flat_map(|o| &o.areas)
            .map(|a| shape::flatten(&a.outer).len())
            .sum();
        let united = image(&objects).expect("union");
        let after: usize = united.iter().map(|a| shape::flatten(&a.outer).len()).sum();
        assert_eq!(united.len(), 1);
        assert!(after < before / 2, "{before} -> {after}");
    }
}

#[cfg(test)]
mod appearance_tests {
    use super::*;

    #[test]
    fn a_named_color_is_a_word_and_a_numbered_color_is_not() {
        let job = job::read(
            br#"{"Header":{},"GeneralSpecs":{"Finish":"ENIG"},
                "MaterialStackup":[{"Type":"SolderMask","Color":"Green"},{"Type":"Copper"},
                    {"Type":"SolderMask","Color":"R10G20B30"}]}"#,
        );
        let mut notes = Notes::default();
        let look = appearance(job.as_ref().ok(), &mut notes);
        let words = &look.color_words;
        assert_eq!(words.top_solder_mask.as_deref(), Some("Green"));
        assert_eq!(words.bottom_solder_mask, None);
        assert_eq!(words.names_only, [true, false, false, false]);
        let bottom = look.bottom_solder_mask.map(|c| (c.r, c.g, c.b));
        assert_eq!(bottom, Some((10, 20, 30)));
        assert!(!look.default_colors);
        assert_eq!(look.finish_names[0].as_deref(), Some("ENIG"));
    }
}

#[cfg(test)]
mod name_limit_tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    /// A test netlist gives a long net name once, and every object of its island would copy it.
    #[test]
    fn a_long_net_name_on_a_large_island_is_refused() {
        let name: std::sync::Arc<str> = "N".repeat(1 << 20).into();
        let given = BTreeMap::from([(0, Some(name))]);
        let islands = [vec![0; MAX_COPIED_NAMES / (1 << 20) + 1]];
        let mut notes = Notes::default();
        let refused = name_nets(&mut [], &islands, &given, None, &mut notes);
        assert!(refused.unwrap_err().to_string().contains("names of nets"));
    }
}
