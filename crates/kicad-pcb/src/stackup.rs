//! The sheets of the stack-up, and notes for the fabrication data that the geometry does not use.
use crate::reader::Tally;
use board_model::{Layer, LayerKind, Severity, Stratum, StratumKind};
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
            // The bare word starts the next sheet of a dielectric; `sheets` reads it.
            None if name.starts_with("dielectric") && is_sublayer(field) => {}
            // KiCad 10.0.9 drops this form when it saves (our CC0 board k10-sublayers).
            Some("addsublayer") => tally.add(
                Severity::Warning,
                "stack-up sublayer(s) written as a list, which KiCad does not keep; left out",
            ),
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
                        "stack-up field(s) with thickness lock or metadata omitted",
                        format!("{name}: {}", value(flag)),
                    );
                }
            }
            _ => unused(field, name, tally),
        }
    }
}

fn is_sublayer(node: &Node) -> bool {
    matches!(node, Node::Atom(word) if word == "addsublayer")
}

/// Every sheet of the stack-up, top first. Empty when we cannot list all of them.
pub(crate) fn sheets(root: &Node, layers: &[Layer]) -> Vec<Stratum> {
    list(root, layers).unwrap_or_default()
}

fn list(root: &Node, layers: &[Layer]) -> Option<Vec<Stratum>> {
    let stack = root.child("setup")?.child("stackup")?;
    let finish = stack
        .child("copper_finish")
        .and_then(|f| f.str_at(0))
        .filter(|f| !f.is_empty());
    let is_copper =
        |l: &Layer| matches!(l.kind, LayerKind::Copper | LayerKind::Plane) && l.name != "*.Cu";
    let mut strata: Vec<Stratum> = Vec::new();
    let mut used = BTreeSet::new();
    for entry in stack.children("layer") {
        let name = entry.str_at(0)?;
        let kind = if name.ends_with(".Cu") {
            StratumKind::Copper
        } else if matches!(name, "F.Mask" | "B.Mask") {
            StratumKind::SolderMask
        } else if name.starts_with("dielectric") {
            StratumKind::Dielectric
        } else {
            // Silkscreen and paste have no part in the thickness.
            continue;
        };
        let layer = if kind == StratumKind::Copper {
            let index = layers.iter().position(|l| l.name == name && is_copper(l))?;
            if !used.insert(index) {
                return None;
            }
            Some(index)
        } else {
            None
        };
        let outer = matches!(name, "F.Cu" | "B.Cu");
        // A dielectric states its type once, for all of its sublayers.
        let dielectric_type = entry
            .child("type")
            .and_then(|t| t.str_at(0))
            .filter(|t| kind == StratumKind::Dielectric && !t.is_empty());
        for (i, sheet) in entry.args().split(is_sublayer).enumerate() {
            // Only a dielectric has more than one sheet.
            if i > 0 && kind != StratumKind::Dielectric {
                return None;
            }
            let field = |head: &str| sheet.iter().find(|n| n.head() == Some(head));
            let mut thicknesses = sheet.iter().filter(|n| n.head() == Some("thickness"));
            let thickness = thicknesses
                .next()
                .and_then(|t| t.num(0))
                .filter(|t| *t > 0.0);
            if thicknesses.next().is_some() {
                return None;
            }
            let Some(thickness) = thickness else {
                // A mask without a thickness adds nothing to the board's.
                if kind == StratumKind::SolderMask {
                    continue;
                }
                return None;
            };
            strata.push(Stratum {
                kind,
                name: name.to_string(),
                thickness,
                layer,
                material: field("material")
                    .and_then(|m| m.str_at(0))
                    .filter(|m| !m.is_empty())
                    .map(str::to_string),
                dielectric_type: dielectric_type.map(str::to_string),
                dielectric_constant: field("epsilon_r")
                    .and_then(|e| e.num(0))
                    .filter(|e| *e >= 1.0),
                loss_tangent: field("loss_tangent")
                    .and_then(|l| l.num(0))
                    .filter(|l| (0.0..=1.0).contains(l)),
                finish: finish.filter(|_| outer).map(str::to_string),
            });
        }
    }
    // The sheets must run from F.Cu to B.Cu with at most one mask outside each, hold every
    // copper layer, and have a dielectric: otherwise the list would have a gap.
    let mut body = strata.as_slice();
    if let [first, rest @ ..] = body {
        if first.name == "F.Mask" {
            body = rest;
        }
    }
    if let [rest @ .., last] = body {
        if last.name == "B.Mask" {
            body = rest;
        }
    }
    let whole = body.first().is_some_and(|s| s.name == "F.Cu")
        && body.last().is_some_and(|s| s.name == "B.Cu")
        && body.iter().all(|s| s.kind != StratumKind::SolderMask)
        && body.iter().any(|s| s.kind == StratumKind::Dielectric)
        && used.len() == layers.iter().filter(|l| is_copper(l)).count();
    whole.then_some(strata)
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
