//! What happens when validation finds something wrong inside one object of a converted board.
//!
//! One bad object must not stop a whole board. A contour that crosses itself is taken apart
//! where every fill rule gives the same area. Every other object that is not valid is left out.
//! Both get a note with the finding's code and path, and we validate again. Only the outline,
//! the layers, and the stack can refuse a board, and a valid document passes unchanged.
mod steps;

use super::copper::{contour_of, separate, untangle, Untangled, SLIVER};
use super::pours::unzone;
use super::{invalid, Limits, MAX_NAMED_FINDINGS, SOURCE_RULES};
use board_model as b;
use dutchman_board_core::{BudgetExceeded, Finding, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model as n;
use std::collections::{BTreeMap, BTreeSet};

/// The document has one board, and every path of an object starts here.
const BOARD: &str = "/boards/board";
/// The most times one document is validated. An object is repaired at most once and then left
/// out, so three validations are enough unless leaving one out makes another invalid.
const ROUNDS: usize = 4;
/// Points on each curve, as many as validation takes.
const SAMPLES: usize = 24;
const CROSSES: &str = "region.self_intersecting";
/// Millimeters: how near the last sampled point is to the first one when they are the same point,
/// as validation takes it.
const CLOSED: f64 = 0.001;

/// An object that validation can find something wrong in, by its ID. The IDs are our own and
/// hold no character that a path escapes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Object {
    Outline(usize),
    Route(String),
    Via(String),
    CopperRegion(String),
    Zone(String),
    Graphic(String),
    Text(String),
    Rule(String),
    Keepout(String),
    Variant(String),
    /// A pad of a footprint. Each component has a footprint of its own.
    Pad(String, String),
    /// A component with its footprint.
    Part(String),
}

impl Object {
    /// The object that a finding's path is in. `None` when it is about the board itself.
    fn of(path: &str) -> Option<Object> {
        let mut steps = path.strip_prefix(BOARD)?.strip_prefix('/')?.split('/');
        let (family, id) = (steps.next()?, steps.next()?.to_string());
        Some(match family {
            "boundary" => Object::Outline(id.parse().ok()?),
            "routes" => Object::Route(id),
            "vias" => Object::Via(id),
            "copper_regions" => Object::CopperRegion(id),
            "zones" => Object::Zone(id),
            "graphics" => Object::Graphic(id),
            "texts" => Object::Text(id),
            "rules" => Object::Rule(id),
            "keepouts" => Object::Keepout(id),
            "variants" => Object::Variant(id),
            "components" => Object::Part(id),
            "footprints" => match (steps.next(), steps.next()) {
                (Some("pads"), Some(pad)) => Object::Pad(id, pad.to_string()),
                _ => Object::Part(component_of(&id)),
            },
            _ => return None,
        })
    }

    /// The ID of a zone that has a saved fill.
    fn filled_zone(&self, doc: &n::Document) -> Option<n::Id> {
        let Object::Zone(id) = self else {
            return None;
        };
        let zone = doc.boards.get("board")?.zones.get(id)?;
        zone.fill.is_some().then(|| id.clone())
    }

    fn path(&self) -> String {
        match self {
            Object::Outline(i) => format!("{BOARD}/boundary/{i}"),
            Object::Route(id) => format!("{BOARD}/routes/{id}"),
            Object::Via(id) => format!("{BOARD}/vias/{id}"),
            Object::CopperRegion(id) => format!("{BOARD}/copper_regions/{id}"),
            Object::Zone(id) => format!("{BOARD}/zones/{id}"),
            Object::Graphic(id) => format!("{BOARD}/graphics/{id}"),
            Object::Text(id) => format!("{BOARD}/texts/{id}"),
            Object::Rule(id) => format!("{BOARD}/rules/{id}"),
            Object::Keepout(id) => format!("{BOARD}/keepouts/{id}"),
            Object::Variant(id) => format!("{BOARD}/variants/{id}"),
            Object::Pad(footprint, id) => format!("{BOARD}/footprints/{footprint}/pads/{id}"),
            Object::Part(id) => format!("{BOARD}/components/{id}"),
        }
    }

    /// What a person calls it, and what else goes or stays when it is left out.
    fn words(&self) -> (&'static str, &'static str) {
        match self {
            Object::Outline(_) => ("board outline", ""),
            Object::Route(_) => ("track", ""),
            Object::Via(_) => ("via", ""),
            Object::CopperRegion(_) => ("filled copper area", ""),
            // Only a zone without a saved fill is left out.
            Object::Zone(_) => (
                "copper pour",
                " It was saved without a fill, so no copper of it is left. Draw it again.",
            ),
            Object::Graphic(_) => ("drawing", ""),
            Object::Text(_) => ("text", ""),
            Object::Rule(_) => ("design rule", " Set it again in your design program."),
            Object::Keepout(_) => ("keepout", ""),
            Object::Variant(_) => ("assembly variant", ""),
            Object::Pad(..) => ("pad", ""),
            Object::Part(_) => ("part", " Its pads are left out with it."),
        }
    }
}

/// The component that has this footprint: `component-3` for `footprint-3`.
fn component_of(footprint: &str) -> String {
    footprint.replacen("footprint", "component", 1)
}

/// A contour that crosses itself and cannot be taken apart.
struct Stuck {
    /// The path of the contour that validation names.
    path: String,
    place: Option<b::Point>,
    /// How large an area the contour measures, in mm².
    size: Option<f64>,
}

impl Stuck {
    /// ` It measures about 2.0000 mm².`, or nothing.
    fn measures(&self) -> String {
        self.size.map_or(String::new(), |size| {
            format!(" Its contour measures about {size:.4} mm2.")
        })
    }
}

/// A repair, or why there is none.
type Attempt<T> = Result<T, Option<Stuck>>;

/// An outer contour and the holes in it.
type Area = (n::Path, Vec<n::Path>);

/// Makes the document of `source` valid, or refuses it. A valid document stays as it is.
pub(crate) fn settle(
    doc: &mut n::Document,
    source: &b::Board,
    limits: &mut Limits,
) -> Result<(), Refusal> {
    // The repaired objects. Their notes wait here, because an object may still be left out.
    let mut repaired: BTreeMap<Object, Vec<Note>> = BTreeMap::new();
    for round in 1..=ROUNDS {
        let findings = n::validate(doc, limits.budget)?;
        if findings.is_empty() {
            break;
        }
        let mut objects: BTreeMap<Object, Vec<&Finding>> = BTreeMap::new();
        let mut board: Vec<&Finding> = Vec::new();
        for finding in &findings {
            match Object::of(&finding.path) {
                Some(object) => objects.entry(object).or_default().push(finding),
                None => board.push(finding),
            }
        }
        if !board.is_empty() {
            return Err(refused(&board));
        }
        if round == ROUNDS {
            return Err(refused(&findings.iter().collect::<Vec<_>>()));
        }
        for (object, found) in objects {
            limits.check(1, doc)?;
            // A zone with saved copper gives up the zone and keeps that copper. One without has only
            // its outline, so we repair that.
            if let Some(id) = object.filled_zone(doc) {
                let Some(board) = doc.boards.get_mut("board") else {
                    return Err(refused(&found));
                };
                let Some(pieces) = unzone(board, source, &id, &mut limits.work)? else {
                    return Err(refused(&found));
                };
                let (code, message) = if pieces == 0 {
                    (
                        "target.feature_dropped",
                        "The outline of this zone cannot make a zone, and it has no saved copper, \
                         so it is missing from the new file. Draw the zone again there.",
                    )
                } else {
                    (
                        "target.intent_flattened",
                        "The outline or saved copper of this zone cannot make a zone, so the new \
                         file holds the copper as plain shapes. You cannot fill it again there. \
                         Draw the zone again if you need to.",
                    )
                };
                let note = Note::new(code, Stage::Encode, message);
                doc.notes.push(note.with_path(object.path()));
                continue;
            }
            let attempt = if repaired.contains_key(&object) {
                Err(None)
            } else {
                mend(doc, source, &object, &found, &mut limits.work)?
            };
            let stuck = match attempt {
                Ok(notes) => {
                    repaired.insert(object, notes);
                    continue;
                }
                Err(stuck) => stuck,
            };
            if let Object::Outline(i) = object {
                return Err(outline_refusal(doc, i, &found, stuck, &mut limits.work)?);
            }
            repaired.remove(&object);
            limits.work.spend(search_work(doc, &object))?;
            leave_out(doc, &object, &found, stuck);
        }
    }
    doc.notes.extend(repaired.into_values().flatten());
    limits.check(0, doc)?;
    Ok(())
}

fn refused(findings: &[&Finding]) -> Refusal {
    let named = findings.get(..MAX_NAMED_FINDINGS).unwrap_or(findings);
    invalid(format!(
        "neutral adapter validation: {} findings, first {named:?}",
        findings.len()
    ))
}

/// ` near (1.0000, 2.0000) mm`, or nothing.
pub(crate) fn near(place: Option<b::Point>) -> String {
    // Adding zero turns a negative zero into zero.
    let round = |v: f64| (v * 1e4).round() / 1e4 + 0.0;
    place.map_or(String::new(), |p| {
        format!(" near ({:.4}, {:.4}) mm", round(p.x), round(p.y))
    })
}

/// Where the points sampled along a contour cross, as validation compares them.
fn sampled_place(
    contour: &[n::CurveUse],
    work: &mut WorkMeter,
) -> Result<Option<b::Point>, BudgetExceeded> {
    work.spend((contour.len() as u64).saturating_mul(SAMPLES as u64))?;
    let place = n::crossing_place(&n::sample_path(contour, SAMPLES), work)?;
    Ok(place.map(|p| b::Point { x: p.x, y: p.y }))
}

/// Why a board without a valid outline is refused, for the person who has to correct it.
fn outline_refusal(
    doc: &n::Document,
    i: usize,
    found: &[&Finding],
    stuck: Option<Stuck>,
    work: &mut WorkMeter,
) -> Result<Refusal, BudgetExceeded> {
    let holes = format!("{}/holes/", Object::Outline(i).path());
    let hole_of = |path: &str| path.strip_prefix(&holes).map(str::to_string);
    let stuck = match (stuck, found.iter().find(|f| f.code == CROSSES)) {
        (Some(stuck), _) => stuck,
        (None, Some(finding)) => {
            let region = doc.boards.get("board").and_then(|b| b.boundary.get(i));
            let contour = region.and_then(|r| match hole_of(&finding.path) {
                Some(k) => k.parse::<usize>().ok().and_then(|k| r.holes.get(k)),
                None => Some(&r.outer),
            });
            let place = match contour {
                Some(contour) => sampled_place(contour, work)?,
                None => None,
            };
            Stuck {
                path: finding.path.clone(),
                place,
                size: None,
            }
        }
        (None, None) => return Ok(refused(found)),
    };
    let what = match hole_of(&stuck.path) {
        Some(_) => "A cutout of the board outline",
        None => "The board outline",
    };
    Ok(invalid(format!(
        "{what} crosses itself{}, so we cannot tell the shape of the board. Correct the outline \
         there, and convert the board again. ({CROSSES} at {})",
        near(stuck.place),
        stuck.path
    )))
}

/// Repairs the contours of one object, and returns the notes about them.
fn mend(
    doc: &mut n::Document,
    source: &b::Board,
    object: &Object,
    found: &[&Finding],
    work: &mut WorkMeter,
) -> Result<Attempt<Vec<Note>>, BudgetExceeded> {
    let mut repair = Repair {
        crossing: BTreeSet::new(),
        empty: BTreeSet::new(),
        outside: BTreeSet::new(),
        outline: matches!(object, Object::Outline(_)),
        added: match object {
            Object::Graphic(_) => "the drawing is filled there",
            Object::Zone(_) => "the pour covers it",
            Object::Keepout(_) => "the keepout covers it",
            _ => "copper was added there",
        },
        frame: match object {
            Object::Pad(..) => " in the pad's own frame",
            _ => "",
        },
        notes: Vec::new(),
        work,
    };
    for finding in found {
        match finding.code.as_str() {
            CROSSES => repair.crossing.insert(finding.path.clone()),
            "region.winding" | "path.empty" => repair.empty.insert(finding.path.clone()),
            // A cutout of the board outside its outline cuts nothing. In any other object a
            // crossing contour can be the reason; the next validation tells.
            "region.hole_outside" => repair.outline && repair.outside.insert(finding.path.clone()),
            _ => return Ok(Err(None)),
        };
    }
    // A crossing outline can be why a cutout seems to be outside it, so that comes first.
    if !repair.crossing.is_empty() {
        repair.outside.clear();
    }
    if repair.crossing.is_empty() && repair.empty.is_empty() && repair.outside.is_empty() {
        return Ok(Err(None));
    }
    let Some(board) = doc.boards.get_mut("board") else {
        return Ok(Err(None));
    };
    let path = object.path();
    let stuck = match object {
        Object::Outline(i) => match board.boundary.get_mut(*i) {
            Some(region) => repair.outline(region, &path)?,
            None => Err(None),
        },
        Object::CopperRegion(id) => match board.copper_regions.get_mut(id) {
            Some(item) => {
                let index = id.strip_prefix("copper-").map(str::parse::<usize>);
                let read = index.and_then(|i| source.copper.get(i.ok()?));
                repair.copper(item, &path, read)?
            }
            None => Err(None),
        },
        Object::Graphic(id) => repair.graphic(&mut board.graphics, id, &path)?,
        // The outline of a pour, and a keepout, may have several areas.
        Object::Zone(id) => match board.zones.get_mut(id) {
            Some(zone) => repair.several(&mut zone.boundary, &format!("{path}/boundary"))?,
            None => Err(None),
        },
        Object::Keepout(id) => match board.keepouts.get_mut(id) {
            Some(keepout) => repair.several(&mut keepout.regions, &format!("{path}/regions"))?,
            None => Err(None),
        },
        Object::Pad(footprint, id) => {
            let footprint = board.footprints.get_mut(footprint);
            match footprint.and_then(|f| f.pads.get_mut(id)) {
                Some(pad) => repair.pad(pad, &path)?,
                None => Err(None),
            }
        }
        _ => Err(None),
    };
    Ok(stuck.map(|()| repair.notes))
}

/// The repair of the contours of one object.
struct Repair<'a> {
    /// Paths of contours that cross themselves.
    crossing: BTreeSet<String>,
    /// Paths of contours without an area.
    empty: BTreeSet<String>,
    /// Paths of cutouts of the board that lie wholly outside its outline.
    outside: BTreeSet<String>,
    /// The board outline stays one contour, and no cutout of it is left out unless it cuts
    /// nothing.
    outline: bool,
    /// What a hole that is left out does.
    added: &'static str,
    /// The frame of the coordinates, when it is not the board's.
    frame: &'static str,
    notes: Vec<Note>,
    work: &'a mut WorkMeter,
}

impl Repair<'_> {
    fn left_out(&mut self, path: &str, message: String) {
        let note = Note::new("target.feature_dropped", Stage::Encode, message);
        self.notes.push(note.with_path(path));
    }

    fn outline(
        &mut self,
        region: &mut n::Region,
        path: &str,
    ) -> Result<Attempt<()>, BudgetExceeded> {
        let before = self.notes.len();
        // What came out as one area that validation may still find crossing: a sliver of a step
        // can be left where curves meet. We then try without the steps of the contour as it came.
        let mut doubtful = None;
        let stuck = match self.region(region, path)? {
            Ok(mut parts) if parts.len() == 1 => match parts.pop() {
                Some(part) if self.still_crosses(&part)? => {
                    doubtful = Some(part);
                    None
                }
                Some(part) => {
                    *region = part;
                    return Ok(Ok(()));
                }
                None => None,
            },
            Ok(_) => None,
            Err(stuck) => stuck,
        };
        let taken = self.notes.split_off(before);
        let smoothed = if !self.smooth(region, path)? {
            Err(stuck)
        } else {
            match self.region(region, path)? {
                Ok(mut parts) => match (parts.pop(), parts.is_empty()) {
                    (Some(part), true) => Ok(part),
                    _ => Err(None),
                },
                Err(stuck) => Err(stuck),
            }
        };
        Ok(match (smoothed, doubtful) {
            (Ok(part), _) => {
                *region = part;
                Ok(())
            }
            // The next validation decides, as it would have without this attempt.
            (Err(_), Some(part)) => {
                self.notes.truncate(before);
                self.notes.extend(taken);
                *region = part;
                Ok(())
            }
            (Err(stuck), None) => Err(stuck),
        })
    }

    /// Whether validation would find that a contour of the region crosses itself.
    fn still_crosses(&mut self, region: &n::Region) -> Result<bool, BudgetExceeded> {
        for contour in std::iter::once(&region.outer).chain(&region.holes) {
            if self.contour_crosses(contour)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether validation would find that the contour crosses itself.
    fn contour_crosses(&mut self, contour: &[n::CurveUse]) -> Result<bool, BudgetExceeded> {
        let points = self.sampled(contour)?;
        if n::crossing_place(&points, self.work)?.is_none() {
            return Ok(false);
        }
        // The last point repeats the first one, and the short edge between them may seem to cross
        // a neighbor.
        let open = match (points.first(), points.split_last()) {
            (Some(first), Some((last, open))) if first.distance(*last) <= CLOSED => open,
            _ => return Ok(true),
        };
        Ok(n::crossing_place(open, self.work)?.is_some())
    }

    /// Takes the tiniest steps out of each contour of the board that crosses itself, when it does
    /// not cross without them. False when no contour changed.
    fn smooth(&mut self, region: &mut n::Region, path: &str) -> Result<bool, BudgetExceeded> {
        let mut changed = false;
        let holes = region.holes.iter_mut().enumerate();
        let holes = holes.map(|(k, hole)| (hole, format!("{path}/holes/{k}")));
        for (contour, path) in std::iter::once((&mut region.outer, path.to_string())).chain(holes) {
            if !self.crossing.contains(path.as_str()) {
                continue;
            }
            let Some(smooth) = self.without_steps(contour, &path)? else {
                continue;
            };
            *contour = smooth;
            self.crossing.remove(path.as_str());
            changed = true;
        }
        Ok(changed)
    }

    /// The contour without the tiniest steps, with a note, when it then no longer crosses itself.
    fn without_steps(
        &mut self,
        contour: &[n::CurveUse],
        path: &str,
    ) -> Result<Option<n::Path>, BudgetExceeded> {
        // Only the steps that turn back at first, and all of them when that is not enough.
        for any in [false, true] {
            self.work.spend(contour.len() as u64)?;
            let Some(found) = steps::without(contour, any) else {
                continue;
            };
            let points = self.sampled(&found)?;
            if points.len() < 3 || n::crossing_place(&points, self.work)?.is_some() {
                continue;
            }
            let place = sampled_place(contour, self.work)?;
            let gone = contour.len().saturating_sub(found.len());
            let what = if path.contains("/holes/") {
                "A cutout of the board outline"
            } else {
                "The board outline"
            };
            let message = format!(
                "{what} crossed itself{} in steps shorter than {} mm. We took {gone} such \
                 step(s) out of it, and no part of it moved by more than {} mm.",
                near(place),
                steps::LONGEST,
                steps::LONGEST
            );
            let note = Note::new("target.setting_derived", Stage::Encode, message);
            self.notes.push(note.with_path(path));
            return Ok(Some(found));
        }
        Ok(None)
    }

    /// A filled copper area. Its holes are joined where they meet, and that step takes every
    /// contour for a simple one, so near a crossing it can lose a hole. We take the contours
    /// apart as the source gives them, and join the holes after that.
    fn copper(
        &mut self,
        item: &mut n::CopperRegion,
        path: &str,
        source: Option<&b::CopperItem>,
    ) -> Result<Attempt<()>, BudgetExceeded> {
        let Some(b::CopperItem::Region { contour, holes, .. }) = source else {
            // Copper that the source holds in another form, such as a letter of a copper text.
            return self.several(&mut item.regions, &format!("{path}/regions"));
        };
        let read = super::region(contour, holes);
        let base = if item.regions.as_slice() == std::slice::from_ref(&read) {
            format!("{path}/regions/0")
        } else {
            self.look(&read, path)?;
            if self.crossing.is_empty() && self.empty.is_empty() {
                // Only joining the holes made a crossing, so they stay as they were read.
                item.regions = vec![read];
                return Ok(Ok(()));
            }
            path.to_string()
        };
        let parts = match self.region(&read, &base)? {
            Ok(parts) => parts,
            Err(stuck) => return Ok(Err(stuck)),
        };
        let mut regions = Vec::new();
        for part in parts {
            let outer = contour_of(&part.outer);
            let holes: Option<Vec<_>> = part.holes.iter().map(|h| contour_of(h)).collect();
            let joined = match outer.zip(holes) {
                Some((outer, holes)) => separate(&outer, &holes, self.work)?,
                None => None,
            };
            let joined: Option<Vec<n::Region>> =
                joined.map(|areas| areas.iter().map(|(c, h)| super::region(c, h)).collect());
            // Joining the holes must not bring back a crossing.
            let mut sound = joined.is_some();
            for region in joined.iter().flatten() {
                sound = sound && !self.still_crosses(region)?;
            }
            match joined {
                Some(joined) if sound => regions.extend(joined),
                _ => regions.push(part),
            }
        }
        if regions.is_empty() {
            return Ok(Err(None));
        }
        item.regions = regions;
        Ok(Ok(()))
    }

    /// Finds the contours of a region that cross themselves or enclose nothing.
    fn look(&mut self, region: &n::Region, path: &str) -> Result<(), BudgetExceeded> {
        self.crossing.clear();
        self.empty.clear();
        let holes = region.holes.iter().enumerate();
        let holes = holes.map(|(k, hole)| (hole, -1.0, format!("{path}/holes/{k}")));
        let outer = (&region.outer, 1.0, format!("{path}/outer"));
        for (contour, turn, name) in std::iter::once(outer).chain(holes) {
            let points = self.sampled(contour)?;
            if n::crossing_place(&points, self.work)?.is_some() {
                // Validation names the region itself when its outer contour crosses.
                let outer = turn > 0.0;
                self.crossing.insert(if outer {
                    path.to_string()
                } else {
                    name.clone()
                });
            }
            if n::signed_area(&points) * turn <= 0.0 {
                self.empty.insert(name);
            }
        }
        Ok(())
    }

    /// A drawing has one area, so each further one becomes a drawing of its own.
    fn graphic(
        &mut self,
        graphics: &mut BTreeMap<n::Id, n::Graphic>,
        id: &str,
        path: &str,
    ) -> Result<Attempt<()>, BudgetExceeded> {
        let Some(mut item) = graphics.get(id).cloned() else {
            return Ok(Err(None));
        };
        // Each part copies the rest of the drawing, so the whole area must not stay in it.
        let empty = n::GraphicGeometry::Area {
            region: n::Region {
                outer: Vec::new(),
                holes: Vec::new(),
                fill_rule: None,
            },
        };
        let n::GraphicGeometry::Area { region } = std::mem::replace(&mut item.geometry, empty)
        else {
            return Ok(Err(None));
        };
        let parts = match self.region(&region, &format!("{path}/geometry/region"))? {
            Ok(parts) if !parts.is_empty() => parts,
            Ok(_) => return Ok(Err(None)),
            Err(stuck) => return Ok(Err(stuck)),
        };
        for (i, region) in parts.into_iter().enumerate() {
            let id = match i {
                0 => id.to_string(),
                _ => format!("{id}-part-{}", i.saturating_add(1)),
            };
            let part = n::Graphic {
                geometry: n::GraphicGeometry::Area { region },
                ..item.clone()
            };
            graphics.insert(id, part);
        }
        Ok(Ok(()))
    }

    /// Regions that are a union, each of which may become several.
    fn several(
        &mut self,
        regions: &mut Vec<n::Region>,
        path: &str,
    ) -> Result<Attempt<()>, BudgetExceeded> {
        let mut all = Vec::new();
        for (i, region) in regions.iter().enumerate() {
            match self.region(region, &format!("{path}/{i}"))? {
                Ok(parts) => all.extend(parts),
                Err(stuck) => return Ok(Err(stuck)),
            }
        }
        if all.is_empty() {
            return Ok(Err(None));
        }
        *regions = all;
        Ok(Ok(()))
    }

    /// A drawn pad shape is a union of areas. One without any area has no copper on its layer.
    fn pad(&mut self, pad: &mut n::Pad, path: &str) -> Result<Attempt<()>, BudgetExceeded> {
        for (layer, own) in &mut pad.padstack.layers {
            let n::LayerShape::Shape {
                shape: n::Shape::Custom { operations },
                ..
            } = own
            else {
                continue;
            };
            let mut parts = Vec::new();
            for (i, operation) in operations.iter().enumerate() {
                let path = format!("{path}/padstack/layers/{layer}/shape/operations/{i}/region");
                match self.region(&operation.region, &path)? {
                    Ok(regions) => {
                        parts.extend(regions.into_iter().map(|region| n::CustomOperation {
                            op: operation.op,
                            region,
                        }))
                    }
                    Err(stuck) => return Ok(Err(stuck)),
                }
            }
            if parts.is_empty() {
                *own = n::LayerShape::NoCopper;
            } else {
                *operations = parts;
            }
        }
        Ok(Ok(()))
    }

    /// A region with the contours that validation names taken apart or left out. No region is
    /// left when its outer contour encloses nothing.
    fn region(
        &mut self,
        region: &n::Region,
        path: &str,
    ) -> Result<Attempt<Vec<n::Region>>, BudgetExceeded> {
        let crosses = self.crossing.contains(path);
        let outer = format!("{path}/outer");
        if !crosses && self.empty.contains(outer.as_str()) {
            self.left_out(
                path,
                format!("This shape has no area, so it was left out ({outer})."),
            );
            return Ok(Ok(Vec::new()));
        }
        let mut holes = Vec::new();
        for (k, hole) in region.holes.iter().enumerate() {
            let path = format!("{path}/holes/{k}");
            if self.crossing.contains(path.as_str()) {
                match self.hole(hole, &path)? {
                    Ok(cut) => holes.extend(cut),
                    Err(stuck) => return Ok(Err(stuck)),
                }
            } else if self.outside.contains(path.as_str()) {
                // A cutout around the whole outline is outside it too, and it does cut. It
                // stays, so the board is refused.
                let start = self.sampled(&region.outer)?.first().copied();
                let cut = self.sampled(hole)?;
                if start.is_some_and(|p| surrounds(&cut, p)) {
                    holes.push(hole.clone());
                    continue;
                }
                let place = cut.first().map(|p| b::Point { x: p.x, y: p.y });
                let message = format!(
                    "A cutout{} lies wholly outside the board outline, so it cuts nothing and \
                     was left out.",
                    near(place)
                );
                self.left_out(&path, message);
            } else if self.empty.contains(path.as_str()) {
                let message = "This hole encloses nothing, so it was left out. It cut nothing.";
                self.left_out(&path, message.to_string());
            } else {
                holes.push(hole.clone());
            }
        }
        if !crosses {
            return Ok(Ok(vec![n::Region {
                outer: region.outer.clone(),
                holes,
                fill_rule: None,
            }]));
        }
        let outline = self.outline;
        let whole = |areas: &[Area]| {
            !outline || (areas.len() == 1 && areas.iter().all(|(_, holes)| holes.is_empty()))
        };
        Ok(match self.apart(&region.outer, path, whole)? {
            Ok(areas) => self.shared(areas, holes)?,
            Err(stuck) => Err(stuck),
        })
    }

    /// The holes that one crossing hole is. Outside a board outline, a hole that cannot be taken
    /// apart is left out.
    fn hole(
        &mut self,
        hole: &[n::CurveUse],
        path: &str,
    ) -> Result<Attempt<Vec<n::Path>>, BudgetExceeded> {
        let open = |areas: &[Area]| areas.iter().all(|(_, islands)| islands.is_empty());
        let before = self.notes.len();
        let taken = self.apart(hole, path, open)?;
        // A cutout of the board that does not come out as one hole may only have steps that
        // nobody drew. Taking it apart would leave each of them as a hole of its own.
        if self.outline && !matches!(&taken, Ok(areas) if areas.len() <= 1) {
            let apart = self.notes.split_off(before);
            if let Some(smooth) = self.without_steps(hole, path)? {
                return Ok(Ok(vec![smooth]));
            }
            self.notes.extend(apart);
        }
        Ok(match taken {
            Ok(areas) => Ok(areas.iter().map(|(cut, _)| turned(cut)).collect()),
            Err(Some(stuck)) if !self.outline => {
                let message = format!(
                    "This hole crosses itself{}{}, and we cannot tell which part of it \
                     is open. It was left out, so {}.{} ({CROSSES} at {path})",
                    near(stuck.place),
                    self.frame,
                    self.added,
                    stuck.measures()
                );
                self.left_out(path, message);
                Ok(Vec::new())
            }
            Err(stuck) => Err(stuck),
        })
    }

    /// The areas of a contour that crosses itself, with a note, if `accepts` takes them.
    fn apart(
        &mut self,
        contour: &[n::CurveUse],
        path: &str,
        accepts: impl Fn(&[Area]) -> bool,
    ) -> Result<Attempt<Vec<Area>>, BudgetExceeded> {
        // The board outline has its own way with slivers ([`Repair::outline`]).
        let (areas, left_out, overlaps, place) = match untangle(contour, !self.outline, self.work)?
        {
            Some(Untangled::Areas {
                areas,
                left_out,
                overlaps,
                place,
            }) => (Some(areas), left_out, overlaps, place),
            Some(Untangled::Unclear(place)) => (None, 0, (0, 0.0), Some(place)),
            None => (None, 0, (0, 0.0), None),
        };
        let place = match place {
            Some(place) => Some(place),
            None => sampled_place(contour, self.work)?,
        };
        let Some(mut areas) = areas.filter(|areas| accepts(areas)) else {
            let size = n::signed_area(&self.sampled(contour)?).abs();
            let path = path.to_string();
            let size = Some(size);
            return Ok(Err(Some(Stuck { path, place, size })));
        };
        let at = format!("{}{}", near(place), self.frame);
        if areas.is_empty() {
            let message = format!(
                "This contour crosses itself{at} and encloses nothing, so it was left out. \
                 ({CROSSES} at {path})"
            );
            self.left_out(path, message);
            return Ok(Ok(areas));
        }
        if !self.outline {
            areas = self.without_crossing(areas, path)?;
            if areas.is_empty() {
                return Ok(Ok(areas));
            }
        }
        let contours = areas.iter().map(|(_, holes)| holes.len().saturating_add(1));
        let contours = contours.fold(0_usize, usize::saturating_add);
        // One contour with nothing left out is the same contour: only its sampled points cross.
        if contours > 1 || left_out > 0 || overlaps.0 > 0 {
            let mut rest = match left_out {
                0 => String::new(),
                _ => format!(", and {left_out} piece(s) that enclose nothing were left out"),
            };
            if overlaps.0 > 0 {
                rest.push_str(&format!(
                    ". {} sliver(s) of {:.6} mm2 in all, no wider than {SLIVER} mm on average, \
                     that it goes around twice count once",
                    overlaps.0, overlaps.1
                ));
            }
            let message = format!(
                "This outline crosses itself{at}. It was taken apart into {contours} contour(s) \
                 that enclose the same area{rest}. ({CROSSES} at {path})"
            );
            let note = Note::new("source.recovery_applied", Stage::Encode, message);
            self.notes.push(note.with_path(path));
        }
        Ok(Ok(areas))
    }

    /// The areas without the pieces that validation would still find crossing themselves, so that
    /// such a piece does not cost the whole object. Says what went, with its size.
    fn without_crossing(
        &mut self,
        areas: Vec<Area>,
        path: &str,
    ) -> Result<Vec<Area>, BudgetExceeded> {
        // The slivers, and their area in all.
        let mut slivers = (0_usize, 0.0);
        let mut kept = Vec::new();
        for (outer, holes) in areas {
            if self.contour_crosses(&outer)? {
                let lost = "so that part was left out";
                self.lose(&outer, path, lost, &mut slivers)?;
                continue;
            }
            let mut cut = Vec::new();
            for hole in holes {
                if self.contour_crosses(&hole)? {
                    let lost = format!("so it is not open, and {}", self.added);
                    self.lose(&hole, path, &lost, &mut slivers)?;
                } else {
                    cut.push(hole);
                }
            }
            kept.push((outer, cut));
        }
        if slivers.0 > 0 {
            let message = format!(
                "{} sliver(s) of {:.6} mm2 in all, no wider than {SLIVER} mm on average, still \
                 crossed themselves after the contour was taken apart and were left out. \
                 ({CROSSES} at {path})",
                slivers.0, slivers.1
            );
            let note = Note::new("source.recovery_applied", Stage::Encode, message);
            self.notes.push(note.with_path(path));
        }
        Ok(kept)
    }

    /// One piece that still crosses itself: counted when it is a sliver, and named when not.
    fn lose(
        &mut self,
        piece: &[n::CurveUse],
        path: &str,
        lost: &str,
        slivers: &mut (usize, f64),
    ) -> Result<(), BudgetExceeded> {
        let points = self.sampled(piece)?;
        // The lobes of what crosses itself cancel in its signed area, so we add them up.
        let size = match untangle(piece, true, self.work)? {
            Some(Untangled::Areas { areas, .. }) => {
                let mut size = 0.0;
                for (outer, _) in &areas {
                    size += n::signed_area(&self.sampled(outer)?).abs();
                }
                size
            }
            _ => n::signed_area(&points).abs(),
        };
        let next = points.iter().cycle().skip(1);
        let length: f64 = points.iter().zip(next).map(|(a, b)| a.distance(*b)).sum();
        if 2.0 * size <= SLIVER * length {
            slivers.0 = slivers.0.saturating_add(1);
            slivers.1 += size;
            return Ok(());
        }
        let place = sampled_place(piece, self.work)?;
        let message = format!(
            "A piece of this shape still crosses itself{}{} after it was taken apart, {lost}: \
             about {size:.4} mm2. ({CROSSES} at {path})",
            near(place),
            self.frame
        );
        self.left_out(path, message);
        Ok(())
    }

    /// Regions of these areas. With more than one, each of `holes` has to lie in one of them
    /// alone; otherwise it would cut several, and there is no repair.
    fn shared(
        &mut self,
        areas: Vec<Area>,
        holes: Vec<n::Path>,
    ) -> Result<Attempt<Vec<n::Region>>, BudgetExceeded> {
        let mut regions: Vec<(Vec<n::Point>, n::Region)> = Vec::new();
        for (outer, holes) in areas {
            let points = self.sampled(&outer)?;
            let region = n::Region {
                outer,
                holes,
                fill_rule: None,
            };
            regions.push((points, region));
        }
        let several = regions.len() > 1;
        for hole in holes {
            let cut = self.sampled(&hole)?;
            // The smallest area around the hole.
            let mut own: Option<(f64, usize)> = None;
            for (i, (points, _)) in regions.iter().enumerate().filter(|_| several) {
                let pairs = (points.len() as u64).saturating_mul(cut.len() as u64);
                self.work.spend(pairs.saturating_mul(2))?;
                if points.iter().any(|p| n::point_in_polygon(*p, &cut)) {
                    return Ok(Err(None));
                }
                let size = n::signed_area(points);
                if cut.iter().all(|p| n::point_in_polygon(*p, points))
                    && own.filter(|(least, _)| *least <= size).is_none()
                {
                    own = Some((size, i));
                }
            }
            let i = match own {
                Some((_, i)) => i,
                None if several => return Ok(Err(None)),
                None => 0,
            };
            if let Some((_, region)) = regions.get_mut(i) {
                region.holes.push(hole);
            }
        }
        Ok(Ok(regions.into_iter().map(|(_, region)| region).collect()))
    }

    fn sampled(&mut self, contour: &[n::CurveUse]) -> Result<Vec<n::Point>, BudgetExceeded> {
        self.work
            .spend((contour.len() as u64).saturating_mul(SAMPLES as u64))?;
        Ok(n::sample_path(contour, SAMPLES))
    }
}

/// Whether the point lies inside the ring.
fn surrounds(ring: &[n::Point], p: n::Point) -> bool {
    let next = ring.iter().cycle().skip(1);
    let crossings = ring.iter().zip(next).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    });
    crossings.count() % 2 == 1
}

/// The same contour, run the other way.
fn turned(contour: &[n::CurveUse]) -> n::Path {
    let mut out: n::Path = contour.iter().rev().cloned().collect();
    for part in &mut out {
        part.reversed = !part.reversed;
    }
    out
}

/// Objects that one work unit looks through when an object is left out.
const LOOKED_PER_UNIT: usize = 16;

/// The work to leave `object` out. What names a part or a rule is looked for in the whole
/// document each time, so many bad ones on a large board would take the square of its size.
fn search_work(doc: &n::Document, object: &Object) -> u64 {
    let looked = match object {
        Object::Part(_) => doc.boards.get("board").map_or(0, |board| {
            [
                board.graphics.len(),
                board.texts.len(),
                board.keepouts.len(),
                board.variants.len(),
            ]
            .into_iter()
            .chain(board.groups.values().map(|group| group.members.len()))
            .fold(0_usize, usize::saturating_add)
        }),
        Object::Rule(_) => doc
            .extensions
            .get(SOURCE_RULES)
            .and_then(|e| e.value.get("rules")?.as_array())
            .map_or(0, Vec::len),
        _ => 0,
    };
    looked.div_ceil(LOOKED_PER_UNIT) as u64
}

/// Takes one object out of the document and says why.
fn leave_out(doc: &mut n::Document, object: &Object, found: &[&Finding], stuck: Option<Stuck>) {
    if let Some(board) = doc.boards.get_mut("board") {
        remove(board, object);
        if let Object::Part(id) = object {
            let freed = without_owner(board, id);
            doc.notes.extend(freed.into_iter().map(|path| {
                let message =
                    "The part this belongs to was left out, so it is on the board itself.";
                Note::new("target.feature_dropped", Stage::Encode, message).with_path(path)
            }));
        }
    }
    if let Object::Rule(id) = object {
        // The source record named the rule that is gone.
        let rules = doc.extensions.get_mut(SOURCE_RULES);
        let records = rules.and_then(|e| e.value.get_mut("rules")?.as_array_mut());
        for record in records.into_iter().flatten() {
            if record.get("rule").and_then(|r| r.as_str()) == Some(id.as_str()) {
                if let Some(fields) = record.as_object_mut() {
                    fields.remove("rule");
                }
            }
        }
    }
    let (what, besides) = object.words();
    let reason = found.first().map_or(String::new(), |f| {
        let more = match found.len() {
            0 | 1 => String::new(),
            count => format!(", and {} more", count.saturating_sub(1)),
        };
        format!(": {} ({} at {}{more})", f.message, f.code, f.path)
    });
    let crossing = stuck.map_or(String::new(), |stuck| {
        let frame = match object {
            Object::Pad(..) => " in the pad's own frame",
            _ => "",
        };
        format!(
            " It crosses itself{}{frame}, and the source does not say which part is filled.{}",
            near(stuck.place),
            stuck.measures()
        )
    });
    let message = format!("This {what} was left out{reason}.{crossing}{besides}");
    doc.notes
        .push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(object.path()));
}

/// Frees the drawings, texts, and keepouts of a part that is gone, and gives the paths of their owners.
fn without_owner(board: &mut n::Board, part: &str) -> Vec<String> {
    let mut freed = Vec::new();
    let graphics = board.graphics.iter_mut();
    let graphics = graphics.map(|(id, g)| ("graphics", id, &mut g.owner));
    let texts = board.texts.iter_mut();
    let texts = texts.map(|(id, t)| ("texts", id, &mut t.owner));
    let keepouts = board.keepouts.iter_mut();
    let keepouts = keepouts.map(|(id, k)| ("keepouts", id, &mut k.owner));
    for (kind, id, owner) in graphics.chain(texts).chain(keepouts) {
        let own = |o: &n::ObjectRef| o.kind == n::ObjectKind::Component && o.id == part;
        if owner.as_ref().is_some_and(own) {
            *owner = None;
            freed.push(format!("/boards/board/{kind}/{id}/owner"));
        }
    }
    freed
}

fn remove(board: &mut n::Board, object: &Object) {
    match object {
        Object::Outline(_) => {}
        Object::Route(id) => drop(board.routes.remove(id)),
        Object::Via(id) => drop(board.vias.remove(id)),
        Object::CopperRegion(id) => drop(board.copper_regions.remove(id)),
        Object::Zone(id) => drop(board.zones.remove(id)),
        Object::Graphic(id) => drop(board.graphics.remove(id)),
        Object::Text(id) => drop(board.texts.remove(id)),
        Object::Rule(id) => drop(board.rules.remove(id)),
        Object::Keepout(id) => drop(board.keepouts.remove(id)),
        Object::Variant(id) => drop(board.variants.remove(id)),
        Object::Pad(footprint, id) => {
            let component = component_of(footprint);
            if footprint.starts_with("loose-") {
                // We made this carrier for the one pad.
                board.footprints.remove(footprint);
                board.components.remove(&component);
                return;
            }
            if let Some(own) = board.footprints.get_mut(footprint) {
                own.pads.remove(id);
            }
            if let Some(own) = board.components.get_mut(&component) {
                own.pad_nets.remove(id);
            }
        }
        Object::Part(id) => {
            if let Some(own) = board.components.remove(id) {
                board.footprints.remove(&own.footprint);
            }
            for variant in board.variants.values_mut() {
                variant.overrides.remove(id);
            }
            for group in board.groups.values_mut() {
                (group.members).retain(|m| m.kind != n::ObjectKind::Component || m.id != *id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    fn closed(corners: &[(f64, f64)]) -> n::Path {
        let next = corners.iter().cycle().skip(1);
        corners
            .iter()
            .zip(next)
            .map(|(a, b)| {
                n::CurveUse::new(n::Curve::Line {
                    start: n::Point::new(a.0, a.1),
                    end: n::Point::new(b.0, b.1),
                })
            })
            .collect()
    }

    /// A piece that still crosses itself costs itself alone, and is named with its size.
    #[test]
    fn a_piece_that_still_crosses_itself_does_not_cost_the_others() {
        let square = closed(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        // Two lobes of 2 x 0.002 / 2 = 0.002 mm² each, and two of 1 mm² each.
        let sliver = closed(&[(5.0, 0.0), (9.0, 0.002), (9.0, 0.0), (5.0, 0.002)]);
        let eight = closed(&[(10.0, 0.0), (12.0, 2.0), (12.0, 0.0), (10.0, 2.0)]);
        let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
        let mut repair = Repair {
            crossing: BTreeSet::new(),
            empty: BTreeSet::new(),
            outside: BTreeSet::new(),
            outline: false,
            added: "copper was added there",
            frame: "",
            notes: Vec::new(),
            work: &mut work,
        };
        let areas = [square.clone(), sliver, eight].map(|outer| (outer, Vec::new()));
        let kept = repair.without_crossing(areas.into(), "/shape").unwrap();
        assert_eq!(kept, vec![(square, Vec::new())]);
        let said: Vec<&str> = repair.notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].contains("about 2.0000 mm2"), "{said:?}");
        assert!(said[1].contains("1 sliver(s) of 0.004000 mm2"), "{said:?}");
    }

    #[test]
    fn leaving_out_a_rule_costs_a_look_at_every_record() {
        let mut doc = n::Document::new("project");
        let rule = Object::Rule("rule-0".into());
        assert_eq!(search_work(&doc, &rule), 0);
        let records = vec![serde_json::json!({}); 33];
        doc.extensions.insert(
            SOURCE_RULES.into(),
            n::Extension {
                version: "1".into(),
                required: false,
                value: serde_json::json!({ "rules": records }),
            },
        );
        // 33 records at 16 for each unit.
        assert_eq!(search_work(&doc, &rule), 3);
        // Nothing else names a track, so nothing is looked for.
        assert_eq!(search_work(&doc, &Object::Route("copper-0".into())), 0);
    }

    #[test]
    fn leaving_out_a_part_costs_a_look_at_what_may_name_it() {
        let mut board = n::Board::default();
        for i in 0..20 {
            let variant = n::Variant {
                name: None,
                attributes: BTreeMap::new(),
                source_ref: None,
                locked: None,
                overrides: BTreeMap::new(),
            };
            board.variants.insert(format!("variant-{i}"), variant);
        }
        let mut doc = n::Document::new("project");
        doc.boards.insert("board".into(), board);
        let part = Object::Part("component-0".into());
        assert_eq!(search_work(&doc, &part), 2);
    }
}
