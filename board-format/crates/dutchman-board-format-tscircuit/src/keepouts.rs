//! Keepouts, from the vendored `pcb_keepout.ts`. A `pcb_keepout` keeps out tracks, vias, poured
//! copper, and parts with their pads. `allow_traces` lets tracks in, and `allow_placements` lets
//! parts and pads in. No field lets vias or poured copper in.
use super::areas::{set, upright_rectangle, Copper, INNER};
use super::envelope::listed;
use super::growth::Growth;
use super::{extras, full_circle, serialized, SAME_POINT};
use dutchman_board_core::{Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn omitted(notes: &mut Vec<Note>, path: &str, why: &str) {
    let message = format!("This keepout is omitted: {why}");
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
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

/// The element of an area that is exactly one circle or one upright rectangle.
fn area(region: &Region) -> Option<Value> {
    if !region.holes.is_empty() || region.fill_rule.is_some() {
        return None;
    }
    if let Some((center, radius)) = full_circle(&region.outer) {
        return Some(
            json!({"type":"pcb_keepout","shape":"circle","center":center,"radius":radius}),
        );
    }
    let (center, width, height) = upright_rectangle(&region.outer)?;
    (width > SAME_POINT && height > SAME_POINT).then(|| {
        json!({"type":"pcb_keepout","shape":"rect","center":center,"width":width,"height":height})
    })
}

/// Writes each keepout of the board whose rules and every area the element holds exactly, and
/// notes the others whole: a keepout written in part would keep out less than the source.
pub(super) fn write(
    copper: &Copper,
    path: &str,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut WorkMeter, &mut Growth),
) -> Result<(), Refusal> {
    let board = copper.board;
    for (id, keepout) in &board.keepouts {
        let path = format!("{path}/keepouts/{id}");
        let size: usize = keepout
            .regions
            .iter()
            .map(|r| r.outer.len().saturating_add(1))
            .fold(board.layers.len(), usize::saturating_add);
        work.spend(size as u64)?;
        if let Some(why) = unheld_rules(keepout) {
            omitted(notes, &path, &why);
            growth.report(notes)?;
            continue;
        }
        if keepout.regions.is_empty() {
            omitted(notes, &path, "it has no area");
            growth.report(notes)?;
            continue;
        }
        let Some(areas) = keepout.regions.iter().map(area).collect::<Option<Vec<_>>>() else {
            omitted(
                notes,
                &path,
                "an area of it is not exactly one circle or upright rectangle, and the \
                 definitions do not say whether an outline keepout is an area or its line",
            );
            growth.report(notes)?;
            continue;
        };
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
        let found: BTreeSet<&str> = wanted
            .iter()
            .filter_map(|id| copper.stack_name(id))
            .collect();
        let layers: Vec<&str> = std::iter::once("top")
            .chain(INNER)
            .chain(std::iter::once("bottom"))
            .filter(|name| found.contains(name))
            .collect();
        if layers.is_empty() {
            omitted(
                notes,
                &path,
                "none of its layers is a copper layer that the file can name",
            );
            growth.report(notes)?;
            continue;
        }
        if wanted.iter().any(|id| copper.stack_name(id).is_none()) {
            let message = "Layers of this keepout are omitted: the file cannot name them";
            let note = Note::new("target.feature_dropped", Stage::Encode, message);
            notes.push(note.with_path(format!("{path}/layers")));
        }
        for (k, mut element) in areas.into_iter().enumerate() {
            let piece = if k == 0 {
                path.clone()
            } else {
                format!("{path}/{k}")
            };
            set(&mut element, "pcb_keepout_id", json!(piece));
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
            &["layers", "regions", "affects", "restriction", "name"],
            &path,
            notes,
        );
        growth.report(notes)?;
    }
    Ok(())
}
