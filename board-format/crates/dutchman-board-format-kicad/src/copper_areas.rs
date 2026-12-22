//! Copper regions, zones, and keepouts, in the forms of our CC0 KiCad 10 boards.
//!
//! A plain copper region becomes a filled graphic, never a zone. A zone keeps its designed
//! boundary and known settings; its saved fill is written only when it is current. A keepout
//! becomes a rule area. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::{point, quoted};
use dutchman_board_core::{Budget, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::{
    Board, CopperRegion, Curve, CurveUse, FillStyle, FillValidity, Id, Keepout, LayerKind, NetRef,
    ObjectClass, Point, Region, Restriction, Side, Thermal, ThermalMode, Zone,
};
use std::collections::{BTreeMap, BTreeSet};

/// Points closer than this are one point, millimeters (KiCad's own grid is one nanometer).
const SAME_POINT: f64 = 1e-6;
/// The boundary hatch KiCad draws on screen. It is a display choice, not a design value.
const DISPLAY_HATCH: &str = "(hatch edge 0.5)";

const OUTSIDE: &str = "Outside the KiCad board writer envelope";
const UNKNOWN: &str = "The value is unknown, so none is written; KiCad may apply its own default";

/// Writes every copper region, zone, and keepout of the board, in ID order.
pub(super) fn write(
    board: &Board,
    stack_output: &str,
    budget: &Budget,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    let mut writer = Writer {
        board,
        layers: copper_names(board, stack_output.contains("(stackup")),
        meter: WorkMeter::new(budget),
        output,
        notes,
    };
    for (id, region) in &board.copper_regions {
        writer.copper_region(&format!("{path}/copper_regions/{id}"), region)?;
        writer.check(budget)?;
    }
    for (id, zone) in &board.zones {
        writer.zone(&format!("{path}/zones/{id}"), zone)?;
        writer.check(budget)?;
    }
    for (id, keepout) in &board.keepouts {
        writer.keepout(&format!("{path}/keepouts/{id}"), keepout)?;
        writer.check(budget)?;
    }
    Ok(())
}

/// The written name of each copper layer. Internal layers have one only on a written stack.
fn copper_names(board: &Board, stacked: bool) -> BTreeMap<&Id, String> {
    let is_copper = |id: &&Id| {
        board
            .layers
            .get(*id)
            .is_some_and(|l| l.kind == LayerKind::Copper)
    };
    let order: Vec<&Id> = board
        .stackup
        .iter()
        .flat_map(|s| s.strata.iter())
        .filter_map(|s| s.layer.as_ref())
        .filter(is_copper)
        .collect();
    board
        .layers
        .iter()
        .filter(|(_, layer)| layer.kind == LayerKind::Copper)
        .filter_map(|(id, layer)| {
            let name = match layer.side {
                Side::Top => "F.Cu".to_string(),
                Side::Bottom => "B.Cu".to_string(),
                Side::Internal if stacked => {
                    format!("In{}.Cu", order.iter().position(|o| *o == id)?)
                }
                _ => return None,
            };
            Some((id, name))
        })
        .collect()
}

struct Writer<'a> {
    board: &'a Board,
    layers: BTreeMap<&'a Id, String>,
    meter: WorkMeter,
    output: &'a mut String,
    notes: &'a mut Vec<Note>,
}

impl Writer<'_> {
    fn check(&self, budget: &Budget) -> Result<(), Refusal> {
        budget.check(
            "max_output_bytes",
            budget.max_output_bytes,
            self.output.len() as u64,
        )?;
        Ok(())
    }

    fn dropped(&mut self, path: &str, message: &str) {
        self.notes
            .push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
    }

    fn flattened(&mut self, path: &str, message: &str) {
        self.notes
            .push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    }

    fn net_name(&self, net: &NetRef) -> Option<String> {
        match net {
            NetRef::Net { id } => self.board.nets.get(id).map(|n| quoted(&n.net_name)),
            _ => None,
        }
    }

    /// Reports the common object fields, which none of these forms carry.
    fn metadata(
        &mut self,
        path: &str,
        name: &Option<String>,
        attributes: &BTreeMap<String, String>,
        source_ref: &Option<String>,
        locked: Option<bool>,
    ) {
        for (key, present) in [
            ("name", name.is_some()),
            ("attributes", !attributes.is_empty()),
            ("source_ref", source_ref.is_some()),
            ("locked", locked.is_some()),
        ] {
            if present {
                self.dropped(&format!("{path}/{key}"), OUTSIDE);
            }
        }
    }

    fn copper_region(&mut self, path: &str, copper: &CopperRegion) -> Result<(), Refusal> {
        let Some(layer) = self.layers.get(&copper.layer).cloned() else {
            self.dropped(path, "The copper layer has no written KiCad layer");
            return Ok(());
        };
        let net = self
            .net_name(&copper.net)
            .map(|name| format!(" (net {name})"))
            .unwrap_or_default();
        let mut written = false;
        for (i, region) in copper.regions.iter().enumerate() {
            let shape = if region.holes.is_empty() {
                filled_graphic(region)
            } else {
                ring(region, &mut self.meter)?.map(|r| format!("(gr_poly {}", points(&r)))
            };
            match shape {
                Some(shape) => {
                    if !region.holes.is_empty() {
                        self.flattened(&format!("{path}/regions/{i}/holes"), BRIDGED);
                    }
                    self.output.push_str(&format!(
                        "{shape} (stroke (width 0) (type default)) (fill yes) (layer {}){net})\n",
                        quoted(&layer)
                    ));
                    written = true;
                }
                None => self.dropped(
                    &format!("{path}/regions/{i}"),
                    "A filled KiCad graphic is written without a fill rule, with circular arcs at most, and with holes only when every contour is straight and they are apart",
                ),
            }
        }
        if !written {
            return Ok(());
        }
        // A filled graphic with no net says exactly that it is unconnected.
        if net.is_empty() && copper.net != NetRef::Unconnected {
            self.dropped(&format!("{path}/net"), UNKNOWN);
        }
        self.metadata(
            path,
            &copper.name,
            &copper.attributes,
            &copper.source_ref,
            copper.locked,
        );
        Ok(())
    }

    fn zone(&mut self, path: &str, zone: &Zone) -> Result<(), Refusal> {
        let ring = match zone.boundary.as_slice() {
            [region] => ring(region, &mut self.meter)?.map(|r| (r, !region.holes.is_empty())),
            _ => None,
        };
        let Some((boundary, has_holes)) = ring else {
            self.dropped(
                path,
                "A zone is written with one boundary region of straight lines, whose holes are apart",
            );
            return Ok(());
        };
        let mut layers = Vec::new();
        for (i, id) in zone.layers.iter().enumerate() {
            match self.layers.get(id) {
                Some(name) => layers.push((id, name.clone())),
                None => self.dropped(
                    &format!("{path}/layers/{i}"),
                    "The copper layer has no written KiCad layer",
                ),
            }
        }
        if layers.is_empty() {
            return Ok(());
        }
        if layers.len() > 1 {
            self.flattened(
                &format!("{path}/layers"),
                "One zone on several layers becomes one zone for each layer",
            );
        }
        if has_holes {
            self.flattened(&format!("{path}/boundary/0/holes"), BRIDGED);
        }
        let net = match self.net_name(&zone.net) {
            Some(name) => format!(" (net {name})"),
            None => {
                if zone.net != NetRef::Unconnected {
                    self.dropped(&format!("{path}/net"), UNKNOWN);
                }
                String::new()
            }
        };
        let settings = self.zone_settings(path, zone);
        let fills = self.current_fill(path, zone)?;
        for (id, name) in layers {
            let name = quoted(&name);
            self.output.push_str(&format!(
                "(zone{net} (layer {name}) {DISPLAY_HATCH}{settings}\n(polygon {})\n",
                points(&boundary)
            ));
            for ring in fills.get(id).into_iter().flatten() {
                self.output.push_str(&format!(
                    "(filled_polygon (layer {name}) {})\n",
                    points(ring)
                ));
            }
            self.output.push_str(")\n");
        }
        self.metadata(
            path,
            &zone.name,
            &zone.attributes,
            &zone.source_ref,
            zone.locked,
        );
        Ok(())
    }

    /// The known zone settings as tokens. Each unknown or unsupported one gets a note.
    fn zone_settings(&mut self, path: &str, zone: &Zone) -> String {
        let mut out = String::new();
        match zone.clearance {
            Some(clearance) => {
                out.push_str(&format!(" (connect_pads (clearance {clearance}))"));
            }
            None => self.dropped(&format!("{path}/clearance"), UNKNOWN),
        }
        match zone.min_width {
            Some(width) => out.push_str(&format!(" (min_thickness {width})")),
            None => self.dropped(&format!("{path}/min_width"), UNKNOWN),
        }
        out.push_str(" (fill yes");
        let hatch = self.hatch(path, zone);
        if hatch.is_some() {
            out.push_str(" (mode hatch)");
        }
        self.thermal(&format!("{path}/thermal"), zone.thermal.as_ref(), &mut out);
        out.push_str(&hatch.unwrap_or_default());
        out.push(')');
        // Our boards show neither a zone priority nor what each island mode number means.
        for (key, known) in [
            ("priority", zone.priority.is_some()),
            ("island_removal", zone.island_removal.is_some()),
        ] {
            self.dropped(
                &format!("{path}/{key}"),
                if known { OUTSIDE } else { UNKNOWN },
            );
        }
        if zone.tie.is_some() {
            self.dropped(&format!("{path}/tie"), OUTSIDE);
        }
        out
    }

    /// The hatch tokens of a hatched zone. No mode token means a solid fill.
    fn hatch(&mut self, path: &str, zone: &Zone) -> Option<String> {
        let style = format!("{path}/fill_style");
        match zone.fill_style {
            Some(FillStyle::Hatched) => {}
            other => {
                match other {
                    Some(FillStyle::Solid) => {}
                    None => self.dropped(&style, UNKNOWN),
                    _ => self.dropped(&style, OUTSIDE),
                }
                if zone.hatch.is_some() {
                    self.dropped(&format!("{path}/hatch"), OUTSIDE);
                }
                return None;
            }
        }
        let tokens = zone.hatch.as_ref().and_then(|hatch| {
            // KiCad stores the open gap between lines; the neutral pitch is line plus gap.
            let gap = ((hatch.pitch - hatch.width) * 1e9).round() / 1e9;
            // The grid looks the same after a quarter turn. At 0 and 45 degrees it also looks
            // the same from below, so no assumption about the direction of the angle is made.
            let angle = hatch.angle.rem_euclid(90.0);
            (gap > 0.0 && (angle == 0.0 || angle == 45.0)).then(|| {
                format!(
                    " (hatch_thickness {}) (hatch_gap {gap}) (hatch_orientation {angle})",
                    hatch.width
                )
            })
        });
        if tokens.is_none() {
            let message = "A hatch is written with a known pitch wider than its line, at 0 or 45 degrees; KiCad reads this zone as solid";
            self.dropped(&style, message);
            if zone.hatch.is_some() {
                self.dropped(&format!("{path}/hatch"), message);
            }
        }
        tokens
    }

    fn thermal(&mut self, path: &str, thermal: Option<&Thermal>, out: &mut String) {
        let Some(thermal) = thermal else {
            self.dropped(path, UNKNOWN);
            return;
        };
        if thermal.mode != ThermalMode::Relief {
            self.dropped(
                path,
                "Only thermal relief is written; KiCad may apply relief to this zone",
            );
            return;
        }
        for (key, token, value) in [
            ("gap", "thermal_gap", thermal.gap),
            ("spoke_width", "thermal_bridge_width", thermal.spoke_width),
        ] {
            match value {
                Some(value) => out.push_str(&format!(" ({token} {value})")),
                None => self.dropped(&format!("{path}/{key}"), UNKNOWN),
            }
        }
        for (key, present) in [
            ("spoke_count", thermal.spoke_count.is_some()),
            ("spoke_angle", thermal.spoke_angle.is_some()),
        ] {
            if present {
                self.dropped(&format!("{path}/{key}"), OUTSIDE);
            }
        }
    }

    /// The saved fill by layer, when it is current. A layer whose fill has one piece outside the
    /// envelope gets none at all, because a partial fill would not be the saved result.
    fn current_fill<'z>(
        &mut self,
        path: &str,
        zone: &'z Zone,
    ) -> Result<BTreeMap<&'z Id, Vec<Vec<Point>>>, Refusal> {
        let mut out = BTreeMap::new();
        let Some(fill) = &zone.fill else {
            return Ok(out);
        };
        let path = format!("{path}/fill");
        if fill.validity != FillValidity::Current {
            self.dropped(
                &path,
                "The saved fill is not known to be current, so the zone is written unfilled",
            );
            return Ok(out);
        }
        for (id, regions) in &fill.regions {
            // The layer itself already has a note.
            if !self.layers.contains_key(id) {
                continue;
            }
            let mut rings = Vec::new();
            for region in regions {
                match ring(region, &mut self.meter)? {
                    Some(ring) => rings.push(ring),
                    None => break,
                }
            }
            if rings.len() == regions.len() {
                out.insert(id, rings);
            } else {
                self.dropped(
                    &format!("{path}/regions/{id}"),
                    "A saved fill is written with straight lines and holes that are apart",
                );
            }
        }
        for (key, present) in [
            ("engine", fill.engine.is_some()),
            ("engine_version", fill.engine_version.is_some()),
            ("input_digest", fill.input_digest.is_some()),
        ] {
            if present {
                self.dropped(&format!("{path}/{key}"), OUTSIDE);
            }
        }
        Ok(out)
    }

    fn keepout(&mut self, path: &str, keepout: &Keepout) -> Result<(), Refusal> {
        if keepout.restriction != Restriction::Prohibit {
            self.dropped(path, "Only a prohibiting keepout is written as a rule area");
            return Ok(());
        }
        let mut layers = BTreeSet::new();
        if keepout.layers.is_empty() {
            layers.extend(self.layers.values().cloned());
            self.dropped(
                &format!("{path}/layers"),
                "A keepout on every layer is written on the copper layers only",
            );
        }
        for (i, id) in keepout.layers.iter().enumerate() {
            match self.layers.get(id) {
                Some(name) => {
                    layers.insert(name.clone());
                }
                None => self.dropped(
                    &format!("{path}/layers/{i}"),
                    "The layer is not a written KiCad copper layer",
                ),
            }
        }
        if layers.is_empty() {
            return Ok(());
        }
        let mut rules = String::new();
        for (token, class) in [
            ("tracks", ObjectClass::Track),
            ("vias", ObjectClass::Via),
            ("pads", ObjectClass::Pad),
            ("copperpour", ObjectClass::Pour),
            ("footprints", ObjectClass::Component),
        ] {
            let value = if keepout.affects.contains(&class) {
                "not_allowed"
            } else {
                "allowed"
            };
            rules.push_str(&format!(" ({token} {value})"));
        }
        let mut written = false;
        for (i, region) in keepout.regions.iter().enumerate() {
            let region_path = format!("{path}/regions/{i}");
            let Some(boundary) = ring(region, &mut self.meter)? else {
                self.dropped(
                    &region_path,
                    "A rule area is written with straight lines and holes that are apart",
                );
                continue;
            };
            if !region.holes.is_empty() {
                self.flattened(&format!("{region_path}/holes"), BRIDGED);
            }
            for name in &layers {
                self.output.push_str(&format!(
                    "(zone (layer {}) {DISPLAY_HATCH} (keepout{rules})\n(polygon {}))\n",
                    quoted(name),
                    points(&boundary)
                ));
            }
            written = true;
        }
        if !written {
            return Ok(());
        }
        if layers.len() > 1 || keepout.regions.len() > 1 {
            self.flattened(
                path,
                "One keepout becomes one rule area for each layer and region",
            );
        }
        if !keepout.rule_overrides.is_empty() {
            self.dropped(&format!("{path}/rule_overrides"), OUTSIDE);
        }
        self.metadata(
            path,
            &keepout.name,
            &keepout.attributes,
            &keepout.source_ref,
            keepout.locked,
        );
        Ok(())
    }
}

const BRIDGED: &str =
    "Holes join the outer contour through zero-width bridges; the covered area is exact";

fn points(ring: &[Point]) -> String {
    let mut out = String::from("(pts");
    for p in ring {
        out.push_str(&format!(" (xy {})", point(*p)));
    }
    out.push(')');
    out
}

fn near(a: Point, b: Point, tolerance: f64) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= tolerance
}

// ----- plain copper -----

/// A region without holes as an unfinished `gr_circle` or `gr_poly`: exact, or nothing.
fn filled_graphic(region: &Region) -> Option<String> {
    if !region.holes.is_empty() || region.fill_rule.is_some() {
        return None;
    }
    if let [CurveUse {
        curve: Curve::Circle { center, radius },
        interval: None,
        ..
    }] = region.outer.as_slice()
    {
        return Some(format!(
            "(gr_circle (center {}) (end {})",
            point(*center),
            point(Point::new(center.x + radius, center.y))
        ));
    }
    let mut out = String::from("(gr_poly (pts");
    let mut last: Option<Point> = None;
    let mut pieces = 0usize;
    for used in &region.outer {
        let (a, b) = used.effective_interval()?;
        let (a, b) = if used.reversed { (b, a) } else { (a, b) };
        let sweep = match &used.curve {
            Curve::Line { .. } => {
                let start = used.curve.point_at(a)?;
                // An arc before this line already ends here.
                if last.is_none_or(|p| !near(p, start, 1e-9)) {
                    out.push_str(&format!(" (xy {})", point(start)));
                }
                last = None;
                pieces += 1;
                continue;
            }
            Curve::Arc { sweep, .. } => sweep * (b - a),
            Curve::Circle { .. } => 360.0 * (b - a),
            _ => return None,
        };
        // No test board shows an arc of more than half a turn, so we write two shorter ones.
        let parts = if sweep.abs() > 180.0 { 2 } else { 1 };
        for i in 0..parts {
            let t = a + (b - a) * f64::from(i) / f64::from(parts);
            let u = a + (b - a) * f64::from(i + 1) / f64::from(parts);
            let end = used.curve.point_at(u)?;
            out.push_str(&format!(
                " (arc (start {}) (mid {}) (end {}))",
                point(used.curve.point_at(t)?),
                point(used.curve.point_at((t + u) / 2.0)?),
                point(end)
            ));
            last = Some(end);
            pieces += 1;
        }
    }
    out.push(')');
    (pieces >= 2).then_some(out)
}

// ----- one ring with its holes -----

/// The corners of a contour made of lines only.
fn corners(path: &[CurveUse]) -> Option<Vec<Point>> {
    let mut out: Vec<Point> = Vec::with_capacity(path.len());
    for used in path {
        if !matches!(used.curve, Curve::Line { .. }) {
            return None;
        }
        let (start, _) = used.endpoints()?;
        if out.last().is_none_or(|p| !near(*p, start, 1e-9)) {
            out.push(start);
        }
    }
    while out.len() > 1
        && matches!((out.first(), out.last()), (Some(a), Some(b)) if near(*a, *b, 1e-9))
    {
        out.pop();
    }
    (out.len() >= 3).then_some(out)
}

/// The region as one closed ring. Each hole is reached by a zero-width bridge from its leftmost
/// corner to the nearest contour on its left, the form KiCad saves its own fills in. `None` when
/// a contour is not made of lines, has a fill rule, or touches or crosses another contour.
fn ring(region: &Region, meter: &mut WorkMeter) -> Result<Option<Vec<Point>>, Refusal> {
    if region.fill_rule.is_some() {
        return Ok(None);
    }
    let Some(mut ring) = corners(&region.outer) else {
        return Ok(None);
    };
    if region.holes.is_empty() {
        return Ok(Some(ring));
    }
    let mut holes = Vec::with_capacity(region.holes.len());
    for hole in &region.holes {
        let Some(mut hole) = corners(hole) else {
            return Ok(None);
        };
        let first = hole
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)))
            .map_or(0, |(i, _)| i);
        hole.rotate_left(first);
        holes.push(hole);
    }
    if contours_cross(&ring, &holes, meter)? {
        return Ok(None);
    }
    // From left to right, everything on a hole's left is already part of the ring.
    let key = |h: &Vec<Point>| h.first().copied().unwrap_or_default();
    holes.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
    });
    for hole in &holes {
        meter.spend(ring.len() as u64)?;
        match bridge(&ring, hole) {
            Some(joined) => ring = joined,
            None => return Ok(None),
        }
    }
    Ok(Some(ring))
}

/// Adds one hole to the ring. `None` when the hole touches the ring or lies outside the copper.
fn bridge(ring: &[Point], hole: &[Point]) -> Option<Vec<Point>> {
    let from = *hole.first()?;
    let next = |i: usize| ring.get(i + 1).or_else(|| ring.first()).copied();
    // The nearest point of the ring straight to the left.
    let mut best: Option<(usize, f64)> = None;
    for (i, a) in ring.iter().enumerate() {
        let b = next(i)?;
        if from.y < a.y.min(b.y) || from.y > a.y.max(b.y) {
            continue;
        }
        let x = if a.y == b.y {
            if a.x.min(b.x) <= from.x && from.x <= a.x.max(b.x) {
                from.x
            } else {
                a.x.max(b.x)
            }
        } else {
            a.x + (from.y - a.y) / (b.y - a.y) * (b.x - a.x)
        };
        if x <= from.x && best.is_none_or(|(_, found)| x > found) {
            best = Some((i, x));
        }
    }
    let (edge, x) = best?;
    let mut to = Point::new(x, from.y);
    if near(to, from, SAME_POINT) {
        return None;
    }
    let mut at = edge;
    if ring.iter().any(|p| near(*p, to, SAME_POINT)) {
        // Bridges pass a corner more than once; take the pass that opens toward the hole.
        at = (0..ring.len()).find(|&i| {
            let previous = i.checked_sub(1).map_or(ring.last(), |j| ring.get(j));
            match (ring.get(i), previous, next(i)) {
                (Some(v), Some(p), Some(n)) => {
                    near(*v, to, SAME_POINT) && opens_toward(*p, *v, n, from)
                }
                _ => false,
            }
        })?;
        to = *ring.get(at)?;
    } else if next(edge)?.y >= ring.get(edge)?.y {
        // Copper is on the left of the ring's direction, so this edge must run down.
        return None;
    }
    let mut out = Vec::with_capacity(ring.len() + hole.len() + 3);
    out.extend_from_slice(ring.get(..=at)?);
    if out.last() != Some(&to) {
        out.push(to);
    }
    out.extend_from_slice(hole);
    out.push(from);
    out.push(to);
    out.extend_from_slice(ring.get(at + 1..)?);
    Some(out)
}

/// Whether the inside of a counterclockwise ring at corner `v` contains the direction to `target`.
fn opens_toward(previous: Point, v: Point, next: Point, target: Point) -> bool {
    let angle = |p: Point| (p.y - v.y).atan2(p.x - v.x);
    let turn = |p: Point| (angle(p) - angle(next)).rem_euclid(std::f64::consts::TAU);
    let opening = match turn(previous) {
        t if t == 0.0 => std::f64::consts::TAU,
        t => t,
    };
    let direction = turn(target);
    direction > 0.0 && direction < opening
}

/// Whether two different contours of one region cross. Edges are compared in order of their left
/// ends, so only edges that share a range of X are tested against each other.
fn contours_cross(
    outer: &[Point],
    holes: &[Vec<Point>],
    meter: &mut WorkMeter,
) -> Result<bool, Refusal> {
    let mut edges: Vec<(usize, Point, Point)> = Vec::new();
    for (i, contour) in std::iter::once(outer)
        .chain(holes.iter().map(Vec::as_slice))
        .enumerate()
    {
        let ends = contour.iter().cycle().skip(1);
        edges.extend(contour.iter().zip(ends).map(|(a, b)| (i, *a, *b)));
    }
    edges.sort_by(|a, b| a.1.x.min(a.2.x).total_cmp(&b.1.x.min(b.2.x)));
    for (n, (i, a, b)) in edges.iter().enumerate() {
        let right = a.x.max(b.x);
        for (j, c, d) in edges.iter().skip(n + 1) {
            if c.x.min(d.x) > right {
                break;
            }
            meter.spend(1)?;
            if i != j && segments_cross(*a, *b, *c, *d) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let opposite = |s: f64, t: f64| (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0);
    opposite(side(a, b, c), side(a, b, d)) && opposite(side(c, d, a), side(c, d, b))
}
