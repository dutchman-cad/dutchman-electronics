//! A zone's spoke angle can be kept on its round pads when all nearby relief zones agree.
//! We check the pad frame that the writer actually emits, including the part's placement.
use super::{
    add, build, flip_for, num, one_turn, parts, turned, Built, Flip, Layers, ALL_COPPER,
    OUTER_COPPER,
};
use crate::copper_areas;
use dutchman_board_core::{Refusal, WorkMeter};
use dutchman_board_model::{
    point_in_polygon, Component, Id, NetRef, Pad, Point, Shape, Side, ThermalMode, Zone,
};
use std::collections::{BTreeMap, BTreeSet};

/// Degrees: we have measured whole quarter turns only.
const QUARTER_TOLERANCE: f64 = 1e-6;

#[derive(Default)]
pub(super) struct Angles {
    /// One entry for each pad emitted from a source pad, in the order of `build`.
    pads: BTreeMap<(Id, Id), Vec<Option<f64>>>,
    pub(super) kept: BTreeSet<Id>,
}

struct Relief<'a> {
    id: &'a Id,
    zone: &'a Zone,
    boundary: Option<Vec<Area>>,
}

struct Area {
    outer: Vec<Point>,
    holes: Vec<Vec<Point>>,
}

impl Area {
    fn holds(&self, at: Point, meter: &mut WorkMeter) -> Result<bool, Refusal> {
        meter.spend(
            (self.outer.len() as u64)
                .saturating_mul(2)
                .saturating_add(1),
        )?;
        if !contains(&self.outer, at) {
            return Ok(false);
        }
        for hole in &self.holes {
            meter.spend((hole.len() as u64).saturating_mul(2).saturating_add(1))?;
            if contains(hole, at) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Angles {
    pub(super) fn new(layers: &Layers, meter: &mut WorkMeter) -> Result<Self, Refusal> {
        let board = layers.board;
        meter.spend((board.zones.len() as u64).saturating_mul(2))?;
        if !board.zones.values().any(|zone| {
            zone.thermal
                .as_ref()
                .is_some_and(|t| t.mode == ThermalMode::Relief && t.spoke_angle.is_some())
        }) {
            return Ok(Self::default());
        }
        let mut out = Self::default();
        // A zone with no round pads loses no angle. Each pad that cannot keep it removes the zone.
        let mut zones = Vec::new();
        for (id, zone) in &board.zones {
            if !zone
                .thermal
                .as_ref()
                .is_some_and(|t| t.mode == ThermalMode::Relief)
            {
                continue;
            }
            let boundary = boundary(zone, meter)?;
            if boundary.is_some() && zone.thermal.as_ref().and_then(|t| t.spoke_angle).is_some() {
                out.kept.insert(id.clone());
            }
            zones.push(Relief { id, zone, boundary });
        }
        for (part, component) in &board.components {
            meter.spend(1)?;
            let Some(footprint) = board.footprints.get(&component.footprint) else {
                continue;
            };
            for (id, pad) in &footprint.pads {
                out.pad(layers, &zones, component, (part, id), pad, meter)?;
            }
        }
        Ok(out)
    }

    pub(super) fn get(&self, part: &str, pad: &str) -> &[Option<f64>] {
        self.pads
            .get(&(part.to_string(), pad.to_string()))
            .map_or(&[], Vec::as_slice)
    }

    fn pad(
        &mut self,
        layers: &Layers,
        zones: &[Relief<'_>],
        component: &Component,
        ids: (&Id, &Id),
        pad: &Pad,
        meter: &mut WorkMeter,
    ) -> Result<(), Refusal> {
        meter.spend(1)?;
        let (part, id) = ids;
        let Some(net @ NetRef::Net { .. }) = component.pad_nets.get(id) else {
            return Ok(());
        };
        meter.spend(super::work(pad).saturating_add(layers.looked_at))?;
        let flip = flip_for(component);
        let copper = copper_layers(layers, pad, flip, meter)?;
        if !copper.values().any(|round| *round) {
            return Ok(());
        }
        let placement = &component.placement;
        let at = add(
            placement.position,
            turned(flip.apply(pad.position), placement.rotation),
        );
        let mut touching = Vec::new();
        let mut agreed = None;
        let mut known = true;
        let mut needs_angle = false;
        for relief in zones {
            meter.spend(1_u64.saturating_add(relief.zone.layers.len() as u64))?;
            if &relief.zone.net != net
                || !relief
                    .zone
                    .layers
                    .iter()
                    .any(|l| copper.contains_key(l.as_str()))
            {
                continue;
            }
            let inside = match &relief.boundary {
                None => {
                    known = false;
                    true
                }
                Some(areas) => {
                    let mut inside = false;
                    for area in areas {
                        inside |= area.holds(at, meter)?;
                    }
                    inside
                }
            };
            if !inside {
                continue;
            }
            let angle = relief
                .zone
                .thermal
                .as_ref()
                .and_then(|t| t.spoke_angle)
                .filter(|a| a.is_finite());
            match angle {
                Some(angle) if agreed.is_none_or(|a| a == angle) => agreed = Some(angle),
                _ => known = false,
            }
            if relief
                .zone
                .layers
                .iter()
                .any(|l| copper.get(l.as_str()) == Some(&true))
            {
                needs_angle |= angle.is_some();
                touching.push(relief);
            }
        }
        if touching.is_empty() {
            return Ok(());
        }
        // A pad's own relief or angle wins. Unequal settings cannot be written on one KiCad pad.
        meter.spend((pad.padstack.thermal.len() as u64).saturating_mul(2))?;
        let mut own = pad.padstack.thermal.values();
        let first = own.next();
        let uniform = own.all(|t| Some(t) == first);
        let own_angle = first.filter(|_| uniform).and_then(|t| t.spoke_angle);
        let inherited = uniform
            && pad
                .padstack
                .thermal
                .values()
                .all(|t| t.spoke_angle.is_none() && t.mode == ThermalMode::Inherit);
        let built = if matches!(placement.side, Side::Top | Side::Bottom) {
            build(layers, pad, flip).ok()
        } else {
            None
        };
        let written_work = (layers.stack.len() as u64).saturating_add(1);
        let part_count = built.as_ref().map_or(0, Vec::len) as u64;
        meter.spend(
            part_count
                .saturating_mul(copper.len() as u64)
                .saturating_mul(written_work),
        )?;
        let assigned: Vec<Option<f64>> = built
            .iter()
            .flatten()
            .map(|built| {
                let round = copper
                    .iter()
                    .any(|(layer, round)| *round && written_on(layers, built, layer));
                (known
                    && needs_angle
                    && inherited
                    && round
                    && quarter_turn(component, pad, built)
                    && !built.bare
                    && built.approximated.is_empty())
                .then_some(agreed)
                .flatten()
            })
            .collect();
        for relief in touching {
            meter.spend(relief.zone.layers.len() as u64)?;
            let angle = relief.zone.thermal.as_ref().and_then(|t| t.spoke_angle);
            for layer in relief
                .zone
                .layers
                .iter()
                .filter(|l| copper.get(l.as_str()) == Some(&true))
            {
                meter.spend(part_count.saturating_mul(written_work))?;
                let kept = built
                    .iter()
                    .flatten()
                    .zip(&assigned)
                    .any(|(built, assigned)| {
                        written_on(layers, built, layer)
                            && quarter_turn(component, pad, built)
                            && angle.is_some()
                            && (own_angle.or(*assigned) == angle)
                    });
                if !kept {
                    self.kept.remove(relief.id);
                }
            }
        }
        if assigned.iter().any(Option::is_some) {
            self.pads.insert((part.clone(), id.clone()), assigned);
        }
        Ok(())
    }
}

fn boundary(zone: &Zone, meter: &mut WorkMeter) -> Result<Option<Vec<Area>>, Refusal> {
    let mut areas = Vec::new();
    for region in &zone.boundary {
        meter.spend(1)?;
        if region.fill_rule.is_some() {
            return Ok(None);
        }
        let Some(outer) = copper_areas::chords(&region.outer, meter)? else {
            return Ok(None);
        };
        let mut holes = Vec::new();
        meter.spend(region.holes.len() as u64)?;
        for hole in &region.holes {
            let Some(hole) = copper_areas::chords(hole, meter)? else {
                return Ok(None);
            };
            holes.push(hole);
        }
        areas.push(Area { outer, holes });
    }
    Ok(Some(areas))
}

/// The boundary belongs to the outer contour; a hole's boundary belongs to the hole.
fn contains(contour: &[Point], at: Point) -> bool {
    if point_in_polygon(at, contour) {
        return true;
    }
    let ends = contour.iter().cycle().skip(1);
    contour.iter().zip(ends).any(|(a, b)| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let square = dx * dx + dy * dy;
        let t = if square > 0.0 {
            (((at.x - a.x) * dx + (at.y - a.y) * dy) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        at.distance(Point::new(a.x + t * dx, a.y + t * dy)) <= super::SAME
    })
}

/// Physical copper layer IDs and whether their source shape is round. Bottom parts reverse the stack.
fn copper_layers<'a>(
    layers: &'a Layers,
    pad: &Pad,
    flip: Flip,
    meter: &mut WorkMeter,
) -> Result<BTreeMap<&'a str, bool>, Refusal> {
    let mut out = BTreeMap::new();
    for side in [Side::Top, Side::Internal, Side::Bottom] {
        for id in layers.copper(side) {
            meter.spend(
                (layers.stack.len() as u64)
                    .saturating_mul(2)
                    .saturating_add(1),
            )?;
            let source = if flip.bottom {
                match layers.stack.iter().position(|(layer, _)| layer == *id) {
                    Some(i) => layers.stack.iter().rev().nth(i).map(|(layer, _)| layer),
                    None => layers
                        .copper(match side {
                            Side::Top => Side::Bottom,
                            Side::Bottom => Side::Top,
                            _ => side,
                        })
                        .first()
                        .copied(),
                }
            } else {
                Some(*id)
            };
            if let Some((shape, _, _)) = source
                .and_then(|l| pad.padstack.layers.get(l))
                .and_then(parts)
            {
                out.insert(id.as_str(), matches!(shape, Shape::Circle { .. }));
            }
        }
    }
    Ok(out)
}

fn quarter_turn(component: &Component, pad: &Pad, built: &Built<'_>) -> bool {
    let flip = flip_for(component);
    let turn = num(one_turn(
        component.placement.rotation,
        flip.sign() * one_turn(pad.rotation, built.turn),
    ));
    (turn - (turn / 90.0).round() * 90.0).abs() <= QUARTER_TOLERANCE
}

fn written_on(layers: &Layers, built: &Built<'_>, layer: &str) -> bool {
    if built.layers == ALL_COPPER || built.layers == OUTER_COPPER {
        return true;
    }
    let name = match layers.board.layers.get(layer).map(|layer| layer.side) {
        Some(Side::Top) => Some("F.Cu"),
        Some(Side::Bottom) => Some("B.Cu"),
        _ => layers
            .stack
            .iter()
            .find(|(id, _)| id == layer)
            .map(|(_, name)| name.as_str()),
    };
    name.is_some_and(|name| {
        built
            .layers
            .split_whitespace()
            .any(|l| l.trim_matches('"') == name)
    })
}
