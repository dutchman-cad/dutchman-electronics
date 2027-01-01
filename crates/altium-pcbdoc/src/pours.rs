//! Designed pours: the outline, layer, and net of each solid pour of `/Polygons6/Data`, and which
//! saved copper regions are its fill.
//!
//! Worked out from our own CC0 test boards (see LEGAL.md) and the numbers in their README.txt.
//! Each record is text:
//!
//! - `POLYGONTYPE=Polygon` for a pour (`one-pour`, `pour-modes`); `Split Plane` is read by
//!   `planes.rs`.
//! - `HATCHSTYLE=Solid`, `45Degree`, `90Degree`, or `None` for the four fill modes of
//!   `pour-modes`. Only a solid pour is saved as regions; the others are saved as tracks.
//! - `KIND0`, `VX0`, `VY0`, and so on: the corners, in mil, with the first one repeated at the
//!   end. `one-pour` has (5, 5), (45, 5), (45, 25), and (5, 25) mm. Every edge of our pours is
//!   straight, with `KIND` 0.
//! - `KIND` 1 is an arc, with `CX`, `CY`, `R`, `SA`, and `EA` as in the board's own vertex list
//!   (see `board.rs`, shown by `outline-with-arcs` and `outline-with-notch`): the arc runs
//!   counter-clockwise from `SA` to `EA` degrees, and its corner lies at either end, the next
//!   corner at the other. No pour of ours has one. On openly licensed boards, every arc of a pour
//!   has its two corners at its two ends, both ways round occur, some cross 0 degrees, and the
//!   saved copper follows the arcs, some at a fixed distance from them; read with its straight
//!   edges alone or with an arc run the other way round, such an outline leaves saved copper
//!   outside. No board shows a whole circle, so an arc whose two corners are one point is not
//!   read.
//! - `LAYER=TOP` or `BOTTOM` (`one-pour`, `small-board`).
//! - `NET`, an index into `/Nets6/Data` (see `docs/altium-region-nets.md`).
//! - `NECKWIDTHTHRESHOLD`, a length, with `REMOVENECKS=TRUE`: copper narrower than this is removed.
//!   With `FALSE` every neck stays, so the pour states no minimum width. With
//!   `NECKWIDTHFROMRULE=TRUE` ("Obey Rules") the length is the one of the Width rule: Altium
//!   wrote 10mil, the rule's minimum, into it, and removed the necks below that.
//! - `POUROVERSTYLE=1` covers tracks of the pour's net; `2` leaves the clearance around them. Both
//!   join vias by thermal reliefs. KiCad has no such setting, so we only say so.
//! - `REMOVEDEAD=TRUE`: every piece that reaches nothing of the net is removed. Otherwise
//!   `REMOVEISLANDSBYAREA=TRUE` removes the pieces smaller than `AREATHRESHOLD`, in squares of
//!   1/10000 mil, and `FALSE` keeps them all. `pour-settings` has pours that differ in one of
//!   these settings each, with necks and islands on both sides of the limits.
//!
//! A region, track, arc, or fill names its pour in body bytes 5..7 (the same file). A pour is
//! listed only when we know it whole: everything that names it is a saved copper region, on one
//! layer and the pour's net, inside the outline. Its copper stays where it is in the board; the
//! pour only points at it. What a pour's outline or settings lose is said in
//! [`board_model::Board::pour_notes`], not in the notes of the read.
//!
//! `POURINDEX` numbers the four pours of `pour-modes` 0 to 3, but no board of ours has two pours
//! that overlap, so we do not know which one wins, and we give no order.

use board_model::{
    Contour, CopperItem, DesignRule, NetClass, Note, Point, Pour, PourFill, PourIslands,
    PourThermal, RuleConstraint, RuleTarget, Segment, Severity, Side,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::board::{vertex_contour, Properties, REGION_RECORD};
use crate::components::text_records;
use crate::copper::{polygon_net, read_u16, records, CopperLayers};

/// The record types of `/Tracks6/Data`, `/Arcs6/Data`, and `/Fills6/Data` (see `copper.rs`).
const TRACK_RECORD: u8 = 0x04;
const ARC_RECORD: u8 = 0x01;
const FILL_RECORD: u8 = 0x06;
/// Where a record's body holds the index of its pour.
const POLYGON_INDEX_AT: usize = 5;
/// The most corners of one pour outline, the repeated last one included.
const MAX_CORNERS: usize = 100_000;
/// The most edge tests spent placing saved copper in outlines, for all pours together.
const MAX_EDGE_TESTS: usize = 50_000_000;
/// The side of the square that `AREATHRESHOLD` counts, 1/10000 mil, in mm.
const AREA_UNIT_MM: f64 = 0.0254 / 10_000.0;
/// What we say about each pour that a program can fill again.
const REFILL: &str = "Where Altium left gaps around tracks and vias of this pour's own net, KiCad \
     fills them when it fills the zone again";
/// Why a pour has no clearance when a cutout may be missing on its layer.
const UNREAD_CUTOUT: &str = "a region on its layer that may be a pour cutout is not readable, and \
     filling the pour again would cover it";
/// The repository's measurement tolerance, in mm.
const TOLERANCE: f64 = 0.001;

/// The streams that say what a pour is and what names it.
pub(crate) struct Streams<'a> {
    pub polygons: Option<&'a [u8]>,
    pub tracks: Option<&'a [u8]>,
    pub arcs: Option<&'a [u8]>,
    pub fills: Option<&'a [u8]>,
    pub regions: Option<&'a [u8]>,
    /// The layers on which a cutout may be missing from what we read (`cutouts.rs`).
    pub unread_cutouts: &'a BTreeSet<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct Pours {
    pub pours: Vec<Pour>,
    pub notes: Vec<Note>,
    /// What holds for one pour alone, by its place in `pours`.
    pub own_notes: BTreeMap<usize, Vec<Note>>,
}

/// Why a pour is not listed. The order is the order of the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Left {
    Hatched,
    Curved,
    Empty,
    NotWhole,
}

impl Left {
    fn words(self) -> &'static str {
        match self {
            Left::Hatched => "hatched or outline-only",
            Left::Curved => "curved-edged",
            Left::Empty => "unfilled",
            Left::NotWhole => "partly readable",
        }
    }
}

/// Lists the solid pours of the board that we know whole. `pieces` holds each saved region of a
/// pour as its record index in `/Polygons6/Data` and its place in `copper`. With `mapped`, a
/// layer mapping has moved the copper, so nothing can point at it.
pub(crate) fn read(
    streams: &Streams<'_>,
    copper: &[CopperItem],
    pieces: &[(u16, usize)],
    layers: &CopperLayers,
    rules: &[DesignRule],
    classes: &[NetClass],
    mapped: bool,
) -> Result<Pours, String> {
    let mut found = Pours::default();
    let records_of_pours = match streams.polygons {
        Some(data) => text_records(data, "/Polygons6/Data")?,
        None => Vec::new(),
    };
    let designed: Vec<(usize, &Properties)> = records_of_pours
        .iter()
        .enumerate()
        .filter(|(_, r)| r.get("POLYGONTYPE").map(str::trim) == Some("Polygon"))
        .collect();
    if designed.is_empty() {
        return Ok(found);
    }
    if mapped {
        found.notes.push(note(format!(
            "{} pour outline(s) and their settings omitted: a layer mapping moves the saved \
             copper, which is kept as drawn",
            designed.len()
        )));
        return Ok(found);
    }

    // What names each pour: how many regions, and whether anything else does.
    let mut regions = BTreeMap::<u16, usize>::new();
    let mut others = BTreeSet::<u16>::new();
    for (data, kind, stream) in [
        (streams.tracks, TRACK_RECORD, "/Tracks6/Data"),
        (streams.arcs, ARC_RECORD, "/Arcs6/Data"),
        (streams.fills, FILL_RECORD, "/Fills6/Data"),
        (streams.regions, REGION_RECORD, "/Regions6/Data"),
    ] {
        let Some(data) = data else { continue };
        // The readers of these streams have already said what they could not read.
        for body in records(data, kind, stream, &mut Vec::new())? {
            let Some(pour) = read_u16(body, POLYGON_INDEX_AT) else {
                continue;
            };
            if kind == REGION_RECORD {
                let count = regions.entry(pour).or_default();
                *count = count.saturating_add(1);
            } else {
                others.insert(pour);
            }
        }
    }
    let mut saved = BTreeMap::<u16, Vec<usize>>::new();
    for &(pour, item) in pieces {
        saved.entry(pour).or_default().push(item);
    }

    let clearances = Clearances::new(rules, classes);
    // Why pours have no clearance, and how many.
    let mut unclear = BTreeMap::<String, usize>::new();
    let thermal = deciding_rule(rules, "PolygonConnect").and_then(thermal_of);
    let mut left = BTreeMap::<Left, usize>::new();
    let mut tests = MAX_EDGE_TESTS;
    'designed: for (index, record) in designed {
        let index = u16::try_from(index).ok();
        let items = index
            .and_then(|i| saved.get(&i))
            .map_or(&[][..], Vec::as_slice);
        let why = 'pour: {
            if record.get("HATCHSTYLE").map(str::trim) != Some("Solid") {
                break 'pour Left::Hatched;
            }
            let outline = match designed_outline(record) {
                Ok(outline) => outline,
                Err(why) => break 'pour why,
            };
            let Some(index) = index else {
                break 'pour Left::NotWhole;
            };
            let named = regions.get(&index).copied().unwrap_or(0);
            if named == 0 && !others.contains(&index) {
                break 'pour Left::Empty;
            }
            if others.contains(&index) || named != items.len() {
                break 'pour Left::NotWhole;
            }
            let Ok(net) = polygon_net(record, layers) else {
                break 'pour Left::NotWhole;
            };
            let Some(layer) = layer_of(record, items, copper, &net, layers) else {
                break 'pour Left::NotWhole;
            };
            if !inside(&edges(&outline), items, copper, &mut tests) {
                break 'pour Left::NotWhole;
            }
            let min_width = min_width(record);
            // A refill would cover a cutout that we do not know, so such a pour does not state all
            // that a refill follows.
            let clearance = if streams.unread_cutouts.contains(&layer) {
                Err(UNREAD_CUTOUT.to_string())
            } else {
                clearances.of(net.as_deref())
            };
            let clearance = match clearance {
                Ok(clearance) => Some(clearance),
                Err(why) => {
                    let count = unclear.entry(why).or_default();
                    *count = count.saturating_add(1);
                    None
                }
            };
            if min_width.is_some() && clearance.is_some() && thermal.is_some() {
                // Only such a pour states all that a refill follows.
                let own = found.own_notes.entry(found.pours.len()).or_default();
                own.push(Note {
                    severity: Severity::Info,
                    message: REFILL.into(),
                });
            }
            found.pours.push(Pour {
                outline,
                layers: BTreeSet::from([layer]),
                net,
                fill: PourFill::Solid,
                copper: items.to_vec(),
                clearance,
                thermal,
                min_width,
                islands: islands(record),
                // No board of ours has two pours that overlap.
                priority: None,
            });
            continue 'designed;
        };
        let count = left.entry(why).or_default();
        *count = count.saturating_add(1);
    }

    for (why, count) in left {
        found.notes.push(note(format!(
            "{count} {} pour(s): the outline and settings are omitted; the saved copper is kept \
             as drawn",
            why.words()
        )));
    }
    let count = found.pours.len();
    if count > 0 {
        let wide = found.pours.iter().filter(|p| p.min_width.is_none()).count();
        if wide > 0 {
            found.notes.push(note(format!(
                "{wide} solid pour(s): the minimum width is omitted, because the pour keeps narrow \
                 necks or its neck width is not readable, so filling them again follows the rules \
                 of the program that does it"
            )));
        }
        let unsaid = found.pours.iter().filter(|p| p.islands.is_none()).count();
        if unsaid > 0 {
            found.notes.push(note(format!(
                "{unsaid} solid pour(s): island removal is omitted, because its settings are not \
                 readable, so filling them again follows the rules of the program that does it"
            )));
        }
        for (why, count) in unclear {
            found.notes.push(note(format!(
                "{count} solid pour(s): the clearance is omitted, because {why}"
            )));
        }
        if thermal.is_none() {
            found.notes.push(note(format!(
                "{count} solid pour(s): the thermal relief is omitted, because no PolygonConnect \
                 rule for every object that we can read comes before all other PolygonConnect \
                 rules"
            )));
        }
    }
    Ok(found)
}

/// The value of a switch, which our boards write as `TRUE` or `FALSE`.
fn switch(record: &Properties, key: &str) -> Option<bool> {
    match record.get(key)?.trim() {
        "TRUE" => Some(true),
        "FALSE" => Some(false),
        _ => None,
    }
}

/// The narrowest copper that filling the pour keeps, in mm.
fn min_width(record: &Properties) -> Option<f64> {
    let width = record.length_mm("NECKWIDTHTHRESHOLD").ok().flatten()?;
    (switch(record, "REMOVENECKS")? && width > 0.0).then_some(width)
}

/// What filling the pour does with a piece that reaches nothing of its net.
fn islands(record: &Properties) -> Option<PourIslands> {
    if switch(record, "REMOVEDEAD")? {
        return Some(PourIslands::Remove);
    }
    if !switch(record, "REMOVEISLANDSBYAREA")? {
        return Some(PourIslands::Keep);
    }
    let units: f64 = record.get("AREATHRESHOLD")?.trim().parse().ok()?;
    let area = units * AREA_UNIT_MM * AREA_UNIT_MM;
    (area.is_finite() && area >= 0.0).then_some(PourIslands::RemoveSmaller(area))
}

fn note(message: String) -> Note {
    Note {
        severity: Severity::Dropped,
        message,
    }
}

/// The Clearance rules that are on, the first one first.
///
/// `pour-clearances-a`, `-b`, and `-c` hold the same pours and tracks under the same rules in
/// another order: the first rule that is for the pour or for the other object decides, also when a
/// later one asks for more. `InPolygon` is for every pour, against every object.
struct Clearances<'a> {
    rules: Vec<&'a DesignRule>,
    classes: &'a [NetClass],
}

impl<'a> Clearances<'a> {
    fn new(rules: &'a [DesignRule], classes: &'a [NetClass]) -> Self {
        let mut rules: Vec<_> = (rules.iter())
            .filter(|r| r.enabled && r.kind == "Clearance")
            .collect();
        rules.sort_by_key(|r| std::cmp::Reverse(r.priority));
        Clearances { rules, classes }
    }

    /// What a pour of this net keeps from every object that no earlier rule is for, in mm, or
    /// why we cannot tell. The earlier rules are then each for one other net or net class, and
    /// the board has them as rules of their own.
    fn of(&self, net: Option<&str>) -> Result<f64, String> {
        let Some(first) = self.rules.first() else {
            return Err("the board has no Clearance rule that is on".into());
        };
        // One distance for every object needs no order.
        if let Ok(min) = stated(first) {
            let same = |r: &&DesignRule| r.board_wide && stated(r).is_ok_and(|m| close(m, min));
            if self.rules.iter().all(same) {
                return Ok(min);
            }
        }
        let next = self.rules.iter().skip(1);
        let ordered = (self.rules.iter().zip(next))
            .all(|(a, b)| b.priority.is_some() && a.priority != b.priority);
        if !ordered {
            return Err("the Clearance rules do not say which of them comes first".into());
        }
        for rule in &self.rules {
            if !self.is_for(rule, net)? {
                continue;
            }
            let min = stated(rule)?;
            // A program that fills the pour again keeps at least the distance of the whole board.
            if let Some(whole) = self.rules.iter().find(|r| r.board_wide) {
                if min < stated(whole)? && !close(min, stated(whole)?) {
                    return Err(format!(
                        "the Clearance rule \"{}\" asks for less than the one for every object",
                        rule.name
                    ));
                }
            }
            return Ok(min);
        }
        Err("no Clearance rule is for them".into())
    }

    /// Whether the rule is for every object of a pour of this net.
    fn is_for(&self, rule: &DesignRule, net: Option<&str>) -> Result<bool, String> {
        if rule.board_wide || rule.scopes == ["InPolygon", "All"] {
            return Ok(true);
        }
        let holds = match &rule.target {
            Some(RuleTarget::Net(name)) => Some(net == Some(name.as_str())),
            Some(RuleTarget::NetClass(name)) => {
                let mut named = self.classes.iter().filter(|c| c.name == *name);
                // Two classes of one name leave open which one is meant.
                match (named.next(), named.next()) {
                    (Some(class), None) => Some(net.is_some_and(|net| class.nets.contains(net))),
                    _ => None,
                }
            }
            None => None,
        };
        let holds = holds.ok_or_else(|| {
            format!(
                "the Clearance rule \"{}\" may be for them, and we cannot read what it is for",
                rule.name
            )
        })?;
        // The distance to the objects of a rule for another net has to be known too.
        stated(rule).map(|_| holds)
    }
}

/// The one distance of a Clearance rule, in mm.
fn stated(rule: &DesignRule) -> Result<f64, String> {
    match rule.constraint {
        Some(RuleConstraint::Clearance { min }) => Ok(min),
        _ => Err(format!(
            "the Clearance rule \"{}\" has values that we cannot read",
            rule.name
        )),
    }
}

/// Whether two lengths, in mm, are one within the precision of the file.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The rule of this kind that holds for every pour: it is switched on, it is for every object,
/// and it comes before every other rule of its kind that is on. A rule for some objects that
/// comes first may hold for a pour, and then we do not know which rule does.
fn deciding_rule<'a>(rules: &'a [DesignRule], kind: &str) -> Option<&'a DesignRule> {
    let on: Vec<&'a DesignRule> = rules
        .iter()
        .filter(|r| r.enabled && r.kind == kind)
        .collect();
    if let [one] = on[..] {
        return one.board_wide.then_some(one);
    }
    let best = on
        .iter()
        .copied()
        .filter(|r| r.board_wide)
        .max_by_key(|r| r.priority)?;
    // A missing priority says nothing about the order, and neither do two equal ones.
    let priority = best.priority?;
    let first = on
        .iter()
        .filter(|r| !std::ptr::eq(**r, best))
        .all(|r| r.priority.is_some_and(|other| other < priority));
    first.then_some(best)
}

/// The three `CONNECTSTYLE` values of `plane-polygon-connect`, with its relief of 10 mil gap,
/// 10 mil spokes, and 4 entries.
fn thermal_of(rule: &DesignRule) -> Option<PourThermal> {
    let text = |key: &str| rule.fields.get(key).map(|v| v.trim());
    let length = |key: &str| {
        let mil: f64 = text(key)?.strip_suffix("mil")?.parse().ok()?;
        let mm = mil * 0.0254;
        (mm.is_finite() && mm > 0.0 && mm <= 1000.0).then_some(mm)
    };
    match text("CONNECTSTYLE")? {
        "Relief" => Some(PourThermal::Relief {
            gap: length("AIRGAPWIDTH")?,
            spoke_width: length("RELIEFCONDUCTORWIDTH")?,
            spoke_count: text("RELIEFENTRIES")?.parse().ok()?,
            spoke_angle: (rule.fields.get("POLYGONRELIEFANGLE").map(String::as_str)
                == Some("90 Angle"))
            .then_some(90.0),
        }),
        "Direct" => Some(PourThermal::Solid),
        "NoConnect" => Some(PourThermal::Isolated),
        _ => None,
    }
}

/// The outline of a pour, from its vertex list, whose last corner repeats the first.
fn designed_outline(record: &Properties) -> Result<Contour, Left> {
    let mut corners = Vec::new();
    let mut arcs = false;
    let mut last_kind = "";
    for i in 0..=MAX_CORNERS {
        let Some(kind) = record.get(&format!("KIND{i}")) else {
            break;
        };
        if i == MAX_CORNERS {
            return Err(Left::NotWhole);
        }
        last_kind = kind.trim();
        match last_kind {
            "0" => {}
            "1" => arcs = true,
            // We know no other kind of edge.
            _ => return Err(Left::Curved),
        }
        let at = |key: String| record.length_mm(&key).ok().flatten();
        match (at(format!("VX{i}")), at(format!("VY{i}"))) {
            (Some(x), Some(y)) => corners.push(Point { x, y }),
            _ => return Err(Left::NotWhole),
        }
    }
    let first = *corners.first().ok_or(Left::NotWhole)?;
    let last = corners.pop().ok_or(Left::NotWhole)?;
    if !same(first, last) {
        return Err(Left::NotWhole);
    }
    if arcs {
        // The repeated corner starts no edge, so it has no arc.
        if last_kind != "0" {
            return Err(Left::Curved);
        }
        return curved_outline(record);
    }
    corners.dedup_by(|a, b| same(*a, *b));
    if corners.len() < 3 {
        return Err(Left::NotWhole);
    }
    let ends = corners.iter().skip(1).chain(corners.first());
    Ok(Contour {
        segments: corners
            .iter()
            .zip(ends)
            .map(|(&from, &to)| Segment::Line { from, to })
            .collect(),
    })
}

/// An outline with arcs, read like the board's own shape, so it runs counter-clockwise. An arc
/// that does not end at its two corners, or whose corners are one point, leaves the whole outline
/// unread.
fn curved_outline(record: &Properties) -> Result<Contour, Left> {
    let mut doubts = Vec::new();
    let mut outline =
        vertex_contour(record, "a pour outline", &mut doubts).map_err(|_| Left::NotWhole)?;
    let unsure = outline.segments.iter().any(|segment| {
        let (from, to) = ends(segment);
        matches!(segment, Segment::Arc { .. }) && (from.x - to.x).hypot(from.y - to.y) <= TOLERANCE
    });
    if !doubts.is_empty() || unsure {
        return Err(Left::Curved);
    }
    outline.segments.retain(|segment| match *segment {
        Segment::Line { from, to } => !same(from, to),
        Segment::Arc { .. } => true,
    });
    Ok(outline)
}

fn same(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

/// Where a segment starts and where it ends.
fn ends(segment: &Segment) -> (Point, Point) {
    match *segment {
        Segment::Line { from, to } => (from, to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => (
            on_circle(center, radius, start_deg),
            on_circle(center, radius, end_deg),
        ),
    }
}

/// A piece of an outline as the inside test takes it: one that only rises or only falls.
#[derive(Clone, Copy, Debug)]
enum Edge {
    Line(Point, Point),
    Arc {
        center: Point,
        radius: f64,
        /// The piece runs `sweep` degrees counter-clockwise from `start`.
        start: f64,
        sweep: f64,
        ends: [Point; 2],
        /// 1 right of the center, -1 left of it.
        side: f64,
    },
}

/// The outline as a closed run of [`Edge`]s, its arcs kept as arcs, so that nothing is lost to
/// chords. Segments that do not quite meet are joined with a line.
fn edges(outline: &Contour) -> Vec<Edge> {
    let mut edges = Vec::with_capacity(outline.segments.len());
    let mut first = None;
    let mut last: Option<Point> = None;
    for segment in &outline.segments {
        let (from, to) = ends(segment);
        if let Some(last) = last.filter(|&last| last != from) {
            edges.push(Edge::Line(last, from));
        }
        first.get_or_insert(from);
        last = Some(to);
        let Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } = *segment
        else {
            edges.push(Edge::Line(from, to));
            continue;
        };
        let span = segment.sweep_deg().unwrap_or(0.0).abs();
        let (low, low_point, high_point) = if clockwise {
            (end_deg, to, from)
        } else {
            (start_deg, from, to)
        };
        // Cut at the top and the bottom of the circle, where the way up turns.
        let mut cuts = [(90.0, radius), (270.0, -radius)].map(|(deg, rise)| {
            let point = Point {
                x: center.x,
                y: center.y + rise,
            };
            ((deg - low).rem_euclid(360.0), point)
        });
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = (0.0, low_point);
        for next in cuts
            .into_iter()
            .filter(|cut| cut.0 > 0.0 && cut.0 < span)
            .chain([(span, high_point)])
        {
            let middle = (low + (at.0 + next.0) / 2.0).to_radians().cos();
            edges.push(Edge::Arc {
                center,
                radius,
                start: low + at.0,
                sweep: next.0 - at.0,
                ends: [at.1, next.1],
                side: if middle < 0.0 { -1.0 } else { 1.0 },
            });
            at = next;
        }
    }
    if let (Some(first), Some(last)) = (first, last) {
        if first != last {
            edges.push(Edge::Line(last, first));
        }
    }
    edges
}

/// The one layer of the saved copper, when every piece is a region on it and on the pour's net,
/// and the record's `LAYER` agrees. `TOP` and `BOTTOM` name a face; any other name must not be on
/// a face.
fn layer_of(
    record: &Properties,
    items: &[usize],
    copper: &[CopperItem],
    net: &Option<String>,
    layers: &CopperLayers,
) -> Option<usize> {
    let mut found = None;
    for &item in items {
        let CopperItem::Region {
            layer, net: own, ..
        } = copper.get(item)?
        else {
            return None;
        };
        if own != net || *found.get_or_insert(*layer) != *layer {
            return None;
        }
    }
    let layer = found?;
    let side = match crate::layer_name::normalized(record.get("LAYER")?).as_str() {
        "TOP" | "TOPLAYER" => Some(Side::Top),
        "BOTTOM" | "BOTTOMLAYER" => Some(Side::Bottom),
        _ => None,
    };
    (layers.layers.get(layer)?.side == side).then_some(layer)
}

/// Whether every saved piece has a corner inside the outline or on it, so that it is the fill of
/// this outline.
fn inside(edges: &[Edge], items: &[usize], copper: &[CopperItem], tests: &mut usize) -> bool {
    items.iter().all(|&item| {
        let Some(CopperItem::Region { contour, .. }) = copper.get(item) else {
            return false;
        };
        contour.segments.iter().any(|segment| {
            let Some(rest) = tests.checked_sub(edges.len()) else {
                return false;
            };
            *tests = rest;
            touches(edges, ends(segment).0)
        })
    })
}

/// Whether `p` is inside the closed outline `edges` (even-odd rule) or on its edge.
fn touches(edges: &[Edge], p: Point) -> bool {
    let mut inside = false;
    for edge in edges {
        match *edge {
            Edge::Line(a, b) => {
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let square = dx * dx + dy * dy;
                let t = if square > 0.0 {
                    (((p.x - a.x) * dx + (p.y - a.y) * dy) / square).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if (a.x + t * dx - p.x).hypot(a.y + t * dy - p.y) <= TOLERANCE {
                    return true;
                }
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / dy * dx {
                    inside = !inside;
                }
            }
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
                ends: [a, b],
                side,
            } => {
                let (dx, dy) = (p.x - center.x, p.y - center.y);
                let turn = (dy.atan2(dx).to_degrees() - start).rem_euclid(360.0);
                let on_arc = turn <= sweep && (dx.hypot(dy) - radius).abs() <= TOLERANCE;
                let at_end = [a, b]
                    .iter()
                    .any(|end| (end.x - p.x).hypot(end.y - p.y) <= TOLERANCE);
                if on_arc || at_end {
                    return true;
                }
                if (a.y > p.y) != (b.y > p.y) {
                    let across = (radius * radius - dy * dy).max(0.0).sqrt();
                    if p.x < center.x + side * across {
                        inside = !inside;
                    }
                }
            }
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rule with this priority, where a higher number comes first.
    fn rule(priority: Option<i32>, board_wide: bool) -> DesignRule {
        DesignRule {
            name: String::new(),
            kind: "PolygonConnect".into(),
            scopes: Vec::new(),
            board_wide,
            target: None,
            enabled: true,
            priority,
            constraint: None,
            least_clearance: None,
            fields: BTreeMap::new(),
        }
    }

    #[test]
    fn only_a_rule_for_every_object_that_comes_first_decides() {
        let found =
            |rules: &[DesignRule]| deciding_rule(rules, "PolygonConnect").map(|r| r.priority);
        assert_eq!(found(&[rule(None, true)]), Some(None));
        assert_eq!(found(&[rule(None, false)]), None);
        for (other, wins) in [
            (rule(Some(-2), false), true),
            (rule(Some(-2), true), true),
            (rule(Some(-1), false), false),
            (rule(Some(-1), true), false),
            (rule(None, false), false),
        ] {
            let rules = [other, rule(Some(-1), true)];
            assert_eq!(found(&rules).is_some(), wins, "{rules:?}");
        }
        // A rule for some objects that comes first leaves it open.
        assert_eq!(found(&[rule(Some(0), false), rule(Some(-1), true)]), None);
        let mut off = rule(Some(0), false);
        off.enabled = false;
        assert!(found(&[off, rule(Some(-1), true)]).is_some());
    }

    /// A Clearance rule with Altium's priority, where 1 comes first.
    fn gap(priority: i32, scope: &str, min: f64) -> DesignRule {
        let name = |start: &str| Some(scope.strip_prefix(start)?.strip_suffix("')")?.to_string());
        DesignRule {
            name: format!("R{priority}"),
            kind: "Clearance".into(),
            scopes: vec![scope.into(), "All".into()],
            target: name("InNet('")
                .map(RuleTarget::Net)
                .or_else(|| name("InNetClass('").map(RuleTarget::NetClass)),
            constraint: Some(RuleConstraint::Clearance { min }),
            ..rule(Some(-priority), scope == "All")
        }
    }

    #[test]
    fn the_first_clearance_rule_for_the_pour_decides() {
        let class = |name: &str, nets: &[&str]| NetClass {
            name: name.into(),
            nets: nets.iter().map(|n| n.to_string()).collect(),
        };
        let classes = [class("POWER", &["HV", "PWR"])];
        let of = |rules: &[DesignRule], net: &str| Clearances::new(rules, &classes).of(Some(net));
        let (net, class_rule) = ("InNet('HV')", "InNetClass('POWER')");
        // The larger distance of a later rule does not count, in whatever order the file has them.
        let rules = [
            gap(4, "All", 0.2),
            gap(5, "All", 0.3),
            gap(1, net, 0.5),
            gap(2, class_rule, 0.35),
        ];
        assert_eq!(of(&rules, "GND"), Ok(0.2));
        assert_eq!(of(&rules, "PWR"), Ok(0.35));
        assert_eq!(of(&rules, "HV"), Ok(0.5));
        assert_eq!(Clearances::new(&rules, &classes).of(None), Ok(0.2));
        let mut rules = rules.to_vec();
        rules.push(gap(3, "InPolygon", 0.4));
        assert_eq!(of(&rules, "GND"), Ok(0.4));
        assert_eq!(of(&rules, "PWR"), Ok(0.35));
        rules.push(gap(0, "InPolygon", 0.45));
        assert_eq!(of(&rules, "HV"), Ok(0.45));
        // A rule we cannot place matters only before the one that decides.
        rules.push(gap(6, "WithinRoom('A')", 1.0));
        assert_eq!(of(&rules, "HV"), Ok(0.45));
        rules.push(gap(-1, "WithinRoom('A')", 1.0));
        assert!(of(&rules, "HV").is_err_and(|why| why.contains("\"R-1\" may be for them")));
    }

    #[test]
    fn a_clearance_that_the_rules_leave_open_is_not_guessed() {
        let of = |rules: &[DesignRule], classes: &[NetClass]| {
            Clearances::new(rules, classes).of(Some("GND"))
        };
        let all = gap(9, "All", 0.2);
        assert!(of(&[], &[]).is_err());
        assert_eq!(of(std::slice::from_ref(&all), &[]), Ok(0.2));
        // One distance for all needs no order, and two need one.
        let unranked = |min: f64| DesignRule {
            priority: None,
            ..gap(1, "All", min)
        };
        assert_eq!(of(&[unranked(0.2), unranked(0.2)], &[]), Ok(0.2));
        assert!(of(&[unranked(0.2), unranked(0.3)], &[]).is_err());
        assert!(of(&[all.clone(), unranked(0.3)], &[]).is_err());
        assert!(of(&[gap(1, "All", 0.2), gap(1, "All", 0.3)], &[]).is_err());
        // A class the board lacks, or has twice, may hold any net.
        let of_class = [gap(1, "InNetClass('A')", 0.5), all.clone()];
        assert!(of(&of_class, &[]).is_err());
        let class = NetClass {
            name: "A".into(),
            ..NetClass::default()
        };
        assert_eq!(of(&of_class, std::slice::from_ref(&class)), Ok(0.2));
        assert!(of(&of_class, &[class.clone(), class]).is_err());
        // Values we cannot read, of a rule for another net too.
        let unread = DesignRule {
            constraint: None,
            ..gap(1, "InNet('HV')", 0.5)
        };
        assert!(of(&[unread, all.clone()], &[]).is_err_and(|why| why.contains("values")));
        // Another program would keep the distance of the whole board.
        assert!(of(&[gap(1, "InPolygon", 0.1), all.clone()], &[]).is_err());
        // A rule that is off does not count.
        let mut off = gap(1, "InPolygon", 0.4);
        off.enabled = false;
        assert_eq!(of(&[off, all], &[]), Ok(0.2));
    }

    /// A pour record from its vertices: the kind and corner of each, and for an arc its center,
    /// radius, and two angles, in mil.
    fn record(vertices: &[(u8, f64, f64, [f64; 5])]) -> Properties {
        let mut text = String::new();
        for (i, (kind, x, y, [cx, cy, r, sa, ea])) in vertices.iter().enumerate() {
            text.push_str(&format!(
                "|KIND{i}={kind}|VX{i}={x}mil|VY{i}={y}mil|CX{i}={cx}mil|CY{i}={cy}mil\
                 |R{i}={r}mil|SA{i}={sa}|EA{i}={ea}"
            ));
        }
        Properties::parse(text.as_bytes())
    }

    const LINE: [f64; 5] = [0.0; 5];

    /// A 1000 mil square, listed counter-clockwise from its lower left corner, with `arc` in place
    /// of its right side.
    fn square(arc: [f64; 5]) -> Properties {
        record(&[
            (0, 0.0, 0.0, LINE),
            (1, 1000.0, 0.0, arc),
            (0, 1000.0, 1000.0, LINE),
            (0, 0.0, 1000.0, LINE),
            (0, 0.0, 0.0, LINE),
        ])
    }

    fn mil(x: f64, y: f64) -> Point {
        Point {
            x: x * 0.0254,
            y: y * 0.0254,
        }
    }

    fn holds(record: &Properties, x: f64, y: f64) -> bool {
        touches(&edges(&designed_outline(record).unwrap()), mil(x, y))
    }

    #[test]
    fn an_arc_with_its_corner_at_the_start_angle_bulges_out() {
        // From 270 to 90 degrees, across 0, around (1000, 500).
        let out = square([1000.0, 500.0, 500.0, 270.0, 90.0]);
        let outline = designed_outline(&out).unwrap();
        assert_eq!(outline.segments.len(), 4);
        assert!(outline.segments.iter().any(|s| matches!(
            s,
            Segment::Arc {
                clockwise: false,
                ..
            }
        ) && s.sweep_deg() == Some(180.0)));
        assert!(holds(&out, 1400.0, 500.0));
        assert!(holds(&out, 1500.0, 500.0));
        assert!(holds(&out, 500.0, 500.0));
        assert!(!holds(&out, 1501.0, 500.0));
        assert!(!holds(&out, 1400.0, 50.0));
        assert!(!holds(&out, -100.0, 500.0));
    }

    #[test]
    fn an_arc_with_its_corner_at_the_end_angle_cuts_in() {
        // The same circle from 90 to 270 degrees, walked from 270 back to 90.
        let cut = square([1000.0, 500.0, 500.0, 90.0, 270.0]);
        let outline = designed_outline(&cut).unwrap();
        assert!(outline.segments.iter().any(|s| matches!(
            s,
            Segment::Arc {
                clockwise: true,
                ..
            }
        ) && s.sweep_deg() == Some(-180.0)));
        assert!(holds(&cut, 400.0, 500.0));
        assert!(holds(&cut, 500.0, 500.0));
        assert!(!holds(&cut, 600.0, 500.0));
        assert!(holds(&cut, 800.0, 20.0));
    }

    #[test]
    fn a_point_beside_the_top_of_an_arc_is_on_one_side_of_it() {
        // Three quarters of a circle of radius 100 around (1000, 1000), across its top and
        // bottom, closed by two straight edges through its center.
        let pie = record(&[
            (1, 1100.0, 1000.0, [1000.0, 1000.0, 100.0, 0.0, 270.0]),
            (0, 1000.0, 900.0, LINE),
            (0, 1000.0, 1000.0, LINE),
            (0, 1100.0, 1000.0, LINE),
        ]);
        for (x, y) in [(1000.0, 1099.0), (901.0, 1000.0), (940.0, 940.0)] {
            assert!(holds(&pie, x, y), "{x} {y}");
        }
        for (x, y) in [
            (800.0, 1100.0),
            (800.0, 900.0),
            (1060.0, 940.0),
            (1000.0, 1101.0),
        ] {
            assert!(!holds(&pie, x, y), "{x} {y}");
        }
    }

    #[test]
    fn an_arc_that_we_cannot_place_leaves_the_outline_unread() {
        for arc in [
            // A radius that does not reach the corners, and none at all.
            [1000.0, 500.0, 400.0, 270.0, 90.0],
            [1000.0, 500.0, 0.0, 270.0, 90.0],
            // It ends short of the next corner.
            [1000.0, 500.0, 500.0, 270.0, 80.0],
        ] {
            assert_eq!(designed_outline(&square(arc)), Err(Left::Curved), "{arc:?}");
        }
        // A whole circle, as one corner and its repeat: no board shows how Altium writes one.
        for (sa, ea) in [(0.0, 360.0), (0.0, 0.0)] {
            let circle = record(&[
                (1, 1100.0, 1000.0, [1000.0, 1000.0, 100.0, sa, ea]),
                (0, 1100.0, 1000.0, LINE),
            ]);
            assert_eq!(designed_outline(&circle), Err(Left::Curved));
        }
        let kind = record(&[
            (7, 0.0, 0.0, LINE),
            (0, 1.0, 0.0, LINE),
            (0, 0.0, 0.0, LINE),
        ]);
        assert_eq!(designed_outline(&kind), Err(Left::Curved));
    }

    #[test]
    fn an_outline_with_too_many_corners_is_not_read() {
        let vertices = vec![(1, 0.0, 0.0, [1.0, 0.0, 1.0, 180.0, 0.0]); MAX_CORNERS + 1];
        assert_eq!(designed_outline(&record(&vertices)), Err(Left::NotWhole));
    }
}

#[cfg(test)]
#[path = "layer_name/pour_tests.rs"]
mod layer_name_tests;

#[cfg(test)]
#[path = "pour_thermal_tests.rs"]
mod thermal_tests;
