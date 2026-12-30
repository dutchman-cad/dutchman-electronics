//! Copper regions, zones, and keepouts, in the forms of our CC0 KiCad 10 boards.
//!
//! A plain copper region becomes a filled graphic, never a zone. A zone keeps its designed
//! boundary and known settings; its saved fill is written only when it is current. A keepout
//! becomes a rule area. The evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::annotations::{area_in_footprint, owner as part_of};
use super::marks::Marks;
use super::{point, quoted};
use crate::net_rules;
use crate::numbers::HALF_TURN;
use dutchman_board_core::{not_written, Budget, Note, NoteMeter, Refusal, Stage, WorkMeter};
use dutchman_board_model::{
    contours_meet as edges_meet, name_net_classes, object_path, point_in_polygon, Board, Bounds,
    CopperRegion, Curve, CurveUse, Document, FillStyle, FillValidity, Id, Keepout, LayerKind,
    NetRef, ObjectClass, ObjectKind, Point, Region, Restriction, Side, Thermal, ThermalMode, Zone,
};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

mod bridges;
mod merged;
mod tiles;

pub(super) use merged::{cut, rings, Rings};

/// Points closer than this are one point, millimeters (KiCad's own grid is one nanometer).
const SAME_POINT: f64 = 1e-6;
/// The farthest a chord may lie from its arc where no board of ours shows an arc, millimeters.
/// It is five times finer than our 0.001 mm limit, so that round clearances keep their area too.
const MAX_SAGITTA: f64 = 0.0002;
/// Millimeters: a hollow arc of filled copper with a smaller radius is written as chords. The
/// clearance circles around vias and pads are this small.
const HOLLOW_RADIUS: f64 = 1.0;
/// The most work to compare the outlines of zones with no priority. Beyond it, a zone counts as
/// overlapping.
const MOST_ORDER_WORK: u64 = 40_000_000;
/// The boundary hatch KiCad draws on screen. It is a display choice, not a design value.
const DISPLAY_HATCH: &str = "(hatch edge 0.5)";

/// The attribute that marks a zone with all the settings of a KiCad zone.
const KICAD_ZONE: &str = "kicad.zone";

const UNKNOWN: &str =
    "The original board does not give this value, so KiCad may use its own. Check it there";

/// Writes every copper region, zone, and keepout of the board, in the order of [`super::in_order`].
pub(super) fn write(
    board: &Board,
    copper: &[(String, String)],
    budget: &Budget,
    (output, marks): (&mut String, &mut Marks),
    notes: &mut Vec<Note>,
    path: &str,
    (kept_angles, unruled): (&BTreeSet<Id>, &BTreeSet<String>),
) -> Result<Vec<String>, Refusal> {
    let mut writer = Writer {
        board,
        layers: layer_names(board, copper),
        stacked: !copper.is_empty(),
        meter: WorkMeter::new(budget),
        report: NoteMeter::default(),
        budget,
        output,
        notes,
        placed: Vec::new(),
        shapes: Vec::new(),
        spoke_angle_kept: false,
    };
    for (id, region) in super::in_order(&board.copper_regions) {
        writer.check()?;
        // A shape of a part is in its footprint.
        if part_of(board, region.owner.as_ref()).is_some() {
            continue;
        }
        let from = writer.output.len();
        let at = object_path(path, "copper_regions", id);
        writer.copper_region(&at, region, false)?;
        if region.owner.is_some() && writer.output.len() > from {
            writer.left_out(&format!("{at}/owner"));
        }
        let locked = region.locked == Some(true);
        marks.stamp(writer.output, from, ObjectKind::CopperRegion, id, locked);
    }
    for (id, zone) in super::in_order(&board.zones) {
        writer.check()?;
        writer.spoke_angle_kept = kept_angles.contains(id);
        let from = writer.output.len();
        writer.zone(&object_path(path, "zones", id), zone, unruled.contains(id))?;
        // A KiCad zone has its lock among its own words.
        let own = has_kicad_settings(zone) && !written_as_shapes(zone);
        let locked = !own && zone.locked == Some(true);
        marks.stamp(writer.output, from, ObjectKind::Zone, id, locked);
    }
    writer.unordered_zones()?;
    for (id, keepout) in super::in_order(&board.keepouts) {
        writer.check()?;
        // A keepout of a part is in its footprint.
        if part_of(board, keepout.owner.as_ref()).is_some() {
            continue;
        }
        let from = writer.output.len();
        let at = object_path(path, "keepouts", id);
        writer.keepout(&at, keepout)?;
        if keepout.owner.is_some() && writer.output.len() > from {
            writer.left_out(&format!("{at}/owner"));
        }
        let locked = keepout.locked == Some(true);
        marks.stamp(writer.output, from, ObjectKind::Keepout, id, locked);
    }
    Ok(writer.shapes)
}

/// The copper shapes and keepouts of each part that owns some, as they stand in its footprint. A
/// shape is in the frame of the part, with its net: KiCad keeps the net that a shape of a footprint
/// states. A keepout keeps its board coordinates, as KiCad 10.0.9 saved one inside a footprint of
/// our CC0 board `k10-footprint-zone`.
pub(super) fn footprint_shapes(
    board: &Board,
    copper: &[(String, String)],
    budget: &Budget,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<BTreeMap<Id, String>, Refusal> {
    let mut output = String::new();
    // Where the text of each shape is, and whose it is.
    let mut spans: Vec<(&Id, std::ops::Range<usize>)> = Vec::new();
    let mut writer = Writer {
        board,
        layers: layer_names(board, copper),
        stacked: !copper.is_empty(),
        meter: WorkMeter::new(budget),
        report: NoteMeter::default(),
        budget,
        output: &mut output,
        notes,
        placed: Vec::new(),
        shapes: Vec::new(),
        spoke_angle_kept: false,
    };
    for (id, region) in super::in_order(&board.copper_regions) {
        let Some(part) = part_of(board, region.owner.as_ref()) else {
            continue;
        };
        let Some(component) = board.components.get(part) else {
            continue;
        };
        writer.check()?;
        let path = object_path(path, "copper_regions", id);
        let turned: Option<Vec<_>> = region
            .regions
            .iter()
            .map(|area| area_in_footprint(&component.placement, area))
            .collect();
        let Some(regions) = turned else {
            writer.dropped(
                &path,
                "This copper shape of a part has a curve that we cannot turn with the part, so \
                 it is missing from the new file",
            );
            continue;
        };
        let local = CopperRegion {
            regions,
            ..region.clone()
        };
        let from = writer.output.len();
        writer.copper_region(&path, &local, false)?;
        if region.locked == Some(true) {
            super::marks::lock(writer.output, from);
        }
        spans.push((part, from..writer.output.len()));
    }
    for (id, keepout) in &board.keepouts {
        let Some(part) = part_of(board, keepout.owner.as_ref()) else {
            continue;
        };
        writer.check()?;
        let path = format!("{path}/keepouts/{id}");
        let from = writer.output.len();
        writer.keepout(&path, keepout)?;
        spans.push((part, from..writer.output.len()));
        if keepout.locked == Some(true) {
            writer.left_out(&format!("{path}/locked"));
        }
    }
    let mut held: BTreeMap<Id, String> = BTreeMap::new();
    for (part, span) in spans {
        let text = held.entry(part.clone()).or_default();
        // Each shape is one line.
        for line in output.get(span).unwrap_or_default().split_inclusive('\n') {
            match line.strip_prefix("(gr_") {
                Some(rest) => {
                    text.push_str("(fp_");
                    text.push_str(rest);
                }
                None => text.push_str(line),
            }
        }
    }
    Ok(held)
}

/// The written name of each copper layer. Internal layers have one only in the layer table.
fn layer_names<'a>(board: &'a Board, copper: &[(String, String)]) -> BTreeMap<&'a Id, String> {
    board
        .layers
        .iter()
        .filter(|(_, layer)| layer.kind == LayerKind::Copper)
        .filter_map(|(id, layer)| {
            let name = match layer.side {
                Side::Top => "F.Cu".to_string(),
                Side::Bottom => "B.Cu".to_string(),
                Side::Internal => copper.iter().find(|(c, _)| c == id)?.1.clone(),
                _ => return None,
            };
            Some((id, name))
        })
        .collect()
}

struct Writer<'a> {
    /// Every round pad within the current zone kept its angle, or there was no round pad.
    spoke_angle_kept: bool,
    board: &'a Board,
    layers: BTreeMap<&'a Id, String>,
    /// Whether the stack of the board is one KiCad can have.
    stacked: bool,
    meter: WorkMeter,
    report: NoteMeter,
    budget: &'a Budget,
    output: &'a mut String,
    notes: &'a mut Vec<Note>,
    /// The zones written so far.
    placed: Vec<Placed>,
    /// The paths of the filled shapes written with a named net, in the order they are written.
    shapes: Vec<String>,
}

/// A written zone, as far as its fill order matters.
struct Placed {
    path: String,
    layers: Vec<String>,
    rings: Vec<Ring>,
    /// Whether the document states no priority.
    unordered: bool,
}

impl Writer<'_> {
    /// Checks the output and the loss report so far. Every written shape repeats a net name and a
    /// layer name, so one object with many shapes is checked after each of them.
    fn check(&mut self) -> Result<(), Refusal> {
        self.budget.check(
            "max_output_bytes",
            self.budget.max_output_bytes,
            self.output.len() as u64,
        )?;
        self.report.check(self.budget, self.notes)?;
        Ok(())
    }

    /// Notes a value that the KiCad board does not get.
    fn left_out(&mut self, path: &str) {
        self.dropped(path, &not_written("the KiCad board", path));
    }

    fn dropped(&mut self, path: &str, message: &str) {
        self.notes
            .push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
    }

    fn flattened(&mut self, path: &str, message: &str) {
        self.notes
            .push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    }

    /// Reports how far the chords written for the arcs of an area lie from the true curve.
    fn chorded(&mut self, path: &str, deviation: Option<f64>) {
        if let Some(deviation) = deviation {
            // Rounded up, so that the stated number is never too small.
            let limit = (deviation * 1e6).ceil() / 1e6;
            self.flattened(
                path,
                &format!(
                    "Circular arcs are written as chords at most {limit} mm from the true curve"
                ),
            );
        }
    }

    /// Reports the hollow arcs of filled copper that are written as chords.
    fn hollowed(&mut self, path: &str, deviation: Option<f64>) {
        if let Some(deviation) = deviation {
            // Rounded up, so that the stated number is never too small.
            let limit = (deviation * 1e6).ceil() / 1e6;
            let message = format!(
                "Small arcs around a gap in the copper become short straight lines, at most \
                 {limit} mm from the true curve, so that KiCad does not measure a smaller gap \
                 than the board has"
            );
            let mut note =
                Note::new("geometry.approximated", Stage::Encode, message).with_path(path);
            note.method = Some("Uniform angular chords".into());
            note.error_bound = Some(limit);
            self.notes.push(note);
        }
    }

    /// Reports contours that were joined into the rings of a region.
    fn joined(&mut self, path: &str, found: &Rings) {
        joined_notes(self.notes, path, found);
    }

    /// Why a copper layer has no name in the file.
    fn no_layer(&self, id: &Id) -> &'static str {
        let layer = self.board.layers.get(id);
        let inner = layer.is_some_and(|l| l.kind == LayerKind::Copper && l.side == Side::Internal);
        if !inner {
            "We do not know whether this copper layer is on top, on the bottom, or inside, so \
             this is missing from the new file"
        } else if self.stacked {
            "The layer stack does not list this inner copper layer, so this is missing from the \
             new file"
        } else {
            "KiCad needs an even number of copper layers, from 2 to 32, in order from top to \
             bottom. This board does not give that, so this inner copper is missing from the \
             new file"
        }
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
                self.left_out(&format!("{path}/{key}"));
            }
        }
    }

    fn copper_region(
        &mut self,
        path: &str,
        copper: &CopperRegion,
        of_zone: bool,
    ) -> Result<(), Refusal> {
        let Some(layer) = self.layers.get(&copper.layer).cloned() else {
            self.dropped(path, self.no_layer(&copper.layer));
            return Ok(());
        };
        let net = self
            .net_name(&copper.net)
            .map(|name| format!(" (net {name})"))
            .unwrap_or_default();
        let mut written = false;
        for (i, region) in copper.regions.iter().enumerate() {
            self.check()?;
            // A saved fill is a list of regions by layer; a copper area holds its in `regions`.
            let region_path = if of_zone {
                format!("{path}/{i}")
            } else {
                format!("{path}/regions/{i}")
            };
            // How many shapes a large area is written as, when it is cut into pieces.
            let mut pieces = None;
            let shapes = if region.holes.is_empty() && region.fill_rule.is_none() {
                // A circle stays one graphic of its own.
                let large = match contour(&region.outer, &mut self.meter)? {
                    Some(ring) if whole_circle(&region.outer).is_none() => {
                        tiles::split(&ring, &mut self.meter)?
                    }
                    _ => None,
                };
                match large {
                    Some(large) => {
                        self.chorded(&region_path, large.deviation);
                        pieces = Some(large.pieces.len());
                        Some(
                            large
                                .pieces
                                .iter()
                                .map(Vec::as_slice)
                                .map(polygon)
                                .collect(),
                        )
                    }
                    None => filled_graphic(region).map(|shape| vec![shape]),
                }
            } else {
                match rings(region, Arcs::Exact, &mut self.meter)? {
                    Some(mut found) => {
                        self.joined(&region_path, &found);
                        let mut deviation = None;
                        for ring in &mut found.rings {
                            let chorded = chord_hollows(&mut ring.corners, &mut self.meter)?;
                            deviation = larger(deviation, chorded);
                        }
                        self.hollowed(&region_path, deviation);
                        let mut polygons = Vec::with_capacity(found.rings.len());
                        let mut cut = false;
                        let mut chorded = None;
                        for ring in &found.rings {
                            match tiles::split(&ring.corners, &mut self.meter)? {
                                Some(large) => {
                                    cut = true;
                                    chorded = larger(chorded, large.deviation);
                                    polygons.extend(
                                        large.pieces.iter().map(Vec::as_slice).map(polygon),
                                    );
                                }
                                None => polygons.push(polygon(&ring.corners)),
                            }
                        }
                        self.chorded(&region_path, chorded);
                        pieces = cut.then_some(polygons.len());
                        Some(polygons)
                    }
                    None => None,
                }
            };
            let Some(shapes) = shapes else {
                self.dropped(
                    &region_path,
                    "This copper shape has a curve KiCad cannot draw, is too complex, or has no \
                     copper left, so it is missing from the new file",
                );
                continue;
            };
            if !region.holes.is_empty() {
                self.flattened(&format!("{region_path}/holes"), BRIDGED);
            }
            if let Some(pieces) = pieces {
                self.flattened(
                    &region_path,
                    &format!(
                        "This large copper area is written as {pieces} pieces that share their \
                         edges, so that KiCad opens the file fast. The covered area is the same"
                    ),
                );
            }
            for shape in shapes {
                self.output.push_str(&format!(
                    "{shape} (stroke (width 0) (type default)) (fill yes) (layer {}){net})\n",
                    quoted(&layer)
                ));
                self.check()?;
                written = true;
                if let NetRef::Net { id } = &copper.net {
                    let net = self.board.nets.get(id);
                    if net.is_some_and(|net| !net.net_name.is_empty()) {
                        self.shapes.push(path.to_string());
                    }
                }
            }
        }
        if !written {
            return Ok(());
        }
        // A filled graphic with no net says exactly that it is unconnected. The saved copper of a
        // zone has the net of its zone, which has a note of its own.
        if net.is_empty() && copper.net != NetRef::Unconnected && !of_zone {
            super::unknown_net(self.notes, format!("{path}/net"));
        }
        // The lock is added to the written shapes.
        self.metadata(
            path,
            &copper.name,
            &copper.attributes,
            &copper.source_ref,
            None,
        );
        Ok(())
    }

    fn zone(&mut self, path: &str, zone: &Zone, unruled: bool) -> Result<(), Refusal> {
        let kicad = has_kicad_settings(zone);
        // A KiCad zone states each hole of its outline as a polygon of its own.
        let apart = match zone.boundary.as_slice() {
            [region] if kicad && region.fill_rule.is_none() && !region.holes.is_empty() => {
                outline_and_holes(region, &mut self.meter)?
            }
            _ => None,
        };
        let (found, holes, chords) = match apart {
            Some((found, holes, chords)) => (Some(found), holes, chords),
            None => (
                merged::union(&zone.boundary, Arcs::Chords, &mut self.meter)?,
                Vec::new(),
                None,
            ),
        };
        self.chorded(&format!("{path}/boundary/0/holes"), chords);
        let Some(found) = found else {
            self.dropped(
                path,
                "The outline of this zone has a curve KiCad cannot draw, or is too complex, so \
                 there is no KiCad zone for it in the new file. Draw it there again",
            );
            if zone.net != NetRef::Unconnected && self.net_name(&zone.net).is_none() {
                super::unknown_net(self.notes, format!("{path}/net"));
            }
            return self.fill_as_copper(path, zone, &BTreeMap::new());
        };
        let boundary = &found.rings;
        let several = zone.boundary.len() > 1;
        let mut layers = Vec::new();
        for (i, id) in zone.layers.iter().enumerate() {
            self.check()?;
            match self.layers.get(id) {
                Some(name) => layers.push((id, name.clone())),
                None => self.dropped(&format!("{path}/layers/{i}"), self.no_layer(id)),
            }
        }
        if layers.is_empty() {
            return Ok(());
        }
        // One KiCad zone holds all the layers: the document gives them one outline, net, priority,
        // and set of settings, and only the saved fill differs.
        layers.sort_by_key(|(_, name)| rank(name));
        for (i, region) in zone.boundary.iter().enumerate() {
            self.check()?;
            if !region.holes.is_empty() && holes.is_empty() {
                self.flattened(&format!("{path}/boundary/{i}/holes"), BRIDGED);
            }
        }
        if several {
            self.several_regions(&format!("{path}/boundary"), zone.boundary.len(), &found);
        } else if boundary.joined {
            self.joined(&format!("{path}/boundary/0"), boundary);
        } else {
            self.chorded(&format!("{path}/boundary/0"), boundary.deviation());
        }
        let net = match self.net_name(&zone.net) {
            Some(name) => format!(" (net {name})"),
            None => {
                if zone.net != NetRef::Unconnected {
                    super::unknown_net(self.notes, format!("{path}/net"));
                }
                String::new()
            }
        };
        if written_as_shapes(zone) {
            self.flattened(
                path,
                if unruled {
                    "This zone becomes fixed copper shapes, not a KiCad zone, because a clearance \
                     rule for one net or net class is left out and a new fill would keep another \
                     distance there. You cannot fill or reshape it in KiCad"
                } else {
                    "This zone becomes fixed copper shapes, not a KiCad zone, because the original \
                     does not give every fill setting and a new fill could break connections. You \
                     cannot fill or reshape it in KiCad"
                },
            );
            self.metadata(path, &zone.name, &zone.attributes, &zone.source_ref, None);
            return self.fill_as_copper(path, zone, &BTreeMap::new());
        }
        let settings = self.zone_settings(path, zone);
        let display = display_hatch(zone);
        let (locked, named) = match (kicad, zone.locked, &zone.name) {
            (false, _, _) => (String::new(), String::new()),
            (true, locked, name) => (
                match locked {
                    Some(true) => " (locked yes)".to_string(),
                    _ => String::new(),
                },
                name.as_ref()
                    .map(|name| format!(" (name {})", quoted(name)))
                    .unwrap_or_default(),
            ),
        };
        let fills = self.current_fill(path, zone)?;
        self.fill_as_copper(path, zone, &fills)?;
        let mut written: Vec<String> = layers.iter().map(|(_, name)| name.clone()).collect();
        written.dedup();
        let on = layer_token(&written);
        let id = zone.attributes.get(UUID);
        let id = id.filter(|value| kicad && written_attribute(UUID, value));
        let alone = boundary.rings.len() == 1;
        // The saved rings of each layer, each with the zone of the piece that has most of its
        // corners.
        let mut saved_fills = Vec::with_capacity(layers.len());
        for (layer, name) in layers {
            let saved = fills.get(layer).map_or(&[][..], Vec::as_slice);
            let mut owners = Vec::with_capacity(saved.len());
            for ring in saved {
                // One region in one piece has nothing to choose between.
                owners.push(if several || boundary.rings.len() > 1 {
                    owner(&boundary.rings, ring, &mut self.meter)?
                } else {
                    Some(0)
                });
            }
            if owners.contains(&None) {
                self.dropped(
                    &format!("{path}/fill/regions/{layer}"),
                    "Some saved copper lies outside every zone in the new file, so it is \
                     missing there. Fill the zones again and check it",
                );
            }
            saved_fills.push((quoted(&name), saved, owners));
        }
        let mut copy = 0_u8;
        for (piece, outline) in boundary.rings.iter().enumerate() {
            let uuid = id.map(|id| copy_uuid(id, (!alone).then_some(copy)));
            copy = copy.wrapping_add(1);
            let uuid = uuid.unwrap_or_default();
            self.output.push_str(&format!(
                "(zone{net}{locked} {on}{named}{uuid} {display}{settings}\n(polygon {})\n",
                points(&outline.corners)
            ));
            for hole in &holes {
                self.output
                    .push_str(&format!("(polygon {})\n", points(hole)));
            }
            for (name, saved, owners) in &saved_fills {
                for (ring, _) in saved.iter().zip(owners).filter(|(_, o)| **o == Some(piece)) {
                    self.output.push_str(&format!(
                        "(filled_polygon (layer {name}) {})\n",
                        points(ring)
                    ));
                }
                self.check()?;
            }
            self.output.push_str(")\n");
            self.check()?;
        }
        if kicad {
            let mut attributes = zone.attributes.clone();
            attributes.retain(|key, value| !written_attribute(key, value));
            self.metadata(path, &None, &attributes, &zone.source_ref, None);
        } else {
            self.metadata(path, &zone.name, &zone.attributes, &zone.source_ref, None);
        }
        self.placed.push(Placed {
            path: path.to_string(),
            layers: written,
            rings: found.rings.rings,
            unordered: zone.priority.is_none(),
        });
        Ok(())
    }

    /// Notes, for each layer, the zones with no priority whose outlines overlap another zone.
    /// Where a zone overlaps none, its priority has no meaning, and nothing is lost.
    fn unordered_zones(&mut self) -> Result<(), Refusal> {
        let placed = std::mem::take(&mut self.placed);
        let mut local = WorkMeter::new(&Budget {
            max_work_units: MOST_ORDER_WORK,
            ..Budget::default()
        });
        let layers: BTreeSet<&String> = placed.iter().flat_map(|z| &z.layers).collect();
        for layer in layers {
            let here: Vec<&Placed> = placed.iter().filter(|z| z.layers.contains(layer)).collect();
            let mut paths = Vec::new();
            for (i, zone) in here.iter().enumerate().filter(|(_, z)| z.unordered) {
                let mut others = here.iter().enumerate().filter(|&(j, _)| j != i);
                if others.any(|(_, other)| overlapping(&zone.rings, &other.rings, &mut local)) {
                    paths.push(format!("{}/priority", zone.path));
                }
            }
            if paths.is_empty() {
                continue;
            }
            let message = format!(
                "The priority of {} zone(s) on {layer} that overlap other zones is unknown, so \
                 none is written; KiCad may fill a shared area from either zone",
                paths.len()
            );
            let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
            note.count = paths.len() as u64;
            for path in paths {
                note = note.with_path(path);
            }
            self.notes.push(note);
        }
        self.meter.spend(local.used().min(MOST_ORDER_WORK))?;
        self.check()
    }

    /// Writes the current fill of each layer that did not go into a zone as plain copper, so
    /// that no saved copper is lost. `fills` holds the layers that did.
    fn fill_as_copper(
        &mut self,
        path: &str,
        zone: &Zone,
        fills: &BTreeMap<&Id, Vec<Vec<Corner>>>,
    ) -> Result<(), Refusal> {
        let Some(fill) = zone
            .fill
            .as_ref()
            .filter(|f| f.validity == FillValidity::Current)
        else {
            return Ok(());
        };
        for (id, regions) in &fill.regions {
            if fills.contains_key(id) || !self.layers.contains_key(id) {
                continue;
            }
            let copper = CopperRegion {
                owner: None,
                name: None,
                attributes: BTreeMap::new(),
                source_ref: None,
                locked: None,
                net: zone.net.clone(),
                layer: id.clone(),
                regions: regions.clone(),
            };
            self.copper_region(&format!("{path}/fill/regions/{id}"), &copper, true)?;
        }
        Ok(())
    }

    /// Says how the boundary regions of one zone were written.
    fn several_regions(&mut self, path: &str, regions: usize, found: &merged::Union) {
        let written = found.rings.rings.len();
        let zones = if written == 1 {
            "one zone".to_string()
        } else {
            format!("{written} separate zones with the same settings")
        };
        let joined = if found.joined {
            "; contours and regions that touch or overlap are joined"
        } else {
            ""
        };
        self.flattened(
            path,
            &format!("The {regions} boundary regions of one zone are written as {zones}{joined}"),
        );
        if found.holed {
            self.flattened(path, BRIDGED);
        }
        self.chorded(path, found.rings.deviation());
    }

    /// The known zone settings as tokens. Each unknown or unsupported one gets a note.
    fn zone_settings(&mut self, path: &str, zone: &Zone) -> String {
        let mut out = String::new();
        // KiCad fills the higher priority first. No priority token means 0, the lowest.
        // An unknown priority matters only where zones overlap: see `unordered_zones`.
        match zone.priority {
            Some(0) | None => {}
            Some(priority @ 1..) => out.push_str(&format!(" (priority {priority})")),
            Some(_) => self.left_out(&format!("{path}/priority")),
        }
        let kicad = has_kicad_settings(zone);
        let own = |key: &str| {
            let value = zone.attributes.get(key)?;
            (kicad && written_attribute(key, value)).then_some(value.as_str())
        };
        // With the teardrop mark, a refill removes the zone unless its pad or via still asks for
        // a teardrop, and we do not keep those settings.
        if own("kicad.teardrop").is_some() {
            self.flattened(path, TEARDROP);
        }
        // A solid connection and no connection are forms of their own; no word means relief.
        let connect = match zone.thermal.as_ref().map(|t| t.mode) {
            Some(ThermalMode::Solid) => " yes",
            Some(ThermalMode::None) => " no",
            _ => "",
        };
        match zone.clearance {
            Some(clearance) => {
                out.push_str(&format!(" (connect_pads{connect} (clearance {clearance}))"));
            }
            None => {
                if !connect.is_empty() {
                    out.push_str(&format!(" (connect_pads{connect})"));
                }
                self.dropped(&format!("{path}/clearance"), UNKNOWN);
            }
        }
        match zone.min_width {
            Some(width) => out.push_str(&format!(" (min_thickness {width})")),
            None => self.dropped(&format!("{path}/min_width"), UNKNOWN),
        }
        // KiCad saves a zone that was never filled without the word.
        out.push_str(if kicad && zone.fill.is_none() {
            " (fill"
        } else {
            " (fill yes"
        });
        let hatch = self.hatch(path, zone);
        if hatch.is_some() {
            out.push_str(" (mode hatch)");
        }
        self.thermal(
            &format!("{path}/thermal"),
            zone.thermal.as_ref(),
            kicad,
            &mut out,
        );
        if let Some(kind) = own("kicad.smoothing") {
            out.push_str(&format!(" (smoothing {kind})"));
        }
        if let Some(radius) = own("kicad.radius") {
            out.push_str(&format!(" (radius {radius})"));
        }
        self.islands(&format!("{path}/island_removal"), zone, &mut out);
        if let Some(hatch) = hatch {
            out.push_str(&hatch);
            for (key, token) in [
                ("kicad.hatch_border_algorithm", "hatch_border_algorithm"),
                ("kicad.hatch_min_hole_area", "hatch_min_hole_area"),
            ] {
                if let Some(value) = own(key) {
                    out.push_str(&format!(" ({token} {value})"));
                }
            }
        }
        out.push(')');
        if zone.tie.is_some() {
            self.left_out(&format!("{path}/tie"));
        }
        out
    }

    /// What a refill does with a piece of copper that reaches no pad or via of the zone's net.
    /// Mode 0 removes each one, mode 1 keeps them, and mode 2 removes those smaller than the
    /// area, in square millimeters. With no mode, KiCad removes each one.
    fn islands(&mut self, path: &str, zone: &Zone, out: &mut String) {
        let Some(islands) = &zone.island_removal else {
            self.dropped(path, UNKNOWN);
            return;
        };
        match (islands.enabled, islands.min_area) {
            (false, area) => {
                out.push_str(" (island_removal_mode 1)");
                if area.is_some() {
                    self.left_out(&format!("{path}/min_area"));
                }
            }
            (true, None) => out.push_str(" (island_removal_mode 0)"),
            (true, Some(area)) => out.push_str(&format!(
                " (island_removal_mode 2) (island_area_min {area})"
            )),
        }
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
                    _ => self.left_out(&style),
                }
                if zone.hatch.is_some() {
                    self.left_out(&format!("{path}/hatch"));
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
            (gap > 0.0 && gap.is_finite() && (angle == 0.0 || angle == 45.0)).then(|| {
                format!(
                    " (hatch_thickness {}) (hatch_gap {gap}) (hatch_orientation {angle})",
                    hatch.width
                )
            })
        });
        if tokens.is_none() {
            let message =
                "KiCad hatches only at 0 or 45 degrees, with a known spacing wider than the line, \
             so this zone is solid in the new file. Set its hatch there";
            self.dropped(&style, message);
            if zone.hatch.is_some() {
                self.dropped(&format!("{path}/hatch"), message);
            }
        }
        tokens
    }

    fn thermal(&mut self, path: &str, thermal: Option<&Thermal>, kicad: bool, out: &mut String) {
        let Some(thermal) = thermal else {
            self.dropped(path, UNKNOWN);
            return;
        };
        if matches!(thermal.mode, ThermalMode::Solid | ThermalMode::None) {
            // Written with the pad connection. A KiCad zone keeps its gap and spoke width for
            // the pads that ask for a relief themselves; another source's have no use.
            if kicad {
                for (token, value) in [
                    ("thermal_gap", thermal.gap),
                    ("thermal_bridge_width", thermal.spoke_width),
                ] {
                    if let Some(value) = value {
                        out.push_str(&format!(" ({token} {value})"));
                    }
                }
            }
            for (key, present) in [
                ("gap", thermal.gap.is_some() && !kicad),
                ("spoke_width", thermal.spoke_width.is_some() && !kicad),
                ("spoke_count", thermal.spoke_count.is_some()),
                ("spoke_angle", thermal.spoke_angle.is_some()),
            ] {
                if present {
                    self.left_out(&format!("{path}/{key}"));
                }
            }
            return;
        }
        if thermal.mode != ThermalMode::Relief {
            self.dropped(
                path,
                "The zone takes its pad connection from the design rules, which the new file \
                 does not hold, so KiCad may use thermal spokes. Check how its pads join",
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
            (
                "spoke_angle",
                thermal.spoke_angle.is_some() && !self.spoke_angle_kept,
            ),
        ] {
            if present {
                self.left_out(&format!("{path}/{key}"));
            }
        }
    }

    /// The saved fill by layer, when it is current. A layer whose fill has one piece outside the
    /// envelope gets none at all, because a partial fill would not be the saved result.
    fn current_fill<'z>(
        &mut self,
        path: &str,
        zone: &'z Zone,
    ) -> Result<BTreeMap<&'z Id, Vec<Vec<Corner>>>, Refusal> {
        let mut out = BTreeMap::new();
        let Some(fill) = &zone.fill else {
            return Ok(out);
        };
        let path = format!("{path}/fill");
        if fill.validity != FillValidity::Current {
            self.dropped(
                &path,
                "We do not know that the saved copper is up to date, so this zone is empty in \
                 the new file. Fill it in KiCad",
            );
            return Ok(out);
        }
        for (id, regions) in &fill.regions {
            self.check()?;
            // The layer itself already has a note.
            if !self.layers.contains_key(id) {
                continue;
            }
            let mut corners = Vec::new();
            let mut written = 0;
            let mut deviation: Option<f64> = None;
            for region in regions {
                match merged::rings(region, Arcs::Chords, &mut self.meter)? {
                    Some(found) => {
                        if found.joined {
                            self.joined(&format!("{path}/regions/{id}"), &found);
                        } else {
                            deviation = larger(deviation, found.deviation());
                        }
                        corners.extend(found.rings.into_iter().map(|r| r.corners));
                        written += 1;
                    }
                    None => break,
                }
            }
            if written == regions.len() {
                self.chorded(&format!("{path}/regions/{id}"), deviation);
                out.insert(id, corners);
            } else {
                self.dropped(
                    &format!("{path}/regions/{id}"),
                    "The saved copper of this zone has a curve KiCad cannot draw, or is too \
                     complex, so it is missing from the new file. Fill the zone in KiCad",
                );
            }
        }
        for (key, present) in [
            ("engine", fill.engine.is_some()),
            ("engine_version", fill.engine_version.is_some()),
            ("input_digest", fill.input_digest.is_some()),
        ] {
            if present {
                self.left_out(&format!("{path}/{key}"));
            }
        }
        Ok(out)
    }

    fn keepout(&mut self, path: &str, keepout: &Keepout) -> Result<(), Refusal> {
        if keepout.restriction != Restriction::Prohibit {
            self.dropped(path, "This keepout forbids nothing that KiCad can forbid, so it is missing from the new \
             file");
            return Ok(());
        }
        let mut layers = BTreeSet::new();
        if keepout.layers.is_empty() {
            layers.extend(self.layers.values().cloned());
            self.dropped(
                &format!("{path}/layers"),
                "A keepout for every layer covers only the copper layers in the new file",
            );
        }
        for (i, id) in keepout.layers.iter().enumerate() {
            self.check()?;
            match self.layers.get(id) {
                Some(name) => {
                    layers.insert(name.clone());
                }
                None => self.dropped(
                    &format!("{path}/layers/{i}"),
                    "This layer is not a copper layer in the new file, so this is missing there",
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
        let mut layers: Vec<String> = layers.into_iter().collect();
        layers.sort_by_key(|name| rank(name));
        let on = layer_token(&layers);
        // The name of a rule area is in the form of a zone's name, as k10-zone-layers has it.
        let named = keepout
            .name
            .as_ref()
            .map(|name| format!(" (name {})", quoted(name)))
            .unwrap_or_default();
        // The rule areas written so far.
        let mut areas = 0_usize;
        for (i, region) in keepout.regions.iter().enumerate() {
            self.check()?;
            let region_path = format!("{path}/regions/{i}");
            let Some(boundary) = rings(region, Arcs::Chords, &mut self.meter)? else {
                self.dropped(
                    &region_path,
                    "The outline of this keepout has a curve KiCad cannot draw, or is too \
                     complex, so it is missing from the new file. Draw it there again",
                );
                continue;
            };
            if !region.holes.is_empty() {
                self.flattened(&format!("{region_path}/holes"), BRIDGED);
            }
            if boundary.joined {
                self.joined(&region_path, &boundary);
            } else {
                self.chorded(&region_path, boundary.deviation());
            }
            for piece in &boundary.rings {
                self.output.push_str(&format!(
                    "(zone {on}{named} {DISPLAY_HATCH} (keepout{rules})\n(polygon {}))\n",
                    points(&piece.corners)
                ));
                areas = areas.saturating_add(1);
                self.check()?;
            }
        }
        if areas == 0 {
            return Ok(());
        }
        if areas > 1 {
            self.flattened(
                path,
                "A keepout with several areas becomes one KiCad rule area for each, so a later \
                 change must be made to each",
            );
        }
        if !keepout.rule_overrides.is_empty() {
            self.left_out(&format!("{path}/rule_overrides"));
        }
        self.metadata(path, &None, &keepout.attributes, &keepout.source_ref, None);
        Ok(())
    }
}

/// The place of a written copper layer in KiCad's stack, from the front to the back.
fn rank(name: &str) -> u32 {
    let inner = name
        .strip_prefix("In")
        .and_then(|rest| rest.strip_suffix(".Cu"))
        .and_then(|number| number.parse().ok());
    match name {
        "F.Cu" => 0,
        _ => inner.unwrap_or(u32::MAX),
    }
}

/// The layer token of a zone or a rule area: `layer` for one layer, `layers` for several.
fn layer_token(names: &[String]) -> String {
    match names {
        [name] => format!("(layer {})", quoted(name)),
        _ => {
            let mut token = String::from("(layers");
            for name in names {
                token.push(' ');
                token.push_str(&quoted(name));
            }
            token.push(')');
            token
        }
    }
}

/// Whether the zone came with all the settings of a KiCad zone.
pub(super) fn has_kicad_settings(zone: &Zone) -> bool {
    zone.attributes.contains_key(KICAD_ZONE)
}

/// The attribute that holds the ID of a KiCad zone.
pub(super) const UUID: &str = "kicad.uuid";

const TEARDROP: &str = "A teardrop becomes an ordinary zone, so that KiCad keeps it when you fill \
     the zones. KiCad's teardrop tool does not change it any more";

/// The ID token of one written zone. Where one zone of the document is written as several, each
/// gets its own ID: `copy` replaces the last two digits, which keeps the order between the IDs of
/// different zones.
fn copy_uuid(id: &str, copy: Option<u8>) -> String {
    match (copy, id.get(..34)) {
        (Some(copy), Some(start)) => format!(" (uuid \"{start}{copy:02x}\")"),
        _ => format!(" (uuid \"{id}\")"),
    }
}

/// Whether an attribute of a KiCad zone is one we write back. The values come from the document,
/// so only the words and numbers KiCad saves pass.
fn written_attribute(key: &str, value: &str) -> bool {
    let number = |v: &str| v.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0);
    match key {
        KICAD_ZONE => true,
        "kicad.teardrop" => value == "padvia",
        UUID => {
            value.len() == 36
                && value.bytes().enumerate().all(|(i, b)| match i {
                    8 | 13 | 18 | 23 => b == b'-',
                    _ => b.is_ascii_hexdigit(),
                })
        }
        "kicad.smoothing" => matches!(value, "fillet" | "chamfer"),
        "kicad.radius" | "kicad.hatch_min_hole_area" => number(value),
        "kicad.hatch_border_algorithm" => value == "hatch_thickness",
        "kicad.hatch_display" => value.strip_prefix("edge ").is_some_and(number),
        _ => false,
    }
}

/// How KiCad draws the outline of the zone on screen.
fn display_hatch(zone: &Zone) -> String {
    let own = zone.attributes.get("kicad.hatch_display");
    match own.filter(|value| written_attribute("kicad.hatch_display", value)) {
        Some(value) if has_kicad_settings(zone) => format!("(hatch {value})"),
        _ => DISPLAY_HATCH.to_string(),
    }
}

/// An outline, its holes, and how far the chords of the holes lie from their arcs.
type Apart = (merged::Union, Vec<Vec<Corner>>, Option<f64>);

/// The outline of a region as one ring and each hole as a ring of its own, when each is one.
fn outline_and_holes(region: &Region, meter: &mut WorkMeter) -> Result<Option<Apart>, Refusal> {
    let alone = |path: &dutchman_board_model::Path| {
        [Region {
            outer: path.clone(),
            holes: Vec::new(),
            fill_rule: None,
        }]
    };
    let one = |found: &merged::Union| found.rings.rings.len() == 1 && !found.joined;
    let Some(outline) = merged::union(&alone(&region.outer), Arcs::Chords, meter)?.filter(one)
    else {
        return Ok(None);
    };
    let mut holes = Vec::new();
    let mut chords = None;
    for hole in &region.holes {
        let found = merged::union(&alone(hole), Arcs::Chords, meter)?.filter(one);
        let Some(found) = found else {
            return Ok(None);
        };
        chords = larger(chords, found.rings.deviation());
        holes.extend(found.rings.rings.into_iter().map(|r| r.corners));
    }
    Ok(Some((outline, holes, chords)))
}

/// Takes the clearance from each zone that a refill would keep at another distance from some net
/// than its saved copper: the board has a clearance rule for that net that the KiCad files do not
/// have. Such a zone is then written as its saved copper. Gives the board, and the IDs of those
/// zones. A zone with KiCad's own settings was filled by KiCad, without that rule.
pub(super) fn without_lost_rules<'a>(
    document: Cow<'a, Document>,
    budget: &Budget,
) -> Result<(Cow<'a, Document>, BTreeSet<String>), Refusal> {
    let mut found = BTreeSet::new();
    let mut boards = Vec::new();
    {
        // The rules name the classes as the project file does.
        let (named, _) = name_net_classes(&document);
        for (id, board) in &named.boards {
            let lost = net_rules::lost_clearances(board, budget)?;
            let zones: BTreeSet<String> = (board.zones.iter())
                .filter(|(_, zone)| !has_kicad_settings(zone) && !written_as_shapes(zone))
                .filter(|(_, zone)| {
                    let own = zone.clearance;
                    has_saved_copper(zone) && lost.iter().any(|&l| own.is_some_and(|o| o != l))
                })
                .map(|(zone, _)| zone.clone())
                .collect();
            if !zones.is_empty() {
                boards.push((id.clone(), zones));
            }
        }
    }
    let mut document = document;
    for (id, zones) in boards {
        if let Some(board) = document.to_mut().boards.get_mut(&id) {
            for zone in zones {
                if let Some(zone) = board.zones.get_mut(&zone) {
                    zone.clearance = None;
                }
                found.insert(zone);
            }
        }
    }
    Ok((document, found))
}

/// Whether the zone has copper that a refill would replace.
fn has_saved_copper(zone: &Zone) -> bool {
    zone.fill.as_ref().is_some_and(|fill| {
        fill.validity == FillValidity::Current && fill.regions.values().any(|r| !r.is_empty())
    })
}

/// Whether a zone is written as its saved copper, in filled shapes, and as no KiCad zone.
pub(super) fn written_as_shapes(zone: &Zone) -> bool {
    has_saved_copper(zone) && !states_refill_settings(zone)
}

/// Whether the zone states what a refill follows: the clearance, the minimum width, and the pad
/// connection. With KiCad's own values for any of these, filling again can open connections.
fn states_refill_settings(zone: &Zone) -> bool {
    let connection = zone.thermal.as_ref().is_some_and(|t| match t.mode {
        ThermalMode::Solid | ThermalMode::None => true,
        ThermalMode::Relief => t.gap.is_some() && t.spoke_width.is_some(),
        _ => false,
    });
    zone.clearance.is_some() && zone.min_width.is_some() && connection
}

/// Whether the outlines of two zones share an area. Also when there is too much to compare.
fn overlapping(a: &[Ring], b: &[Ring], meter: &mut WorkMeter) -> bool {
    a.iter().any(|a| {
        b.iter().any(|b| {
            meter.spend(a.corners.len() as u64).is_err()
                || meter.spend(b.corners.len() as u64).is_err()
                || (boxes_overlap(a, b) && merged::overlap(a, b, meter) != Some(false))
        })
    })
}

/// Whether the boxes of the corners of two rings share an area.
fn boxes_overlap(a: &Ring, b: &Ring) -> bool {
    let of = |ring: &Ring| {
        let start = (
            Point::new(f64::MAX, f64::MAX),
            Point::new(f64::MIN, f64::MIN),
        );
        ring.corners.iter().fold(start, |(min, max), c| {
            (
                Point::new(min.x.min(c.at.x), min.y.min(c.at.y)),
                Point::new(max.x.max(c.at.x), max.y.max(c.at.y)),
            )
        })
    };
    let (a, b) = (of(a), of(b));
    a.0.x < b.1.x && b.0.x < a.1.x && a.0.y < b.1.y && b.0.y < a.1.y
}

/// Reports contours that were joined into the rings of a region, and the chords that took.
pub(super) fn joined_notes(notes: &mut Vec<Note>, path: &str, found: &Rings) {
    if !found.joined {
        return;
    }
    let pieces = found.rings.len();
    let message = if pieces == 1 {
        "Outlines that touch or overlap are joined into one shape. The covered area is the same"
            .to_string()
    } else {
        format!(
            "Outlines that touch or overlap are joined, and the area becomes {pieces} separate \
         shapes"
        )
    };
    notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    if let Some(deviation) = found.deviation() {
        // Rounded up, so that the stated number is never too small.
        let limit = (deviation * 1e6).ceil() / 1e6;
        let message = format!(
            "Circular arcs are written as chords at most {limit} mm from the true curve where contours are joined"
        );
        let mut note = Note::new("geometry.approximated", Stage::Encode, message).with_path(path);
        note.method = Some("Uniform angular chords".into());
        note.error_bound = Some(limit);
        notes.push(note);
    }
}

const BRIDGED: &str =
    "The holes in this shape join its edge by cuts with no width, so you see a seam there. The \
     covered area is the same";

/// A ring as an unfinished `gr_poly`.
fn polygon(ring: &[Corner]) -> String {
    format!("(gr_poly {}", points(ring))
}

/// The point list of a ring. A line that follows an arc starts at the arc's end, so its own start
/// is not written again.
pub(super) fn points(ring: &[Corner]) -> String {
    let mut out = String::from("(pts");
    let mut after_arc = false;
    let ends = ring.iter().cycle().skip(1);
    for (corner, end) in ring.iter().zip(ends) {
        match &corner.bend {
            Some(bend) => out.push_str(&format!(
                " (arc (start {}) (mid {}) (end {}))",
                point(corner.at),
                point(bend.point(bend.start + bend.sweep / 2.0)),
                point(end.at)
            )),
            None if after_arc => {}
            None => out.push_str(&format!(" (xy {})", point(corner.at))),
        }
        after_arc = corner.bend.is_some();
    }
    out.push(')');
    out
}

fn near(a: Point, b: Point, tolerance: f64) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= tolerance
}

// ----- plain copper -----

/// The entries a point list needs. Our boards show none with fewer, and our reader takes a
/// shorter one for unreadable.
const LEAST_ENTRIES: usize = 3;

/// A region without holes as an unfinished `gr_circle` or `gr_poly`: exact, or nothing.
pub(super) fn filled_graphic(region: &Region) -> Option<String> {
    if !region.holes.is_empty() || region.fill_rule.is_some() {
        return None;
    }
    if let Some((center, radius)) = whole_circle(&region.outer) {
        return Some(format!(
            "(gr_circle (center {}) (end {})",
            point(center),
            point(Point::new(center.x + radius, center.y))
        ));
    }
    // An arc and its chord are two entries. Shorter arcs of the same circle make up the rest.
    for split in 1..=LEAST_ENTRIES as u32 {
        let (points, entries) = point_list(&region.outer, split)?;
        if entries >= LEAST_ENTRIES {
            return Some(format!("(gr_poly {points}"));
        }
    }
    None
}

/// The center and radius of a closed contour that goes once round one circle, in one piece or in
/// several arcs.
fn whole_circle(path: &[CurveUse]) -> Option<(Point, f64)> {
    let mut circle: Option<(Point, f64)> = None;
    let mut turned = 0.0;
    for used in path {
        let (center, radius, sweep) = match &used.curve {
            Curve::Circle { center, radius } => (*center, *radius, 360.0),
            Curve::Arc {
                center,
                radius,
                sweep,
                ..
            } => (*center, *radius, *sweep),
            _ => return None,
        };
        let (first, size) = *circle.get_or_insert((center, radius));
        if !near(first, center, 1e-9) || (size - radius).abs() > 1e-9 {
            return None;
        }
        let (a, b) = used.effective_interval()?;
        turned += sweep * if used.reversed { a - b } else { b - a };
    }
    circle.filter(|_| (f64::abs(turned) - 360.0).abs() <= 1e-6)
}

/// A contour of lines and circular arcs as a `pts` list, and how many entries it has. Each arc is
/// written as `split` arcs, or twice as many when it is longer than half a turn.
fn point_list(path: &[CurveUse], split: u32) -> Option<(String, usize)> {
    let mut out = String::from("(pts");
    let mut last: Option<Point> = None;
    let mut entries = 0usize;
    for used in path {
        let (a, b) = used.effective_interval()?;
        let (a, b) = if used.reversed { (b, a) } else { (a, b) };
        let sweep = match &used.curve {
            Curve::Line { .. } => {
                let start = used.curve.point_at(a)?;
                // An arc before this line already ends here.
                if last.is_none_or(|p| !near(p, start, 1e-9)) {
                    out.push_str(&format!(" (xy {})", point(start)));
                    entries += 1;
                }
                last = None;
                continue;
            }
            Curve::Arc { sweep, .. } => sweep * (b - a),
            Curve::Circle { .. } => 360.0 * (b - a),
            _ => return None,
        };
        // No test board shows an arc of more than half a turn, so we write two shorter ones.
        let parts = split * if sweep.abs() > HALF_TURN { 2 } else { 1 };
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
            entries += 1;
        }
    }
    out.push(')');
    Some((out, entries))
}

// ----- one ring with its holes -----

/// How the arcs of a ring are written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Arcs {
    /// As arcs, where our boards show an `arc` in the point list.
    Exact,
    /// As chords, where they show only corners.
    Chords,
}

/// A closed ring, and the largest distance of its chords from the arcs they replace.
#[derive(Clone)]
pub(super) struct Ring {
    pub(super) corners: Vec<Corner>,
    deviation: Option<f64>,
    /// Whether contours of lines only touch without crossing, so that they may still overlap.
    contact: bool,
}

/// A corner of a ring and the edge that leaves it for the next corner: a line, or an arc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Corner {
    at: Point,
    bend: Option<Bend>,
}

/// A circular arc of at most half a turn. Angles are in degrees; a positive sweep is
/// counterclockwise.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bend {
    center: Point,
    radius: f64,
    start: f64,
    sweep: f64,
}

impl Bend {
    fn point(&self, angle: f64) -> Point {
        let (s, c) = angle.to_radians().sin_cos();
        Point::new(
            self.center.x + self.radius * c,
            self.center.y + self.radius * s,
        )
    }

    /// How far along the sweep an angle lies, or `None` when the arc does not reach it. A point
    /// up to `slack` millimeters past either end counts as that end.
    fn along(&self, angle: f64, slack: f64) -> Option<f64> {
        let slack = (slack / self.radius).to_degrees();
        let turn = ((angle - self.start) * self.sweep.signum()).rem_euclid(360.0);
        let whole = self.sweep.abs();
        let turn = if turn <= whole + slack {
            turn.min(whole)
        } else if turn >= 360.0 - slack {
            0.0
        } else {
            return None;
        };
        Some(turn * self.sweep.signum())
    }

    /// Two shorter arcs of the same circle that meet `along` degrees into the sweep.
    fn split(&self, along: f64) -> (Bend, Bend) {
        let before = Bend {
            sweep: along,
            ..*self
        };
        let after = Bend {
            start: self.start + along,
            sweep: self.sweep - along,
            ..*self
        };
        (before, after)
    }

    fn reversed(&self) -> Bend {
        Bend {
            start: self.start + self.sweep,
            sweep: -self.sweep,
            ..*self
        }
    }

    /// The direction in which the arc leaves its start, in radians. The small tilt puts it on
    /// the right side of a line, or of a flatter arc, that leaves in the same direction.
    fn direction(&self) -> f64 {
        let side = self.sweep.signum();
        (self.start + 90.0 * side).to_radians() + 1e-6 * side / (1.0 + self.radius)
    }

    /// The direction from the center to `p`, in degrees.
    fn angle_of(&self, p: Point) -> f64 {
        (p.y - self.center.y)
            .atan2(p.x - self.center.x)
            .to_degrees()
    }
}

fn larger(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

/// The corners of a contour made of lines, circular arcs, and circles only.
fn contour(path: &[CurveUse], meter: &mut WorkMeter) -> Result<Option<Vec<Corner>>, Refusal> {
    meter.spend(path.len() as u64)?;
    Ok(contour_corners(path))
}

fn contour_corners(path: &[CurveUse]) -> Option<Vec<Corner>> {
    let mut out: Vec<Corner> = Vec::with_capacity(path.len());
    // Whether the last corner is only the end of an arc, which the next curve starts from.
    let mut after_arc = false;
    let mut line_end: Option<Point> = None;
    for used in path {
        let (start, bend) = match &used.curve {
            Curve::Line { .. } => {
                let (start, end) = used.endpoints()?;
                line_end = Some(end);
                (start, None)
            }
            Curve::Arc { .. } | Curve::Circle { .. } => {
                let bend = whole_bend(used)?;
                if path.len() == 1 && bend.sweep.abs() >= 360.0 - 1e-9 {
                    return Some(full_circle(&bend));
                }
                let start = bend.point(bend.start);
                // The line before the arc holds the designed number of the corner they share.
                let start = line_end
                    .take()
                    .filter(|end| near(*end, start, SAME_POINT))
                    .unwrap_or(start);
                (start, Some(bend))
            }
            _ => return None,
        };
        // No test board shows an arc of more than half a turn, so we write two shorter ones.
        let (first, second) = match bend {
            Some(bend) if bend.sweep.abs() > HALF_TURN => {
                let (first, second) = bend.split(bend.sweep / 2.0);
                (Some(first), Some(second))
            }
            other => (other, None),
        };
        let tolerance = if after_arc { SAME_POINT } else { 1e-9 };
        match out.last_mut() {
            Some(last) if near(last.at, start, tolerance) => {
                if after_arc {
                    last.at = start;
                }
                last.bend = first;
            }
            _ => out.push(Corner {
                at: start,
                bend: first,
            }),
        }
        if let Some(second) = second {
            out.push(Corner {
                at: second.point(second.start),
                bend: Some(second),
            });
        }
        after_arc = false;
        if let Some(bend) = second.or(first) {
            out.push(Corner {
                at: bend.point(bend.start + bend.sweep),
                bend: None,
            });
            after_arc = true;
        }
    }
    let mut tolerance = if after_arc { SAME_POINT } else { 1e-9 };
    while out.len() > 1
        && matches!((out.first(), out.last()), (Some(a), Some(b)) if near(a.at, b.at, tolerance))
    {
        out.pop();
        tolerance = 1e-9;
    }
    let least = if out.iter().any(|c| c.bend.is_some()) {
        2
    } else {
        3
    };
    (out.len() >= least).then_some(out)
}

/// A circular curve use as one arc in its direction of travel, of any sweep up to a full turn.
fn whole_bend(used: &CurveUse) -> Option<Bend> {
    let (a, b) = used.effective_interval()?;
    let (a, b) = if used.reversed { (b, a) } else { (a, b) };
    let (center, radius, start, sweep) = match &used.curve {
        Curve::Arc {
            center,
            radius,
            start_angle,
            sweep,
        } => (*center, *radius, *start_angle, *sweep),
        Curve::Circle { center, radius } => (*center, *radius, 0.0, 360.0),
        _ => return None,
    };
    let bend = Bend {
        center,
        radius,
        start: start + sweep * a,
        sweep: sweep * (b - a),
    };
    (bend.sweep != 0.0 && radius > 0.0).then_some(bend)
}

/// A full circle as two half turns, from its leftmost point to its rightmost and back.
fn full_circle(bend: &Bend) -> Vec<Corner> {
    let Bend { center, radius, .. } = *bend;
    [(-radius, 180.0), (radius, 0.0)]
        .into_iter()
        .map(|(x, start)| Corner {
            at: Point::new(center.x + x, center.y),
            bend: Some(Bend {
                center,
                radius,
                start,
                sweep: 180.0 * bend.sweep.signum(),
            }),
        })
        .collect()
}

/// Turns a hole so that it starts at its leftmost point. An arc whose leftmost point lies
/// between its ends is split there.
fn start_leftmost(hole: &mut Vec<Corner>) {
    let mut first = hole
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.at.x.total_cmp(&b.at.x).then(a.at.y.total_cmp(&b.at.y)))
        .map_or(0, |(i, _)| i);
    let mut left = hole.get(first).map_or(0.0, |c| c.at.x) - 1e-9;
    let mut cut = None;
    for (i, corner) in hole.iter().enumerate() {
        let Some(bend) = corner.bend else { continue };
        let x = bend.center.x - bend.radius;
        if let (true, Some(along)) = (x < left, bend.along(180.0, 0.0)) {
            left = x;
            cut = Some((i, bend, along));
        }
    }
    if let Some((i, bend, along)) = cut {
        let (before, after) = bend.split(along);
        if let Some(corner) = hole.get_mut(i) {
            corner.bend = Some(before);
        }
        first = i + 1;
        hole.insert(
            first,
            Corner {
                at: Point::new(bend.center.x - bend.radius, bend.center.y),
                bend: Some(after),
            },
        );
    }
    hole.rotate_left(first);
}

/// Replaces the arcs of a contour by chords whose corners lie on the arc. Returns the largest
/// distance between a chord and its arc.
fn flatten(
    contour: &mut Vec<Corner>,
    sagitta: f64,
    meter: &mut WorkMeter,
) -> Result<Option<f64>, Refusal> {
    flatten_where(contour, sagitta, meter, |_| true)
}

/// Writes as chords the small arcs of a ring that have their center outside the copper. KiCad
/// 10.0.9 checks an arc as chords of its own, which cut into such a gap by more than it forgives.
fn chord_hollows(ring: &mut Vec<Corner>, meter: &mut WorkMeter) -> Result<Option<f64>, Refusal> {
    // Twice the signed area, positive for a counterclockwise ring, arcs included.
    let next = ring.iter().cycle().skip(1);
    let area: f64 = ring
        .iter()
        .zip(next)
        .map(|(a, b)| {
            let slice = a.bend.map_or(0.0, |bend| {
                let turn = bend.sweep.to_radians();
                bend.radius * bend.radius * (turn - turn.sin())
            });
            a.at.x * b.at.y - b.at.x * a.at.y + slice
        })
        .sum();
    flatten_where(ring, MAX_SAGITTA, meter, |bend| {
        bend.radius < HOLLOW_RADIUS && bend.sweep * area < 0.0
    })
}

/// [`flatten`] for the arcs that `wanted` picks. The others stay arcs.
fn flatten_where(
    contour: &mut Vec<Corner>,
    sagitta: f64,
    meter: &mut WorkMeter,
    wanted: impl Fn(&Bend) -> bool,
) -> Result<Option<f64>, Refusal> {
    let mut out = Vec::with_capacity(contour.len());
    let mut deviation: Option<f64> = None;
    for corner in contour.iter() {
        let chorded = corner.bend.filter(&wanted);
        out.push(Corner {
            at: corner.at,
            bend: corner.bend.filter(|_| chorded.is_none()),
        });
        let Some(bend) = chorded else { continue };
        let step = 2.0 * (1.0 - sagitta / bend.radius).max(0.0).acos();
        let step = step.to_degrees().min(45.0);
        let count = (bend.sweep.abs() / step).ceil().max(1.0);
        meter.spend(count as u64)?;
        for i in 1..count as u64 {
            out.push(Corner {
                at: bend.point(bend.start + bend.sweep * (i as f64 / count)),
                bend: None,
            });
        }
        let quarter = (bend.sweep / count / 4.0).to_radians().sin();
        deviation = larger(deviation, Some(2.0 * bend.radius * quarter * quarter));
    }
    *contour = out;
    Ok(deviation)
}

/// The region as one closed ring. Each hole is reached by a zero-width bridge from its leftmost
/// point to the nearest contour on its left, the form KiCad saves its own fills in. `None` when
/// a contour has a curve other than a line or a circular arc, has a fill rule, or touches or
/// crosses another contour.
pub(super) fn ring(
    region: &Region,
    arcs: Arcs,
    meter: &mut WorkMeter,
) -> Result<Option<Ring>, Refusal> {
    if region.fill_rule.is_some() {
        return Ok(None);
    }
    let Some(mut ring) = contour(&region.outer, meter)? else {
        return Ok(None);
    };
    let mut holes = Vec::with_capacity(region.holes.len());
    for hole in &region.holes {
        let Some(mut hole) = contour(hole, meter)? else {
            return Ok(None);
        };
        start_leftmost(&mut hole);
        holes.push(hole);
    }
    let curved = std::iter::once(&ring)
        .chain(&holes)
        .flatten()
        .any(|c| c.bend.is_some());
    let mut contact = false;
    if !holes.is_empty() && contours_meet(&ring, &holes, curved, &mut contact, meter)? {
        return Ok(None);
    }
    let mut deviation = None;
    if curved && arcs == Arcs::Chords {
        for contour in std::iter::once(&mut ring).chain(&mut holes) {
            deviation = larger(deviation, flatten(contour, MAX_SAGITTA, meter)?);
        }
        // Contours closer than the chords are accurate could cross now.
        if !holes.is_empty() && contours_meet(&ring, &holes, true, &mut contact, meter)? {
            return Ok(None);
        }
    }
    // From left to right, everything on a hole's left is already part of the ring.
    let key = |h: &Vec<Corner>| h.first().map_or(Point::default(), |c| c.at);
    holes.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
    });
    if !holes.is_empty() {
        match bridges::join(&ring, &holes, meter)? {
            Some(joined) => ring = joined,
            None => return Ok(None),
        }
    }
    Ok(Some(Ring {
        corners: ring,
        deviation,
        contact,
    }))
}

/// The corners of a contour, with its arcs as chords. `None` when it has a curve other than a
/// line or a circular arc.
pub(super) fn chords(
    path: &[CurveUse],
    meter: &mut WorkMeter,
) -> Result<Option<Vec<Point>>, Refusal> {
    let Some(mut corners) = contour(path, meter)? else {
        return Ok(None);
    };
    flatten(&mut corners, MAX_SAGITTA, meter)?;
    Ok(Some(corners.iter().map(|c| c.at).collect()))
}

/// Millimeters: a corner of a saved fill this close to the outline of a piece belongs to it.
const ON_OUTLINE: f64 = 0.001;

/// Which piece has most of the corners of a ring inside it or on its outline. `None` when no
/// piece has one.
fn owner(
    pieces: &[Ring],
    ring: &[Corner],
    meter: &mut WorkMeter,
) -> Result<Option<usize>, Refusal> {
    let mut best = (None, 0);
    for (i, piece) in pieces.iter().enumerate() {
        meter.spend((piece.corners.len() as u64).saturating_mul(ring.len() as u64))?;
        let outline: Vec<Point> = piece.corners.iter().map(|c| c.at).collect();
        let inside = ring
            .iter()
            .filter(|c| point_in_polygon(c.at, &outline) || on_outline(c.at, &outline))
            .count();
        if inside > best.1 {
            best = (Some(i), inside);
        }
    }
    Ok(best.0)
}

/// Whether a point lies on an edge of a polygon. [`point_in_polygon`] may say either there.
fn on_outline(p: Point, outline: &[Point]) -> bool {
    let ends = outline.iter().cycle().skip(1);
    outline.iter().zip(ends).any(|(a, b)| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let square = dx * dx + dy * dy;
        let t = if square > 0.0 {
            (((p.x - a.x) * dx + (p.y - a.y) * dy) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        near(Point::new(a.x + t * dx, a.y + t * dy), p, ON_OUTLINE)
    })
}

/// Where a ray to the left from `from` meets the edge from `a` to `b`: the nearest X, and for an
/// arc also the place along its sweep.
fn ray_hit(a: &Corner, b: Point, from: Point) -> Option<(f64, Option<f64>)> {
    if let Some(bend) = &a.bend {
        let rise = from.y - bend.center.y;
        if rise.abs() > bend.radius + 1e-9 {
            return None;
        }
        let half = (bend.radius * bend.radius - rise * rise).max(0.0).sqrt();
        // The right side of the circle comes first on the way to the left.
        return [half, -half].into_iter().find_map(|run| {
            let x = bend.center.x + run;
            let along = bend.along(rise.atan2(run).to_degrees(), 1e-9)?;
            (x <= from.x).then_some((x, Some(along)))
        });
    }
    let a = a.at;
    if from.y < a.y.min(b.y) || from.y > a.y.max(b.y) {
        return None;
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
    (x <= from.x).then_some((x, None))
}

/// Whether the inside of a counterclockwise ring at corner `v` contains the direction to `target`.
fn opens_toward(previous: &Corner, v: &Corner, next: Point, target: Point) -> bool {
    let angle = |p: Point| (p.y - v.at.y).atan2(p.x - v.at.x);
    let leaving = v.bend.map_or_else(|| angle(next), |b| b.direction());
    let arriving = previous
        .bend
        .map_or_else(|| angle(previous.at), |b| b.reversed().direction());
    let turn = |direction: f64| (direction - leaving).rem_euclid(std::f64::consts::TAU);
    let opening = match turn(arriving) {
        0.0 => std::f64::consts::TAU,
        t => t,
    };
    let direction = turn(angle(target));
    direction > 0.0 && direction < opening
}

/// One edge of a contour, for the test of contours against each other.
struct Edge {
    contour: usize,
    a: Point,
    b: Point,
    bend: Option<Bend>,
    bounds: Bounds,
}

/// Every edge of the contours, in order.
fn contour_edges<'c>(contours: impl Iterator<Item = &'c [Corner]>) -> Vec<Edge> {
    let mut edges = Vec::new();
    for (i, contour) in contours.enumerate() {
        let ends = contour.iter().cycle().skip(1);
        edges.extend(contour.iter().zip(ends).map(|(a, b)| Edge::new(i, a, b.at)));
    }
    edges
}

impl Edge {
    fn new(contour: usize, corner: &Corner, b: Point) -> Edge {
        let a = corner.at;
        let mut bounds = Bounds::around([a, b]);
        if let Some(bend) = &corner.bend {
            let Bend { center, radius, .. } = *bend;
            // The outermost points of the circle that the arc reaches.
            for (angle, x, y) in [
                (180.0, -radius, 0.0),
                (0.0, radius, 0.0),
                (90.0, 0.0, radius),
                (270.0, 0.0, -radius),
            ] {
                if bend.along(angle, 0.0).is_some() {
                    let far = Point::new(center.x + x, center.y + y);
                    bounds = bounds.with(&Bounds::around([far]));
                }
            }
        }
        Edge {
            contour,
            a,
            b,
            bend: corner.bend,
            bounds,
        }
    }

    /// Whether `p` lies on the edge.
    fn holds(&self, p: Point) -> bool {
        if near(self.a, p, SAME_POINT) || near(self.b, p, SAME_POINT) {
            return true;
        }
        if let Some(bend) = &self.bend {
            return (p.distance(bend.center) - bend.radius).abs() <= SAME_POINT
                && bend.along(bend.angle_of(p), 0.0).is_some();
        }
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let square = dx * dx + dy * dy;
        if square <= 0.0 {
            return false;
        }
        let t = ((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / square;
        (0.0..=1.0).contains(&t)
            && near(
                Point::new(self.a.x + t * dx, self.a.y + t * dy),
                p,
                SAME_POINT,
            )
    }
}

/// Whether two different contours of one region cross, or with `touching` also whether they
/// touch. Only edges that lie close together are tested against each other. A region of lines
/// only is tested for crossings; a hole that touches the ring where its bridge would start is
/// found by [`bridges::join`]. Without `touching`, `contact` is set when two of them touch.
fn contours_meet(
    outer: &[Corner],
    holes: &[Vec<Corner>],
    touching: bool,
    contact: &mut bool,
    meter: &mut WorkMeter,
) -> Result<bool, Refusal> {
    let edges = contour_edges(std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)));
    let slack = if touching { SAME_POINT } else { 0.0 };
    // A box a little too large only costs a comparison.
    let boxes: Vec<(usize, Bounds)> = edges
        .iter()
        .map(|e| (e.contour, e.bounds.grown(SAME_POINT)))
        .collect();
    let found = edges_meet(&boxes, meter, |i, j| {
        let (Some(one), Some(other)) = (edges.get(i.min(j)), edges.get(i.max(j))) else {
            return false;
        };
        // The edge that starts farther left comes first, so rounding falls the same way always.
        let (one, other) = if other.bounds.left < one.bounds.left {
            (other, one)
        } else {
            (one, other)
        };
        if !touching && !*contact && other.bounds.left <= one.bounds.right + SAME_POINT {
            *contact = edges_touch(one, other);
        }
        other.bounds.left <= one.bounds.right + slack
            && (segments_cross(one, other) || (touching && edges_touch(one, other)))
    })?;
    Ok(found)
}

/// Whether two lines cross between their ends. An arc never does; see [`edges_touch`].
fn segments_cross(one: &Edge, other: &Edge) -> bool {
    if one.bend.is_some() || other.bend.is_some() {
        return false;
    }
    let (a, b, c, d) = (one.a, one.b, other.a, other.b);
    let side = |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let opposite = |s: f64, t: f64| (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0);
    opposite(side(a, b, c), side(a, b, d)) && opposite(side(c, d, a), side(c, d, b))
}

/// Whether an end of one edge lies on the other, or an arc meets the other edge anywhere.
fn edges_touch(one: &Edge, other: &Edge) -> bool {
    if other.holds(one.a) || other.holds(one.b) || one.holds(other.a) || one.holds(other.b) {
        return true;
    }
    let shared = match (&one.bend, &other.bend) {
        (None, None) => return false,
        (Some(arc), None) => line_and_circle(other.a, other.b, arc),
        (None, Some(arc)) => line_and_circle(one.a, one.b, arc),
        (Some(arc), Some(second)) => two_circles(arc, second),
    };
    shared
        .into_iter()
        .flatten()
        .any(|p| one.holds(p) && other.holds(p))
}

/// Where the line through `a` and `b` meets the circle of an arc, or comes nearest to it.
fn line_and_circle(a: Point, b: Point, arc: &Bend) -> Option<[Point; 2]> {
    let length = a.distance(b);
    if length <= 0.0 {
        return None;
    }
    let (ux, uy) = ((b.x - a.x) / length, (b.y - a.y) / length);
    let t = (arc.center.x - a.x) * ux + (arc.center.y - a.y) * uy;
    let foot = Point::new(a.x + t * ux, a.y + t * uy);
    let away = foot.distance(arc.center);
    let half = (arc.radius * arc.radius - away * away).max(0.0).sqrt();
    Some([half, -half].map(|h| Point::new(foot.x + h * ux, foot.y + h * uy)))
}

/// Where the circles of two arcs meet, or the point of the first that is nearest to the second.
fn two_circles(one: &Bend, other: &Bend) -> Option<[Point; 2]> {
    let apart = one.center.distance(other.center);
    if apart <= 0.0 {
        return None;
    }
    let (ux, uy) = (
        (other.center.x - one.center.x) / apart,
        (other.center.y - one.center.y) / apart,
    );
    let (r, s) = (one.radius, other.radius);
    let run = ((apart * apart + (r - s) * (r + s)) / (2.0 * apart)).clamp(-r, r);
    let half = (r * r - run * run).max(0.0).sqrt();
    let on = Point::new(one.center.x + run * ux, one.center.y + run * uy);
    Some([half, -half].map(|h| Point::new(on.x - h * uy, on.y + h * ux)))
}
