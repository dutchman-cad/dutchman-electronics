//! Fitted state, properties, and assembly variants, in the forms of our CC0 KiCad 10 boards. The
//! evidence for each form is in `docs/neutral-format/kicad-writer.md`.
use super::kept::{VariantDetails, VariantPart};
use super::{dropped as outside, quoted, Growth};
use dutchman_board_core::{Budget, Note, Refusal, Stage};
use dutchman_board_model::{
    Board, Component, Footprint, Id, Placement, Plating, Side, VariantOverride, BODIES_OF_NO_PART,
    HOLDS_ATTRIBUTE, PADS_OF_NO_PART,
};
use std::collections::{BTreeMap, BTreeSet};

/// What KiCad calls the board without a variant, so no variant may have that name.
const BASE: &str = "< Default >";

/// What KiCad is told about a footprint that is no part: it has no symbol, and it belongs in no
/// position file and no bill of materials.
pub(super) const NOT_A_PART: [&str; 3] =
    ["board_only", "exclude_from_pos_files", "exclude_from_bom"];

/// The names a data field cannot take: the fields that the designator and the value fill, and
/// `Footprint`, which KiCad 10.0.9 keeps for itself and drops from a footprint that it saves.
/// KiCad tells names apart by case, so `VALUE` is a name of its own.
const OWN_FIELDS: [&str; 3] = ["Reference", "Value", "Footprint"];

/// KiCad's own fields for a data sheet and a description, in its spelling.
const KICAD_FIELDS: [&str; 2] = ["Datasheet", "Description"];
/// The note of a designator or a value that names a variable.
pub(super) const VARIABLE: &str = "KiCad reads part of this text as a variable, so it can show \
                                   other words. Check it there";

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
    changes: BTreeMap<&'a Id, Vec<Change<'a>>>,
}

/// What one variant changes of one component.
struct Change<'a> {
    /// The variant's name.
    name: &'a str,
    change: Option<&'a VariantOverride>,
    /// The marks and fields that the document keeps for KiCad.
    kept: Option<&'a VariantPart<'a>>,
}

impl<'a> Variants<'a> {
    /// Writes the board's list of variants and notes what no form of KiCad's holds.
    pub(super) fn write(
        board: &'a Board,
        kept: &'a BTreeMap<&'a str, VariantDetails<'a>>,
        growth: &mut Growth,
        output: &mut String,
        notes: &mut Vec<Note>,
        path: &str,
    ) -> Result<Variants<'a>, Refusal> {
        let mut names = BTreeSet::from([BASE]);
        let mut changes: BTreeMap<&Id, Vec<Change>> = BTreeMap::new();
        let mut list = String::new();
        for (id, variant) in super::in_order(&board.variants) {
            growth.report(notes)?;
            let field = format!("{path}/variants/{id}");
            let given = variant.name.as_deref().filter(|n| !n.is_empty());
            let name = given.unwrap_or(id);
            if !names.insert(name) {
                dropped(
                    notes,
                    &field,
                    "Another assembly variant has this name, and KiCad tells them apart only by \
                     name, so this one is missing from the new file",
                );
                continue;
            }
            let details = kept.get(id.as_str());
            let description = details
                .map(|d| d.description)
                .filter(|text| !text.is_empty())
                .map(|text| format!(" (description {})", quoted(text)))
                .unwrap_or_default();
            list.push_str(&format!("(variant (name {}){description})", quoted(name)));
            growth.room(output.len().saturating_add(list.len()))?;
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
                    dropped(
                        notes,
                        &field,
                        "Its part is not in the new file, so this change to it is left out",
                    );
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
                // Only a value of its own is written in the entry.
                let own = change.value.as_ref();
                if own != placed.and_then(|c| c.value.as_ref())
                    && own.is_some_and(|value| value.contains("${"))
                {
                    dropped(notes, &format!("{field}/value"), VARIABLE);
                }
                let kept = details.and_then(|d| d.parts.get(component.as_str()));
                changes.entry(component).or_default().push(Change {
                    name,
                    change: Some(change),
                    kept,
                });
            }
            // The parts of which the variant changes only a mark or a field.
            for (component, said) in details.into_iter().flat_map(|d| &d.parts) {
                if variant.overrides.contains_key(*component) {
                    continue;
                }
                if let Some((component, _)) = board.components.get_key_value(*component) {
                    changes.entry(component).or_default().push(Change {
                        name,
                        change: None,
                        kept: Some(said),
                    });
                }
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
        for Change { name, change, kept } in self.changes.get(id).into_iter().flatten() {
            let mut entry = String::new();
            let fitted = change.and_then(|c| c.fitted);
            if let Some(fitted) = fitted.filter(|f| Some(*f) != component.fitted) {
                entry.push_str(if fitted { " (dnp no)" } else { " (dnp yes)" });
            }
            // In the order that KiCad 10.0.9 saves (`k10-keeps`), the fields by their names.
            let mut fields: BTreeMap<&str, &str> = BTreeMap::new();
            if let Some(kept) = kept {
                for (word, set) in [
                    ("exclude_from_bom", kept.exclude_from_bom),
                    ("exclude_from_pos_files", kept.exclude_from_position_files),
                ] {
                    if let Some(set) = set {
                        entry.push_str(&format!(" ({word} {})", if set { "yes" } else { "no" }));
                    }
                }
                fields.extend(&kept.fields);
            }
            if let Some(value) = change
                .and_then(|c| c.value.as_deref())
                .filter(|v| Some(*v) != component.value.as_deref())
            {
                fields.insert("Value", value);
            }
            for (field, value) in fields {
                entry.push_str(&format!(
                    " (field (name {}) (value {}))",
                    quoted(field),
                    quoted(value)
                ));
                budget.check(
                    "max_output_bytes",
                    budget.max_output_bytes,
                    output.len().saturating_add(entry.len()) as u64,
                )?;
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

/// Writes a component's properties as hidden fields, and its `attr` words.
pub(super) fn part(
    component: &Component,
    footprint: &Footprint,
    growth: &mut Growth,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    // Every name that the part has, so that a number never takes one.
    let mut taken: BTreeSet<String> = component.properties.keys().cloned().collect();
    taken.extend(OWN_FIELDS.map(String::from));
    for (name, text) in &component.properties {
        growth.check(output, notes)?;
        // A JSON pointer escapes these two characters, which an ID rarely has and a name may.
        let key = name.replace('~', "~0").replace('/', "~1");
        let field = format!("{path}/properties/{key}");
        if name.is_empty() {
            dropped(notes, &field, "A data field with no name is missing from the new file, because KiCad needs a name");
            continue;
        }
        let mut written = name.clone();
        if OWN_FIELDS.contains(&name.as_str()) {
            // At most one more number than the part has names is tried.
            let mut number = 2usize;
            written = format!("{name}_{number}");
            while !taken.insert(written.clone()) {
                number = number.saturating_add(1);
                written = format!("{name}_{number}");
            }
            notes.push(
                Note::new(
                    "target.intent_flattened",
                    Stage::Encode,
                    "KiCad already has a field of this name, so your data field has a number \
                     after its name",
                )
                .with_path(&field),
            );
        } else if let Some(own) = KICAD_FIELDS
            .into_iter()
            .find(|own| own.eq_ignore_ascii_case(name))
        {
            // A data sheet that another program names in capitals goes where KiCad looks for
            // it, unless the part has that field too.
            if taken.insert(own.to_string()) {
                written = own.to_string();
            }
        }
        if text.contains("${") {
            dropped(notes, &field, "KiCad reads part of this text as a variable, so it can show other words. Check it \
             there");
        }
        output.push_str(&hidden_field(&written, text, "Fab", &component.placement));
    }
    let mut words: Vec<&str> = mounting(footprint).into_iter().collect();
    let holds = if component.holds_only_pads_of_no_part(Some(footprint)) {
        Some(PADS_OF_NO_PART)
    } else if component.holds_only_bodies_of_no_part(Some(footprint)) {
        Some(BODIES_OF_NO_PART)
    } else {
        None
    };
    if let Some(holds) = holds {
        // KiCad needs a footprint to hold a pad or a 3D model. This one is no part, and the hidden field says
        // what it is to a reader. The footprint has no value, and KiCad 10.0.9 shows a field that
        // it has to add.
        output.push_str(&hidden_field("Value", "", "Fab", &component.placement));
        output.push_str(&hidden_field(
            HOLDS_ATTRIBUTE,
            holds,
            "Fab",
            &component.placement,
        ));
        words.extend(NOT_A_PART);
    }
    for (word, marked) in [
        ("board_only", component.board_only),
        (
            "exclude_from_pos_files",
            component.exclude_from_position_files,
        ),
        ("exclude_from_bom", component.exclude_from_bom),
        ("allow_missing_courtyard", component.allow_missing_courtyard),
        (
            "allow_soldermask_bridges",
            component.allow_solder_mask_bridges,
        ),
    ] {
        if marked == Some(true) {
            words.push(word);
        }
    }
    if component.fitted == Some(false) {
        words.push("dnp");
    }
    if !words.is_empty() {
        output.push_str(&format!("(attr {})\n", words.join(" ")));
    }
    Ok(())
}

/// The mounting kind of a footprint: through hole when a pad has a plated hole, surface mount
/// when it has pads without a hole, and none otherwise. A plated pad with the number of a surface
/// pad, such as a via in a thermal pad, does not make a part through-hole.
fn mounting(footprint: &Footprint) -> Option<&'static str> {
    let surface: BTreeSet<&str> = footprint
        .pads
        .values()
        .filter(|pad| pad.drills.is_empty())
        .filter_map(|pad| pad.number.as_deref())
        .filter(|number| !number.is_empty())
        .collect();
    let through = footprint.pads.values().any(|pad| {
        pad.drills.iter().any(|d| d.plating == Plating::Plated)
            && !pad.number.as_deref().is_some_and(|n| surface.contains(n))
    });
    if through {
        Some("through_hole")
    } else if footprint.pads.values().any(|pad| pad.drills.is_empty()) {
        Some("smd")
    } else {
        None
    }
}
