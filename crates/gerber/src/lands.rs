//! The flashed lands of drilled holes. A plated hole whose lands on both outer copper layers are
//! flashes centered on it becomes one through-hole pad, with the shape of each face, instead of
//! a bare hole beside plain copper. A via takes its diameter from its lands when every copper
//! layer it spans flashes the same circle there, since a via has no shape of its own per layer.
//! Either way the flashes leave the layer's copper, so nothing is drawn twice; every other land
//! (drawn, set off from its hole, on a plane) stays as its layer file draws it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use board_model::{Contour, CopperItem, Hole, Layer, LayerKind, Point, Segment};

use crate::component::{Exposure, MAX_PAD_CHECKS};
use crate::layer::{FlashKind, LayerFile, Object};
use crate::shape::{self, Area, Bounds};

/// Two diameters this close (mm) are one.
const SAME_SIZE: f64 = 1e-6;
/// The most points of lands and holes that are worked into the faces of pads, over all holes of a
/// set. 100,000 holes with 200 points on each of 4 layers need 80 million.
const MAX_FACE_POINTS: usize = 100_000_000;

/// One flash that may be the land of a hole.
pub(crate) struct Land<'a> {
    at: Point,
    /// Its index in [`LayerFile::objects`].
    index: usize,
    object: &'a Object,
    kind: FlashKind,
    refdes: Option<&'a Arc<str>>,
    number: Option<&'a str>,
}

/// The flashes of a positive copper layer that can leave its copper whole: dark, with no hole in
/// their shape, and with no later clear object that can touch them. In order of x. `None` when
/// finding them takes more than [`MAX_PAD_CHECKS`] comparisons.
pub(crate) fn lands(file: &LayerFile) -> Option<Vec<Land<'_>>> {
    let clear: Vec<(usize, Bounds)> = file
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.dark)
        .filter_map(|(i, o)| bounds(o).map(|b| (i, b)))
        .collect();
    let flashes = file.flashes.len().saturating_add(file.pads.len());
    if flashes.saturating_mul(clear.len()) > MAX_PAD_CHECKS {
        return None;
    }
    let bare = file
        .flashes
        .iter()
        .map(|f| (f.at, f.object, f.kind, None, None));
    let named = file.pads.iter().map(|p| {
        let number = p
            .pin
            .as_ref()
            .and_then(|fields| fields.get(1))
            .map(String::as_str)
            .filter(|n| !n.is_empty());
        let kind = FlashKind::of(p.function.as_ref());
        (p.at, p.object, kind, Some(&p.refdes), number)
    });
    let mut found: Vec<Land<'_>> = bare
        .chain(named)
        .filter_map(|(at, index, kind, refdes, number)| {
            let object = file.objects.get(index)?;
            let b = bounds(object)?;
            let touched = clear.iter().any(|(j, cb)| *j > index && cb.overlaps(&b));
            let whole = object.areas.iter().all(|a| a.holes.is_empty());
            (object.dark && whole && !touched).then_some(Land {
                at,
                index,
                object,
                kind,
                refdes,
                number,
            })
        })
        .collect();
    found.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
    Some(found)
}

fn bounds(o: &Object) -> Option<Bounds> {
    o.areas
        .iter()
        .filter_map(shape::Area::bounds)
        .reduce(Bounds::join)
}

/// The lands centered within `tolerance` of `at`; `None` once `checks` passes
/// [`MAX_PAD_CHECKS`].
fn centered<'l, 'a>(
    lands: &'l [Land<'a>],
    at: Point,
    tolerance: f64,
    checks: &mut usize,
) -> Option<Vec<&'l Land<'a>>> {
    let start = lands.partition_point(|l| l.at.x < at.x - tolerance);
    let mut found = Vec::new();
    for land in lands.iter().skip(start) {
        if land.at.x > at.x + tolerance {
            break;
        }
        *checks = checks.saturating_add(1);
        if *checks > MAX_PAD_CHECKS {
            return None;
        }
        if shape::dist(land.at, at) <= tolerance {
            found.push(land);
        }
    }
    Some(found)
}

/// The diameter of a land that is one circle about its flash point.
fn circle(land: &Land<'_>) -> Option<f64> {
    let [area] = land.object.areas.as_slice() else {
        return None;
    };
    let mut found: Option<f64> = None;
    for segment in &area.outer.segments {
        let Segment::Arc { center, radius, .. } = segment else {
            return None;
        };
        let same = found.is_none_or(|r| (r - radius).abs() <= SAME_SIZE);
        if !same || shape::dist(*center, land.at) > SAME_SIZE {
            return None;
        }
        found = Some(*radius);
    }
    found.map(|r| r * 2.0)
}

/// The one outline of the lands together, when the whole hole lies in it: the face a pad with
/// that hole can have. A land of several primitives (a macro aperture) becomes their union, so
/// that no shape of the pad crosses the hole. `None` when the hole reaches outside the lands.
///
/// The points it works on are added to `checks`; past [`MAX_FACE_POINTS`] there is no face.
fn face(lands: &[&Land<'_>], hole: &Contour, checks: &mut Checks) -> Option<Vec<Contour>> {
    let areas: Vec<&Area> = lands.iter().flat_map(|l| &l.object.areas).collect();
    if areas.is_empty() {
        return None;
    }
    checks.faces = areas
        .iter()
        .map(|a| &a.outer)
        .chain([hole])
        .fold(checks.faces, |n, c| {
            n.saturating_add(shape::flattened_points(c))
        });
    if checks.faces > MAX_FACE_POINTS {
        return None;
    }
    let outline = match areas.as_slice() {
        [] => return None,
        [only] => only.outer.clone(),
        several => {
            let dark: Vec<(bool, &Area)> = several.iter().map(|a| (true, *a)).collect();
            let mut joined = shape::render(&dark).ok()?;
            let only = joined.pop()?;
            if !joined.is_empty() || !only.holes.is_empty() {
                return None;
            }
            only.outer
        }
    };
    let land = Area::solid(outline.clone());
    let outside = shape::subtract(&[Area::solid(hole.clone())], &[&land]).ok()?;
    outside.is_empty().then(|| vec![outline])
}

/// The one value all that give one agree on.
fn agreed<'a>(mut values: impl Iterator<Item = &'a str>) -> Option<String> {
    let first = values.next()?;
    values.all(|v| v == first).then(|| first.to_string())
}

fn net(lands: &[&Land<'_>]) -> Option<String> {
    agreed(lands.iter().filter_map(|l| l.object.net.as_deref()))
}

/// What the holes took.
#[derive(Default)]
pub(crate) struct Joined {
    /// The objects that left the copper, by copper layer number.
    pub taken: BTreeMap<u32, BTreeSet<usize>>,
    /// Finding lands stopped at [`MAX_PAD_CHECKS`] comparisons.
    pub over_limit: bool,
}

/// What joining holes and lands needs to know of the board.
pub(crate) struct Join<'l, 'a> {
    /// The lands of each positive copper layer that is not a plane, by its number.
    pub lands: &'l BTreeMap<u32, Vec<Land<'a>>>,
    /// The mask openings of both sides.
    pub openings: Exposure,
    /// Each copper layer number's index into the board's layers.
    pub copper_index: &'l BTreeMap<u32, usize>,
    pub layers: &'l [Layer],
    pub count: u32,
    /// The layer of a pad on all copper layers.
    pub drills_layer: usize,
    /// How far (mm) a land's center may lie from its hole's.
    pub tolerance: f64,
}

/// The comparisons made so far.
#[derive(Default)]
struct Checks {
    lands: usize,
    openings: usize,
    /// Points worked into the faces of pads.
    faces: usize,
}

impl Join<'_, '_> {
    /// Turns the plated holes of `items` (vias and hole-only pads) into through-hole pads and
    /// vias with rings where their lands allow it.
    pub(crate) fn join(&self, items: &mut [CopperItem]) -> Joined {
        let mut joined = Joined::default();
        let mut checks = Checks::default();
        for item in items {
            let new = match item {
                CopperItem::Via {
                    at,
                    diameter,
                    drill,
                    net,
                    layers,
                    ..
                } => {
                    let span = match layers {
                        Some((a, b)) => self.number(*a).zip(self.number(*b)),
                        None => Some((1, self.count)),
                    };
                    let ring = span
                        .and_then(|span| self.ring(*at, *drill, span, &mut joined, &mut checks));
                    if let Some((size, name)) = ring {
                        *diameter = size;
                        *net = name;
                    }
                    None
                }
                CopperItem::PolygonPad {
                    at,
                    hole: Some(hole),
                    plated: true,
                    shapes,
                    ..
                } if shapes.is_empty() => self.hole(*at, *hole, &mut joined, &mut checks),
                _ => None,
            };
            if let Some(new) = new {
                *item = new;
            }
            if checks.faces > MAX_FACE_POINTS {
                joined.over_limit = true;
            }
            if joined.over_limit {
                break;
            }
        }
        joined
    }

    fn number(&self, index: usize) -> Option<u32> {
        self.copper_index
            .iter()
            .find(|(_, i)| **i == index)
            .map(|(n, _)| *n)
    }

    /// The lands of copper layer `number` at a hole; empty for a layer that gives none. Looking at
    /// a layer without lands there is a check too: a pad holds something for each inner layer.
    fn at(
        &self,
        number: u32,
        at: Point,
        joined: &mut Joined,
        checks: &mut Checks,
    ) -> Vec<&Land<'_>> {
        let before = checks.lands;
        let found = match self.lands.get(&number) {
            Some(lands) => centered(lands, at, self.tolerance, &mut checks.lands),
            None => Some(Vec::new()),
        };
        // A layer whose lands were compared has paid already.
        if checks.lands == before {
            checks.lands = checks.lands.saturating_add(1);
        }
        match found {
            Some(found) if checks.lands <= MAX_PAD_CHECKS => found,
            _ => {
                joined.over_limit = true;
                Vec::new()
            }
        }
    }

    /// The diameter and net of a via whose lands, the same circle on every layer it spans, leave
    /// the copper. `None` leaves them there.
    fn ring(
        &self,
        at: Point,
        drill: f64,
        span: (u32, u32),
        joined: &mut Joined,
        checks: &mut Checks,
    ) -> Option<(f64, Option<String>)> {
        // A via's ring is drawn on both faces, which a board of one copper layer does not have.
        if self.count < 2 {
            return None;
        }
        let mut size: Option<f64> = None;
        let mut all = Vec::new();
        for number in span.0.min(span.1)..=span.0.max(span.1) {
            let lands = self.at(number, at, joined, checks);
            if lands.is_empty() {
                return None;
            }
            for land in lands {
                let pad = land.refdes.is_some()
                    || !matches!(land.kind, FlashKind::Via | FlashKind::Plain);
                let diameter = circle(land)?;
                if pad || size.is_some_and(|s| (s - diameter).abs() > SAME_SIZE) {
                    return None;
                }
                size = Some(diameter);
                all.push((number, land));
            }
        }
        let size = size.filter(|s| *s > drill + SAME_SIZE)?;
        let lands: Vec<&Land<'_>> = all.iter().map(|(_, l)| *l).collect();
        let name = net(&lands);
        for (number, land) in all {
            joined.taken.entry(number).or_default().insert(land.index);
        }
        Some((size, name))
    }

    /// What a plated through hole with lands on the outer layers is: a via or a through-hole pad.
    /// `None` leaves the bare hole and the copper as they are.
    fn hole(
        &self,
        at: Point,
        hole: Hole,
        joined: &mut Joined,
        checks: &mut Checks,
    ) -> Option<CopperItem> {
        if self.count == 0 {
            return None;
        }
        let outline = hole.outline(at, 0.0);
        let top = self.at(1, at, joined, checks);
        let bottom = if self.count > 1 {
            self.at(self.count, at, joined, checks)
        } else {
            Vec::new()
        };
        let shapes = face(&top, &outline, checks)?;
        let back = if self.count > 1 {
            face(&bottom, &outline, checks)?
        } else {
            Vec::new()
        };
        let outer: Vec<&Land<'_>> = top.iter().chain(&bottom).copied().collect();
        if outer.iter().any(|l| l.kind == FlashKind::Smd) {
            return None;
        }
        if let Some(drill) = hole.round_diameter() {
            let plain = outer
                .iter()
                .all(|l| l.kind == FlashKind::Plain && l.refdes.is_none() && circle(l).is_some());
            let via = outer.iter().any(|l| l.kind == FlashKind::Via)
                || (plain && self.openings.open(at, &mut checks.openings) == Some(false));
            if via {
                let ring = self.ring(at, drill, (1, self.count), joined, checks);
                let (diameter, name) = ring.unwrap_or((drill, net(&outer)));
                return Some(CopperItem::Via {
                    protection: Default::default(),
                    net: name,
                    at,
                    diameter,
                    drill,
                    tented: [Some(true); 2],
                    mask_expansion: [Some(0.0); 2],
                    layers: None,
                });
            }
        }
        let mut taken: Vec<(u32, &Land<'_>)> = top.iter().map(|l| (1, *l)).collect();
        taken.extend(bottom.iter().map(|l| (self.count, *l)));
        let mut inner = Vec::new();
        for number in 2..self.count {
            let mut lands = self.at(number, at, joined, checks);
            // Nothing is made of this hole then, so the layers left are not looked at.
            if joined.over_limit || checks.faces > MAX_FACE_POINTS {
                return None;
            }
            let found = face(&lands, &outline, checks)
                .filter(|_| lands.iter().all(|l| l.kind != FlashKind::Smd));
            if found.is_none() {
                lands.clear();
            }
            let own = found.unwrap_or_default();
            taken.extend(lands.iter().map(|l| (number, *l)));
            // An inner layer without an entry repeats the front shape; one without a land of
            // its own must say that it has none. A plane without an entry says that already: a
            // plated hole has no land on it unless the pad states one.
            let index = *self.copper_index.get(&number)?;
            let plane = self
                .layers
                .get(index)
                .is_some_and(|l| l.kind == LayerKind::Plane);
            if own != shapes && !plane {
                inner.push((index, own));
            }
        }
        // A second hit at the same place would draw the lands twice: it stays a bare hole.
        let again = taken
            .iter()
            .any(|(n, l)| joined.taken.get(n).is_some_and(|t| t.contains(&l.index)));
        if again || joined.over_limit || checks.faces > MAX_FACE_POINTS {
            return None;
        }
        let all: Vec<&Land<'_>> = taken.iter().map(|(_, l)| *l).collect();
        let owner = agreed(all.iter().filter_map(|l| l.refdes.map(|r| &**r)));
        let number = agreed(all.iter().filter_map(|l| l.number));
        let name = net(&all);
        let layer = if self.count > 1 {
            self.drills_layer
        } else {
            *self.copper_index.get(&1)?
        };
        for (n, land) in taken {
            joined.taken.entry(n).or_default().insert(land.index);
        }
        Some(CopperItem::PolygonPad {
            number,
            net: name,
            inner,
            layer,
            at,
            bottom: (self.count > 1 && back != shapes).then_some(back),
            shapes,
            hole: Some(hole),
            plated: true,
            owner,
            // The mask is the mask layer's: the pad opens none of its own.
            tented: [Some(true); 2],
            mask_expansion: [None; 2],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_at_a_layer_costs_what_it_compares_and_at_least_one() {
        let object = Object {
            dark: true,
            areas: Vec::new(),
            path: None,
            net: None,
            pen: None,
            part: None,
        };
        let land = |x: f64| Land {
            at: Point { x, y: 0.0 },
            index: 0,
            object: &object,
            kind: FlashKind::Plain,
            refdes: None,
            number: None,
        };
        let lands = BTreeMap::from([(1, vec![land(0.0), land(0.0), land(5.0)])]);
        let copper_index = BTreeMap::new();
        let join = Join {
            lands: &lands,
            openings: Exposure::new(&[], Vec::new()),
            copper_index: &copper_index,
            layers: &[],
            count: 3,
            drills_layer: 0,
            tolerance: 0.01,
        };
        let mut joined = Joined::default();
        let mut checks = Checks::default();
        let mut look = |number: u32, x: f64, checks: &mut Checks| {
            let found = join.at(number, Point { x, y: 0.0 }, &mut joined, checks);
            (found.len(), checks.lands, joined.over_limit)
        };
        // Two lands are compared here, and the look itself adds nothing.
        assert_eq!(look(1, 0.0, &mut checks), (2, 2, false));
        // Nothing is near, and layer 2 has no lands at all.
        assert_eq!(look(1, 9.0, &mut checks), (0, 3, false));
        assert_eq!(look(2, 0.0, &mut checks), (0, 4, false));
        // The last look that fits, and the first that does not.
        checks.lands = MAX_PAD_CHECKS - 1;
        assert_eq!(look(2, 0.0, &mut checks), (0, MAX_PAD_CHECKS, false));
        assert_eq!(look(2, 0.0, &mut checks), (0, MAX_PAD_CHECKS + 1, true));
    }
}
