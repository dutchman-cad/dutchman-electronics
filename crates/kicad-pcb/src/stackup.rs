//! Preserve fabrication data that has no field in the neutral geometry model.
use crate::reader::Tally;
use board_model::Severity;
use std::collections::BTreeSet;

use crate::sexpr::Node;

// The s-expression parser bounds both nesting and total nodes. Retaining the original values
// avoids inventing electrical defaults or translating a material name into a guessed material.
fn value(node: &Node) -> String {
    match node {
        Node::Atom(s) => s.clone(),
        Node::Str(s) => format!("{s:?}"),
        Node::List(items) => format!(
            "({})",
            items.iter().map(value).collect::<Vec<_>>().join(" ")
        ),
    }
}

fn unused(node: &Node, context: &str, tally: &mut Tally) {
    let valid = match node.head() {
        Some("epsilon_r") => node.num(0).is_some_and(|n| n >= 1.0),
        Some("loss_tangent") => node.num(0).is_some_and(|n| (0.0..=1.0).contains(&n)),
        Some("thickness") => node.num(0).is_some_and(|n| n >= 0.0),
        _ => true,
    };
    let detail = format!("{context}: read {}", value(node));
    if valid {
        tally.field("stack-up field(s) not used by the geometry model", detail);
    } else {
        tally.add(
            Severity::Warning,
            format!("stack-up field(s) with invalid numeric value; not used: {detail}"),
        );
    }
}

fn fields<'a>(
    nodes: impl Iterator<Item = &'a Node>,
    name: &str,
    physical: bool,
    colors: &mut BTreeSet<String>,
    tally: &mut Tally,
) {
    for field in nodes {
        match field.head() {
            Some("addsublayer") => fields(field.args().iter(), name, physical, colors, tally),
            Some("color") if matches!(name, "F.Mask" | "B.Mask" | "F.SilkS" | "B.SilkS") => {
                if !colors.insert(name.into()) || field.str_at(0).is_none_or(str::is_empty) {
                    tally.field(
                        "stack-up field(s) with unused appearance data",
                        format!("{name}: read {}", value(field)),
                    );
                }
            }
            Some("thickness") if physical => {
                // Placement consumes the number; only its editor lock is lost.
                for flag in field.args().iter().skip(1) {
                    tally.field(
                        "stack-up field(s) with thickness lock or metadata dropped",
                        format!("{name}: {}", value(flag)),
                    );
                }
            }
            _ => unused(field, name, tally),
        }
    }
}

/// Physical thickness and appearance are handled separately. Retain other fields in grouped notes.
pub fn read(root: &Node, tally: &mut Tally) {
    let Some(stack) = root.child("setup").and_then(|s| s.child("stackup")) else {
        return;
    };
    let mut finish_seen = false;
    let mut colors = BTreeSet::new();
    for entry in stack.args() {
        if entry.head() == Some("copper_finish") {
            if finish_seen || entry.str_at(0).is_none_or(str::is_empty) {
                tally.field(
                    "stack-up field(s) with unused appearance data",
                    format!("fabrication: read {}", value(entry)),
                );
            }
            finish_seen = true;
        } else if entry.head() == Some("layer") {
            let name = entry.str_at(0).unwrap_or("unnamed layer");
            if entry.str_at(0).is_none() {
                tally.add(
                    Severity::Warning,
                    "stack-up layer(s) without a name; fields retained in notes",
                );
            }
            let physical =
                name.ends_with(".Cu") || name.ends_with(".Mask") || name.starts_with("dielectric");
            // Appearance uses only the first entry for a given layer, even if it has no color.
            let mut entry_colors = colors.clone();
            fields(
                entry
                    .args()
                    .iter()
                    .skip(usize::from(entry.str_at(0).is_some())),
                name,
                physical,
                &mut entry_colors,
                tally,
            );
            colors.insert(name.into());
        } else {
            unused(entry, "fabrication", tally);
        }
    }
}
