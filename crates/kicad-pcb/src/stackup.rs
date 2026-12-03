//! Preserve fabrication data that has no field in the neutral geometry model.
use board_model::{Note, Severity};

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

fn unused(node: &Node, context: &str, notes: &mut Vec<Note>) {
    let numeric = matches!(
        node.head(),
        Some("epsilon_r" | "loss_tangent" | "thickness")
    );
    let valid = !numeric || node.num(0).is_some_and(|n| n >= 0.0);
    notes.push(Note {
        severity: if valid {
            Severity::Info
        } else {
            Severity::Warning
        },
        message: format!(
            "Stack-up {context}: read {}; {}",
            value(node),
            if valid {
                "not used by the geometry model"
            } else {
                "invalid nonnegative numeric value; not used"
            }
        ),
    });
}

/// Thicknesses used for placement and colors/finish used for appearance are handled by the
/// physical-stack and appearance readers. Everything else is retained explicitly in notes.
pub fn read(root: &Node, notes: &mut Vec<Note>) {
    let Some(stack) = root.child("setup").and_then(|s| s.child("stackup")) else {
        return;
    };
    for entry in stack.args() {
        if entry.head() != Some("layer") {
            if entry.head() != Some("copper_finish") {
                unused(entry, "fabrication", notes);
            }
            continue;
        }
        let name = entry.str_at(0).unwrap_or("unnamed layer");
        for field in entry.args().iter().skip(1) {
            match field.head() {
                Some("color") if matches!(name, "F.Mask" | "B.Mask" | "F.SilkS" | "B.SilkS") => {}
                Some("thickness")
                    if name.ends_with(".Cu")
                        || name.ends_with(".Mask")
                        || name.starts_with("dielectric") =>
                {
                    // A locked thickness still affects placement, but the manufacturing lock
                    // itself cannot be represented in the neutral model.
                    if field.args().len() > 1 {
                        unused(field, name, notes);
                    }
                }
                _ => unused(field, name, notes),
            }
        }
    }
}
