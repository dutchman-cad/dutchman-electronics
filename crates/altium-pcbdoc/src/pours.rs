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
//! - `LAYER=TOP` or `BOTTOM` (`one-pour`, `small-board`).
//! - `NET`, an index into `/Nets6/Data` (see `docs/altium-region-nets.md`).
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
    Contour, CopperItem, DesignRule, Note, Point, Pour, PourFill, PourThermal, RuleConstraint,
    Segment, Severity, Side,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::board::{Properties, REGION_RECORD};
use crate::components::text_records;
use crate::copper::{polygon_net, read_u16, records, CopperLayers};

/// The record types of `/Tracks6/Data`, `/Arcs6/Data`, and `/Fills6/Data` (see `copper.rs`).
const TRACK_RECORD: u8 = 0x04;
const ARC_RECORD: u8 = 0x01;
const FILL_RECORD: u8 = 0x06;
/// Where a record's body holds the index of its pour.
const POLYGON_INDEX_AT: usize = 5;
/// The most corners of one pour outline.
const MAX_CORNERS: usize = 100_000;
/// The most edge tests spent placing saved copper in outlines, for all pours together.
const MAX_EDGE_TESTS: usize = 50_000_000;
/// The repository's measurement tolerance, in mm.
const TOLERANCE: f64 = 0.001;

/// The streams that say what a pour is and what names it.
pub(crate) struct Streams<'a> {
    pub polygons: Option<&'a [u8]>,
    pub tracks: Option<&'a [u8]>,
    pub arcs: Option<&'a [u8]>,
    pub fills: Option<&'a [u8]>,
    pub regions: Option<&'a [u8]>,
}

#[derive(Debug, Default)]
pub(crate) struct Pours {
    pub pours: Vec<Pour>,
    pub notes: Vec<Note>,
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

    // Only the connect rules show on a board of ours which rule of several holds.
    let clearance = only_rule(rules, "Clearance").and_then(|r| match r.constraint {
        Some(RuleConstraint::Clearance { min }) => Some(min),
        _ => None,
    });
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
            let corners = match corners(record) {
                Ok(corners) => corners,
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
            if !inside(&corners, items, copper, &mut tests) {
                break 'pour Left::NotWhole;
            }
            found.pours.push(Pour {
                outline: outline(&corners),
                layers: BTreeSet::from([layer]),
                net,
                fill: PourFill::Solid,
                copper: items.to_vec(),
                clearance,
                thermal,
                // No test board of ours differs in only one of these settings.
                min_width: None,
                islands: None,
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
        found.notes.push(note(format!(
            "{count} solid pour(s): island removal and the minimum width are omitted, so \
             filling them again follows the rules of the program that does it"
        )));
        if clearance.is_none() {
            found.notes.push(note(format!(
                "{count} solid pour(s): the clearance is omitted, because the board does not \
                 have exactly one Clearance rule, for every object, that we can read"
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

fn note(message: String) -> Note {
    Note {
        severity: Severity::Dropped,
        message,
    }
}

/// The rule of this kind, when it is the only one switched on and it is for every object. With
/// more, a rule for some objects may hold for a pour.
fn only_rule<'a>(rules: &'a [DesignRule], kind: &str) -> Option<&'a DesignRule> {
    let mut of_kind = rules.iter().filter(|r| r.enabled && r.kind == kind);
    let rule = of_kind.next()?;
    (rule.board_wide && of_kind.next().is_none()).then_some(rule)
}

/// The rule of this kind that holds for every pour: it is switched on, it is for every object,
/// and it comes before every other rule of its kind that is on. A rule for some objects that
/// comes first may hold for a pour, and then we do not know which rule does.
fn deciding_rule<'a>(rules: &'a [DesignRule], kind: &str) -> Option<&'a DesignRule> {
    let on: Vec<&'a DesignRule> = rules
        .iter()
        .filter(|r| r.enabled && r.kind == kind)
        .collect();
    if on.len() == 1 {
        return only_rule(rules, kind);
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
        }),
        "Direct" => Some(PourThermal::Solid),
        "NoConnect" => Some(PourThermal::Isolated),
        _ => None,
    }
}

/// The corners of a pour's outline, without the repeated last one.
fn corners(record: &Properties) -> Result<Vec<Point>, Left> {
    let mut corners = Vec::new();
    for i in 0..=MAX_CORNERS {
        let Some(kind) = record.get(&format!("KIND{i}")) else {
            break;
        };
        if i == MAX_CORNERS {
            return Err(Left::NotWhole);
        }
        // Another kind of edge is not a straight one. No pour of ours has one.
        if kind.trim() != "0" {
            return Err(Left::Curved);
        }
        let at = |key: String| record.length_mm(&key).ok().flatten();
        match (at(format!("VX{i}")), at(format!("VY{i}"))) {
            (Some(x), Some(y)) => corners.push(Point { x, y }),
            _ => return Err(Left::NotWhole),
        }
    }
    let same = |a: &Point, b: &Point| (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6;
    let first = *corners.first().ok_or(Left::NotWhole)?;
    let last = corners.pop().ok_or(Left::NotWhole)?;
    corners.dedup_by(|a, b| same(a, b));
    if !same(&first, &last) || corners.len() < 3 {
        return Err(Left::NotWhole);
    }
    Ok(corners)
}

fn outline(corners: &[Point]) -> Contour {
    let ends = corners.iter().skip(1).chain(corners.first());
    Contour {
        segments: corners
            .iter()
            .zip(ends)
            .map(|(&from, &to)| Segment::Line { from, to })
            .collect(),
    }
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
    let side = match record.get("LAYER")?.trim() {
        "TOP" => Some(Side::Top),
        "BOTTOM" => Some(Side::Bottom),
        _ => None,
    };
    (layers.layers.get(layer)?.side == side).then_some(layer)
}

/// Whether every saved piece has a corner inside the outline or on it, so that it is the fill of
/// this outline.
fn inside(corners: &[Point], items: &[usize], copper: &[CopperItem], tests: &mut usize) -> bool {
    items.iter().all(|&item| {
        let Some(CopperItem::Region { contour, .. }) = copper.get(item) else {
            return false;
        };
        contour.segments.iter().any(|segment| {
            let at = match *segment {
                Segment::Line { from, .. } => from,
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let (sin, cos) = start_deg.to_radians().sin_cos();
                    Point {
                        x: center.x + radius * cos,
                        y: center.y + radius * sin,
                    }
                }
            };
            let Some(rest) = tests.checked_sub(corners.len()) else {
                return false;
            };
            *tests = rest;
            touches(corners, at)
        })
    })
}

/// Whether `p` is inside the closed polygon `corners` (even-odd rule) or on its edge.
fn touches(corners: &[Point], p: Point) -> bool {
    let mut inside = false;
    let ends = corners.iter().skip(1).chain(corners.first());
    for (a, b) in corners.iter().zip(ends) {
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
        // Where no board shows the order, a second rule leaves it open.
        let two = [rule(Some(-2), false), rule(Some(-1), true)];
        assert!(only_rule(&two, "PolygonConnect").is_none());
        let one = [rule(Some(-1), true)];
        assert!(only_rule(&one, "PolygonConnect").is_some());
    }
}
