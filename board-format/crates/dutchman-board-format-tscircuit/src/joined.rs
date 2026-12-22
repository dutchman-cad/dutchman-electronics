//! Copper that reaches the hole of a via or plated pad on a layer where it has no ring, as an
//! internal plane does.
use super::areas::Copper;
use dutchman_board_core::{BudgetExceeded, Note, Stage, WorkMeter};
use dutchman_board_model::*;
use std::collections::BTreeMap;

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
        let points = sample_path(path, SAMPLES);
        let (mut low, mut high) = (
            Point::new(f64::INFINITY, f64::INFINITY),
            Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        for p in &points {
            low = Point::new(low.x.min(p.x), low.y.min(p.y));
            high = Point::new(high.x.max(p.x), high.y.max(p.y));
        }
        Ok(Contour { points, low, high })
    }

    pub(super) fn contains(&self, p: Point, work: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
        work.spend(1)?;
        if p.x < self.low.x || p.x > self.high.x || p.y < self.low.y || p.y > self.high.y {
            return Ok(false);
        }
        work.spend(self.points.len() as u64)?;
        Ok(point_in_polygon(p, &self.points))
    }
}

/// An outer contour with its holes.
type Area = (Contour, Vec<Contour>);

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
                let outer = Contour::new(&area.outer, work)?;
                let holes: Result<Vec<_>, _> =
                    area.holes.iter().map(|h| Contour::new(h, work)).collect();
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
    if joined.is_empty() {
        return;
    }
    let message = "A layer without a ring is listed because copper of the same net reaches the \
                   hole there; Circuit JSON cannot say that the ring is absent";
    notes.push(
        Note::new("target.intent_flattened", Stage::Encode, message)
            .with_path(format!("{path}/padstack/layers")),
    );
}
