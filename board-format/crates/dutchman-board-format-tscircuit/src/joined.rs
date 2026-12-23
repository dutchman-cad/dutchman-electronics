//! Copper that reaches the hole of a via or plated pad on a layer where it has no ring, as an
//! internal plane does.
use super::areas::{segments_cross, Copper};
use super::shapes::{chords_within, sampled_within};
use dutchman_board_core::{BudgetExceeded, Note, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::Value;
use std::collections::BTreeMap;

/// How far a ring may reach past the edge of copper and still lie inside it, in millimeters.
const ON_EDGE: f64 = 0.001;

/// How far the chords of a ring, and of the copper around it, may lie from their arcs, in
/// millimeters. It is a tenth of `ON_EDGE`: coarser chords of a small ring stay inside copper that
/// the ring itself reaches past.
pub(super) const CHORD_ERROR: f64 = 0.0001;

/// Chords for one curve. The hole of a via lies far from the edges of a relief or a clearance.
const SAMPLES: usize = 32;

/// A contour as straight pieces, with the box around it.
pub(super) struct Contour {
    pub(super) points: Vec<Point>,
    low: Point,
    high: Point,
}

impl Contour {
    pub(super) fn new(path: &[CurveUse], work: &mut WorkMeter) -> Result<Contour, BudgetExceeded> {
        work.spend((path.len() as u64).saturating_mul(SAMPLES as u64))?;
        Ok(Contour::around(sample_path(path, SAMPLES)))
    }

    /// Chords within `CHORD_ERROR` of each arc, to tell whether a ring lies inside.
    fn fine(path: &[CurveUse], work: &mut WorkMeter) -> Result<Contour, BudgetExceeded> {
        let mut points = Vec::new();
        for piece in path {
            let pieces = chords_within(&piece.curve, CHORD_ERROR, 1024);
            work.spend(pieces as u64)?;
            let skip = usize::from(!points.is_empty());
            points.extend(piece.sample(pieces).into_iter().skip(skip));
        }
        Ok(Contour::around(points))
    }

    fn around(points: Vec<Point>) -> Contour {
        let (mut low, mut high) = (
            Point::new(f64::INFINITY, f64::INFINITY),
            Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        for p in &points {
            low = Point::new(low.x.min(p.x), low.y.min(p.y));
            high = Point::new(high.x.max(p.x), high.y.max(p.y));
        }
        Contour { points, low, high }
    }

    pub(super) fn contains(&self, p: Point, work: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
        work.spend(1)?;
        if p.x < self.low.x || p.x > self.high.x || p.y < self.low.y || p.y > self.high.y {
            return Ok(false);
        }
        work.spend(self.points.len() as u64)?;
        Ok(point_in_polygon(p, &self.points))
    }

    /// Whether an edge of this contour enters the ring or crosses it.
    fn cuts(
        &self,
        ring: &[Point],
        (low, high): (Point, Point),
        work: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        work.spend(1)?;
        if high.x < self.low.x || low.x > self.high.x || high.y < self.low.y || low.y > self.high.y
        {
            return Ok(false);
        }
        work.spend(self.points.len() as u64)?;
        for (a, b) in self.points.iter().zip(self.points.iter().cycle().skip(1)) {
            let beside = a.x.max(b.x) < low.x || a.x.min(b.x) > high.x;
            if beside || a.y.max(b.y) < low.y || a.y.min(b.y) > high.y {
                continue;
            }
            work.spend(ring.len() as u64)?;
            let mut sides = ring.iter().zip(ring.iter().cycle().skip(1));
            if point_in_polygon(*a, ring) || sides.any(|(c, d)| segments_cross(*a, *b, *c, *d)) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// An outer contour with its holes.
type Area = (Contour, Vec<Contour>);

/// Whether the area holds all of what lies inside the ring.
fn holds(
    (outer, holes): &Area,
    ring: &[Point],
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let Some(first) = ring.first() else {
        return Ok(false);
    };
    let mut low = Point::new(f64::INFINITY, f64::INFINITY);
    let mut high = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in ring {
        low = Point::new(low.x.min(p.x), low.y.min(p.y));
        high = Point::new(high.x.max(p.x), high.y.max(p.y));
    }
    work.spend(ring.len() as u64)?;
    if !outer.contains(*first, work)? || outer.cuts(ring, (low, high), work)? {
        return Ok(false);
    }
    for hole in holes {
        if hole.contains(*first, work)? || hole.cuts(ring, (low, high), work)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The filled copper regions of a board by layer ID and net ID.
pub(super) struct Joined<'a>(BTreeMap<(&'a str, &'a str), Vec<Area>>);

impl<'a> Joined<'a> {
    /// Empty, at no cost, for a board where every via and pad has a ring on each layer it names.
    pub(super) fn new(board: &'a Board, work: &mut WorkMeter) -> Result<Self, BudgetExceeded> {
        let pads = board.footprints.values().flat_map(|f| f.pads.values());
        let ringless = pads
            .map(|p| &p.padstack)
            .chain(board.vias.values().map(|v| &v.padstack))
            .any(|s| s.layers.values().any(|l| *l == LayerShape::NoCopper));
        let mut found: BTreeMap<_, Vec<Area>> = BTreeMap::new();
        // A plain region on its layer, and the current fill of a zone, are both filled copper.
        let regions = board.copper_regions.values();
        let regions = regions.map(|r| (&r.net, &r.layer, &r.regions));
        let fills = board.zones.values().flat_map(|z| {
            let current = z.fill.as_ref();
            let current = current.filter(|f| f.validity == FillValidity::Current);
            let layers = current.into_iter().flat_map(|f| &f.regions);
            layers.map(|(layer, regions)| (&z.net, layer, regions))
        });
        for (net, layer, regions) in regions.chain(fills).filter(|_| ringless) {
            let NetRef::Net { id } = net else {
                continue;
            };
            let areas = found.entry((layer.as_str(), id.as_str())).or_default();
            for area in regions.iter().filter(|a| a.fill_rule.is_none()) {
                let outer = Contour::fine(&area.outer, work)?;
                let holes: Result<Vec<_>, _> =
                    area.holes.iter().map(|h| Contour::fine(h, work)).collect();
                areas.push((outer, holes?));
            }
        }
        Ok(Joined(found))
    }

    fn reaches(
        &self,
        (layer, net): (&str, &str),
        at: Point,
        work: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        for (outer, holes) in self.0.get(&(layer, net)).into_iter().flatten() {
            if !outer.contains(at, work)? {
                continue;
            }
            let mut cut = false;
            for hole in holes {
                cut = cut || hole.contains(at, work)?;
            }
            if !cut {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether one area of the net on the layer holds the whole ring. A ring that only several
    /// areas cover together counts as not held.
    fn covers(
        &self,
        key: (&str, &str),
        ring: &[Vec<Point>],
        work: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        for area in self.0.get(&key).into_iter().flatten() {
            let mut all = !ring.is_empty();
            for contour in ring {
                all = all && holds(area, contour, work)?;
            }
            if all {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The layers of `joined` where the element's outer shape reaches past the copper of the net,
    /// so that the ring listed there draws copper the board may not have. `ring` is the edge of
    /// that shape on the board, around `at`; it is drawn in by `ON_EDGE` for the test.
    pub(super) fn past(
        &self,
        copper: &Copper,
        (joined, net): (&[&'static str], Option<&NetRef>),
        (at, ring): (Point, &mut [Vec<Point>]),
        work: &mut WorkMeter,
    ) -> Result<Vec<&'static str>, BudgetExceeded> {
        let Some(NetRef::Net { id: net }) = net else {
            return Ok(joined.to_vec());
        };
        for p in ring.iter_mut().flatten() {
            let far = p.distance(at);
            if far > ON_EDGE {
                let keep = 1.0 - ON_EDGE / far;
                *p = Point::new(at.x + (p.x - at.x) * keep, at.y + (p.y - at.y) * keep);
            }
        }
        let mut found = Vec::new();
        for (id, name) in copper.inner() {
            if joined.contains(&name) && !self.covers((id, net), ring, work)? {
                found.push(name);
            }
        }
        Ok(found)
    }

    /// The note for a via whose element lists a layer without a ring, where the ring reaches past
    /// the copper there.
    pub(super) fn note_via(
        &self,
        copper: &Copper,
        joined: &[&'static str],
        via: &Via,
        element: Option<&Value>,
        (path, notes): (&str, &mut Vec<Note>),
        work: &mut WorkMeter,
    ) -> Result<(), BudgetExceeded> {
        if joined.is_empty() {
            return Ok(());
        }
        let size = element
            .and_then(|e| e.get("outer_diameter"))
            .and_then(Value::as_f64);
        let mut ring = size.map_or_else(Vec::new, |diameter| {
            sampled_within(&Shape::Circle { diameter }, CHORD_ERROR)
        });
        for p in ring.iter_mut().flatten() {
            *p = Point::new(via.position.x + p.x, via.position.y + p.y);
        }
        let told = (joined, Some(&via.net));
        let past = self.past(copper, told, (via.position, &mut ring), work)?;
        note(&past, path, notes);
        Ok(())
    }

    /// The inner layers where this padstack has no ring, and copper of its net reaches the hole at
    /// `at`. For a part on the bottom side the model does not say which inner layer is which, so
    /// they count only when the padstack has copper on none of them.
    pub(super) fn layers(
        &self,
        copper: &Copper,
        (padstack, net): (&Padstack, Option<&NetRef>),
        (at, bottom): (Point, bool),
        work: &mut WorkMeter,
    ) -> Result<Vec<&'static str>, BudgetExceeded> {
        let Some(NetRef::Net { id: net }) = net.filter(|_| !self.0.is_empty()) else {
            return Ok(Vec::new());
        };
        let none = |id: &str| padstack.layers.get(id) == Some(&LayerShape::NoCopper);
        let mut inner = copper.inner().map(|(id, _)| id);
        let mut beyond = copper.beyond().iter();
        if bottom && !(inner.all(none) && beyond.all(|id| none(id))) {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for (id, name) in copper.inner() {
            let drawn = copper.name(id).is_some();
            if drawn && none(id) && self.reaches((id, net), at, work)? {
                found.push(name);
            }
        }
        Ok(found)
    }
}

/// Says that `layers` lists layers where the source has no ring.
pub(super) fn note(joined: &[&str], path: &str, notes: &mut Vec<Note>) {
    let layers = match joined {
        [one] => one.to_string(),
        [first, last] => format!("{first} and {last}"),
        [others @ .., last] => format!("{}, and {last}", others.join(", ")),
        [] => return,
    };
    let message = format!(
        "Circuit JSON lists {layers} here, where there is no ring, because copper of the same net \
         reaches the hole there; it cannot say that the ring is absent"
    );
    notes.push(
        Note::new("target.intent_flattened", Stage::Encode, message)
            .with_path(format!("{path}/padstack/layers")),
    );
}
