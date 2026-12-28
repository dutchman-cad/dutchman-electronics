//! Keepouts, from the vendored `pcb_keepout.ts`. A `pcb_keepout` keeps out tracks, vias, poured
//! copper, and parts with their pads. `allow_traces` lets tracks in, and `allow_placements` lets
//! parts and pads in. No field lets vias or poured copper in.
use super::areas::{odd_quarter, set, upright_rectangle, Copper, INNER};
use super::envelope::listed;
use super::growth::Growth;
use super::{extras, full_circle, loss, serialized, transform, Parts, SAME_POINT};
use dutchman_board_core::{Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The most characters of a name that a note repeats.
const MOST_NAME: usize = 40;

/// Whose keepout is written, and how the notes name it.
struct Held<'a> {
    /// What the IDs of its elements start with: its own, for each part that holds it.
    id: String,
    /// Where it is in the document, which is what a note names.
    path: String,
    /// The `pcb_component_id` of the part whose footprint it is part of.
    part: Option<&'a str>,
    /// The designator of that part.
    designator: Option<&'a str>,
    /// Where the footprint that holds it is placed; `None` for a keepout in board coordinates.
    place: Option<&'a Placement>,
}

fn omitted(notes: &mut Vec<Note>, held: &Held, keepout: &Keepout, why: &str) {
    let short = |name: &str| name.chars().take(MOST_NAME).collect::<String>();
    let mut which = String::from("This keepout");
    if let Some(name) = keepout.name.as_deref().filter(|n| !n.is_empty()) {
        which.push_str(&format!(" (\"{}\")", short(name)));
    }
    if let Some(part) = held.designator.filter(|d| !d.is_empty()) {
        which.push_str(&format!(" of the part {}", short(part)));
    }
    let message = format!("{which} is omitted: {why}");
    notes.push(
        Note::new("target.feature_dropped", Stage::Encode, message).with_path(held.path.as_str()),
    );
}

/// Why `pcb_keepout` cannot hold the rules of this keepout; `None` when it can.
fn unheld_rules(keepout: &Keepout) -> Option<String> {
    if keepout.affects.is_empty() {
        return Some("the source does not say what it keeps out".into());
    }
    let has = |class: ObjectClass| keepout.affects.contains(&class);
    let names: Vec<String> = keepout
        .affects
        .iter()
        .map(|class| {
            let name = match class {
                ObjectClass::Track => "tracks",
                ObjectClass::Via => "vias",
                ObjectClass::Pad => "pads",
                ObjectClass::Pour => "poured copper",
                ObjectClass::Component => "parts",
            };
            name.to_string()
        })
        .collect();
    let names = listed(&names);
    if keepout.restriction != Restriction::Prohibit {
        return Some(format!(
            "it allows {names}, and pcb_keepout only keeps things out"
        ));
    }
    let held = has(ObjectClass::Via)
        && has(ObjectClass::Pour)
        && has(ObjectClass::Pad) == has(ObjectClass::Component);
    (!held).then(|| {
        format!(
            "it keeps out {names}, and pcb_keepout always keeps out vias and poured copper, and \
             keeps out parts and their pads only together"
        )
    })
}

/// The element of an area that is exactly one circle or one upright rectangle on the board.
/// `place` is where its footprint is placed, if the area is in the frame of one.
fn area(region: &Region, place: Option<&Placement>) -> Option<Value> {
    let on_board = |p: Point| place.map_or(p, |place| transform(p, place));
    if !region.holes.is_empty() || region.fill_rule.is_some() {
        return None;
    }
    if let Some((center, radius)) = full_circle(&region.outer) {
        let center = on_board(center);
        return Some(
            json!({"type":"pcb_keepout","shape":"circle","center":center,"radius":radius}),
        );
    }
    let (center, width, height) = upright_rectangle(&region.outer)?;
    // A rectangle has no turn in the definitions, so it must stand upright on the board too.
    let (width, height) = match place.map(|place| odd_quarter(place.rotation)) {
        None | Some(Some(false)) => (width, height),
        Some(Some(true)) => (height, width),
        Some(None) => return None,
    };
    let center = on_board(center);
    (width > SAME_POINT && height > SAME_POINT).then(|| {
        json!({"type":"pcb_keepout","shape":"rect","center":center,"width":width,"height":height})
    })
}

/// Writes each keepout of the board, and of the footprint of each part, whose rules and every area
/// the element holds exactly, and notes the others whole: a keepout written in part would keep out
/// less than the source. One that is part of a footprint names its part in `pcb_component_id`.
pub(super) fn write(
    copper: &Copper,
    (path, parts): (&str, &Parts),
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut WorkMeter, &mut Growth),
) -> Result<(), Refusal> {
    let board = copper.board;
    for (id, keepout) in &board.keepouts {
        let part = parts.of(keepout.owner.as_ref());
        let owner = keepout.owner.as_ref().filter(|_| part.is_some());
        let held = Held {
            id: object_path(path, "keepouts", id),
            path: object_path(path, "keepouts", id),
            part,
            designator: owner
                .and_then(|o| board.components.get(&o.id))
                .map(|c| c.designator.as_str()),
            place: None,
        };
        let limits = (&mut *work, &mut *growth);
        let written = one(copper, &held, keepout, out, notes, limits)?;
        if written && part.is_none() && keepout.owner.is_some() {
            loss(notes, &format!("{}/owner", held.path));
        }
        growth.report(notes)?;
    }
    for (id, component) in &board.components {
        let Some(footprint) = board.footprints.get(&component.footprint) else {
            continue;
        };
        if footprint.rule_areas.is_empty() {
            continue;
        }
        // A part that is left out has its own note.
        let owner = ObjectRef {
            kind: ObjectKind::Component,
            id: id.clone(),
        };
        let Some(part) = parts.of(Some(&owner)) else {
            continue;
        };
        for (area, keepout) in &footprint.rule_areas {
            let held = Held {
                id: format!("{path}/components/{id}/footprint/rule_areas/{area}"),
                path: object_path(
                    &object_path(path, "footprints", &component.footprint),
                    "rule_areas",
                    area,
                ),
                part: Some(part),
                designator: Some(component.designator.as_str()),
                place: Some(&component.placement),
            };
            let limits = (&mut *work, &mut *growth);
            let written = one(copper, &held, keepout, out, notes, limits)?;
            if written && keepout.owner.is_some() {
                loss(notes, &format!("{}/owner", held.path));
            }
            growth.report(notes)?;
        }
    }
    Ok(())
}

/// Writes one keepout, and says whether it did.
fn one(
    copper: &Copper,
    held: &Held,
    keepout: &Keepout,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut WorkMeter, &mut Growth),
) -> Result<bool, Refusal> {
    let board = copper.board;
    let path = held.path.as_str();
    let size: usize = keepout
        .regions
        .iter()
        .map(|r| r.outer.len().saturating_add(1))
        .fold(board.layers.len(), usize::saturating_add);
    work.spend(size as u64)?;
    if let Some(why) = unheld_rules(keepout) {
        omitted(notes, held, keepout, &why);
        return Ok(false);
    }
    if keepout.regions.is_empty() {
        omitted(notes, held, keepout, "it has no area");
        return Ok(false);
    }
    let areas = keepout.regions.iter().map(|r| area(r, held.place));
    let Some(areas) = areas.collect::<Option<Vec<_>>>() else {
        omitted(
            notes,
            held,
            keepout,
            "an area of it is not exactly one circle or upright rectangle, and the \
             definitions do not say whether an outline keepout is an area or its line",
        );
        return Ok(false);
    };
    // A footprint is described as if it were on the top.
    let bottom = held.place.is_some_and(|p| p.side == Side::Bottom);
    let named = |id: &str| copper.stack_name(copper.placed(id, bottom));
    // No layer means every layer.
    let wanted: Vec<&str> = if keepout.layers.is_empty() {
        let copper_layers = board
            .layers
            .iter()
            .filter(|(_, l)| l.kind == LayerKind::Copper);
        copper_layers.map(|(id, _)| id.as_str()).collect()
    } else {
        keepout.layers.iter().map(String::as_str).collect()
    };
    let found: BTreeSet<&str> = wanted.iter().filter_map(|id| named(id)).collect();
    let layers: Vec<&str> = std::iter::once("top")
        .chain(INNER)
        .chain(std::iter::once("bottom"))
        .filter(|name| found.contains(name))
        .collect();
    if layers.is_empty() {
        omitted(
            notes,
            held,
            keepout,
            "none of its layers is a copper layer that the file can name",
        );
        return Ok(false);
    }
    if wanted.iter().any(|id| named(id).is_none()) {
        let message = "Layers of this keepout are omitted: the file cannot name them";
        let note = Note::new("target.feature_dropped", Stage::Encode, message);
        notes.push(note.with_path(format!("{path}/layers")));
    }
    for (k, mut element) in areas.into_iter().enumerate() {
        let piece = if k == 0 {
            held.id.clone()
        } else {
            format!("{}/{k}", held.id)
        };
        set(&mut element, "pcb_keepout_id", json!(piece));
        if let Some(part) = held.part {
            set(&mut element, "pcb_component_id", json!(part));
        }
        set(&mut element, "layers", json!(layers));
        let allow_traces = !keepout.affects.contains(&ObjectClass::Track);
        set(&mut element, "allow_traces", json!(allow_traces));
        let allow_placements = !keepout.affects.contains(&ObjectClass::Component);
        set(&mut element, "allow_placements", json!(allow_placements));
        if let Some(name) = keepout.name.as_deref().filter(|n| !n.is_empty()) {
            set(&mut element, "description", json!(name));
        }
        out.push(element);
        growth.elements(out)?;
    }
    extras(
        &serialized(keepout),
        &[
            "layers",
            "regions",
            "affects",
            "restriction",
            "name",
            "owner",
        ],
        path,
        notes,
    );
    Ok(true)
}
