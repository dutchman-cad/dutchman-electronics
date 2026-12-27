//! The bare-board test netlist beside a Gerber set (an IPC-D-356 file): a list of test points,
//! each with its net, its part and pin, its place, and the side it can be probed from.
//!
//! What the columns hold comes from files KiCad 10.0.9 wrote for our own CC0 boards, compared in
//! pairs that differ in one thing (docs/gerber/ipc-d-356.md lists each fact with its pair). The
//! standard itself was not used. A line that is not laid out so is counted, never guessed at.
//!
//! The file names copper; it never joins or splits it. Which copper is one net comes from the
//! copper itself, and each such area takes the name of the points that lie on it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use board_model::{Board, CopperItem, Point, Severity};

use crate::assemble::Notes;
use crate::drill::DrillFile;
use crate::net_index::NetIndex;
use crate::shape::{self, Area};

/// The most test points one file may give; the rest are counted.
const MAX_POINTS: usize = 1_000_000;
/// The most line numbers one note gives.
const MAX_LINES_LISTED: usize = 8;
/// The most names one note lists.
const MAX_LISTED: usize = 20;
/// Millimeters for one step of a coordinate or a size under `P  UNITS CUST 0`: 0.0001 inch. (Our
/// hole at x 14 mm is `X+005512`.)
const STEP: f64 = 0.00254;
/// How far (mm) a point may lie from the middle of its pad, via, or hole: both of its
/// coordinates are rounded to [`STEP`], so by up to 0.0018 mm.
const SLACK: f64 = 0.003;
/// How far (mm) apart a point and its hole may be while the file's origin is looked for: the
/// corner it is measured from is rounded too.
const ORIGIN_SLACK: f64 = 2.0 * SLACK;
/// The fewest holes that can show where the file's origin lies.
const MIN_ORIGIN_HOLES: usize = 3;
/// The cell of the grids that find a place again, in mm. Wider than every slack above.
const CELL: f64 = 0.02;
/// The most area checks that finding the copper of all points gets.
const MAX_CHECKS: usize = 50_000_000;
/// The width of the part column: a longer designator is cut.
const PART_WIDTH: usize = 6;
/// The width of the pin column: a longer pin name is cut.
const PIN_WIDTH: usize = 4;
/// The longest net name the net columns hold. KiCad writes one that fits there in capitals.
const SHORT_NAME: usize = 14;
/// The longest net name a `NNAME` line holds: KiCad cuts a longer one at its start.
const LONGEST_NAME: usize = 58;

/// Line numbers, counted, with the first few kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lines {
    pub count: usize,
    first: Vec<usize>,
}

impl Lines {
    pub(crate) fn add(&mut self, line: usize) {
        self.count = self.count.saturating_add(1);
        if self.first.len() < MAX_LINES_LISTED {
            self.first.push(line);
        }
    }

    /// `line 4`, `lines 4 and 7`, or `lines 4, 7, and 12 more`.
    pub(crate) fn text(&self) -> String {
        let mut shown: Vec<String> = self.first.iter().map(ToString::to_string).collect();
        let more = self.count.saturating_sub(shown.len());
        if more > 0 {
            shown.push(format!("{more} more"));
        }
        format!(
            "{} {}",
            if self.count == 1 { "line" } else { "lines" },
            board_model::english_list(&shown, board_model::Conjunction::And)
        )
    }
}

/// One test point.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TestPoint {
    pub line: usize,
    /// `None` for `N/C`: the pad is in no net.
    pub net: Option<Arc<str>>,
    /// The part, cut to [`PART_WIDTH`]; `None` for a via.
    pub part: Option<Arc<str>>,
    /// The pin, cut to [`PIN_WIDTH`]; `None` when the line gives none.
    pub pin: Option<Arc<str>>,
    pub at: Point,
    /// The hole's width in mm, when the point has one.
    pub hole: Option<f64>,
    pub plated: bool,
    /// The copper layer it is probed on, counted from the top; 0 for both faces.
    pub access: u32,
}

/// A netlist file, read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Netlist {
    pub points: Vec<TestPoint>,
    /// Lines of a known kind that are not laid out as we know them.
    bad: Lines,
    /// Lines of a kind we do not know.
    unknown: Lines,
    /// Lines after the end record.
    after_end: Lines,
    /// Points past [`MAX_POINTS`].
    over: Lines,
    /// The file has its end record (`999`).
    ended: bool,
}

/// What a line of the header says, when it is one this reader uses.
fn units(line: &str) -> Option<&str> {
    line.strip_prefix("P  UNITS").map(str::trim)
}

/// Whether a file is a test netlist, by its first bytes: it opens with a parameter line, and one
/// of its first lines gives the version of the format or the units.
pub(crate) fn looks_like_netlist(head: &[u8]) -> bool {
    let head = head.get(..65536).unwrap_or(head);
    let text = String::from_utf8_lossy(head);
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(64)
        .peekable();
    lines.peek().is_some_and(|l| l.starts_with("P  "))
        && lines.any(|l| {
            units(l).is_some_and(|u| u.starts_with("CUST"))
                || l.strip_prefix("P  VER")
                    .is_some_and(|v| v.trim().starts_with("IPC-D-356"))
        })
}

/// A coordinate: a sign and six digits, in steps of [`STEP`].
fn coordinate(field: &str) -> Option<f64> {
    let digits = field.strip_prefix(['+', '-'])?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    field.parse::<i32>().ok().map(|n| f64::from(n) * STEP)
}

/// Digits only.
fn number(field: &str) -> Option<u32> {
    let digits = !field.is_empty() && field.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| field.parse().ok()).flatten()
}

/// One point as its line gives it: its columns, with the net as written (perhaps a stand-in).
struct Raw<'a> {
    net: &'a str,
    part: &'a str,
    pin: Option<&'a str>,
    at: Point,
    hole: Option<f64>,
    plated: bool,
    access: u32,
}

/// Reads the columns of a point's line, counted from 0: the net in 3 to 16, the part in 20 to
/// 25, `-` in 26 and the pin in 27 to 30, `D`, the hole, and `P` or `U` in 32 to 37, `A` and the
/// side in 38 to 40, `X` and `Y` from 41 and 49.
fn point(line: &str) -> Option<Raw<'_>> {
    // The columns are bytes: KiCad writes `?` for every other character.
    if !line.is_ascii() {
        return None;
    }
    let net = line.get(3..17)?.trim();
    let part = line.get(20..26)?.trim();
    let pin = match line.get(26..27)? {
        "-" => Some(line.get(27..31)?.trim()),
        " " => None,
        _ => return None,
    };
    let (hole, plated) = match line.get(32..38)? {
        "      " => (None, false),
        field => {
            let width = number(field.strip_prefix('D')?.get(..4)?)?;
            let plated = match field.get(5..6)? {
                "P" => true,
                "U" => false,
                _ => return None,
            };
            (Some(f64::from(width) * STEP), plated)
        }
    };
    let access = number(line.get(38..41)?.strip_prefix('A')?)?;
    let x = coordinate(line.get(41..49)?.strip_prefix('X')?)?;
    let y = coordinate(line.get(49..57)?.strip_prefix('Y')?)?;
    (!net.is_empty()).then_some(Raw {
        net,
        part,
        pin,
        at: Point { x, y },
        hole,
        plated,
        access,
    })
}

/// One shared copy of each text.
#[derive(Default)]
struct Texts(HashSet<Arc<str>>);

impl Texts {
    fn get(&mut self, text: &str) -> Arc<str> {
        if let Some(known) = self.0.get(text) {
            return known.clone();
        }
        let new: Arc<str> = text.into();
        self.0.insert(new.clone());
        new
    }
}

/// Reads a netlist file. A file whose units we have no proof for is refused.
pub(crate) fn read(bytes: &[u8]) -> Result<Netlist, String> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut list = Netlist::default();
    let mut unit: Option<&str> = None;
    let mut texts = Texts::default();
    // A net name longer than its column stands in a `P  NNAME` line of its own, and the points
    // name it by a stand-in (`M0000`).
    let mut names: HashMap<&str, Arc<str>> = HashMap::new();
    for (at, line) in text.lines().enumerate() {
        let number = at.saturating_add(1);
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        if list.ended {
            list.after_end.add(number);
            continue;
        }
        if let Some(stated) = units(line) {
            if unit.is_some_and(|u| u != stated) {
                return Err("it states two different units (P  UNITS)".into());
            }
            unit = Some(stated);
            continue;
        }
        if let Some(rest) = line.strip_prefix("P  NNAME") {
            match rest.split_once(' ').map(|(k, v)| (k, v.trim())) {
                Some((key, name))
                    if !key.is_empty()
                        && !name.is_empty()
                        && names.len() < MAX_POINTS
                        && !names.contains_key(key) =>
                {
                    names.insert(key, texts.get(name));
                }
                _ => list.bad.add(number),
            }
            continue;
        }
        // The other parameters (the job, the version, the image) say nothing about a net.
        if line.starts_with("P  ") {
            continue;
        }
        match line.get(..3) {
            Some("999") => list.ended = true,
            // A plated hole, a surface pad, an unplated hole, the hole of a blind or buried via,
            // and the ring of such a via.
            Some("317" | "327" | "367" | "307" | "027") => {
                let Some(raw) = point(line) else {
                    list.bad.add(number);
                    continue;
                };
                if list.points.len() >= MAX_POINTS {
                    list.over.add(number);
                    continue;
                }
                let net = (raw.net != "N/C").then(|| texts.get(raw.net));
                let via = raw.part == "VIA" && raw.pin.is_none();
                let mut some = |t: &str| (!t.is_empty()).then(|| texts.get(t));
                let part = if via { None } else { some(raw.part) };
                let pin = raw.pin.and_then(some);
                list.points.push(TestPoint {
                    line: number,
                    net,
                    part,
                    pin,
                    at: raw.at,
                    hole: raw.hole,
                    plated: raw.plated,
                    access: raw.access,
                });
            }
            _ => list.unknown.add(number),
        }
    }
    match unit {
        Some("CUST 0") => {}
        None => return Err("it states no units (P  UNITS)".into()),
        Some(other) => {
            let shown: String = other.chars().take(20).collect();
            return Err(format!(
                "it states the units \"{shown}\", and only \"CUST 0\" (0.0001 inch) is read"
            ));
        }
    }
    for p in &mut list.points {
        if let Some(name) = p.net.as_deref().and_then(|n| names.get(n)) {
            p.net = Some(name.clone());
        }
    }
    Ok(list)
}

/// A grid cell of [`CELL`] mm. `as` saturates.
fn cell(p: Point) -> (i64, i64) {
    ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64)
}

/// The cell of `p` and those around it.
fn cells(p: Point) -> impl Iterator<Item = (i64, i64)> {
    let (x, y) = cell(p);
    (-1..=1).flat_map(move |dx| {
        (-1..=1).map(move |dy: i64| (x.saturating_add(dx), y.saturating_add(dy)))
    })
}

/// Places by where they are, to find the ones near a point.
#[derive(Default)]
struct Places(HashMap<(i64, i64), Vec<(Point, usize)>>);

impl Places {
    fn add(&mut self, at: Point, id: usize) {
        self.0.entry(cell(at)).or_default().push((at, id));
    }

    /// The places within `slack` of `p`, at most the first 64 of each cell: a set may put any
    /// number of things on one spot.
    fn near(&self, p: Point, slack: f64) -> impl Iterator<Item = usize> + '_ {
        let grid = &self.0;
        cells(p)
            .filter_map(move |c| grid.get(&c))
            .flat_map(|list| list.iter().take(64))
            .filter(move |(at, _)| shape::dist(*at, p) <= slack)
            .map(|(_, id)| *id)
    }
}

/// The middle and width of every hole of a set's drill files.
pub(crate) fn drilled(files: &[(&str, &DrillFile)]) -> Vec<(Point, f64)> {
    files
        .iter()
        .flat_map(|(_, f)| &f.holes)
        .map(|h| {
            let to = h.to.unwrap_or(h.at);
            let middle = shape::pt((h.at.x + to.x) / 2.0, (h.at.y + to.y) / 2.0);
            (middle, h.diameter)
        })
        .collect()
}

/// How a netlist's places lie to the set's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Origin {
    /// The same places.
    Same,
    /// The set's place is the file's plus this. KiCad measures the netlist from the board's
    /// drill and place origin, whatever its Gerber files are measured from.
    Moved(Point),
    /// Most holes of the file are not in the set, also from no other origin.
    Other,
}

/// Where the netlist's origin lies: at the set's, or where all its holes and all the set's are
/// the same ones. No copper decides it, and nothing is turned or mirrored.
pub(crate) fn origin(list: &Netlist, holes: &[(Point, f64)]) -> Origin {
    let points: Vec<(Point, f64)> = list
        .points
        .iter()
        .filter_map(|p| Some((p.at, p.hole?)))
        .collect();
    if points.is_empty() {
        return Origin::Same;
    }
    let mut places = Places::default();
    for (i, (at, _)) in holes.iter().enumerate() {
        places.add(*at, i);
    }
    let here = points
        .iter()
        .filter(|(p, _)| places.near(*p, SLACK).next().is_some())
        .count();
    if here.saturating_mul(2) >= points.len() {
        return Origin::Same;
    }
    if holes.len() < MIN_ORIGIN_HOLES {
        return Origin::Other;
    }
    let corner = |list: &[(Point, f64)]| {
        list.iter()
            .fold(shape::pt(f64::INFINITY, f64::INFINITY), |c, (p, _)| {
                shape::pt(c.x.min(p.x), c.y.min(p.y))
            })
    };
    let (theirs, mine) = (corner(&points), corner(holes));
    let shift = shape::pt(mine.x - theirs.x, mine.y - theirs.y);
    if !shape::finite(shift) {
        return Origin::Other;
    }
    // Every point must find a hole of its width, and every hole must be found: only then is
    // there one way to lay the two on each other.
    let mut found: HashSet<usize> = HashSet::new();
    let (mut dx, mut dy) = (0.0, 0.0);
    for (p, width) in &points {
        let there = shape::pt(p.x + shift.x, p.y + shift.y);
        let mut hit = false;
        for i in places.near(there, ORIGIN_SLACK) {
            let Some((at, w)) = holes.get(i) else {
                continue;
            };
            if (w - width).abs() > SLACK {
                continue;
            }
            if !hit {
                dx += at.x - p.x;
                dy += at.y - p.y;
            }
            hit = true;
            found.insert(i);
        }
        if !hit {
            return Origin::Other;
        }
    }
    if found.len() != holes.len() {
        return Origin::Other;
    }
    // The mean over all of them takes the rounding of the corner out.
    let n = points.len() as f64;
    Origin::Moved(shape::pt(dx / n, dy / n))
}

/// A netlist that belongs to the set, its points at the set's places.
pub(crate) struct Fitted<'a> {
    pub name: &'a str,
    pub list: Netlist,
    pub origin: Origin,
    /// The points without a hole that name a part.
    pads: Places,
}

impl<'a> Fitted<'a> {
    /// `None` when the file's holes are not the set's.
    pub(crate) fn new(name: &'a str, list: &Netlist, holes: &[(Point, f64)]) -> Option<Self> {
        let origin = origin(list, holes);
        let mut list = list.clone();
        match origin {
            Origin::Same => {}
            Origin::Moved(by) => {
                for p in &mut list.points {
                    p.at = shape::pt(p.at.x + by.x, p.at.y + by.y);
                }
            }
            Origin::Other => return None,
        }
        let mut pads = Places::default();
        for (i, p) in list.points.iter().enumerate() {
            if p.part.is_some() && p.hole.is_none() {
                pads.add(p.at, i);
            }
        }
        Some(Fitted {
            name,
            list,
            origin,
            pads,
        })
    }

    /// Whether nothing shows that the file is measured from the set's origin: no point of it has
    /// a hole, and most lie on no copper. The names of the few that do would be chance.
    pub(crate) fn is_elsewhere(&self, matched: &Matched) -> bool {
        self.list.points.iter().all(|p| p.hole.is_none()) && matched.mostly_bare()
    }

    /// Whether the file has a surface pad of a part exactly here, probed on copper layer
    /// `number`.
    pub(crate) fn surface_pad(&self, at: Point, number: u32) -> bool {
        self.pads
            .near(at, SLACK)
            .filter_map(|i| self.list.points.get(i))
            .any(|p| p.access == number)
    }
}

/// Where the names of a set's nets may come from, and what the file met.
#[derive(Default)]
pub(crate) struct Matched {
    /// The board's copper item whose middle a point is, by the point's place in the list.
    pub items: Vec<Option<usize>>,
    /// The island that each point lies on, by the point's place in the list.
    pub areas: Vec<Option<usize>>,
    /// The name of each island (by its place in the list of islands) that a point lies on:
    /// `None` when the file says that it is in no net.
    pub names: BTreeMap<usize, Option<Arc<str>>>,
    /// Points on no copper of the set.
    bare: Lines,
    /// Pads and vias that no point lies on.
    pub without_point: usize,
    /// Islands with points of several nets, or of a net and of none, each with its names and
    /// their lines.
    several: Vec<String>,
    several_more: usize,
    /// The area checks ran out before all points were placed.
    pub over_limit: bool,
}

impl Matched {
    /// Whether most of the file's points lie on no copper.
    pub(crate) fn mostly_bare(&self) -> bool {
        self.bare.count.saturating_mul(2) > self.items.len()
    }
}

/// What finding the points' copper needs to know of the board.
pub(crate) struct Copper<'b> {
    pub board: &'b Board,
    /// The items of each connected area of copper.
    pub islands: &'b [Vec<usize>],
    /// Each copper layer number's index into the board's layers.
    pub index: &'b BTreeMap<u32, usize>,
    pub count: u32,
}

impl Copper<'_> {
    /// Whether item `i` has copper or a hole at its middle on one of `numbers`; `drilled` says
    /// whether the point has a hole.
    fn fits(&self, i: usize, numbers: &[u32], drilled: bool) -> bool {
        let on = |index: usize| {
            numbers
                .iter()
                .any(|n| self.index.get(n).is_some_and(|k| *k == index))
        };
        match self.board.copper.get(i) {
            Some(CopperItem::Via { layers, .. }) => layers.is_none_or(|(a, b)| {
                numbers.iter().any(|n| {
                    self.index
                        .get(n)
                        .is_some_and(|k| (a.min(b)..=a.max(b)).contains(k))
                })
            }),
            Some(CopperItem::PolygonPad { hole: Some(_), .. }) => drilled,
            Some(CopperItem::PolygonPad { layer, .. }) => !drilled && on(*layer),
            _ => false,
        }
    }

    /// Finds the copper of every point: the pad, via, or hole whose middle it is, else the
    /// copper that it lies on.
    pub(crate) fn matched(&self, list: &Netlist) -> Matched {
        let mut island_of: HashMap<usize, usize> = HashMap::new();
        for (k, island) in self.islands.iter().enumerate() {
            island_of.extend(island.iter().map(|i| (*i, k)));
        }
        let mut middles = Places::default();
        let mut terminals: HashSet<usize> = HashSet::new();
        for (i, item) in self.board.copper.iter().enumerate() {
            if let CopperItem::Via { at, .. } | CopperItem::PolygonPad { at, .. } = item {
                middles.add(*at, i);
                if island_of.contains_key(&i) {
                    terminals.insert(i);
                }
            }
        }
        let areas = self.areas(&island_of);
        let mut checks_left = MAX_CHECKS;
        let mut out = Matched::default();
        let mut names: BTreeMap<usize, BTreeMap<Option<Arc<str>>, Lines>> = BTreeMap::new();
        for p in &list.points {
            let faces = [1, self.count];
            let own = [p.access];
            let numbers: &[u32] = if p.access == 0 { &faces } else { &own };
            let item = middles
                .near(p.at, SLACK)
                .find(|i| self.fits(*i, numbers, p.hole.is_some()));
            out.items.push(item);
            if let Some(i) = item {
                terminals.remove(&i);
            }
            let island = match item {
                Some(i) => island_of.get(&i).copied(),
                None => numbers.iter().find_map(|n| {
                    let label = areas.get(n)?.at(p.at, &mut checks_left).net?;
                    label.parse::<usize>().ok()
                }),
            };
            out.areas.push(island);
            match island {
                Some(k) => names
                    .entry(k)
                    .or_default()
                    .entry(p.net.clone())
                    .or_default()
                    .add(p.line),
                // An unplated hole has no copper, and its point says so.
                None if item.is_some() && p.net.is_none() => {}
                // Not looked for to the end: the note on the limit says so.
                None if checks_left == 0 => {}
                None => out.bare.add(p.line),
            }
        }
        out.over_limit = checks_left == 0;
        out.without_point = terminals.len();
        for (k, found) in names {
            if found.len() > 1 {
                if out.several.len() < MAX_LISTED {
                    let list: Vec<String> = found
                        .iter()
                        .take(MAX_LISTED)
                        .map(|(n, l)| {
                            format!("{} ({})", n.as_deref().unwrap_or("no net"), l.text())
                        })
                        .collect();
                    out.several.push(list.join(", "));
                } else {
                    out.several_more = out.several_more.saturating_add(1);
                }
            }
            // Of several names the one with the most points, and of those the first by name.
            let mut best: Option<(&Arc<str>, usize)> = None;
            for (name, lines) in &found {
                if let Some(name) = name {
                    if best.is_none_or(|(_, n)| lines.count > n) {
                        best = Some((name, lines.count));
                    }
                }
            }
            out.names.insert(k, best.map(|(n, _)| n.clone()));
        }
        out
    }

    /// The copper of each layer by its number, each area labeled with its island.
    fn areas(&self, island_of: &HashMap<usize, usize>) -> BTreeMap<u32, NetIndex> {
        let number_of: HashMap<usize, u32> = self.index.iter().map(|(n, i)| (*i, *n)).collect();
        let mut by_layer: BTreeMap<u32, Vec<(Area, Arc<str>)>> = BTreeMap::new();
        for (i, item) in self.board.copper.iter().enumerate() {
            let Some(label) = island_of.get(&i).map(|k| Arc::<str>::from(k.to_string())) else {
                continue;
            };
            match item {
                CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    ..
                } => {
                    if let Some(n) = number_of.get(layer) {
                        by_layer.entry(*n).or_default().push((
                            Area {
                                outer: contour.clone(),
                                holes: holes.clone(),
                            },
                            label,
                        ));
                    }
                }
                CopperItem::PolygonPad {
                    layer,
                    shapes,
                    hole: None,
                    ..
                } => {
                    if let Some(n) = number_of.get(layer) {
                        let list = by_layer.entry(*n).or_default();
                        for s in shapes {
                            list.push((Area::solid(s.clone()), Arc::clone(&label)));
                        }
                    }
                }
                _ => {}
            }
        }
        by_layer
            .into_iter()
            .map(|(n, list)| {
                let index = NetIndex::with_holes(list.iter().map(|(a, l)| (a, Some(l))));
                (n, index)
            })
            .collect()
    }
}

/// Whether the net a Gerber file states can be the one a netlist names: KiCad writes `?` for a
/// character that is a space or not ASCII, writes a name of up to 14 characters in capitals, and
/// cuts a very long one at its start.
fn same_name(stated: &str, listed: &str) -> bool {
    let stated: Vec<char> = stated.chars().collect();
    let listed: Vec<char> = listed.chars().collect();
    let cut = stated.len().saturating_sub(listed.len());
    if (cut > 0 && listed.len() < LONGEST_NAME) || stated.len() < listed.len() {
        return false;
    }
    stated
        .iter()
        .skip(cut)
        .zip(&listed)
        .all(|(s, l)| *l == '?' || s.eq_ignore_ascii_case(l))
}

/// Fills the nets of a set whose Gerber files state some: an area without any stated name takes
/// the netlist's, and every other name of the netlist is only compared.
pub(crate) fn fill_stated(
    copper: &mut [CopperItem],
    islands: &[Vec<usize>],
    fitted: &Fitted<'_>,
    matched: &Matched,
    notes: &mut Notes,
) {
    let mut stated: HashMap<usize, BTreeSet<String>> = HashMap::new();
    let mut filled = 0usize;
    for (k, island) in islands.iter().enumerate() {
        let names: BTreeSet<String> = island
            .iter()
            .filter_map(|i| copper.get(*i)?.net().map(str::to_string))
            .collect();
        if !names.is_empty() {
            stated.insert(k, names);
        } else if let Some(Some(name)) = matched.names.get(&k) {
            filled = filled.saturating_add(1);
            for i in island {
                if let Some(net) = copper.get_mut(*i).map(net_of) {
                    *net = Some(name.to_string());
                }
            }
        }
    }
    let mut differ = Lines::default();
    for (p, area) in fitted.list.points.iter().zip(&matched.areas) {
        let Some(names) = area.and_then(|k| stated.get(&k)) else {
            continue;
        };
        let same = p
            .net
            .as_deref()
            .is_some_and(|n| names.iter().any(|s| same_name(s, n)));
        if !same {
            differ.add(p.line);
        }
    }
    let name = fitted.name;
    notes.add(
        Severity::Info,
        format!(
            "the net names are those of the Gerber files (.N attributes); the test netlist {name} \
             gave the names of {filled} more connected copper area(s)"
        ),
    );
    if differ.count > 0 {
        notes.add(
            Severity::Warning,
            format!(
                "{name}: {} test point(s) name another net than the Gerber files state there; \
                 their names were omitted ({})",
                differ.count,
                differ.text()
            ),
        );
    }
}

/// The net of any copper item.
pub(crate) fn net_of(item: &mut CopperItem) -> &mut Option<String> {
    match item {
        CopperItem::Track { net, .. }
        | CopperItem::TrackArc { net, .. }
        | CopperItem::Via { net, .. }
        | CopperItem::Pad { net, .. }
        | CopperItem::PolygonPad { net, .. }
        | CopperItem::Region { net, .. } => net,
    }
}

/// The notes for what the file holds and what it met on the board.
pub(crate) fn notes(fitted: &Fitted<'_>, matched: &Matched, notes: &mut Notes) {
    let (name, list) = (fitted.name, &fitted.list);
    if let Origin::Moved(by) = fitted.origin {
        notes.add(
            Severity::Info,
            format!(
                "{name} measures from another origin than the Gerber files: its points were moved \
                 by ({:.3}, {:.3}) mm, where every hole it lists is a hole of the drill files and \
                 none is left over",
                by.x, by.y
            ),
        );
    }
    let mut lines = |severity: Severity, lines: &Lines, what: &str| {
        if lines.count > 0 {
            notes.add(
                severity,
                format!("{name}: {} {what} ({})", lines.count, lines.text()),
            );
        }
    };
    lines(
        Severity::Warning,
        &list.bad,
        "line(s) that are not laid out as a test netlist's were omitted",
    );
    lines(
        Severity::Warning,
        &list.unknown,
        "record(s) of a kind that is not read were omitted",
    );
    lines(
        Severity::Warning,
        &list.after_end,
        "line(s) after the end of the netlist were omitted",
    );
    lines(
        Severity::Dropped,
        &list.over,
        "test point(s) past the most a file may give were omitted",
    );
    lines(
        Severity::Warning,
        &matched.bare,
        "test point(s) that lie on no copper of the set were omitted",
    );
    if !list.ended {
        notes.add(
            Severity::Warning,
            format!("{name} has no end record (999): it may be cut off"),
        );
    }
    if matched.without_point > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{} pad(s) or via(s) of the set have no test point in {name}",
                matched.without_point
            ),
        );
    }
    if !matched.several.is_empty() {
        let mut list = matched.several.clone();
        if matched.several_more > 0 {
            list.push(format!("{} more", matched.several_more));
        }
        notes.add(
            Severity::Warning,
            format!(
                "{name} gives several net names to one connected copper area; the copper was not \
                 split, it takes the name with the most points, and the others were omitted: {}",
                list.join("; ")
            ),
        );
    }
    if matched.over_limit {
        notes.add(
            Severity::Dropped,
            format!(
                "more than {MAX_CHECKS} checks for the copper under the points of {name}: the net \
                 names of the points left were omitted"
            ),
        );
    }
    let names: BTreeSet<&str> = list
        .points
        .iter()
        .filter_map(|p| p.net.as_deref())
        .collect();
    let replaced = names.iter().filter(|n| n.contains('?')).count();
    let cut = names.iter().filter(|n| n.len() >= LONGEST_NAME).count();
    // A name with a small letter came from a `NNAME` line, which keeps the case.
    let capitals = names
        .iter()
        .filter(|n| n.len() <= SHORT_NAME && n.bytes().any(|b| b.is_ascii_uppercase()))
        .filter(|n| !n.bytes().any(|b| b.is_ascii_lowercase()))
        .count();
    if capitals > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{capitals} net name(s) of {name} are in capitals, as KiCad writes every name of \
                 up to {SHORT_NAME} characters there: small letters of the board's own names are \
                 not known"
            ),
        );
    }
    if replaced > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{replaced} net name(s) of {name} hold a question mark, which KiCad writes for a \
                 space or a character that is not ASCII"
            ),
        );
    }
    if cut > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{cut} net name(s) of {name} have {LONGEST_NAME} characters, the most the file \
                 holds: the start of a longer one is missing"
            ),
        );
    }
}

/// A copper item that is a pad of a part: the item, the part, and the pin.
pub(crate) type PartPad = (usize, Arc<str>, Arc<str>);

/// The parts whose pads a netlist gives.
#[derive(Default)]
pub(crate) struct Parts {
    /// Each copper item that is a pad of a part: the part and the pin.
    pub pads: Vec<PartPad>,
    /// Parts with a pin that is no pad of the set.
    refused: Vec<String>,
    /// Designators that fill their column and have two points for one pin.
    unsure: Vec<String>,
    cut_pins: usize,
}

/// A pin that a netlist names for a part, and the copper item at its point.
type PinPoint<'a> = (Option<&'a Arc<str>>, Option<usize>);

/// Finds the pads of each part: all of its pins must lie at the middle of a pad that has a shape
/// and belongs to nothing yet, or none of its pads is taken, as for the Gerber attributes.
pub(crate) fn parts(board: &Board, list: &Netlist, matched: &Matched) -> Parts {
    let mut by_part: BTreeMap<&Arc<str>, Vec<PinPoint<'_>>> = BTreeMap::new();
    for (p, item) in list.points.iter().zip(&matched.items) {
        // An unplated hole is no pad.
        if p.hole.is_some() && !p.plated {
            continue;
        }
        if let Some(part) = &p.part {
            by_part
                .entry(part)
                .or_default()
                .push((p.pin.as_ref(), *item));
        }
    }
    let mut out = Parts::default();
    let mut taken: HashSet<usize> = HashSet::new();
    let empty: Arc<str> = "".into();
    for (part, points) in by_part {
        let pins: HashSet<Option<&Arc<str>>> = points.iter().map(|(pin, _)| *pin).collect();
        if part.len() >= PART_WIDTH && pins.len() < points.len() {
            // `CONN_1` may be `CONN_1A` and `CONN_1B`: their pins would be one part's.
            out.unsure.push(part.to_string());
            continue;
        }
        let mut own: HashSet<usize> = HashSet::new();
        let pads: Option<Vec<PartPad>> = points
            .iter()
            .map(|(pin, item)| {
                let i = (*item)?;
                let free = matches!(
                    board.copper.get(i),
                    Some(CopperItem::PolygonPad { shapes, owner: None, .. }) if !shapes.is_empty()
                );
                let pin = pin.unwrap_or(&empty);
                (free && !taken.contains(&i) && own.insert(i))
                    .then(|| (i, part.clone(), pin.clone()))
            })
            .collect();
        match pads {
            Some(pads) => {
                taken.extend(own);
                out.pads.extend(pads);
            }
            None => out.refused.push(part.to_string()),
        }
    }
    out.cut_pins = out
        .pads
        .iter()
        .filter(|(_, _, pin)| pin.len() >= PIN_WIDTH)
        .count();
    out
}

/// At most [`MAX_LISTED`] names, and how many more.
fn listed(names: &[String]) -> String {
    let mut shown: Vec<String> = names.iter().take(MAX_LISTED).cloned().collect();
    let more = names.len().saturating_sub(MAX_LISTED);
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    board_model::english_list(&shown, board_model::Conjunction::And)
}

/// The notes for the parts a netlist gave.
pub(crate) fn part_notes(name: &str, parts: &Parts, notes: &mut Notes) {
    let owners: BTreeSet<&str> = parts.pads.iter().map(|(_, part, _)| &**part).collect();
    if !owners.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "{} pad(s) are pads of {} part(s) because the test netlist {name} has their part \
                 and pin exactly there",
                parts.pads.len(),
                owners.len()
            ),
        );
    }
    let cut = owners.iter().filter(|o| o.len() >= PART_WIDTH).count();
    if cut > 0 || parts.cut_pins > 0 {
        notes.add(
            Severity::Info,
            format!(
                "{name} cuts a designator after {PART_WIDTH} characters and a pin name after \
                 {PIN_WIDTH}: {cut} designator(s) and {} pin name(s) have that many, so their end \
                 may be missing",
                parts.cut_pins
            ),
        );
    }
    if !parts.refused.is_empty() {
        notes.add(
            Severity::Info,
            format!(
                "part(s) of {name} with a pin that is not at the middle of a pad of the set; which \
                 pads are theirs was omitted: {}",
                listed(&parts.refused)
            ),
        );
    }
    if !parts.unsure.is_empty() {
        notes.add(
            Severity::Warning,
            format!(
                "designator(s) of {name} with {PART_WIDTH} characters, where the file cuts them, \
                 and one pin in two places: they may be several parts, so which pads are theirs \
                 was omitted: {}",
                listed(&parts.unsure)
            ),
        );
    }
}

#[cfg(test)]
#[path = "netlist_tests.rs"]
mod tests;
