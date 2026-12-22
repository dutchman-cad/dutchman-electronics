//! The `layers` listing for KiCad: every layer of the board's layer table, in stack order, with
//! its type and user name as the table gives them (`(0 "F.Cu" signal)`,
//! `(36 "B.SilkS" user "B.Silkscreen")`, from KiCad's published file-format documentation), what
//! the reader draws it as with no mapping, and how many objects lie on it. Counting walks the
//! board's items and its footprints' items by their `layer` or `layers`, reading no geometry; a
//! wildcard (`*.Cu`, `F&B.Cu`) counts on every layer of the table it names. Dimensions,
//! images, tables and barcodes are not counted.

use std::collections::HashMap;

use board_model::{
    copper_number, DrawnAs, Layer, LayerCounts, LayerKind, LayerListing, LayerPurpose,
};

use super::{read_layers, read_stack, Tally};
use crate::sexpr::Node;

/// Lists the layer table of a parsed board.
pub(crate) fn list(root: &Node) -> Vec<LayerListing> {
    let mut layers = read_layers(root);
    let mut tally = Tally::default();
    let _ = read_stack(root, &mut layers, &mut tally);
    let mut table: HashMap<&str, (Option<&str>, Option<&str>)> = HashMap::new();
    if let Some(entries) = root.child("layers") {
        for entry in entries.args() {
            let Node::List(items) = entry else { continue };
            if let Some(name) = items.get(1).and_then(Node::text) {
                table.entry(name).or_insert((
                    items.get(2).and_then(Node::text),
                    items.get(3).and_then(Node::text),
                ));
            }
        }
    }
    let names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
    let mut counts: HashMap<String, LayerCounts> = HashMap::new();
    for item in root.args() {
        match item.head() {
            Some("footprint" | "module") => {
                for inner in item.args() {
                    count(inner, &names, &mut counts);
                }
            }
            _ => count(item, &names, &mut counts),
        }
    }
    for item in root.args().iter().filter(|n| n.head() == Some("via")) {
        let span = via_span(item, &layers);
        for (index, layer) in layers.iter().enumerate() {
            if layer.kind == LayerKind::Copper
                && layer.name != super::ALL_COPPER
                && span.is_none_or(|(a, b)| (a..=b).contains(&index))
            {
                let count = &mut counts.entry(layer.name.clone()).or_default().vias;
                *count = count.saturating_add(1);
            }
        }
    }
    let mut listed: Vec<LayerListing> = Vec::new();
    for layer in &layers {
        if listed.iter().any(|l| l.name == layer.name) {
            continue;
        }
        let drawn_as = match layer.kind {
            LayerKind::Copper | LayerKind::Plane => {
                DrawnAs::Copper(copper_number(&layers, &layer.name))
            }
            LayerKind::Silkscreen => DrawnAs::Silkscreen(layer.side),
            LayerKind::SolderMask => layer.side.map_or(DrawnAs::LeftOut, DrawnAs::Mask),
            LayerKind::Outline => DrawnAs::Outline,
            LayerKind::Paste | LayerKind::Other => DrawnAs::LeftOut,
        };
        let (kind, user_name) = table
            .get(layer.name.as_str())
            .copied()
            .unwrap_or((None, None));
        listed.push(LayerListing {
            name: layer.name.clone(),
            drawn_as,
            side: layer.side,
            kind: kind.map(str::to_string),
            pair: None,
            user_name: user_name.map(str::to_string),
            purpose: purpose(&layer.name),
            role_source: None,
            counts: counts.get(&layer.name).copied().unwrap_or_default(),
        });
    }
    listed
}

/// What a layer of KiCad's standard layer set is meant for, by its canonical name (KiCad's
/// published file-format documentation names them): the courtyards, the fabrication layers (an
/// assembly drawing), the adhesive layers (glue points), and the user drawing, comment and ECO
/// layers and the margin, which have no purpose of the list and are [`LayerPurpose::Other`].
/// `Dwgs.User` is a free drawing layer, not one for dimensions only, so it is "drawings".
/// Copper, silkscreen, mask, paste, the outline and the numbered `User.N` layers have none.
pub(crate) fn purpose(name: &str) -> Option<LayerPurpose> {
    Some(match name {
        "F.CrtYd" | "B.CrtYd" => LayerPurpose::Courtyard,
        "F.Fab" | "B.Fab" => LayerPurpose::Assembly,
        "F.Adhes" | "B.Adhes" => LayerPurpose::GluePoints,
        "Dwgs.User" => LayerPurpose::Other("drawings".into()),
        "Cmts.User" => LayerPurpose::Other("comments".into()),
        "Eco1.User" => LayerPurpose::Other("eco 1".into()),
        "Eco2.User" => LayerPurpose::Other("eco 2".into()),
        "Margin" => LayerPurpose::Other("margin".into()),
        _ => return None,
    })
}

/// Completes the board's layers once everything is read: each layer of the table gets its object
/// counts (as [`list`] counts them) and its [`purpose`], and a front layer with a purpose is
/// paired with its back layer (`F.CrtYd` with `B.CrtYd`), the layer a flipped footprint's
/// objects move to. Copper, silkscreen, mask and paste layers are not paired: their kind and side
/// already say which face they are. KiCad's table holds every layer, so none is added.
pub(crate) fn complete(layers: &mut [Layer], root: &Node) {
    let listed = list(root);
    for layer in layers.iter_mut() {
        if let Some(entry) = listed.iter().find(|l| l.name == layer.name) {
            layer.counts = Some(entry.counts);
            layer.purpose = purpose(&layer.name);
        }
    }
    let other_side = |name: &str| {
        if let Some(rest) = name.strip_prefix("F.") {
            Some(format!("B.{rest}"))
        } else {
            name.strip_prefix("B.").map(|rest| format!("F.{rest}"))
        }
    };
    let pairs: Vec<Option<usize>> = layers
        .iter()
        .map(|layer| {
            layer.purpose.as_ref()?;
            let other = other_side(&layer.name)?;
            layers.iter().position(|l| l.name == other)
        })
        .collect();
    for (layer, pair) in layers.iter_mut().zip(pairs) {
        layer.pair = pair;
    }
}

/// The table's layers a `layer` or `layers` entry names: itself, or every layer a wildcard
/// (`*.Cu`, `F&B.Cu`) stands for.
fn expand<'a>(name: &str, names: &[&'a str]) -> Vec<&'a str> {
    if let Some(suffix) = name.strip_prefix('*') {
        return names
            .iter()
            .copied()
            .filter(|n| n.ends_with(suffix))
            .collect();
    }
    if let Some(suffix) = name.strip_prefix("F&B") {
        return names
            .iter()
            .copied()
            .filter(|n| {
                n.strip_prefix('F')
                    .or_else(|| n.strip_prefix('B'))
                    .is_some_and(|rest| rest == suffix)
            })
            .collect();
    }
    names.iter().copied().filter(|n| *n == name).collect()
}

/// Counts one board or footprint item on the layers it names.
fn count(item: &Node, names: &[&str], counts: &mut HashMap<String, LayerCounts>) {
    let Some(head) = item.head() else { return };
    let filled = item
        .child("fill")
        .is_some_and(|x| matches!(x.str_at(0), Some("yes") | Some("solid")))
        || item.is_yes("fill");
    let what: fn(&mut LayerCounts) -> &mut usize = match head {
        "gr_line" | "fp_line" | "segment" => |c| &mut c.lines,
        "gr_arc" | "fp_arc" | "arc" => |c| &mut c.arcs,
        "gr_circle" | "fp_circle" if filled => |c| &mut c.areas,
        "gr_circle" | "fp_circle" => |c| &mut c.arcs,
        "gr_rect" | "fp_rect" | "gr_poly" | "fp_poly" | "gr_curve" | "fp_curve" if filled => {
            |c| &mut c.areas
        }
        "gr_rect" | "fp_rect" | "gr_poly" | "fp_poly" | "gr_curve" | "fp_curve" => |c| &mut c.lines,
        "gr_text" | "gr_text_box" | "fp_text" | "fp_text_box" => |c| &mut c.texts,
        // A footprint's fields: shown ones are texts, as the reader draws them.
        "property" if !(item.has_flag("hide") || item.is_yes("hide")) => |c| &mut c.texts,
        "zone" => |c| &mut c.areas,
        "pad" => |c| &mut c.pads,
        _ => return,
    };
    let mut on: Vec<&str> = Vec::new();
    if let Some(layer) = item.child("layer").and_then(|l| l.str_at(0)) {
        on.extend(expand(layer, names));
    }
    if let Some(list) = item.child("layers") {
        for layer in list.args().iter().filter_map(Node::text) {
            on.extend(expand(layer, names));
        }
    }
    on.sort_unstable();
    on.dedup();
    for layer in on {
        let count = what(counts.entry(layer.to_string()).or_default());
        *count = count.saturating_add(1);
    }
}

/// The resolved copper span, or the whole stack for through or invalid spans.
pub(super) fn via_span(n: &Node, layers: &[Layer]) -> Option<(usize, usize)> {
    if !["blind", "buried", "micro"].iter().any(|w| n.has_flag(w)) {
        return None;
    }
    let ends = n.child("layers").map(Node::args).unwrap_or(&[]);
    let found: Vec<usize> = ends
        .iter()
        .filter_map(|e| {
            let name = e.text()?;
            layers.iter().position(|l| {
                l.name == name && l.kind == LayerKind::Copper && l.name != super::ALL_COPPER
            })
        })
        .collect();
    match (ends.len(), found.as_slice()) {
        (2, [a, b]) if a != b => Some(((*a).min(*b), (*a).max(*b))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_name_every_matching_layer() {
        let names = ["F.Cu", "In1.Cu", "B.Cu", "F.Mask", "B.Mask"];
        assert_eq!(expand("*.Cu", &names), ["F.Cu", "In1.Cu", "B.Cu"]);
        assert_eq!(expand("F&B.Cu", &names), ["F.Cu", "B.Cu"]);
        assert_eq!(expand("*.Mask", &names), ["F.Mask", "B.Mask"]);
        assert_eq!(expand("F.Mask", &names), ["F.Mask"]);
        assert!(expand("User.9", &names).is_empty());
    }
}
