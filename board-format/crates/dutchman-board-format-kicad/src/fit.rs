//! Fitted state, properties, and assembly variants, in the forms of our CC0 KiCad 10 boards. The
//! evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::{dropped as outside, quoted, Growth};
use dutchman_board_core::{Budget, Note, Refusal, Stage};
use dutchman_board_model::{
    Board, Component, Footprint, Id, Placement, Side, VariantOverride, HOLDS_ATTRIBUTE,
    PADS_OF_NO_PART,
};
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
        growth: &mut Growth,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Result<Variants<'a>, Refusal> {
        let mut names = BTreeSet::from([BASE]);
        let mut changes: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut list = String::new();
        for (id, variant) in &board.variants {
            growth.report(notes)?;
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
                growth.report(notes)?;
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
        Ok(Variants { changes })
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

/// A field of a footprint that the board does not show. The place and the size are ours: they are
/// those of the hidden fields of our boards.
pub(super) fn hidden_field(name: &str, text: &str, layer: &str, placement: &Placement) -> String {
    let (side, mirror) = if placement.side == Side::Bottom {
        ("B", " (justify mirror)")
    } else {
        ("F", "")
    };
    format!(
        "(property {} {} (at 0 0 {}) (layer \"{side}.{layer}\") (hide yes) (effects (font (size 1.27 1.27)){mirror}))\n",
        quoted(name),
        quoted(text),
        placement.rotation
    )
}

/// Writes a component's properties as hidden fields, and its do-not-populate mark.
pub(super) fn part(
    component: &Component,
    footprint: &Footprint,
    growth: &mut Growth,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    for (name, text) in &component.properties {
        growth.check(output, notes)?;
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
        output.push_str(&hidden_field(name, text, "Fab", &component.placement));
    }
    if component.holds_only_pads_of_no_part(Some(footprint)) {
        // KiCad needs a footprint to hold a pad. This one is no part, so it stays out of the bill
        // of materials and the position files, and the hidden field says what it is to a reader.
        // The footprint has no value, and KiCad 10.0.9 shows a field that it has to add.
        output.push_str(&hidden_field("Value", "", "Fab", &component.placement));
        output.push_str(&hidden_field(
            HOLDS_ATTRIBUTE,
            PADS_OF_NO_PART,
            "Fab",
            &component.placement,
        ));
        output.push_str("(attr exclude_from_pos_files exclude_from_bom)\n");
    }
    if component.fitted == Some(false) {
        // The words KiCad 10.0.9 itself saves for a part of each kind.
        let kind = if footprint.pads.is_empty() {
            ""
        } else if footprint.pads.values().all(|p| p.drills.is_empty()) {
            "smd "
        } else {
            "through_hole "
        };
        output.push_str(&format!("(attr {kind}dnp)\n"));
    }
    Ok(())
}
