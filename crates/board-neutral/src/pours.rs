//! Designed pours become zones. The saved copper of a pour is the zone's current fill, and it is
//! not written a second time as copper regions.
//!
//! The fill is current because it is the copper that the source file holds, the copper that the
//! source program shows and plots from that file.
use super::{copper, pour_order, reader_note, region};
use board_model as b;
use dutchman_board_core::{BudgetExceeded, Note, Stage, WorkMeter};
use dutchman_board_model as n;
use std::collections::{BTreeMap, BTreeSet};

/// The saved areas of one region of copper, as both a copper region and a zone's fill hold them.
pub(crate) fn areas(
    contour: &b::Contour,
    holes: &[b::Contour],
    work: &mut WorkMeter,
) -> Result<Vec<n::Region>, BudgetExceeded> {
    Ok(match copper::separate(contour, holes, work)? {
        Some(areas) => areas.iter().map(|(c, h)| region(c, h)).collect(),
        None => vec![region(contour, holes)],
    })
}

/// The fills of the zones, gathered while the copper is converted.
pub(crate) struct Zones<'a> {
    board: &'a b::Board,
    /// The pour that each of its copper items fills, by item index.
    of: BTreeMap<usize, usize>,
    /// The priority of each pour that lies above or below another one.
    priority: BTreeMap<usize, i32>,
    /// The net and the fill by layer of each pour.
    found: BTreeMap<usize, (n::NetRef, BTreeMap<n::Id, Vec<n::Region>>)>,
}

impl<'a> Zones<'a> {
    /// A pour whose description does not fit its copper is no zone: its copper stays as it is.
    pub(crate) fn new(
        board: &'a b::Board,
        doc: &mut n::Document,
        work: &mut WorkMeter,
    ) -> Result<Zones<'a>, BudgetExceeded> {
        let mut of = BTreeMap::new();
        let mut fitting = Vec::new();
        for (k, pour) in board.pours.iter().enumerate() {
            let mut items = BTreeSet::new();
            // A pour with settings of its own may have been saved without a fill.
            let fits = !pour.outline.segments.is_empty()
                && !pour.layers.is_empty()
                && pour.layers.iter().all(|&l| l < board.layers.len())
                && (!pour.copper.is_empty() || board.zone_settings.pours.contains_key(&k))
                && pour.copper.iter().all(|&i| {
                    let region = matches!(board.copper.get(i),
                        Some(b::CopperItem::Region { layer, net, .. })
                            if pour.layers.contains(layer) && *net == pour.net);
                    region && !of.contains_key(&i) && items.insert(i)
                });
            if fits {
                of.extend(items.into_iter().map(|i| (i, k)));
                fitting.push(k);
            } else {
                let message = "The outline of this copper zone does not fit its saved copper, so the new file \
                 holds the copper as plain shapes. You cannot fill it again there. Draw the \
                 zone again if you need to.";
                let note = Note::new("target.intent_flattened", Stage::Encode, message);
                doc.notes.push(note.with_path(format!("/pours/{k}")));
            }
        }
        // A stated priority needs no order worked out from the copper.
        let unstated: Vec<usize> = fitting
            .iter()
            .copied()
            .filter(|&k| board.pours.get(k).is_some_and(|p| p.priority.is_none()))
            .collect();
        let order = pour_order::order(board, &unstated, work)?;
        order_notes(&order, doc);
        // A zone saved without a fill has no copper to bring it in.
        let found = fitting
            .iter()
            .filter_map(|&k| Some((k, board.pours.get(k)?)))
            .filter(|(_, pour)| pour.copper.is_empty())
            .map(|(k, pour)| (k, (net_of(board, pour), BTreeMap::new())))
            .collect();
        Ok(Zones {
            board,
            of,
            priority: order.ranks,
            found,
        })
    }

    /// Takes the areas of copper item `i` into the fill of its pour. Gives them back when the item
    /// fills no pour.
    pub(crate) fn take(
        &mut self,
        i: usize,
        net: &n::NetRef,
        layer: usize,
        areas: Vec<n::Region>,
    ) -> Option<Vec<n::Region>> {
        let Some(&k) = self.of.get(&i) else {
            return Some(areas);
        };
        let (_, fill) = self
            .found
            .entry(k)
            .or_insert_with(|| (net.clone(), BTreeMap::new()));
        fill.entry(format!("layer-{layer}"))
            .or_default()
            .extend(areas);
        None
    }

    /// Writes the zones into the board.
    pub(crate) fn finish(self, out: &mut n::Board) {
        for (k, (net, regions)) in self.found {
            let Some(pour) = self.board.pours.get(k) else {
                continue;
            };
            let settings = self.board.zone_settings.pours.get(&k);
            let hatch = settings.and_then(|s| s.hatch);
            let fill_style = match (pour.fill, hatch) {
                (b::PourFill::Solid, None) => n::FillStyle::Solid,
                (b::PourFill::Solid, Some(_)) => n::FillStyle::Hatched,
            };
            if let (n::NetRef::Net { id }, Some(name)) = (&net, &pour.net) {
                out.nets.entry(id.clone()).or_insert_with(|| n::Net {
                    name: None,
                    attributes: Default::default(),
                    source_ref: None,
                    locked: None,
                    net_name: name.clone(),
                    aliases: Default::default(),
                    pins: Default::default(),
                    ties: Default::default(),
                    classes: Default::default(),
                });
            }
            let mut attributes = BTreeMap::new();
            if let Some(settings) = settings {
                attributes.extend(settings.own.clone());
                attributes.insert(KICAD_ZONE.to_string(), "yes".to_string());
            }
            let mut pad_connection = pour.thermal.map(thermal);
            if let (Some(out), Some(s)) = (pad_connection.as_mut(), settings) {
                out.gap = s.thermal_gap;
                out.spoke_width = s.spoke_width;
            }
            let holes = settings.map_or(&[][..], |s| &s.holes[..]);
            out.zones.insert(
                zone_id(k),
                n::Zone {
                    name: settings.and_then(|s| s.name.clone()),
                    attributes,
                    source_ref: None,
                    locked: settings.filter(|s| s.locked).map(|s| s.locked),
                    net,
                    layers: pour.layers.iter().map(|l| format!("layer-{l}")).collect(),
                    boundary: vec![region(&pour.outline, holes)],
                    priority: pour.priority.or_else(|| self.priority.get(&k).copied()),
                    tie: None,
                    clearance: pour.clearance,
                    min_width: pour.min_width,
                    thermal: pad_connection,
                    island_removal: pour.islands.map(island_removal),
                    hatch: hatch.map(|[width, gap, angle]| n::Hatch {
                        pitch: width + gap,
                        angle,
                        width,
                    }),
                    fill_style: Some(fill_style),
                    fill: (!pour.copper.is_empty()).then_some(n::FilledResult {
                        validity: n::FillValidity::Current,
                        engine: None,
                        engine_version: None,
                        input_digest: None,
                        regions,
                    }),
                },
            );
        }
    }
}

/// The reader's notes about single pours, each with the path of its zone. They go in after the
/// document is repaired: a pour that is no zone of it has nothing to fill again.
pub(crate) fn notes(board: &b::Board, doc: &mut n::Document) {
    let Some(out) = doc.boards.get("board") else {
        return;
    };
    let named: Vec<Note> = (board.zone_settings.notes.iter())
        .map(|(&k, notes)| (zone_id(k), notes))
        .filter(|(id, _)| out.zones.contains_key(id))
        .flat_map(|(id, notes)| {
            let path = format!("/boards/board/zones/{id}");
            notes
                .iter()
                .map(move |note| reader_note(note).with_path(path.clone()))
        })
        .collect();
    doc.notes.extend(named);
}

/// Says which priorities were worked out, and which pairs have none.
fn order_notes(order: &pour_order::Order, doc: &mut n::Document) {
    let mut derived = |pours: &BTreeSet<usize>, message: String| {
        if pours.is_empty() {
            return;
        }
        let mut note = Note::new("target.setting_derived", Stage::Encode, message);
        for &k in pours {
            note = note.with_path(format!("/pours/{k}"));
        }
        doc.notes.push(note);
    };
    derived(
        &order.derived,
        format!(
            "{} pour zone(s) get a priority that is derived from the saved copper, not read from \
             the board: where two outlines overlap, the pour with the copper there is higher.",
            order.derived.len()
        ),
    );
    derived(
        &order.sized,
        format!(
            "{} pour zone(s) get a priority that is not read from the board, because KiCad \
             refuses equal priorities where outlines of one net touch or overlap: the smaller \
             outline is higher, and filling them again covers the same area in either order.",
            order.sized.len()
        ),
    );
    let dropped = |message: String| Note::new("target.feature_dropped", Stage::Encode, message);
    if order.unknown > 0 {
        let message = format!(
            "The pour order of {} pair(s) of overlapping pours is omitted, because the saved \
             copper does not show it; filling them again may give the shared area to either one.",
            order.unknown
        );
        doc.notes.push(dropped(message).with_path("/pours"));
    }
    if order.stopped {
        let message = "The pour order of some pours is omitted: the board has too many \
                       overlapping pours to compare them all.";
        doc.notes.push(dropped(message.into()).with_path("/pours"));
    }
}

/// Marks a zone that came with all the settings of a KiCad zone.
const KICAD_ZONE: &str = "kicad.zone";

/// The net of a pour that has no copper to say it.
fn net_of(board: &b::Board, pour: &b::Pour) -> n::NetRef {
    match &pour.net {
        Some(name) => n::NetRef::Net {
            id: format!("net-{name}"),
        },
        None if board.nets_stated => n::NetRef::Unconnected,
        None => n::NetRef::Unknown,
    }
}

/// Writes what a pad says about the pours around it into its padstack.
pub(crate) fn pad_zone(board: &b::Board, pad: usize, stack: &mut n::Padstack) {
    let Some(zone) = board.zone_settings.pads.get(&pad) else {
        return;
    };
    stack.clearance = zone.clearance;
    let mode = match zone.connection {
        Some(b::PadConnection::Isolated) => n::ThermalMode::None,
        Some(b::PadConnection::Relief) => n::ThermalMode::Relief,
        Some(b::PadConnection::Solid) => n::ThermalMode::Solid,
        // The attribute of `pad_attributes` holds the choice by the pad's hole.
        Some(b::PadConnection::ReliefThroughHoles) | None => n::ThermalMode::Inherit,
    };
    let unsaid = zone.connection.is_none()
        && zone.thermal_gap.is_none()
        && zone.spoke_width.is_none()
        && zone.spoke_angle.is_none();
    if unsaid {
        return;
    }
    let thermal = n::Thermal {
        mode,
        spoke_count: None,
        spoke_angle: zone.spoke_angle,
        spoke_width: zone.spoke_width,
        gap: zone.thermal_gap,
    };
    // A connection is a matter of copper layers, not of the pad's mask openings.
    for (i, layer) in board.layers.iter().enumerate() {
        let id = format!("layer-{i}");
        let copper = matches!(layer.kind, b::LayerKind::Copper | b::LayerKind::Plane);
        if copper && stack.layers.contains_key(&id) {
            stack.thermal.insert(id, thermal.clone());
        }
    }
}

/// The attributes of a pad that its padstack has no field for.
pub(crate) fn pad_attributes(board: &b::Board, pad: usize) -> BTreeMap<String, String> {
    let connection = board
        .zone_settings
        .pads
        .get(&pad)
        .and_then(|z| z.connection);
    let mut out = BTreeMap::new();
    if connection == Some(b::PadConnection::ReliefThroughHoles) {
        out.insert("kicad.zone_connect".to_string(), "3".to_string());
    }
    // The padstack says where the copper is; this says that the file named the outer layers only.
    let drilled = board.copper.get(pad).is_some_and(|item| {
        matches!(
            item,
            b::CopperItem::Pad { hole: Some(_), .. }
                | b::CopperItem::PolygonPad { hole: Some(_), .. }
        )
    });
    if drilled && board.outer_pads.contains(&pad) {
        out.insert("kicad.pad_layers".to_string(), "F&B.Cu".to_string());
    }
    out
}

fn zone_id(pour: usize) -> n::Id {
    format!("pour-{pour}")
}

fn island_removal(islands: b::PourIslands) -> n::IslandRemoval {
    let (enabled, min_area) = match islands {
        b::PourIslands::Keep => (false, None),
        b::PourIslands::Remove => (true, None),
        b::PourIslands::RemoveSmaller(area) => (true, Some(area)),
    };
    n::IslandRemoval { enabled, min_area }
}

fn thermal(thermal: b::PourThermal) -> n::Thermal {
    let mut out = n::Thermal {
        mode: n::ThermalMode::None,
        spoke_count: None,
        spoke_angle: None,
        spoke_width: None,
        gap: None,
    };
    match thermal {
        b::PourThermal::Relief {
            gap,
            spoke_width,
            spoke_count,
            spoke_angle,
        } => {
            out.mode = n::ThermalMode::Relief;
            out.gap = Some(gap);
            out.spoke_width = Some(spoke_width);
            out.spoke_count = Some(spoke_count);
            out.spoke_angle = spoke_angle;
        }
        b::PourThermal::Spokes { gap, spoke_width } => {
            out.mode = n::ThermalMode::Relief;
            out.gap = Some(gap);
            out.spoke_width = Some(spoke_width);
        }
        b::PourThermal::Solid => out.mode = n::ThermalMode::Solid,
        b::PourThermal::Isolated => {}
    }
    out
}

/// Turns the zone `id` back into plain copper regions, one for each of its copper items, so that a
/// zone that validation refuses loses no copper. Gives the number of its copper items, or `None`
/// when `id` is no zone of the source.
pub(crate) fn unzone(
    board: &mut n::Board,
    source: &b::Board,
    id: &str,
    work: &mut WorkMeter,
) -> Result<Option<usize>, BudgetExceeded> {
    let pour = id
        .strip_prefix("pour-")
        .and_then(|k| k.parse::<usize>().ok())
        .and_then(|k| source.pours.get(k));
    let (Some(pour), Some(zone)) = (pour, board.zones.remove(id)) else {
        return Ok(None);
    };
    for &i in &pour.copper {
        let Some(b::CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        }) = source.copper.get(i)
        else {
            continue;
        };
        let regions = areas(contour, holes, work)?;
        board.copper_regions.insert(
            format!("copper-{i}"),
            n::CopperRegion {
                owner: None,
                name: None,
                attributes: Default::default(),
                source_ref: None,
                locked: None,
                net: zone.net.clone(),
                layer: format!("layer-{layer}"),
                regions,
            },
        );
    }
    Ok(Some(pour.copper.len()))
}
