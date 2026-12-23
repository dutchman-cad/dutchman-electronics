//! Designed pours become zones. The saved copper of a pour is the zone's current fill, and it is
//! not written a second time as copper regions.
//!
//! The fill is current because it is the copper that the source file holds, the copper that the
//! source program shows and plots from that file.
use super::{copper, pour_order, region};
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
            let fits = !pour.outline.segments.is_empty()
                && !pour.layers.is_empty()
                && pour.layers.iter().all(|&l| l < board.layers.len())
                && !pour.copper.is_empty()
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
                let message = "This pour does not fit its saved copper, so it is no zone; the \
                               copper is written as plain areas.";
                let note = Note::new("target.intent_flattened", Stage::Encode, message);
                doc.notes.push(note.with_path(format!("/pours/{k}")));
            }
        }
        // The order of the others is worked out from their copper.
        let unordered: Vec<usize> = fitting
            .into_iter()
            .filter(|&k| board.pours.get(k).is_some_and(|p| p.priority.is_none()))
            .collect();
        let order = pour_order::order(board, &unordered, work)?;
        order_notes(&order, doc);
        Ok(Zones {
            board,
            of,
            priority: order.ranks,
            found: BTreeMap::new(),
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
            let fill_style = match pour.fill {
                b::PourFill::Solid => n::FillStyle::Solid,
            };
            out.zones.insert(
                zone_id(k),
                n::Zone {
                    name: None,
                    attributes: Default::default(),
                    source_ref: None,
                    locked: None,
                    net,
                    layers: pour.layers.iter().map(|l| format!("layer-{l}")).collect(),
                    boundary: vec![region(&pour.outline, &[])],
                    priority: pour.priority.or_else(|| self.priority.get(&k).copied()),
                    tie: None,
                    clearance: pour.clearance,
                    min_width: pour.min_width,
                    thermal: pour.thermal.map(thermal),
                    island_removal: pour.islands.map(island_removal),
                    hatch: None,
                    fill_style: Some(fill_style),
                    fill: Some(n::FilledResult {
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
        } => {
            out.mode = n::ThermalMode::Relief;
            out.gap = Some(gap);
            out.spoke_width = Some(spoke_width);
            out.spoke_count = Some(spoke_count);
        }
        b::PourThermal::Solid => out.mode = n::ThermalMode::Solid,
        b::PourThermal::Isolated => {}
    }
    out
}

/// Turns the zone `id` back into plain copper regions, one for each of its copper items, so that a
/// zone that validation refuses loses no copper.
pub(crate) fn unzone(
    board: &mut n::Board,
    source: &b::Board,
    id: &str,
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let pour = id
        .strip_prefix("pour-")
        .and_then(|k| k.parse::<usize>().ok())
        .and_then(|k| source.pours.get(k));
    let (Some(pour), Some(zone)) = (pour, board.zones.remove(id)) else {
        return Ok(false);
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
    Ok(true)
}
