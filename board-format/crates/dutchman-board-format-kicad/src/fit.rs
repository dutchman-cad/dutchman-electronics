//! Fitted state, properties, and assembly variants, in the forms of our CC0 KiCad 10 boards. The
//! evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::{dropped as outside, quoted};
use dutchman_board_core::{Budget, Note, Refusal, Stage};
use dutchman_board_model::{Board, Component, Footprint, Id, Side, VariantOverride};
use std::collections::{BTreeMap, BTreeSet};

/// What KiCad calls the board without a variant, so no variant may have that name.
const BASE: &str = "< Default >";

/// The fields that the designator and the value fill.
const OWN_FIELDS: [&str; 2] = ["Reference", "Value"];

fn dropped(notes: &mut Vec<Note>, path: &str, message: &str) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
}

fn check(budget: &Budget, output: &str) -> Result<(), Refusal> {
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        output.len() as u64,
    )?;
    Ok(())
}

/// The variants of a board, sorted by the component they change.
pub(super) struct Variants<'a> {
    changes: BTreeMap<&'a Id, Vec<(&'a str, &'a VariantOverride)>>,
}

impl<'a> Variants<'a> {
    /// Writes the board's list of variants and notes what no form of KiCad's holds.
    pub(super) fn write(
        board: &'a Board,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Variants<'a> {
        let mut names = BTreeSet::from([BASE]);
        let mut changes: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut list = String::new();
        for (id, variant) in &board.variants {
            let field = format!("{path}/variants/{id}");
            let given = variant.name.as_deref().filter(|n| !n.is_empty());
            let name = given.unwrap_or(id);
            if !names.insert(name) {
                dropped(
                    notes,
                    &field,
                    "KiCad knows a variant by its name, and this name is taken",
                );
                continue;
            }
            list.push_str(&format!("(variant (name {}))", quoted(name)));
            for (key, present) in [
                ("attributes", !variant.attributes.is_empty()),
                ("source_ref", variant.source_ref.is_some()),
                ("locked", variant.locked.is_some()),
            ] {
                if present {
                    outside(notes, &format!("{field}/{key}"));
                }
            }
            for (component, change) in &variant.overrides {
                let field = format!("{field}/overrides/{component}");
                let placed = board.components.get(component);
                if !placed.is_some_and(|c| matches!(c.placement.side, Side::Top | Side::Bottom)) {
                    dropped(notes, &field, "The component itself is not written");
                    continue;
                }
                for (key, present) in [
                    ("footprint", change.footprint.is_some()),
                    ("models", change.models.is_some()),
                ] {
                    if present {
                        outside(notes, &format!("{field}/{key}"));
                    }
                }
                changes.entry(component).or_default().push((name, change));
            }
        }
        if !list.is_empty() {
            output.push_str(&format!("(variants {list})\n"));
        }
        Variants { changes }
    }

    /// Writes one footprint's entry for each variant that changes its component. An entry holds
    /// only what differs from the component.
    pub(super) fn footprint(
        &self,
        id: &Id,
        component: &Component,
        budget: &Budget,
        output: &mut String,
    ) -> Result<(), Refusal> {
        for (name, change) in self.changes.get(id).into_iter().flatten() {
            let mut entry = String::new();
            if let Some(fitted) = change.fitted.filter(|f| Some(*f) != component.fitted) {
                entry.push_str(if fitted { " (dnp no)" } else { " (dnp yes)" });
            }
            if let Some(value) = change
                .value
                .as_ref()
                .filter(|v| Some(*v) != component.value.as_ref())
            {
                entry.push_str(&format!(
                    " (field (name \"Value\") (value {}))",
                    quoted(value)
                ));
            }
            if !entry.is_empty() {
                output.push_str(&format!("(variant (name {}){entry})\n", quoted(name)));
                check(budget, output)?;
            }
        }
        Ok(())
    }
}

/// Writes a component's properties as hidden fields, and its do-not-populate mark.
pub(super) fn part(
    component: &Component,
    footprint: &Footprint,
    budget: &Budget,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    let bottom = component.placement.side == Side::Bottom;
    let (layer, mirror) = if bottom {
        ("B.Fab", " (justify mirror)")
    } else {
        ("F.Fab", "")
    };
    for (name, text) in &component.properties {
        // A JSON pointer escapes these two characters, which an ID rarely has and a name may.
        let key = name.replace('~', "~0").replace('/', "~1");
        let field = format!("{path}/properties/{key}");
        if name.is_empty() {
            dropped(notes, &field, "A KiCad field needs a name");
            continue;
        }
        if OWN_FIELDS.contains(&name.as_str()) {
            dropped(
                notes,
                &field,
                "KiCad keeps the designator or the value in the field of this name",
            );
            continue;
        }
        if text.contains("${") {
            dropped(notes, &field, "KiCad reads this literal text as a variable");
        }
        // The place and the size are ours: they are those of the hidden fields of our boards.
        output.push_str(&format!(
            "(property {} {} (at 0 0 {}) (layer \"{layer}\") (hide yes) (effects (font (size 1.27 1.27)){mirror}))\n",
            quoted(name),
            quoted(text),
            component.placement.rotation
        ));
        check(budget, output)?;
    }
    if component.fitted == Some(false) {
        // Every part of our boards with the mark is a surface-mount part.
        let surface =
            !footprint.pads.is_empty() && footprint.pads.values().all(|p| p.drills.is_empty());
        if surface {
            output.push_str("(attr smd dnp)\n");
        } else {
            dropped(
                notes,
                &format!("{path}/fitted"),
                "The do-not-populate mark is written only on a part with surface pads alone",
            );
        }
    }
    Ok(())
}
