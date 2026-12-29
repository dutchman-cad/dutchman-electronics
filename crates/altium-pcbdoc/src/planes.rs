//! Internal planes: the copper of each plane layer, with the clearances and thermal reliefs Altium
//! cuts around every via and through-hole pad.
//!
//! Worked out from our own CC0 test board `four-layer-planes` and the numbers in its README.txt
//! (see LEGAL.md), comparing the file with the Gerber files Altium wrote for its two planes:
//!
//! - `/Polygons6/Data` is a run of records, each a `u32` length and text. A plane's copper is
//!   one record per region with `POLYGONTYPE=Split Plane`, `LAYER=PLANE1` (or `PLANE2`, … for
//!   layer byte 38 + n, see `copper.rs`), the region's net as `NET=` and an index into
//!   `/Nets6/Data` (no `NET` key: no net), and its outline as the same `KINDn`/`VXn`/`VYn`/…
//!   vertex list as the board shape (see `board.rs`). The outline already leaves out the
//!   pull-back from the board edge (0.508 in from the 50 x 30 outline) and the split line (0.25
//!   either side of x = 25): Layer 1 is one region, Layer 2 two. Each lies a few micrometers
//!   inside where we expected (0.51046, 24.74784, 25.25216): that is the file, not rounding.
//!   `/Board6/Data` also has a `PLANEnNETNAME`, which is not the net of a region: it is VCC for
//!   Layer 2, whose right part README.txt leaves without a net, and that part has no `NET`. On
//!   `all-features` before its step 14 it named GND and +3V3, no region had a `NET`, and Altium
//!   showed both planes on no net and cleared every hole. So we do not read it as a net. A plane
//!   none of whose regions has a `NET` key is named in a Warning note, since nothing joins it.
//! - Altium stores no clearance or relief shapes. It cuts them from two design rules in
//!   `/Rules6/Data` (records of a `u16` kind, a `u32` length and text, like those of
//!   `/Nets6/Data` after the kind): `RULEKIND=PlaneClearance` with `CLEARANCE`, and
//!   `RULEKIND=PlaneConnect` with `PLANECONNECTSTYLE=Relief`, `RELIEFEXPANSION`,
//!   `RELIEFAIRGAP`, `RELIEFCONDUCTORWIDTH` and `RELIEFENTRIES`. Both of ours apply to every
//!   object (`SCOPE1EXPRESSION=All`, `SCOPE2EXPRESSION=All`).
//! - The Gerber files give their shapes. A via or pad whose net is not the region's gets a round
//!   clearance of its hole plus twice `CLEARANCE` (0.9 around a 0.3 hole, 1.5 around a 0.9 hole,
//!   with `CLEARANCE` 0.3). One of the region's net gets a thermal relief: a ring of air from
//!   the hole plus twice `RELIEFEXPANSION` (1.316 around a 0.3 hole with 0.508) out to that plus
//!   twice `RELIEFAIRGAP` (1.824 with 0.254), crossed by `RELIEFENTRIES` (4) copper spokes
//!   `RELIEFCONDUCTORWIDTH` (0.254) wide at 45, 135, 225 and 315 degrees. Only the hole is
//!   inside the ring; the copper between it and the ring is the plane's.
//!
//! A pad with a slot or square hole (`all-features` step 15: OCT and RND, slots 0.6 x 1.4 lying
//! at 45 degrees, and SQH, a square of side 0.7, none on a plane's net) is cleared in the shape
//! of its hole. In Altium's Gerber X2 of both planes (`gerber/tests/boards/altium-all-features`)
//! the slots are flashed as an oval 2.416 x 1.616 at 45 degrees (a slot of width and length plus
//! twice the 0.508 clearance, its turn kept) and SQH as a rectangle 1.716 x 1.716 with sharp
//! corners (a square of side plus twice the clearance). SQH is not turned, so a turned square's
//! clearance is taken to turn with it. No board shows the thermal relief of such a pad on its own
//! net: it is drawn round, about the circle that holds the hole, and an Info note names the pad.
//!
//! Each region becomes a [`CopperItem::Region`] on its plane layer, its holes the clearances and
//! the four pieces of air of each relief.
//!
//! Rules for some objects (`plane-polygon-connect`, from `four-layer-planes`: free GND pads R, D
//! and N at (6, 25), (12, 25) and (18, 25) on the GND plane Layer 1): `PlaneConnect_N` with
//! `SCOPE1EXPRESSION=IsPad And (Name = 'Free-N')`, `PLANECONNECTSTYLE=NoConnect` and
//! `PRIORITY=1`, `PlaneConnect_D` the same for `Free-D` with `Direct` and 2, and the board's
//! own `All` rule (Relief) at 3. As everywhere in Altium the rule with the lowest priority
//! number that takes an object wins. `Direct` joins the pad to the plane with no relief, so the
//! plane keeps only the drill; `NoConnect` keeps the plane away as from another net's pad, a
//! round clearance of the hole plus twice `CLEARANCE` (1.400 across with 0.3); our Layer 2,
//! another net, has exactly that round all three pads. Altium's own Gerber of Layer 1
//! (`tests/gerber/plane-polygon-connect.GP1`) confirms all three: a thermal of 2.324 / 1.816 with
//! 0.254 spokes at 45 degrees round R, no flash at D, a 1.400 circle round N. Altium's Top Layer
//! pour shows the same
//! three joins poured in (four relief gaps round R, none round D, a round clearance round N),
//! and is read as poured (see `board.rs`).
//!
//! A connect rule may also be for vias only: `SCOPE1EXPRESSION=IsVia`. With a better priority than
//! the `All` rule it says how every via joins its net's plane. An openly licensed board (see
//! `docs/provenance-log.md`) has such a rule saying `Direct` and an `All` rule saying `Relief`: its
//! maker's plane Gerber leaves the copper whole at every via of the plane's net and has thermal
//! reliefs only elsewhere. Without the rule, the rings of air of close vias cut a plane into pieces
//! that the board does not have.
//!
//! The scopes read exactly: `All`, `IsVia` for a connect rule, and `IsPad And (Name = '…')` for a
//! free pad (`Free-` and its designator). Any other scope, or a name scope on a component's pad,
//! whose query name no test board shows yet, is not read, and a note names the rule.
//!
//! A connect rule may keep a setting for pads and one for vias: its keys then start with `PAD.` and
//! `VIA.` (`PAD.PLANECONNECTSTYLE=Relief`, `VIA.PLANECONNECTSTYLE=Direct`) and the plain keys are
//! absent. We measured this on an openly licensed board, and all our own boards have the plain keys.
//! Each object takes its own keys, and the plain ones where those are missing.
//!
//! A region that lies inside another one is a record of its own, and the record of the outer one
//! does not leave it out: on an openly licensed board the outer region has the outline of the
//! whole plane, although regions of other nets lie in it. So we cut each inner region out of
//! the outer one, together with the split lines drawn around it. A split line is a track or arc on
//! the plane layer with `ff ff` in bytes 5..7 (0.5 wide at x = 25 on `four-layer-planes`); the
//! pull-back from the board edge has `fe ff` there. A plane is negative, so a line is missing
//! copper as wide as the line, and each region's outline lies within 0.0022 of its lines' edges
//! (`four-layer-planes`: 24.74784 against 24.75). We cut [`SEAM`] more around an inner region, so
//! that no strip of the outer net stays in that gap. Only the lines whose middle lies on a
//! region's copper are cut: the outlines already leave out the others.

use std::collections::BTreeMap;

use board_model::{Contour, CopperItem, Hole, MaskOpening, Note, Point, Segment, Severity, Side};

use crate::board::{vertex_contour, Properties};
use crate::components::text_records;
use crate::copper::{CopperLayers, Drill, DrillOf, PlaneLine};
use crate::layer_number::{self, INTERNAL_PLANES};

/// The most slot or square holes named one by one in the note on their round thermal reliefs.
const MAX_NAMED_ROUNDED: usize = 20;
/// The most rule records read before the file is treated as hostile.
const MAX_RULES: usize = 100_000;
/// The most fields of one rule record, and of all of them: each takes far more memory than its
/// bytes in the file. A rule of a real board has less than a thousand.
const MAX_RULE_FIELDS: usize = 10_000;
const MAX_ALL_RULE_FIELDS: usize = 1_000_000;
/// The plane-clearance rule Altium gave our board, used when a file has none: 20 mil.
const DEFAULT_CLEARANCE: f64 = 0.508;
/// The plane-connect rule Altium gave our board, used when a file has none: a relief with
/// 20 mil expansion, 10 mil air gap, 10 mil spokes, 4 of them.
const DEFAULT_CONNECT: Connect = Connect::Relief {
    expansion: 0.508,
    air_gap: 0.254,
    width: 0.254,
};
/// The relief spokes seen on our board, at 45 degrees plus each quarter turn.
const SPOKES_DEG: [f64; 4] = [45.0, 135.0, 225.0, 315.0];
/// The pull-back from the board edge Altium gives a new plane, used when the stack has none: 20 mil.
const DEFAULT_PULL_BACK: f64 = 0.508;
/// Arcs are cut into straight pieces of at most this many degrees to test where a hole lies.
const FLATTEN_STEP_DEG: f64 = 5.0;

/// The most outline pieces held for the holes of all split-plane regions together: every region
/// can be cut by every via, pad, and cutout.
const MAX_HOLE_SEGMENTS: usize = 8_000_000;
/// The most corners of all region outlines together, their arcs cut into straight pieces. A full
/// circle takes 72, far more than its bytes in the file.
const MAX_OUTLINE_CORNERS: usize = 8_000_000;
/// The most steps spent testing vias, pads, and cutouts against the edges of all split-plane
/// regions together.
const MAX_EDGE_TESTS: u64 = 2_000_000_000;
/// The most points one grown piece of a cutout's edge is cut into: two lines and two half circles.
const CAPSULE_POINTS: usize = 74;
/// How far past a hole's reach (mm) a region's box may lie before the hole is skipped, so that
/// rounding never decides.
const BOX_MARGIN: f64 = 1e-6;
/// How far past an inner region's outline (mm) the outer one is cut. It closes the gap of up to
/// 0.0022 between an outline and the edge of its split line, and stays inside the line.
const SEAM: f64 = 0.01;
/// The most outline pieces of one stroke: a whole circle as two half rings, each with two discs.
const STROKE_SEGMENTS: usize = 16;

/// What reading the split-plane regions may still hold and do, shared by all regions.
struct Work {
    segments: usize,
    tests: u64,
    /// The corners that the flattened region outlines may still take.
    corners: usize,
}

impl Work {
    /// Takes `n` outline pieces before they are built.
    fn hold(&mut self, n: usize) -> Result<(), String> {
        self.segments = self.segments.checked_sub(n).ok_or(
            "/Polygons6/Data: the holes in the split-plane regions have too many outline pieces",
        )?;
        Ok(())
    }

    /// Takes the `n` corners of a flattened region outline, which is kept.
    fn keep(&mut self, n: usize) -> Result<(), String> {
        self.corners = self
            .corners
            .checked_sub(n)
            .ok_or("/Polygons6/Data: the split-plane outlines have too many corners")?;
        Ok(())
    }

    /// Takes `n` steps before they are done.
    fn test(&mut self, n: usize) -> Result<(), String> {
        self.tests = u64::try_from(n)
            .ok()
            .and_then(|n| self.tests.checked_sub(n))
            .ok_or("/Polygons6/Data: the split-plane regions take too many steps to cut")?;
        Ok(())
    }
}

/// How a via or pad of a plane's own net joins the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Connect {
    /// A thermal relief: a ring of air `air_gap` wide whose inner edge is `expansion` out from
    /// the hole, crossed by four spokes `width` wide.
    Relief {
        expansion: f64,
        air_gap: f64,
        width: f64,
    },
    /// Solid copper up to the hole.
    Direct,
    /// Not joined: kept away as from another net's via or pad.
    Isolated,
}

/// A `PlaneConnect` rule for some objects only, in a scope that is read exactly.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ObjectRule {
    pub name: String,
    pub priority: i64,
    /// The free pad's query name the rule takes (`Free-D`).
    pub pad: String,
    pub connect: Connect,
}

/// The plane rules: the board-wide ones, and the connect rules for single pads.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rules {
    /// How far a plane keeps from the hole of a via or pad of another net.
    pub clearance: f64,
    /// How pads join their net's plane.
    pub connect: Connect,
    /// How vias join it.
    pub connect_vias: Connect,
    /// The board-wide connect rule's priority (`i64::MAX` when the file has none).
    pub connect_priority: i64,
    /// Connect rules for single pads, by priority, best first.
    pub for_pads: Vec<ObjectRule>,
    /// The place in `for_pads` of the best rule for each pad, by the pad's name.
    best_for_pad: BTreeMap<String, usize>,
}

impl Rules {
    /// How a via or pad joins its own net's plane: the best of the rules that take it.
    fn connect_for(&self, of: &DrillOf) -> Connect {
        if let DrillOf::Pad(name) = of {
            // The best rule for the pad has the lowest number, so no other can win if it does not.
            if let Some(rule) = self
                .best_for_pad
                .get(name)
                .and_then(|&i| self.for_pads.get(i))
                .filter(|r| r.priority < self.connect_priority)
            {
                return rule.connect;
            }
        }
        match of {
            DrillOf::Via => self.connect_vias,
            DrillOf::Pad(_) | DrillOf::ComponentPad => self.connect,
        }
    }
}

/// The free pad a scope takes, for the one form read exactly: `IsPad And (Name = 'X')`.
fn pad_scope(scope: &str) -> Option<String> {
    let rest = scope.trim().strip_prefix("IsPad And (Name = '")?;
    let name = rest.strip_suffix("')")?;
    // Only a free pad's query name is known; one for a component's pad is not read yet.
    (name.len() > "Free-".len() && name.starts_with("Free-") && !name.contains('\''))
        .then(|| name.to_string())
}

/// Reads the board-wide `PlaneClearance` and `PlaneConnect` rules from `/Rules6/Data`, with the
/// values Altium gave our board for any the file lacks.
pub(crate) fn rules(data: Option<&[u8]>, notes: &mut Vec<Note>) -> Result<Rules, String> {
    let records = match data {
        Some(data) => rule_records(data)?,
        None => Vec::new(),
    };
    let mut narrower: Vec<String> = Vec::new();
    let mut for_pads = Vec::new();
    let mut for_vias: Option<(i64, &Properties)> = None;
    let mut pick = |kind: &str| -> Option<(i64, &Properties)> {
        let mut best: Option<(i64, &Properties)> = None;
        for rule in &records {
            if rule.get("RULEKIND").map(str::trim) != Some(kind)
                || rule.get("ENABLED").map(str::trim) == Some("FALSE")
            {
                continue;
            }
            let all = |key: &str| rule.get(key).is_none_or(|v| v.trim() == "All");
            let priority = rule
                .get("PRIORITY")
                .and_then(|p| p.trim().parse().ok())
                .unwrap_or(i64::MAX);
            if !(all("SCOPE1EXPRESSION") && all("SCOPE2EXPRESSION")) {
                let scope = rule
                    .get("SCOPE1EXPRESSION")
                    .filter(|_| kind == "PlaneConnect" && all("SCOPE2EXPRESSION"));
                if scope.is_some_and(|s| s.trim() == "IsVia") {
                    if for_vias.is_none_or(|(p, _)| priority < p) {
                        for_vias = Some((priority, rule));
                    }
                } else if let Some(pad) = scope.and_then(pad_scope) {
                    for_pads.push((priority, pad, rule));
                } else {
                    narrower.push(
                        rule.get("NAME")
                            .map_or_else(|| kind.to_string(), |n| n.trim().to_string()),
                    );
                }
                continue;
            }
            if best.is_none_or(|(p, _)| priority < p) {
                best = Some((priority, rule));
            }
        }
        best
    };
    let clearance_rule = pick("PlaneClearance").map(|(_, r)| r);
    let connect_pick = pick("PlaneConnect");
    let connect_priority = connect_pick.map_or(i64::MAX, |(p, _)| p);
    let connect_rule = connect_pick.map(|(_, r)| r);
    let mut missing = Vec::new();
    let clearance = match clearance_rule {
        Some(rule) => rule.length_mm("CLEARANCE")?,
        None => None,
    }
    .unwrap_or_else(|| {
        missing.push("PlaneClearance");
        DEFAULT_CLEARANCE
    });
    if clearance < 0.0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "the plane clearance rule gives a negative value, {clearance:.3} mm; it is used \
                 as written, so the gaps in the planes are smaller than the holes"
            ),
        });
    }
    let (connect, connect_vias) = match connect_rule {
        Some(rule) => {
            let pads = connect_of(rule, "PAD.", notes)?;
            let mut via_notes = Vec::new();
            let vias = connect_of(rule, "VIA.", &mut via_notes)?;
            // A rule with one setting for both says the same thing twice.
            via_notes.retain(|v| notes.iter().all(|n| n.message != v.message));
            notes.extend(via_notes);
            (pads, vias)
        }
        None => {
            missing.push("PlaneConnect");
            (DEFAULT_CONNECT, DEFAULT_CONNECT)
        }
    };
    // A rule for vias only wins over the board-wide rule when its priority number is lower.
    let connect_vias = match for_vias.filter(|&(priority, _)| priority < connect_priority) {
        Some((_, rule)) => connect_of(rule, "VIA.", notes)?,
        None => connect_vias,
    };
    if !missing.is_empty() {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "no board-wide {} rule: Altium's default values are used for the planes",
                board_model::english_list(&missing, board_model::Conjunction::Or)
            ),
        });
    }
    if !narrower.is_empty() {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{} plane rule(s) for some objects only are not read ({}); the board-wide rule \
                 is used for the vias and pads they name",
                narrower.len(),
                narrower.join(", ")
            ),
        });
    }
    let mut pads = Vec::new();
    for (priority, pad, rule) in for_pads {
        pads.push(ObjectRule {
            name: rule.get("NAME").unwrap_or_default().trim().to_string(),
            priority,
            pad,
            connect: connect_of(rule, "PAD.", notes)?,
        });
    }
    pads.sort_by_key(|r| r.priority);
    let mut best_for_pad = BTreeMap::new();
    for (i, rule) in pads.iter().enumerate() {
        best_for_pad.entry(rule.pad.clone()).or_insert(i);
    }
    Ok(Rules {
        clearance,
        connect,
        connect_vias,
        connect_priority,
        for_pads: pads,
        best_for_pad,
    })
}

/// The connection a `PlaneConnect` rule gives the objects whose own keys start with `object`
/// (`PAD.` or `VIA.`); a key the rule does not have for them alone is read without it.
fn connect_of(rule: &Properties, object: &str, notes: &mut Vec<Note>) -> Result<Connect, String> {
    let own = |key: &str| format!("{object}{key}");
    let field = |key: &str| rule.get(&own(key)).or_else(|| rule.get(key)).map(str::trim);
    let style = field("PLANECONNECTSTYLE").unwrap_or("");
    match style {
        "Direct" => return Ok(Connect::Direct),
        "NoConnect" => return Ok(Connect::Isolated),
        _ => {}
    }
    if style != "Relief" {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "plane connect style {style:?} is not read yet; vias and pads of a plane's net \
                 are drawn with a thermal relief"
            ),
        });
    }
    let entries = field("RELIEFENTRIES");
    if entries.is_some_and(|e| e != "4") {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "thermal reliefs with {} spokes are not read yet; drawn with 4",
                entries.unwrap_or_default()
            ),
        });
    }
    let length = |key: &str, default: f64| -> Result<f64, String> {
        let length = match rule.length_mm(&own(key))? {
            None => rule.length_mm(key)?,
            own => own,
        };
        Ok(length.unwrap_or(default))
    };
    let (expansion, air_gap, width) = (0.508, 0.254, 0.254);
    Ok(Connect::Relief {
        expansion: length("RELIEFEXPANSION", expansion)?,
        air_gap: length("RELIEFAIRGAP", air_gap)?,
        width: length("RELIEFCONDUCTORWIDTH", width)?,
    })
}

/// Splits `/Rules6/Data` into its text records: a `u16` kind, a `u32` length, then the text.
pub(crate) fn rule_records(data: &[u8]) -> Result<Vec<Properties>, String> {
    let mut records = Vec::new();
    let mut at = 0usize;
    let mut all_fields = 0usize;
    while at < data.len() {
        if records.len() >= MAX_RULES {
            return Err(format!("/Rules6/Data has more than {MAX_RULES} records"));
        }
        let len = at
            .checked_add(2)
            .and_then(|start| data.get(start..start.checked_add(4)?))
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(u32::from_le_bytes)
            .and_then(|l| usize::try_from(l).ok())
            .ok_or("/Rules6/Data: length cut short")?;
        let start = at + 6;
        let end = start
            .checked_add(len)
            .filter(|&e| e <= data.len())
            .ok_or("/Rules6/Data: record is longer than the stream")?;
        let record = data
            .get(start..end)
            .ok_or("/Rules6/Data: record out of range")?;
        // Counted before the fields are built.
        let fields = record.iter().filter(|&&byte| byte == b'|').count();
        if fields > MAX_RULE_FIELDS {
            return Err(format!(
                "/Rules6/Data: a rule has more than {MAX_RULE_FIELDS} fields"
            ));
        }
        all_fields = all_fields.saturating_add(fields);
        if all_fields > MAX_ALL_RULE_FIELDS {
            return Err(format!(
                "/Rules6/Data: the rules have more than {MAX_ALL_RULE_FIELDS} fields"
            ));
        }
        records.push(Properties::parse(record));
        at = end;
    }
    Ok(records)
}

/// What [`read`] found in `/Polygons6/Data`.
#[derive(Debug, Default)]
pub(crate) struct Planes {
    /// The copper of each split-plane region.
    pub copper: Vec<CopperItem>,
    /// Polygon records that are not split planes (polygon pours, whose copper is read from
    /// `/Regions6/Data` instead).
    pub others: usize,
}

/// Reads the split-plane regions of `/Polygons6/Data` as copper regions on their plane layers,
/// with a clearance or a thermal relief cut around each of `drills` that reaches them, and the
/// regions and split `lines` that lie on them cut out.
pub(crate) fn read(
    data: &[u8],
    layers: &CopperLayers,
    lines: &[PlaneLine],
    drills: &[Drill],
    cutouts: &[Contour],
    rules: &Rules,
    notes: &mut Vec<Note>,
) -> Result<Planes, String> {
    let work = Work {
        segments: MAX_HOLE_SEGMENTS,
        tests: MAX_EDGE_TESTS,
        corners: MAX_OUTLINE_CORNERS,
    };
    read_within(data, layers, lines, drills, cutouts, rules, work, notes)
}

/// One split-plane record: its outline, and what is needed to compare it with the others.
struct Split {
    layer: usize,
    contour: Contour,
    net: Option<String>,
    /// The corners of the outline, its arcs cut into short straight pieces.
    edge: Vec<Point>,
    bounds: (f64, f64, f64, f64),
    area: f64,
}

impl Split {
    fn new(layer: usize, contour: Contour, net: Option<String>) -> Self {
        let edge = flatten(&contour);
        Split {
            layer,
            net,
            bounds: bounds(&edge),
            area: area(&edge),
            edge,
            contour,
        }
    }

    /// Whether `other` is a smaller region of the same plane with every corner inside this one.
    fn holds(&self, other: &Split, work: &mut Work) -> Result<bool, String> {
        work.test(1)?;
        if self.layer != other.layer
            || other.area >= self.area
            || !overlap(self.bounds, other.bounds)
        {
            return Ok(false);
        }
        for &corner in &other.edge {
            work.test(self.edge.len())?;
            if !contains(&self.edge, corner) {
                return Ok(false);
            }
        }
        Ok(!other.edge.is_empty())
    }
}

/// How often regions and lines were cut out of the regions they lie on, for the notes.
#[derive(Default)]
struct Inner {
    regions: usize,
    lines: usize,
    /// Inner regions with no split line around them.
    unlined: usize,
}

/// Cuts out of `outer` the split lines drawn on its copper and the regions that lie inside it.
fn cut_inner(
    outer: &Split,
    splits: &[Split],
    lines: &[PlaneLine],
    clearance: f64,
    work: &mut Work,
    counts: &mut Inner,
    holes: &mut Vec<Contour>,
) -> Result<(), String> {
    let mut drawn = Vec::new();
    for line in lines {
        work.test(1)?;
        let Some(middle) = middle(&line.segment) else {
            continue;
        };
        if line.layer != outer.layer || beyond(outer.bounds, middle, BOX_MARGIN) {
            continue;
        }
        work.test(outer.edge.len())?;
        if contains(&outer.edge, middle) {
            work.hold(STROKE_SEGMENTS)?;
            let air = stroke(&line.segment, line.width)?;
            drawn.extend(air.iter().map(|piece| bounds(&flatten(piece))));
            holes.extend(air);
            counts.lines += 1;
        }
    }
    for inner in splits {
        if !outer.holds(inner, work)? {
            continue;
        }
        work.test(drawn.len())?;
        let near = widen(inner.bounds, SEAM);
        let by = if drawn.iter().any(|&line| overlap(line, near)) {
            SEAM
        } else {
            counts.unlined += 1;
            clearance.max(SEAM)
        };
        let edges = &inner.contour.segments;
        work.hold(edges.len().saturating_mul(STROKE_SEGMENTS + 1))?;
        holes.push(inner.contour.clone());
        for edge in edges {
            holes.extend(stroke(edge, 2.0 * by)?);
        }
        counts.regions += 1;
    }
    Ok(())
}

/// [`read`] with at most `work` held and done; past it the board is refused, not read in part.
#[allow(clippy::too_many_arguments)]
fn read_within(
    data: &[u8],
    layers: &CopperLayers,
    lines: &[PlaneLine],
    drills: &[Drill],
    cutouts: &[Contour],
    rules: &Rules,
    mut work: Work,
    notes: &mut Vec<Note>,
) -> Result<Planes, String> {
    let cutouts: Vec<Cutout> = cutouts.iter().map(Cutout::new).collect();
    let mut planes = Planes::default();
    let mut cut = 0usize;
    let mut default_pull_back = 0usize;
    let mut no_layer = BTreeMap::<String, usize>::new();
    let mut unreadable = 0usize;
    // The slot and square holes given a round thermal relief, by name.
    let mut rounded: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut name_rounded = |drill: &Drill| {
        let shape = match drill.hole {
            Hole::Round { .. } => return,
            Hole::Square { .. } => "square hole",
            Hole::Slot { .. } => "slot",
        };
        rounded.insert(format!(
            "the {shape} at ({:.3}, {:.3})",
            drill.at.x, drill.at.y
        ));
    };
    let mut splits = Vec::new();
    // Each plane layer with a region, and whether any region of it has a `NET` key.
    let mut stated = BTreeMap::<usize, bool>::new();
    for record in text_records(data, "/Polygons6/Data")? {
        if record.get("POLYGONTYPE").map(str::trim) != Some("Split Plane") {
            planes.others += 1;
            continue;
        }
        let number = record.get("LAYER").and_then(layer_number::of_plane);
        let Some(layer) = number.and_then(|byte| layers.plane_index(byte)) else {
            let named = number.map_or_else(
                || match record.get("LAYER") {
                    Some(name) => format!("a plane with unknown LAYER={name}"),
                    None => "a plane without a number".to_string(),
                },
                |byte| {
                    let label = layers.off_stack_label(byte);
                    label.unwrap_or_else(|| layers.name(byte))
                },
            );
            *no_layer.entry(named).or_default() += 1;
            continue;
        };
        *stated.entry(layer).or_default() |= record.get("NET").is_some();
        let Ok(contour) = vertex_contour(&record, "a split-plane region", notes) else {
            unreadable += 1;
            continue;
        };
        let net = crate::copper::polygon_net(&record, layers);
        layers.check_net(&net);
        let net = net.unwrap_or_else(|()| {
            notes.push(Note {
                severity: Severity::Dropped,
                message: "a split-plane region names a net that /Nets6/Data does not have; read without a net"
                    .into(),
            });
            None
        });
        let split = Split::new(layer, contour, net);
        work.keep(split.edge.len())?;
        splits.push(split);
    }
    let mut inner = Inner::default();
    // The layers are listed by their numbers, planes last, so only the depths tell what lies
    // between the ends of a span. Where one is not known, the hole counts as passing through.
    let depth = |index: usize| Some(layers.layers.get(index)?.position?.depth);
    let passes = |(first, last): (usize, usize), layer: usize| match (
        depth(first),
        depth(last),
        depth(layer),
    ) {
        (Some(a), Some(b), Some(at)) => a.min(b) <= at && at <= a.max(b),
        _ => true,
    };
    for split in &splits {
        let Split {
            layer, net, edge, ..
        } = split;
        let (layer, region_box) = (*layer, split.bounds);
        let steps = edge
            .len()
            .saturating_add(net.as_ref().map_or(0, String::len));
        let mut holes = Vec::new();
        for drill in drills {
            work.test(1)?;
            // A blind or buried via has no hole in a plane its span does not reach.
            if drill.span.is_some_and(|span| !passes(span, layer)) {
                continue;
            }
            let reach = drill
                .hole
                .inset(-rules.clearance)
                .map_or(0.0, |grown| grown.bounding_diameter() / 2.0);
            if beyond(region_box, drill.at, reach + BOX_MARGIN) {
                continue;
            }
            work.test(steps)?;
            let inside = contains(edge, drill.at);
            let own = inside && net.is_some() && drill.net.as_deref() == net.as_deref();
            let connect = if own {
                rules.connect_for(&drill.of)
            } else {
                Connect::Isolated
            };
            if let Connect::Relief {
                expansion,
                air_gap,
                width,
            } = connect
            {
                // Four pieces of four segments each.
                work.hold(16)?;
                let inner = drill.hole.bounding_diameter() / 2.0 + expansion;
                holes.extend(relief(drill.at, inner, inner + air_gap, width));
                name_rounded(drill);
            } else if connect == Connect::Direct {
                // Solid copper up to the hole, which every overlay has cut anyway.
            } else if let Some((air, reach)) = anti_pad(drill.at, drill.hole, rules.clearance) {
                if !inside {
                    work.test(edge.len())?;
                }
                if inside || distance(edge, drill.at) < reach {
                    work.hold(air.segments.len())?;
                    holes.push(air);
                }
            }
        }
        // The region leaves the pull-back from the board's outer edge out, but not from a board
        // cutout (#123): cut every cutout, grown by the plane's pull-back, out of it.
        if !cutouts.is_empty() {
            let pull_back = layers.pull_back(layer).unwrap_or_else(|| {
                default_pull_back += 1;
                DEFAULT_PULL_BACK
            });
            for cutout in &cutouts {
                work.test(1)?;
                if !overlap(
                    widen(cutout.bounds, pull_back.abs() + BOX_MARGIN),
                    region_box,
                ) {
                    continue;
                }
                work.test(cutout.corners.saturating_mul(CAPSULE_POINTS))?;
                work.hold(cutout.segments)?;
                let pieces = grown(cutout.contour, pull_back);
                let near = pieces
                    .iter()
                    .any(|piece| overlap(bounds(&flatten(piece)), region_box));
                if near {
                    holes.extend(pieces);
                    cut += 1;
                }
            }
        }
        cut_inner(
            split,
            &splits,
            lines,
            rules.clearance,
            &mut work,
            &mut inner,
            &mut holes,
        )?;
        planes.copper.push(CopperItem::Region {
            layer,
            contour: split.contour.clone(),
            holes,
            net: net.clone(),
        });
    }
    if !rounded.is_empty() {
        let more = rounded.len().saturating_sub(MAX_NAMED_ROUNDED);
        let mut shown = rounded
            .iter()
            .take(MAX_NAMED_ROUNDED)
            .cloned()
            .collect::<Vec<_>>();
        if more > 0 {
            shown.push(format!("{more} more"));
        }
        let named = board_model::english_list(&shown, board_model::Conjunction::And);
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} pad(s) with a slot or square hole join a plane of their own net by a round \
                 thermal relief about the slot's length or the square's diagonal: {named}",
                rounded.len()
            ),
        });
    }
    let netless: Vec<String> = stated
        .iter()
        .filter(|&(_, &stated)| !stated)
        .filter_map(|(&layer, _)| layers.layers.get(layer))
        .map(|layer| layer.name.clone())
        .collect();
    if !netless.is_empty() {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{} internal plane(s) name no net in the file: {}. Their split-plane regions are \
                 read without a net, and vias and pads are cleared from them, not joined; to \
                 join them, set each plane's net in Altium and save the board",
                netless.len(),
                board_model::english_list(&netless, board_model::Conjunction::And)
            ),
        });
    }
    for (layer, count) in no_layer {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} split-plane region(s) on {layer} left out"),
        });
    }
    if unreadable > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{unreadable} split-plane region(s) have an outline that is not read"),
        });
    }
    if inner.regions > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} split-plane region(s) that lie inside another one are cut out of it",
                inner.regions
            ),
        });
    }
    if inner.lines > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} split line(s) that lie on the copper of a split-plane region are cut out of it",
                inner.lines
            ),
        });
    }
    if inner.unlined > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{} split-plane region(s) that lie inside another one have no split line around \
                 them; the outer region keeps the plane clearance from them",
                inner.unlined
            ),
        });
    }
    if cut > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "board cutouts cut out of split-plane regions {cut} time(s), each grown by its \
                 plane's pull-back from the board edge"
            ),
        });
    }
    if default_pull_back > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{default_pull_back} split-plane region(s) on a plane whose pull-back the stack \
                 does not give; Altium's default of 0.508 is used around cutouts"
            ),
        });
    }
    if !planes.copper.is_empty() {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} split-plane region(s) read as plane copper, with clearances and thermal \
                 reliefs from the plane rules",
                planes.copper.len()
            ),
        });
    }
    Ok(planes)
}

/// A Dropped note for the planes of the stack that got no copper: a plane's copper is read from
/// its split-plane regions only.
pub(crate) fn note_bare(layers: &CopperLayers, copper: &[CopperItem], notes: &mut Vec<Note>) {
    let bare: Vec<String> = INTERNAL_PLANES
        .filter_map(|number| layers.plane_index(number))
        .filter(|&index| {
            !copper
                .iter()
                .any(|item| matches!(item, CopperItem::Region { layer, .. } if *layer == index))
        })
        .filter_map(|index| layers.layers.get(index))
        .map(|layer| layer.name.clone())
        .collect();
    if bare.is_empty() {
        return;
    }
    notes.push(Note {
        severity: Severity::Dropped,
        message: format!(
            "the copper of {} internal plane(s) is omitted: {}. The file holds no split-plane \
             region that could be read for them",
            bare.len(),
            board_model::english_list(&bare, board_model::Conjunction::And)
        ),
    });
}

/// A board cutout with what is needed to tell, for each region, whether to grow it.
struct Cutout<'a> {
    contour: &'a Contour,
    bounds: (f64, f64, f64, f64),
    /// The corners of its flattened edge, and the most segments [`grown`] makes of them.
    corners: usize,
    segments: usize,
}

impl<'a> Cutout<'a> {
    fn new(contour: &'a Contour) -> Self {
        let points = flatten(contour);
        let bounds = match round(contour) {
            Some((c, r)) => (c.x - r, c.y - r, c.x + r, c.y + r),
            None => bounds(&points),
        };
        Cutout {
            contour,
            bounds,
            corners: points.len(),
            segments: points
                .len()
                .saturating_mul(4)
                .saturating_add(contour.segments.len()),
        }
    }
}

/// The clearance a plane keeps round a hole centered at `at` that it does not join: the hole's
/// own shape grown by `by` on every side (a round hole a larger circle, a slot a slot wider and
/// longer, a square a larger square with sharp corners, both at the hole's turn). Also how far
/// the clearance reaches from `at`. `None` when a negative `by` leaves nothing.
fn anti_pad(at: Point, hole: Hole, by: f64) -> Option<(Contour, f64)> {
    let grown = hole.inset(-by)?;
    let reach = grown.bounding_diameter() / 2.0;
    let air = match grown {
        Hole::Round { diameter } => circle(at, diameter / 2.0),
        Hole::Square { .. } | Hole::Slot { .. } => grown.outline(at, 0.0),
    };
    Some((air, reach))
}

fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

/// A whole circle, as two half arcs.
fn circle(center: Point, radius: f64) -> Contour {
    let half = |start_deg: f64| Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    Contour {
        segments: vec![half(0.0), half(180.0)],
    }
}

/// The air of a thermal relief: the ring from `inner` to `outer` (radii about `center`) less
/// four spokes `width` wide at [`SPOKES_DEG`], as four closed pieces. Each runs along the outer
/// edge counter-clockwise from one spoke to the next, then back along the inner edge.
fn relief(center: Point, inner: f64, outer: f64, width: f64) -> Vec<Contour> {
    if outer <= inner {
        // No ring of air, and at size 0 no angle to measure the spokes by.
        return Vec::new();
    }
    let half_angle = |r: f64| ((width / 2.0) / r).clamp(-1.0, 1.0).asin().to_degrees();
    let (inner_half, outer_half) = (half_angle(inner), half_angle(outer));
    let mut pieces = Vec::new();
    for (i, &from) in SPOKES_DEG.iter().enumerate() {
        let to = SPOKES_DEG
            .get(i + 1)
            .copied()
            .unwrap_or(SPOKES_DEG[0] + 360.0);
        let (outer_start, outer_end) = (from + outer_half, to - outer_half);
        let (inner_start, inner_end) = (from + inner_half, to - inner_half);
        if outer_end <= outer_start || inner_end <= inner_start {
            // Spokes as wide as the ring leave no air.
            continue;
        }
        pieces.push(Contour {
            segments: vec![
                Segment::Arc {
                    center,
                    radius: outer,
                    start_deg: outer_start,
                    end_deg: outer_end,
                    clockwise: false,
                },
                Segment::Line {
                    from: on_circle(center, outer, outer_end),
                    to: on_circle(center, inner, inner_end),
                },
                Segment::Arc {
                    center,
                    radius: inner,
                    start_deg: inner_end,
                    end_deg: inner_start,
                    clockwise: true,
                },
                Segment::Line {
                    from: on_circle(center, inner, inner_start),
                    to: on_circle(center, outer, outer_start),
                },
            ],
        });
    }
    pieces
}

/// The corners of a contour, its arcs cut into short straight pieces.
fn flatten(contour: &Contour) -> Vec<Point> {
    let mut points = Vec::new();
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, .. } => points.push(from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = segment.sweep_deg().unwrap_or(0.0);
                // At most 72 pieces for a whole turn; the cast is of a small positive number.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let steps = (sweep.abs() / FLATTEN_STEP_DEG).ceil().clamp(1.0, 72.0) as usize;
                for k in 0..steps {
                    #[allow(clippy::cast_precision_loss)]
                    let deg = start_deg + sweep * (k as f64) / (steps as f64);
                    points.push(on_circle(center, radius, deg));
                }
            }
        }
    }
    points
}

/// The area inside the closed polygon `points`.
fn area(points: &[Point]) -> f64 {
    let next = points.iter().skip(1).chain(points.first());
    let twice: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    twice.abs() / 2.0
}

/// The point halfway along a line or an arc.
fn middle(segment: &Segment) -> Option<Point> {
    match *segment {
        Segment::Line { from, to } => Some(Point {
            x: (from.x + to.x) / 2.0,
            y: (from.y + to.y) / 2.0,
        }),
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => {
            let half = segment.sweep_deg()? / 2.0;
            Some(on_circle(center, radius, start_deg + half))
        }
    }
}

/// What a round pen `width` wide covers along `segment`, as contours whose union it is.
fn stroke(segment: &Segment, width: f64) -> Result<Vec<Contour>, String> {
    // A whole circle goes in two halves, because a ring has a hole and a contour has none.
    let halves = match *segment {
        Segment::Arc {
            center,
            radius,
            start_deg,
            clockwise,
            ..
        } if segment.sweep_deg().is_some_and(|s| s.abs() >= 360.0) => {
            let half = |start_deg: f64| Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg: start_deg + 180.0,
                clockwise,
            };
            vec![half(start_deg), half(start_deg + 180.0)]
        }
        _ => vec![segment.clone()],
    };
    if let Segment::Line { from, to } = *segment {
        if (to.x - from.x).hypot(to.y - from.y) < 1e-9 {
            return Ok(vec![circle(from, width / 2.0)]);
        }
    }
    let mut pieces = Vec::new();
    for half in halves {
        // The side is not used: only the shape is.
        let drawn = MaskOpening::stroke(Side::Top, half, width).map_err(|e| e.to_string())?;
        pieces.extend(drawn.into_iter().map(|piece| piece.contour));
    }
    Ok(pieces)
}

/// A board cutout grown by `by` on every side, as contours whose union is the grown shape: a
/// round cutout (arcs about one center, one radius, a whole turn) as one larger circle; any other
/// as the cutout itself and, along each straight piece of its edge (arcs cut as in [`flatten`]),
/// a capsule reaching `by` to either side, round at both ends.
fn grown(cutout: &Contour, by: f64) -> Vec<Contour> {
    if let Some((center, radius)) = round(cutout) {
        return vec![circle(center, radius + by)];
    }
    let points = flatten(cutout);
    let next = points.iter().skip(1).chain(points.first());
    let mut out = vec![cutout.clone()];
    out.extend(
        points
            .iter()
            .zip(next)
            .filter_map(|(&a, &b)| capsule(a, b, by)),
    );
    out
}

/// The center and radius when every segment of `c` is an arc about one center with one radius
/// (to 1e-9 mm) and the arcs make a whole turn.
fn round(c: &Contour) -> Option<(Point, f64)> {
    let mut first: Option<(Point, f64)> = None;
    let mut turn = 0.0;
    for s in &c.segments {
        let Segment::Arc { center, radius, .. } = *s else {
            return None;
        };
        let same = |(p, r): (Point, f64)| {
            (p.x - center.x).abs() < 1e-9
                && (p.y - center.y).abs() < 1e-9
                && (r - radius).abs() < 1e-9
        };
        match first {
            None => first = Some((center, radius)),
            Some(f) if same(f) => {}
            Some(_) => return None,
        }
        turn += s.sweep_deg().unwrap_or(0.0).abs();
    }
    first.filter(|_| (turn - 360.0).abs() < 1e-6)
}

/// The points within `by` of the segment `a`-`b`: two straight sides and a half circle at each
/// end, counter-clockwise. `None` for a segment of no length.
fn capsule(a: Point, b: Point, by: f64) -> Option<Contour> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.hypot(dy);
    if length <= 0.0 || by <= 0.0 {
        return None;
    }
    let deg = dy.atan2(dx).to_degrees();
    let (nx, ny) = (-dy / length * by, dx / length * by);
    let at = |p: Point, sx: f64, sy: f64| Point {
        x: p.x + sx,
        y: p.y + sy,
    };
    let half = |center: Point, start_deg: f64| Segment::Arc {
        center,
        radius: by,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    Some(Contour {
        segments: vec![
            Segment::Line {
                from: at(a, -nx, -ny),
                to: at(b, -nx, -ny),
            },
            half(b, deg - 90.0),
            Segment::Line {
                from: at(b, nx, ny),
                to: at(a, nx, ny),
            },
            half(a, deg + 90.0),
        ],
    })
}

/// The smallest and largest x and y of `points`.
fn bounds(points: &[Point]) -> (f64, f64, f64, f64) {
    points.iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
    )
}

/// Bounds moved out by `by` on every side.
fn widen(b: (f64, f64, f64, f64), by: f64) -> (f64, f64, f64, f64) {
    (b.0 - by, b.1 - by, b.2 + by, b.3 + by)
}

/// Whether `p` lies more than `by` outside the bounds.
fn beyond(b: (f64, f64, f64, f64), p: Point, by: f64) -> bool {
    let b = widen(b, by);
    p.x < b.0 || p.y < b.1 || p.x > b.2 || p.y > b.3
}

/// Whether two bounds overlap.
fn overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
}

/// Whether `p` lies inside the closed polygon `points` (even-odd rule).
fn contains(points: &[Point], p: Point) -> bool {
    let mut inside = false;
    let next = points.iter().skip(1).chain(points.first());
    for (a, b) in points.iter().zip(next) {
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// The shortest distance from `p` to the edge of the closed polygon `points`.
fn distance(points: &[Point], p: Point) -> f64 {
    let next = points.iter().skip(1).chain(points.first());
    points
        .iter()
        .zip(next)
        .map(|(a, b)| {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a.x + t * dx - p.x).hypot(a.y + t * dy - p.y)
        })
        .fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stack with the one plane Layer 1, and the net GND.
    fn one_plane() -> CopperLayers {
        let board = Properties::parse(
            b"|V9_STACK_LAYER0_NAME=Top Layer|V9_STACK_LAYER0_COPTHICK=1.4mil\
              |V9_STACK_LAYER1_NAME=Layer 1|V9_STACK_LAYER1_COPTHICK=1.4mil\
              |V9_STACK_LAYER2_NAME=Bottom Layer|V9_STACK_LAYER2_COPTHICK=1.4mil\
              |V9_STACK_LAYER0_LAYERID=16777217|V9_STACK_LAYER1_LAYERID=16842753\
              |V9_STACK_LAYER2_LAYERID=16842751\
              |LAYER1NAME=Top Layer|LAYER39NAME=Layer 1|LAYER32NAME=Bottom Layer\
              |LAYER74NAME=Multi-Layer",
        );
        let mut layers = CopperLayers::new(&board);
        layers.nets = vec!["GND".into()];
        layers
    }

    /// A `/Polygons6/Data` record of a region over (0, 0) to (50, 30) of Layer 1, on GND when
    /// `net` is given.
    fn region_record(net: Option<&str>) -> Vec<u8> {
        let mut text = "|POLYGONTYPE=Split Plane|LAYER=PLANE1\
                    |KIND0=0|VX0=0mil|VY0=0mil|KIND1=0|VX1=1968.5mil|VY1=0mil\
                    |KIND2=0|VX2=1968.5mil|VY2=1181.1mil|KIND3=0|VX3=0mil|VY3=1181.1mil\
                    |KIND4=0|VX4=0mil|VY4=0mil"
            .to_string();
        if net.is_some() {
            text.push_str("|NET=0");
        }
        let mut data = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        data.extend_from_slice(text.as_bytes());
        data
    }

    /// The holes cut in a plane Layer 1 over (0, 0) to (50, 30) of the net `net` (no net:
    /// `None`) by `drills`, with Altium's default rules, and the notes on slot or square holes.
    fn plane_with(net: Option<&str>, drills: &[Drill]) -> (Vec<Contour>, Vec<Note>) {
        let (layers, data) = (one_plane(), region_record(net));
        let mut notes = Vec::new();
        let rules = rules(None, &mut notes).unwrap();
        let planes = read(&data, &layers, &[], drills, &[], &rules, &mut notes).unwrap();
        let [CopperItem::Region { holes, .. }] = planes.copper.as_slice() else {
            panic!("{:?}", planes.copper);
        };
        notes.retain(|n| n.message.contains("slot or square"));
        (holes.clone(), notes)
    }

    fn pad_drill(at: Point, hole: Hole, net: Option<&str>) -> Drill {
        Drill {
            at,
            hole,
            net: net.map(String::from),
            of: DrillOf::Pad("Free-S".into()),
            span: None,
        }
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
    }

    /// A plane whose regions have no `NET` key is named in one Warning, and a GND via is cleared
    /// from it, not joined: 0.3 across plus twice 0.508. With one region on a net, no Warning.
    #[test]
    fn a_plane_that_names_no_net_is_named_in_a_warning() {
        let via = Drill {
            at: p(20.0, 15.0),
            hole: Hole::Round { diameter: 0.3 },
            net: Some("GND".into()),
            of: DrillOf::Via,
            span: None,
        };
        let read_nets = |nets: &[Option<&str>]| {
            let data: Vec<u8> = nets.iter().flat_map(|&net| region_record(net)).collect();
            let mut notes = Vec::new();
            let rules = rules(None, &mut notes).unwrap();
            let drills = std::slice::from_ref(&via);
            let planes = read(&data, &one_plane(), &[], drills, &[], &rules, &mut notes).unwrap();
            notes.retain(|n| n.message.contains("name no net"));
            (planes.copper, notes)
        };
        let (copper, notes) = read_nets(&[None]);
        let [CopperItem::Region { net, holes, .. }] = copper.as_slice() else {
            panic!("{copper:?}");
        };
        assert_eq!(net, &None);
        assert_eq!(holes, &[circle(p(20.0, 15.0), 0.15 + DEFAULT_CLEARANCE)]);
        let [note] = notes.as_slice() else {
            panic!("{notes:?}");
        };
        assert_eq!(note.severity, Severity::Warning);
        assert_eq!(
            note.message,
            "1 internal plane(s) name no net in the file: Layer 1. Their split-plane regions are \
             read without a net, and vias and pads are cleared from them, not joined; to join \
             them, set each plane's net in Altium and save the board"
        );
        for nets in [&[Some("GND")][..], &[Some("GND"), None]] {
            assert!(read_nets(nets).1.is_empty(), "{nets:?}");
        }
    }

    /// The plane lies between the outer layers, but is listed after them (top 0, bottom 1, plane
    /// 2): a via through both outer layers passes it, and so does one that ends on it.
    #[test]
    fn a_blind_via_cuts_only_the_planes_its_span_reaches() {
        let via = |span| Drill {
            at: p(20.0, 15.0),
            hole: Hole::Round { diameter: 0.3 },
            net: None,
            of: DrillOf::Via,
            span,
        };
        assert_eq!(one_plane().plane_index(39), Some(2));
        for span in [None, Some((0, 1)), Some((0, 2)), Some((1, 2))] {
            assert_eq!(plane_with(None, &[via(span)]).0.len(), 1, "{span:?}");
        }
        for span in [(0, 0), (1, 1)] {
            assert!(plane_with(None, &[via(Some(span))]).0.is_empty());
        }
    }

    #[test]
    fn rule_records_with_too_many_fields_are_refused() {
        let with = |fields: usize| rule(0, &"|A=".repeat(fields));
        assert_eq!(rule_records(&with(MAX_RULE_FIELDS)).unwrap().len(), 1);
        let error = rule_records(&with(MAX_RULE_FIELDS + 1)).unwrap_err();
        assert!(error.contains("a rule has more than"), "{error}");
        let many = with(MAX_RULE_FIELDS).repeat(MAX_ALL_RULE_FIELDS / MAX_RULE_FIELDS + 1);
        let error = rule_records(&many).unwrap_err();
        assert!(error.contains("the rules have more than"), "{error}");
    }

    #[test]
    fn a_relief_of_no_size_cuts_nothing() {
        assert!(relief(p(0.0, 0.0), 0.0, 0.0, 0.0).is_empty());
        assert!(relief(p(0.0, 0.0), 0.5, 0.5, 0.2).is_empty());
        assert_eq!(relief(p(0.0, 0.0), 0.5, 0.8, 0.2).len(), 4);
    }

    #[test]
    fn region_outlines_with_too_many_corners_are_refused() {
        let data = region_record(None).repeat(3);
        let mut notes = Vec::new();
        let rules = rules(None, &mut notes).unwrap();
        for (corners, fits) in [(12, true), (11, false)] {
            let work = Work {
                segments: MAX_HOLE_SEGMENTS,
                tests: MAX_EDGE_TESTS,
                corners,
            };
            let read = read_within(&data, &one_plane(), &[], &[], &[], &rules, work, &mut notes);
            assert_eq!(read.is_ok(), fits, "{corners}");
        }
    }

    #[test]
    fn a_round_hole_is_cleared_by_a_larger_circle() {
        let drill = pad_drill(p(20.0, 15.0), Hole::Round { diameter: 0.9 }, None);
        let (holes, notes) = plane_with(None, &[drill]);
        assert_eq!(holes, [circle(p(20.0, 15.0), 0.45 + DEFAULT_CLEARANCE)]);
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// Altium's flash for a 0.6 x 1.4 slot at 45 degrees: an oval 2.416 x 1.616 at 45 degrees,
    /// its round ends 1.616 across about points 0.28284 from the center in x and y.
    #[test]
    fn a_slot_is_cleared_by_a_grown_slot_at_its_turn() {
        let slot = Hole::Slot {
            width: 0.6,
            length: 1.4,
            rotation_deg: 45.0,
        };
        let (holes, notes) = plane_with(None, &[pad_drill(p(10.0, 15.0), slot, None)]);
        assert!(notes.is_empty(), "{notes:?}");
        let [hole] = holes.as_slice() else {
            panic!("{holes:?}");
        };
        let arcs: Vec<(Point, f64)> = hole
            .segments
            .iter()
            .filter_map(|s| match *s {
                Segment::Arc { center, radius, .. } => Some((center, radius)),
                Segment::Line { .. } => None,
            })
            .collect();
        let d = 0.4 / 2f64.sqrt();
        assert_eq!(hole.segments.len(), 4, "{hole:?}");
        assert_eq!(arcs.len(), 2, "{hole:?}");
        for ((center, radius), want) in arcs
            .iter()
            .zip([p(10.0 + d, 15.0 + d), p(10.0 - d, 15.0 - d)])
        {
            assert!(close(*center, want), "{center:?}");
            assert!((radius - 0.808).abs() < 1e-9, "{radius}");
        }
    }

    /// Altium's flash for a square of side 0.7: a square 1.716 across with sharp corners. Turned
    /// 45 degrees its corners lie on the axes.
    #[test]
    fn a_square_hole_is_cleared_by_a_larger_sharp_square_at_its_turn() {
        for (turn, corner) in [
            (0.0, p(-0.858, -0.858)),
            (45.0, p(0.0, -0.858 * 2f64.sqrt())),
        ] {
            let square = Hole::Square {
                side: 0.7,
                rotation_deg: turn,
            };
            let (holes, notes) = plane_with(None, &[pad_drill(p(10.0, 15.0), square, None)]);
            assert!(notes.is_empty(), "{notes:?}");
            let [hole] = holes.as_slice() else {
                panic!("{holes:?}");
            };
            assert_eq!(hole.segments.len(), 4, "{hole:?}");
            let Some(&Segment::Line { from, to }) = hole.segments.first() else {
                panic!("{hole:?}");
            };
            assert!(close(from, p(10.0 + corner.x, 15.0 + corner.y)), "{from:?}");
            assert!(((to.x - from.x).hypot(to.y - from.y) - 1.716).abs() < 1e-9);
            assert!(hole
                .segments
                .iter()
                .all(|s| matches!(s, Segment::Line { .. })));
        }
    }

    /// A hole outside the region is cut when its grown shape can reach it: a square's corner
    /// reaches farther than its side.
    #[test]
    fn a_hole_beside_the_region_is_cleared_when_its_clearance_reaches_it() {
        let square = Hole::Square {
            side: 0.7,
            rotation_deg: 45.0,
        };
        let near = pad_drill(p(-1.2, 15.0), square, None);
        let far = pad_drill(p(-1.3, 15.0), square, None);
        assert_eq!(plane_with(None, &[near]).0.len(), 1);
        assert!(plane_with(None, &[far]).0.is_empty());
    }

    /// No board shows the relief of a slot on its own net's plane: it stays round, and an Info
    /// note names the pad. A round via beside it is not named.
    #[test]
    fn a_plane_names_the_slots_it_gives_a_round_relief() {
        let slot = Hole::Slot {
            width: 0.8,
            length: 2.2,
            rotation_deg: 0.0,
        };
        let drills = [
            pad_drill(p(10.0, 15.0), slot, Some("GND")),
            pad_drill(p(20.0, 15.0), Hole::Round { diameter: 0.3 }, Some("GND")),
        ];
        let (holes, notes) = plane_with(Some("GND"), &drills);
        assert_eq!(holes.len(), 8, "{holes:?}");
        let [note] = notes.as_slice() else {
            panic!("{notes:?}");
        };
        assert_eq!(note.severity, Severity::Info);
        assert_eq!(
            note.message,
            "1 pad(s) with a slot or square hole join a plane of their own net by a round thermal \
             relief about the slot's length or the square's diagonal: the slot at (10.000, 15.000)"
        );
    }

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        let c = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
        Contour {
            segments: (0..4)
                .map(|i| Segment::Line {
                    from: c[i],
                    to: c[(i + 1) % 4],
                })
                .collect(),
        }
    }

    /// A `/Polygons6/Data` record of a rectangle on Internal Plane 1 with net `net`.
    fn split_record((x0, y0, x1, y1): (f64, f64, f64, f64), net: usize) -> Vec<u8> {
        let mut text = format!("|POLYGONTYPE=Split Plane|LAYER=PLANE1|NET={net}");
        for (i, (x, y)) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
            .into_iter()
            .enumerate()
        {
            let (x, y) = (x / 0.0254, y / 0.0254);
            text.push_str(&format!("|KIND{i}=0|VX{i}={x:.6}mil|VY{i}={y:.6}mil"));
        }
        let mut data = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        data.extend_from_slice(text.as_bytes());
        data
    }

    /// The contour and holes of each region of `data`, on a board whose nets are GND and 3V3.
    fn regions_of(
        data: &[u8],
        lines: &[PlaneLine],
        drills: &[Drill],
        rules: &Rules,
    ) -> (Vec<(Contour, Vec<Contour>)>, Vec<Note>) {
        let mut layers = CopperLayers::new(&Properties::parse(
            b"|V9_STACK_LAYER0_NAME=Layer 1|V9_STACK_LAYER0_COPTHICK=1.4mil|LAYER39NAME=Layer 1\
              |V9_STACK_LAYER0_LAYERID=16842753",
        ));
        layers.nets = vec!["GND".into(), "3V3".into()];
        let mut notes = Vec::new();
        let planes = read(data, &layers, lines, drills, &[], rules, &mut notes).unwrap();
        let regions = planes
            .copper
            .into_iter()
            .map(|c| match c {
                CopperItem::Region { contour, holes, .. } => (contour, holes),
                other => panic!("{other:?}"),
            })
            .collect();
        (regions, notes)
    }

    /// Whether the region has copper at `at`.
    fn copper_at((contour, holes): &(Contour, Vec<Contour>), at: Point) -> bool {
        contains(&flatten(contour), at) && !holes.iter().any(|h| contains(&flatten(h), at))
    }

    fn line(from: Point, to: Point) -> PlaneLine {
        PlaneLine {
            layer: 0,
            segment: Segment::Line { from, to },
            width: 0.5,
        }
    }

    /// GND over (0, 0) to (50, 30), and in it 3V3 inside four split lines 0.5 wide along
    /// (20, 10) to (30, 20), its outline 0.002 inside the lines as Altium saves it. GND ends at
    /// the outer edge of the lines, 0.25 out, and nothing of it is left inside them.
    #[test]
    fn a_split_inside_a_split_is_cut_out_of_the_outer_one() {
        let mut data = split_record((0.0, 0.0, 50.0, 30.0), 0);
        data.extend(split_record((20.252, 10.252, 29.748, 19.748), 1));
        let c = [p(20.0, 10.0), p(30.0, 10.0), p(30.0, 20.0), p(20.0, 20.0)];
        let mut lines: Vec<PlaneLine> = (0..4).map(|i| line(c[i], c[(i + 1) % 4])).collect();
        // A line whose middle lies on no copper changes nothing.
        lines.push(line(p(60.0, 0.0), p(60.0, 30.0)));
        let rules = rules(None, &mut Vec::new()).unwrap();
        let (regions, notes) = regions_of(&data, &lines, &[], &rules);
        let [outer, inner] = regions.as_slice() else {
            panic!("{regions:?}");
        };
        assert!(inner.1.is_empty(), "{:?}", inner.1);
        for (gnd, supply, at) in [
            (true, false, p(19.749, 15.0)),
            (false, false, p(19.751, 15.0)),
            (false, false, p(20.249, 15.0)),
            (false, false, p(20.251, 15.0)),
            (false, true, p(20.253, 15.0)),
            (false, true, p(25.0, 15.0)),
            (false, true, p(25.0, 19.747)),
            (false, false, p(25.0, 19.749)),
            (false, false, p(25.0, 20.249)),
            (true, false, p(25.0, 20.251)),
        ] {
            assert_eq!(copper_at(outer, at), gnd, "GND at {at:?}");
            assert_eq!(copper_at(inner, at), supply, "3V3 at {at:?}");
        }
        for want in [
            "1 split-plane region(s) that lie inside another one are cut out of it",
            "4 split line(s) that lie on the copper of a split-plane region are cut out of it",
        ] {
            assert!(notes.iter().any(|n| n.message == want), "{notes:?}");
        }
        assert!(notes.iter().all(|n| n.severity == Severity::Info));
    }

    /// With no split line around it, the inner region still cannot touch the outer one, which
    /// keeps the plane clearance (0.508) from it, and a warning says so.
    #[test]
    fn an_inner_split_without_lines_keeps_the_plane_clearance() {
        let mut data = split_record((20.0, 10.0, 30.0, 20.0), 1);
        data.extend(split_record((0.0, 0.0, 50.0, 30.0), 0));
        let rules = rules(None, &mut Vec::new()).unwrap();
        let (regions, notes) = regions_of(&data, &[], &[], &rules);
        let [inner, outer] = regions.as_slice() else {
            panic!("{regions:?}");
        };
        assert!(inner.1.is_empty());
        assert!(copper_at(outer, p(19.491, 15.0)));
        assert!(!copper_at(outer, p(19.493, 15.0)));
        assert!(!copper_at(outer, p(25.0, 15.0)));
        assert!(notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.contains("no split line")));
    }

    /// A split drawn as a whole circle about (25, 15), radius 5 and 0.5 wide.
    #[test]
    fn a_split_line_may_be_an_arc() {
        let ring = PlaneLine {
            layer: 0,
            segment: Segment::Arc {
                center: p(25.0, 15.0),
                radius: 5.0,
                start_deg: 0.0,
                end_deg: 360.0,
                clockwise: false,
            },
            width: 0.5,
        };
        let pieces = stroke(&ring.segment, ring.width).unwrap();
        let covered = |q: Point| pieces.iter().any(|c| contains(&flatten(c), q));
        for (inside, x) in [(false, 4.74), (true, 4.76), (true, 5.24), (false, 5.26)] {
            for deg in [0.0, 90.0, 180.0, 270.0] {
                assert_eq!(
                    covered(on_circle(p(25.0, 15.0), x, deg)),
                    inside,
                    "{x} {deg}"
                );
            }
        }
        assert_eq!(
            stroke(
                &Segment::Line {
                    from: p(1.0, 1.0),
                    to: p(1.0, 1.0)
                },
                0.5
            )
            .unwrap(),
            [circle(p(1.0, 1.0), 0.25)]
        );
    }

    /// A rule with a relief for pads and a direct connection for vias, and a via with a 0.300
    /// hole 0.600 from another net's 0.300 via, whose gap (0.254 from its hole) reaches to 0.196
    /// from the first via's center. The plane joins the via all around, so the gap beside it
    /// cannot cut it off, as it could cut the spokes of a relief. A pad of the same net keeps
    /// its relief: air from 0.450 + 0.125 to 0.450 + 0.250.
    #[test]
    fn a_via_beside_a_gap_joins_directly_by_the_rule_for_vias() {
        let data = rule(
            0x31,
            "|RULEKIND=PlaneClearance|SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|CLEARANCE=10mil",
        );
        let connect = "|RULEKIND=PlaneConnect|SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All\
                       |PAD.PLANECONNECTSTYLE=Relief|PAD.RELIEFEXPANSION=4.9213mil\
                       |PAD.RELIEFENTRIES=4|PAD.RELIEFCONDUCTORWIDTH=4.9213mil\
                       |PAD.RELIEFAIRGAP=4.9213mil|VIA.PLANECONNECTSTYLE=Direct\
                       |VIA.RELIEFEXPANSION=20mil|VIA.RELIEFENTRIES=4\
                       |VIA.RELIEFCONDUCTORWIDTH=10mil|VIA.RELIEFAIRGAP=10mil";
        let mut notes = Vec::new();
        let rules = rules(Some(&[data, rule(0x32, connect)].concat()), &mut notes).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let via = |x: f64, net: &str| Drill {
            at: p(x, 15.0),
            hole: Hole::Round { diameter: 0.3 },
            net: Some(net.into()),
            of: DrillOf::Via,
            span: None,
        };
        let pad = Drill {
            at: p(30.0, 15.0),
            hole: Hole::Round { diameter: 0.9 },
            net: Some("GND".into()),
            of: DrillOf::ComponentPad,
            span: None,
        };
        let (regions, _) = regions_of(
            &split_record((0.0, 0.0, 50.0, 30.0), 0),
            &[],
            &[via(10.0, "GND"), via(10.6, "3V3"), pad],
            &rules,
        );
        let plane = &regions[0];
        for deg in [0.0, 45.0, 90.0, 180.0, 270.0] {
            assert!(copper_at(plane, on_circle(p(10.0, 15.0), 0.151, deg)));
        }
        assert!(copper_at(plane, p(10.195, 15.0)));
        assert!(!copper_at(plane, p(10.197, 15.0)));
        for (copper, r) in [(true, 0.574), (false, 0.576), (false, 0.699), (true, 0.701)] {
            assert_eq!(copper_at(plane, p(30.0 + r, 15.0)), copper, "{r}");
        }
        // Four pieces of air at the pad and the one gap round the other net's via.
        assert_eq!(plane.1.len(), 5);
    }

    /// A pad with a 1.000 hole, whatever its shape on the outer layers, on a plane of another
    /// net: the plane keeps 0.200 from the hole. The pad has no copper on the plane (see
    /// `copper.rs`), so its corner, 1.061 from the center of a 1.500 square, is nothing the plane
    /// has to keep away from.
    #[test]
    fn a_pad_of_another_net_is_cleared_from_its_hole() {
        let data = rule(
            0x31,
            "|RULEKIND=PlaneClearance|SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All\
             |CLEARANCE=7.874016mil",
        );
        let rules = rules(Some(&data), &mut Vec::new()).unwrap();
        let drill = Drill {
            at: p(20.0, 15.0),
            hole: Hole::Round { diameter: 1.0 },
            net: Some("3V3".into()),
            of: DrillOf::ComponentPad,
            span: None,
        };
        let data = split_record((0.0, 0.0, 50.0, 30.0), 0);
        let (regions, _) = regions_of(&data, &[], &[drill], &rules);
        let [hole] = regions[0].1.as_slice() else {
            panic!("{regions:?}");
        };
        let (center, radius) = round(hole).unwrap();
        assert!(close(center, p(20.0, 15.0)));
        assert!((radius - 0.7).abs() < 0.001, "{radius}");
    }

    #[test]
    fn a_round_cutout_grows_into_one_larger_circle() {
        let pieces = grown(&circle(p(46.5, 5.5), 1.5), 0.508);
        assert_eq!(pieces.len(), 1);
        assert_eq!(round(&pieces[0]), Some((p(46.5, 5.5), 2.008)));
    }

    #[test]
    fn a_square_cutout_grows_by_a_capsule_along_each_edge() {
        let cutout = square(10.0, 10.0, 12.0, 12.0);
        assert_eq!(round(&cutout), None);
        let pieces = grown(&cutout, 0.5);
        // The cutout itself and four capsules.
        assert_eq!(pieces.len(), 5);
        assert_eq!(pieces[0], cutout);
        // Every point of every capsule lies within 0.5 (to 1e-9) of the cutout's edge, and the
        // capsules reach 0.5 out: the grown square spans 9.5 to 12.5.
        let edge = flatten(&cutout);
        let mut reach = (f64::INFINITY, f64::NEG_INFINITY);
        for piece in &pieces[1..] {
            for q in flatten(piece) {
                assert!(distance(&edge, q) <= 0.5 + 1e-9, "{q:?}");
                reach = (reach.0.min(q.x), reach.1.max(q.x));
            }
        }
        assert!(
            (reach.0 - 9.5).abs() < 1e-9 && (reach.1 - 12.5).abs() < 1e-9,
            "{reach:?}"
        );
    }

    #[test]
    fn a_segment_of_no_length_gives_no_capsule() {
        assert_eq!(capsule(p(1.0, 1.0), p(1.0, 1.0), 0.5), None);
        assert_eq!(capsule(p(1.0, 1.0), p(2.0, 1.0), 0.0), None);
    }

    fn rule(kind_code: u16, text: &str) -> Vec<u8> {
        let mut out = kind_code.to_le_bytes().to_vec();
        out.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
        out.extend(text.as_bytes());
        out
    }

    #[test]
    fn a_negative_plane_clearance_is_noted() {
        let data = rule(
            0x31,
            "|RULEKIND=PlaneClearance|SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All\
             |CLEARANCE=-11.811mil",
        );
        let mut notes = Vec::new();
        rules(Some(&data), &mut notes).unwrap();
        assert!(
            notes
                .iter()
                .any(|n| n.message.contains("negative value, -0.300 mm")),
            "{notes:?}"
        );
    }

    #[test]
    fn the_board_wide_rules_are_read_and_narrower_ones_noted() {
        let mut data = rule(
            0x31,
            "|RULEKIND=PlaneClearance|ENABLED=TRUE|PRIORITY=1|SCOPE1EXPRESSION=All\
             |SCOPE2EXPRESSION=All|CLEARANCE=11.811mil",
        );
        data.extend(rule(
            0x32,
            "|RULEKIND=PlaneConnect|ENABLED=TRUE|PRIORITY=1|SCOPE1EXPRESSION=All\
             |SCOPE2EXPRESSION=All|PLANECONNECTSTYLE=Relief|RELIEFEXPANSION=20mil\
             |RELIEFENTRIES=4|RELIEFCONDUCTORWIDTH=10mil|RELIEFAIRGAP=10mil",
        ));
        data.extend(rule(
            0x31,
            "|RULEKIND=PlaneClearance|ENABLED=TRUE|PRIORITY=2|SCOPE1EXPRESSION=InNet('GND')\
             |SCOPE2EXPRESSION=All|CLEARANCE=40mil",
        ));
        let mut notes = Vec::new();
        let r = rules(Some(&data), &mut notes).unwrap();
        assert!((r.clearance - 0.3).abs() < 1e-4, "{r:?}");
        assert_eq!(
            r.connect,
            Connect::Relief {
                expansion: 20.0 * 0.0254,
                air_gap: 10.0 * 0.0254,
                width: 10.0 * 0.0254,
            }
        );
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0]
            .message
            .contains("1 plane rule(s) for some objects"));
    }

    /// plane-polygon-connect's rules: Direct for Free-D (priority 2), NoConnect for Free-N (1)
    /// and the board-wide Relief (3); a pad takes the best rule that names it. A scope that is
    /// not read exactly (a net, a component's pad) is named in a note.
    #[test]
    fn connect_rules_for_single_free_pads_win_by_priority() {
        let connect = |priority: u32, scope: &str, style: &str, name: &str| {
            rule(
                0x32,
                &format!(
                    "|RULEKIND=PlaneConnect|NAME={name}|ENABLED=TRUE|PRIORITY={priority}\
                     |SCOPE1EXPRESSION={scope}|SCOPE2EXPRESSION=All|PLANECONNECTSTYLE={style}\
                     |RELIEFEXPANSION=20mil|RELIEFENTRIES=4|RELIEFCONDUCTORWIDTH=10mil\
                     |RELIEFAIRGAP=10mil"
                ),
            )
        };
        let mut data = connect(
            1,
            "IsPad And (Name = 'Free-N')",
            "NoConnect",
            "PlaneConnect_N",
        );
        data.extend(connect(
            2,
            "IsPad And (Name = 'Free-D')",
            "Direct",
            "PlaneConnect_D",
        ));
        data.extend(connect(3, "All", "Relief", "PlaneConnect"));
        data.extend(connect(1, "InNet('GND')", "Direct", "ByNet"));
        data.extend(connect(
            1,
            "IsPad And (Name = 'R1-1')",
            "Direct",
            "ByComponentPad",
        ));
        let mut notes = Vec::new();
        let r = rules(Some(&data), &mut notes).unwrap();
        let pad = |name: &str| r.connect_for(&DrillOf::Pad(name.into()));
        assert_eq!(pad("Free-N"), Connect::Isolated);
        assert_eq!(pad("Free-D"), Connect::Direct);
        assert!(matches!(pad("Free-R"), Connect::Relief { .. }));
        assert!(matches!(
            r.connect_for(&DrillOf::Via),
            Connect::Relief { .. }
        ));
        assert!(matches!(
            r.connect_for(&DrillOf::ComponentPad),
            Connect::Relief { .. }
        ));
        let warnings: Vec<&str> = notes
            .iter()
            .map(|n| n.message.as_str())
            .filter(|m| m.contains("for some objects"))
            .collect();
        assert_eq!(
            warnings,
            [
                "2 plane rule(s) for some objects only are not read (ByNet, ByComponentPad); the \
              board-wide rule is used for the vias and pads they name"
            ]
        );
        assert_eq!(pad_scope("IsPad And (Name = 'Free-')"), None);
        assert_eq!(
            pad_scope("IsPad And (Name = 'Free-1')").as_deref(),
            Some("Free-1")
        );
    }

    /// A rule for one pad with a worse priority than the board-wide rule loses to it.
    #[test]
    fn a_board_wide_rule_of_better_priority_wins() {
        let mut data = rule(
            0x32,
            "|RULEKIND=PlaneConnect|NAME=D|ENABLED=TRUE|PRIORITY=2\
             |SCOPE1EXPRESSION=IsPad And (Name = 'Free-D')|SCOPE2EXPRESSION=All\
             |PLANECONNECTSTYLE=Direct",
        );
        data.extend(rule(
            0x32,
            "|RULEKIND=PlaneConnect|NAME=All|ENABLED=TRUE|PRIORITY=1|SCOPE1EXPRESSION=All\
             |SCOPE2EXPRESSION=All|PLANECONNECTSTYLE=Relief",
        ));
        let mut notes = Vec::new();
        let r = rules(Some(&data), &mut notes).unwrap();
        assert!(matches!(
            r.connect_for(&DrillOf::Pad("Free-D".into())),
            Connect::Relief { .. }
        ));
    }

    /// A rule for vias only (`IsVia`) says how vias join when its priority is better than the
    /// board-wide rule's; pads keep the board-wide rule either way.
    #[test]
    fn a_connect_rule_for_vias_wins_by_priority() {
        let connect = |priority: i64, scope: &str, style: &str| {
            rule(
                0x32,
                &format!(
                    "|RULEKIND=PlaneConnect|ENABLED=TRUE|PRIORITY={priority}\
                     |SCOPE1EXPRESSION={scope}|SCOPE2EXPRESSION=All|PLANECONNECTSTYLE={style}"
                ),
            )
        };
        for (via, all, direct) in [(1, 2, true), (2, 1, false)] {
            let data = [
                connect(via, "IsVia", "Direct"),
                connect(all, "All", "Relief"),
            ]
            .concat();
            let mut notes = Vec::new();
            let r = rules(Some(&data), &mut notes).unwrap();
            assert_eq!(r.connect_for(&DrillOf::Via) == Connect::Direct, direct);
            assert!(matches!(
                r.connect_for(&DrillOf::ComponentPad),
                Connect::Relief { .. }
            ));
            assert!(!notes
                .iter()
                .any(|n| n.message.contains("some objects only")));
        }
    }

    /// Four vias of the plane's net 1 mm apart, with a rule that joins vias directly. Their rings
    /// of air would overlap and cut the copper between them; joined directly, nothing is cut.
    #[test]
    fn close_vias_joined_directly_leave_the_plane_whole() {
        let via_rule = rule(
            0x32,
            "|RULEKIND=PlaneConnect|ENABLED=TRUE|PRIORITY=1|SCOPE1EXPRESSION=IsVia\
             |SCOPE2EXPRESSION=All|PLANECONNECTSTYLE=Direct",
        );
        let all_rule = rule(
            0x32,
            "|RULEKIND=PlaneConnect|ENABLED=TRUE|PRIORITY=2|SCOPE1EXPRESSION=All\
             |SCOPE2EXPRESSION=All|PLANECONNECTSTYLE=Relief|RELIEFEXPANSION=20mil\
             |RELIEFAIRGAP=10mil|RELIEFCONDUCTORWIDTH=10mil",
        );
        let mut notes = Vec::new();
        let rules = rules(Some(&[via_rule, all_rule].concat()), &mut notes).unwrap();
        let drills: Vec<Drill> = [(10.0, 15.0), (11.0, 15.0), (10.0, 16.0), (11.0, 16.0)]
            .into_iter()
            .map(|(x, y)| Drill {
                at: p(x, y),
                hole: Hole::Round { diameter: 0.4 },
                net: Some("GND".into()),
                of: DrillOf::Via,
                span: None,
            })
            .collect();
        let (regions, _) = regions_of(
            &split_record((0.0, 0.0, 50.0, 30.0), 0),
            &[],
            &drills,
            &rules,
        );
        assert!(regions[0].1.is_empty(), "{:?}", regions[0].1);
    }

    #[test]
    fn missing_rules_fall_back_with_a_note_and_hostile_ones_are_errors() {
        let mut notes = Vec::new();
        let r = rules(None, &mut notes).unwrap();
        assert_eq!(r.clearance, DEFAULT_CLEARANCE);
        assert_eq!(r.connect, DEFAULT_CONNECT);
        assert!(notes[0].message.contains("PlaneClearance or PlaneConnect"));

        let mut notes = Vec::new();
        assert!(rules(Some(&[1, 0, 0xff, 0xff, 0xff, 0x7f]), &mut notes).is_err());
        assert!(rules(Some(&[1, 0, 9]), &mut notes).is_err());
        let bad = rule(
            0x31,
            "|RULEKIND=PlaneClearance|SCOPE1EXPRESSION=All|CLEARANCE=xmil",
        );
        assert!(rules(Some(&bad), &mut notes).is_err());
    }

    #[test]
    fn a_relief_is_four_pieces_of_ring_between_spokes_at_45_degrees() {
        let pieces = relief(p(10.0, 10.0), 0.658, 0.912, 0.254);
        assert_eq!(pieces.len(), 4);
        for piece in &pieces {
            let corners = flatten(piece);
            // Every corner lies on the inner or the outer circle.
            for c in &corners {
                let r = (c.x - 10.0).hypot(c.y - 10.0);
                assert!((r - 0.658).abs() < 1e-9 || (r - 0.912).abs() < 1e-9, "{r}");
            }
            // No corner is closer to a spoke's center line than half the spoke width.
            for c in &corners {
                for spoke in SPOKES_DEG {
                    let (s, k) = spoke.to_radians().sin_cos();
                    let (dx, dy) = (c.x - 10.0, c.y - 10.0);
                    let along = dx * k + dy * s;
                    let across = (-dx * s + dy * k).abs();
                    if along > 0.0 {
                        assert!(across > 0.127 - 1e-9, "{across}");
                    }
                }
            }
        }
        // The first piece runs from just past 45 degrees to just short of 135, outside first.
        let first = &pieces[0].segments[0];
        let Segment::Arc {
            start_deg, end_deg, ..
        } = *first
        else {
            panic!("{first:?}");
        };
        let half = (0.127f64 / 0.912).asin().to_degrees();
        assert!((start_deg - (45.0 + half)).abs() < 1e-9);
        assert!((end_deg - (135.0 - half)).abs() < 1e-9);
        // Spokes as wide as the ring leave no air.
        assert!(relief(p(0.0, 0.0), 0.1, 0.2, 1.0).is_empty());
    }

    #[test]
    fn holes_are_found_inside_and_near_a_region() {
        let square = flatten(&circle(p(0.0, 0.0), 1.0));
        assert!(contains(&square, p(0.5, 0.0)));
        assert!(!contains(&square, p(1.5, 0.0)));
        assert!((distance(&square, p(1.5, 0.0)) - 0.5).abs() < 0.01);
    }

    /// Reads `count` square plane regions over (0, 0) to (50, 30), one on top of the other, with
    /// at most `segments` held and `tests` steps.
    fn squares_within(
        count: usize,
        drills: &[Drill],
        cutouts: &[Contour],
        (segments, tests): (usize, u64),
    ) -> Result<Planes, String> {
        let layers = CopperLayers::new(&Properties::parse(
            b"|V9_STACK_LAYER0_NAME=Layer 1|V9_STACK_LAYER0_COPTHICK=1.4mil|LAYER39NAME=Layer 1\
              |V9_STACK_LAYER0_LAYERID=16842753",
        ));
        let text = "|POLYGONTYPE=Split Plane|LAYER=PLANE1\
                    |KIND0=0|VX0=0mil|VY0=0mil|KIND1=0|VX1=1968.5mil|VY1=0mil\
                    |KIND2=0|VX2=1968.5mil|VY2=1181.1mil|KIND3=0|VX3=0mil|VY3=1181.1mil\
                    |KIND4=0|VX4=0mil|VY4=0mil";
        let mut data = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        data.extend_from_slice(text.as_bytes());
        let mut notes = Vec::new();
        let rules = rules(None, &mut notes)?;
        let work = Work {
            segments,
            tests,
            corners: MAX_OUTLINE_CORNERS,
        };
        read_within(
            &data.repeat(count),
            &layers,
            &[],
            drills,
            cutouts,
            &rules,
            work,
            &mut notes,
        )
    }

    /// A round clearance is two arcs, so three regions cut by one drill hold six pieces.
    #[test]
    fn the_holes_of_all_regions_share_one_limit() {
        let drill = [pad_drill(
            p(20.0, 15.0),
            Hole::Round { diameter: 0.9 },
            None,
        )];
        let planes = squares_within(3, &drill, &[], (6, 1_000)).unwrap();
        assert_eq!(planes.copper.len(), 3);
        assert!(squares_within(3, &drill, &[], (5, 1_000)).is_err());
    }

    /// A drill far outside a region costs one step, whatever the number of the region's edges.
    #[test]
    fn a_drill_outside_a_region_s_box_costs_one_step() {
        // Six steps for two drills and three regions, nine to compare the regions.
        let drill = |x: f64| pad_drill(p(x, 15.0), Hole::Round { diameter: 0.9 }, None);
        let far = [drill(1_000.0), drill(-1_000.0)];
        let planes = squares_within(3, &far, &[], (0, 15)).unwrap();
        assert_eq!(planes.copper.len(), 3);
        assert!(squares_within(3, &far, &[], (0, 14)).is_err());
        assert!(squares_within(1, &[drill(20.0)], &[], (100, 2)).is_err());
    }

    #[test]
    fn only_a_cutout_near_a_region_is_grown() {
        let far = [circle(p(1_000.0, 15.0), 1.0)];
        let planes = squares_within(2, &[], &far, (0, 6)).unwrap();
        assert!(planes
            .copper
            .iter()
            .all(|c| matches!(c, CopperItem::Region { holes, .. } if holes.is_empty())));
        let near = [circle(p(20.0, 15.0), 1.0)];
        let planes = squares_within(1, &[], &near, (1_000, 100_000)).unwrap();
        let [CopperItem::Region { holes, .. }] = planes.copper.as_slice() else {
            panic!("{:?}", planes.copper);
        };
        assert_eq!(holes, &[circle(p(20.0, 15.0), 1.0 + DEFAULT_PULL_BACK)]);
        assert!(squares_within(1, &[], &near, (0, 100_000)).is_err());
        assert!(squares_within(1, &[], &near, (1_000, 1)).is_err());
    }

    #[test]
    fn the_best_of_two_rules_for_one_pad_wins() {
        let for_pad = |priority: u32, style: &str| {
            rule(
                0x32,
                &format!(
                    "|RULEKIND=PlaneConnect|NAME=D|ENABLED=TRUE|PRIORITY={priority}\
                     |SCOPE1EXPRESSION=IsPad And (Name = 'Free-D')|SCOPE2EXPRESSION=All\
                     |PLANECONNECTSTYLE={style}"
                ),
            )
        };
        let mut data = for_pad(2, "NoConnect");
        data.extend(for_pad(1, "Direct"));
        let r = rules(Some(&data), &mut Vec::new()).unwrap();
        assert_eq!(
            r.connect_for(&DrillOf::Pad("Free-D".into())),
            Connect::Direct
        );
    }
}
