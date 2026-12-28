//! The sheets of the stack-up, and notes for the fabrication data that the geometry does not use.
use crate::reader::Tally;
use board_model::{Fabrication, Layer, LayerKind, Severity, Stratum, StratumKind};
use std::collections::BTreeSet;

use crate::sexpr::Node;

// The s-expression parser bounds both nesting and total nodes. Retaining the original values
// avoids inventing electrical defaults or translating a material name into a guessed material.
fn value(node: &Node) -> String {
    match node {
        Node::Atom(s) => s.as_str().to_owned(),
        Node::Str(s) => format!("{s:?}"),
        Node::List(items) => format!(
            "({})",
            items.iter().map(value).collect::<Vec<_>>().join(" ")
        ),
    }
}

/// The fields that the design keeps. The neutral conversion answers this note.
const KEPT: &str = "stack-up field(s) not used by the geometry model";
const OMITTED: &str = "stack-up field(s) not used by the geometry model were omitted";

fn unused(node: &Node, context: &str, kept: bool, tally: &mut Tally) {
    let valid = match node.head() {
        Some("epsilon_r") => node.num(0).is_some_and(|n| n >= 1.0),
        Some("loss_tangent") => node.num(0).is_some_and(|n| (0.0..=1.0).contains(&n)),
        Some("thickness") => node.num(0).is_some_and(|n| n >= 0.0),
        _ => true,
    };
    let detail = format!("{context}: read {}", value(node));
    if valid {
        tally.field(if kept { KEPT } else { OMITTED }, detail);
    } else {
        tally.add(
            Severity::Warning,
            format!("stack-up field(s) with invalid numeric value; not used: {detail}"),
        );
    }
}

/// The `type` that KiCad gives the line of a layer other than a dielectric.
fn usual_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "F.SilkS" => "Top Silk Screen",
        "F.Paste" => "Top Solder Paste",
        "F.Mask" => "Top Solder Mask",
        "B.Mask" => "Bottom Solder Mask",
        "B.Paste" => "Bottom Solder Paste",
        "B.SilkS" => "Bottom Silk Screen",
        _ if name.ends_with(".Cu") => "copper",
        _ => return None,
    })
}

/// Whether the design keeps this field of a layer's line. `listed` says that the layer's sheets
/// are in [`Board::strata`](board_model::Board::strata).
fn keeps(field: &Node, name: &str, listed: bool) -> bool {
    let dielectric = name.starts_with("dielectric");
    let sheet = listed && (dielectric || name.ends_with(".Mask"));
    let silk = matches!(name, "F.SilkS" | "B.SilkS");
    match field.head() {
        Some("type") if dielectric => listed,
        Some("type") => usual_type(name).is_some() && field.str_at(0) == usual_type(name),
        Some("material") => sheet || silk,
        Some("epsilon_r" | "loss_tangent") => sheet,
        Some("color") => listed && dielectric,
        _ => false,
    }
}

fn fields<'a>(
    nodes: impl Iterator<Item = &'a Node>,
    name: &str,
    physical: bool,
    listed: bool,
    mut color_seen: bool,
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
                let again = std::mem::replace(&mut color_seen, true);
                if again || field.str_at(0).is_none_or(str::is_empty) {
                    tally.field(
                        "stack-up field(s) with unused appearance data",
                        format!("{name}: read {}", value(field)),
                    );
                }
            }
            Some("thickness") if physical => {
                // The number places the copper, and a listed sheet keeps it with its lock.
                for flag in field.args().iter().skip(1) {
                    if listed && flag.text() == Some("locked") {
                        continue;
                    }
                    tally.field(
                        "stack-up field(s) with thickness lock or metadata omitted",
                        format!("{name}: {}", value(flag)),
                    );
                }
            }
            _ => unused(field, name, keeps(field, name, listed), tally),
        }
    }
}

fn is_sublayer(node: &Node) -> bool {
    matches!(node, Node::Atom(word) if word == "addsublayer")
}

/// The most sheets of a stack-up that are listed. KiCad has 32 copper layers.
const MAX_SHEETS: usize = 1_000;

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
            let locked = field("thickness").is_some_and(|t| t.has_flag("locked"));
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
            // The name and the type are repeated for each sheet.
            if strata.len() >= MAX_SHEETS {
                return None;
            }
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
                color: field("color")
                    .and_then(|c| c.str_at(0))
                    .filter(|c| kind == StratumKind::Dielectric && !c.is_empty())
                    .map(str::to_string),
                locked,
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

/// The marks of the stack-up that the board maker reads, and the silkscreen materials.
pub(crate) fn fabrication(root: &Node) -> Fabrication {
    let Some(stack) = root.child("setup").and_then(|s| s.child("stackup")) else {
        return Fabrication::default();
    };
    let word = |name: &str| stack.child(name).and_then(|n| n.str_at(0));
    let material = |name: &str| {
        stack
            .children("layer")
            .find(|l| l.str_at(0) == Some(name))
            .and_then(|l| l.child("material"))
            .and_then(|m| m.str_at(0))
            .filter(|m| !m.is_empty())
            .map(str::to_string)
    };
    let edge_connector = word("edge_connector");
    Fabrication {
        impedance_controlled: word("dielectric_constraints") == Some("yes"),
        edge_connector: matches!(edge_connector, Some("yes" | "bevelled")),
        bevelled_edge_connector: edge_connector == Some("bevelled"),
        castellated_pads: word("castellated_pads") == Some("yes"),
        edge_plating: word("edge_plating") == Some("yes"),
        silkscreen_material: [material("F.SilkS"), material("B.SilkS")],
    }
}

/// Whether a field of the stack-up is one [`fabrication`] understands.
fn mark(entry: &Node) -> bool {
    let word = entry.str_at(0);
    match entry.head() {
        Some("dielectric_constraints") => matches!(word, Some("yes" | "no")),
        Some("edge_connector") => matches!(word, Some("yes" | "bevelled")),
        Some("castellated_pads" | "edge_plating") => word == Some("yes"),
        _ => false,
    }
}

/// Physical thickness and appearance are handled separately. Other fields are counted in grouped
/// notes: those the design keeps apart from those it does not.
pub(crate) fn read(root: &Node, strata: &[Stratum], tally: &mut Tally) {
    let Some(stack) = root.child("setup").and_then(|s| s.child("stackup")) else {
        return;
    };
    let thick = |l: &Node| {
        l.children("thickness")
            .any(|t| t.num(0).is_some_and(|v| v > 0.0))
    };
    if strata.is_empty() && stack.children("layer").any(thick) {
        tally.add(
            Severity::Info,
            "board(s) whose stack-up does not list every sheet from F.Cu to B.Cu: its sheets were \
             omitted",
        );
    }
    let mut finish_seen = false;
    let mut colors = BTreeSet::new();
    let listed: BTreeSet<&str> = strata.iter().map(|s| s.name.as_str()).collect();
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
            fields(
                entry
                    .args()
                    .iter()
                    .skip(usize::from(entry.str_at(0).is_some())),
                name,
                physical,
                listed.contains(name),
                colors.contains(name),
                tally,
            );
            colors.insert(name);
        } else {
            unused(entry, "fabrication", mark(entry), tally);
        }
    }
}
