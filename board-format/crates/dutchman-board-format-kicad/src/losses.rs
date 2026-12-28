//! What the document says and the board file does not, each noted at its own field. A part of a
//! board that says nothing, or whose value is written, gets no note.
//!
//! The forms written here (the title block, the material values of a sheet, and the copper finish)
//! are those of our CC0 KiCad 10 boards. See `docs/neutral-format/kicad-writer.md`.
use super::{annotations, layer_label, meaningful, quoted, refuse, via_protection, Growth};
use dutchman_board_core::{Listed, Note, Refusal, Stage};
use dutchman_board_model::{
    copper_outside_stack, object_path, path_step, used_nets, Board, Document, Id, Layer, LayerKind,
    MarginOrder, Pad, Padstack, Side, Stackup, Stratum, Transform3, LIBRARY_ATTRIBUTE,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// How far a stated height may be from the sum of the thicknesses, millimeters.
const SAME_HEIGHT: f64 = 1e-6;

/// The user names that our layer table gives KiCad's own layers.
const SHOWN_NAMES: [(&str, &str); 6] = [
    ("F.SilkS", "F.Silkscreen"),
    ("B.SilkS", "B.Silkscreen"),
    ("F.CrtYd", "F.Courtyard"),
    ("B.CrtYd", "B.Courtyard"),
    ("F.Adhes", "F.Adhesive"),
    ("B.Adhes", "B.Adhesive"),
];

fn lost(notes: &mut Vec<Note>, path: String, message: impl Into<String>) {
    notes.push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
}

/// One note for one loss of several objects.
fn lost_together(notes: &mut Vec<Note>, paths: Vec<String>, message: String) {
    if paths.is_empty() {
        return;
    }
    let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
    note.count = paths.len() as u64;
    note.field_paths = paths;
    notes.push(note);
}

/// Notes each field of an object that says something and is not among `written`.
fn rest(
    object: serde_json::Result<Value>,
    written: &[&str],
    path: &str,
    what: &str,
    notes: &mut Vec<Note>,
) -> Result<(), Refusal> {
    let value = object.map_err(|_| refuse("Cannot inspect board"))?;
    for (key, value) in value.as_object().into_iter().flatten() {
        let says = match value {
            // An object that is not locked is what KiCad makes without a word.
            Value::Bool(locked) if key == "locked" => *locked,
            Value::String(text) => !text.is_empty(),
            other => meaningful(other),
        };
        if says && !written.contains(&key.as_str()) {
            // KiCad has locks of its own; we just do not write this one.
            let why = if key == "locked" {
                format!("The new file does not keep that this {what} is locked")
            } else {
                format!("A KiCad board file cannot hold the {key} of a {what}, so it is left out")
            };
            lost(notes, format!("{path}/{key}"), why);
        }
    }
    Ok(())
}

/// The names and the texts of a board with a NUL character, by their paths, or the board itself when
/// only an ID has one. `renamed` has those of nets and layers that lost theirs before `board`.
pub(super) fn with_nul(board: &Board, path: &str, renamed: Vec<String>) -> Result<Listed, Refusal> {
    let value = serde_json::to_value(board).map_err(|_| refuse("Cannot inspect board"))?;
    let mut found: Listed = renamed.into_iter().collect();
    let mut waiting = vec![(path.to_string(), &value)];
    while let Some((at, value)) = waiting.pop() {
        match value {
            Value::String(text) if text.contains('\0') => found.add(at),
            Value::Array(items) => {
                let items = items.iter().enumerate();
                waiting.extend(items.map(|(i, item)| (format!("{at}/{i}"), item)));
            }
            Value::Object(fields) => {
                for (name, field) in fields {
                    let own = format!("{at}/{}", path_step(name));
                    // The name of a data field of a part.
                    if name.contains('\0') && at.ends_with("/properties") {
                        found.add(own.clone());
                    }
                    waiting.push((own, field));
                }
            }
            _ => {}
        }
    }
    if found.is_empty() {
        found.add(path);
    }
    Ok(found)
}

/// What the project and the extensions of the document say. The project's ID is an identity, as
/// the ID of every other object is.
pub(super) fn document(
    document: &Document,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
) -> Result<(), Refusal> {
    let project = &document.project;
    if project.name.as_ref().is_some_and(|n| !n.is_empty()) {
        lost(
            notes,
            "/project/name".into(),
            "A KiCad board file has no place for the project's name",
        );
    }
    for name in project.attributes.keys() {
        lost(
            notes,
            format!("/project/attributes/{}", path_step(name)),
            "A KiCad board file has no place for a project attribute; a project file holds it \
             as a text variable",
        );
        growth.report(notes)?;
    }
    // Dimensions are written as dimensions, or else as the lines and texts that show them.
    // What we keep for a board of KiCad's own has notes for each record that is not written.
    let others = document.extensions.iter().filter(|(key, extension)| {
        key.as_str() != super::dimensions::EXTENSION && !super::kept::ours(key, extension)
    });
    for (key, _) in others {
        lost(
            notes,
            format!("/extensions/{}", path_step(key)),
            format!("KiCad has no place for the extension {key:?}"),
        );
        growth.report(notes)?;
    }
    Ok(())
}

/// What the board says and no writer of one kind of object notes.
#[allow(clippy::too_many_arguments)]
pub(super) fn board(
    board: &Board,
    copper: &[(String, String)],
    annotations: &annotations::Writer,
    stack_written: bool,
    output: &str,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    frame(board, path, notes);
    for id in board.rules.keys() {
        lost(
            notes,
            object_path(path, "rules", id),
            "A KiCad board file holds no design rules, and the project file holds only some. \
             Check the design rules in KiCad",
        );
        growth.report(notes)?;
    }
    layers(
        board,
        copper,
        annotations,
        stack_written,
        output,
        growth,
        notes,
        path,
    )?;
    nets(board, output, growth, notes, path)?;
    footprints(board, growth, notes, path)?;
    components(board, growth, notes, path)?;
    Ok(())
}

fn frame(board: &Board, path: &str, notes: &mut Vec<Note>) {
    let origin = board.frame.origin;
    if origin.x != 0.0 || origin.y != 0.0 {
        lost(
            notes,
            format!("{path}/frame/origin"),
            "The new file does not keep where the original board had its zero point",
        );
    }
    if board
        .frame
        .source_transform
        .is_some_and(|t| t != Transform3::IDENTITY)
    {
        lost(
            notes,
            format!("{path}/frame/source_transform"),
            "The new file does not keep how the original board's positions were moved or turned",
        );
    }
}

/// The KiCad layer that stands for a layer of the document.
fn kicad_layer(
    id: &str,
    layer: &Layer,
    copper: &[(String, String)],
    user: Option<&str>,
    output: &str,
) -> Option<String> {
    let sided = |kind: &str| match layer.side {
        Side::Top => Some(format!("F.{kind}")),
        Side::Bottom => Some(format!("B.{kind}")),
        _ => None,
    };
    match layer.kind {
        LayerKind::Copper => copper
            .iter()
            .find(|(listed, _)| listed == id)
            .map(|(_, name)| name.clone())
            .or_else(|| sided("Cu")),
        LayerKind::SolderMask => sided("Mask"),
        LayerKind::Paste => sided("Paste"),
        LayerKind::Silkscreen => sided("SilkS"),
        LayerKind::Fabrication => sided("Fab"),
        LayerKind::Courtyard => sided("CrtYd"),
        // A user layer is in the table only when something is written on it.
        LayerKind::Mechanical => user
            .filter(|name| output.contains(&format!("\"{name}\" user")))
            .map(str::to_string),
        LayerKind::Dielectric | LayerKind::Outline | LayerKind::Unclassified => None,
    }
}

/// Whether two KiCad layers are the two sides of one kind, which KiCad pairs by itself.
fn opposite(one: &str, other: &str) -> bool {
    matches!(
        (one.split_once('.'), other.split_once('.')),
        (Some(("F", a)), Some(("B", b))) | (Some(("B", a)), Some(("F", b))) if a == b
    )
}

/// Every name and value that the objects of a board, written as JSON, give: all of the board but
/// its layer list and its stack. The key of a layer on which a padstack has no copper is left out,
/// as that puts nothing there.
fn named_by_objects(board: &Value) -> BTreeSet<&str> {
    let mut used = BTreeSet::new();
    let mut left: Vec<&Value> = board
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| !matches!(key.as_str(), "layers" | "stackup"))
        .map(|(_, value)| value)
        .collect();
    while let Some(value) = left.pop() {
        match value {
            Value::String(name) => {
                used.insert(name.as_str());
            }
            Value::Array(items) => left.extend(items),
            Value::Object(fields) => {
                for (key, value) in fields {
                    if value.get("state").and_then(Value::as_str) != Some("no_copper") {
                        used.insert(key.as_str());
                        left.push(value);
                    }
                }
            }
            _ => {}
        }
    }
    used
}

/// Layer names that KiCad replaces with its own, layers that are not in its table, and what else
/// a layer says.
#[allow(clippy::too_many_arguments)]
fn layers(
    board: &Board,
    copper: &[(String, String)],
    annotations: &annotations::Writer,
    stack_written: bool,
    output: &str,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    let outside: BTreeSet<&str> = copper_outside_stack(board, path)
        .into_keys()
        .filter(|_| !copper.is_empty())
        .collect();
    let sheets: BTreeSet<&Id> = board
        .stackup
        .iter()
        .filter(|_| stack_written)
        .flat_map(|s| &s.strata)
        .filter_map(|s| s.layer.as_ref())
        .collect();
    let mut names: BTreeMap<&str, String> = BTreeMap::new();
    for (id, layer) in &board.layers {
        let user = annotations.user_layer(id);
        if let Some(name) = kicad_layer(id, layer, copper, user, output) {
            names.insert(id.as_str(), name);
        }
    }
    // The copper of the stack takes its names first.
    let listed = copper
        .iter()
        .filter_map(|(id, _)| board.layers.get_key_value(id));
    let others = board
        .layers
        .iter()
        .filter(|(id, _)| !copper.iter().any(|(listed, _)| listed == *id));
    // A layer that no object names holds nothing, so nothing is lost when the table lacks it.
    let objects = serde_json::to_value(board).map_err(|_| refuse("Cannot inspect board"))?;
    let used = named_by_objects(&objects);
    let mut taken = BTreeSet::new();
    let (mut renamed_copper, mut copper_paths) = (Vec::new(), Vec::new());
    let (mut renamed, mut renamed_paths) = (Vec::new(), Vec::new());
    let (mut absent, mut absent_paths) = (Vec::new(), Vec::new());
    let (mut trimmed, mut trimmed_paths) = (Vec::new(), Vec::new());
    for (id, layer) in listed.chain(others) {
        let field = object_path(path, "layers", id);
        let name = names.get(id.as_str());
        let sheet = layer.kind == LayerKind::Dielectric && sheets.contains(id);
        if name.is_none() && !sheet {
            // Copper that is left out of the stack has a note of its own.
            if !outside.contains(id.as_str()) && used.contains(id.as_str()) {
                absent.push(layer_label(board, id));
                absent_paths.push(field);
            }
            continue;
        }
        if name.is_some_and(|name| !taken.insert(name.as_str())) {
            lost(
                notes,
                field,
                "KiCad has one layer of this kind on this side, so this layer and another become \
                 one",
            );
            growth.report(notes)?;
            continue;
        }
        let kicad = name.map_or("a dielectric sheet", String::as_str);
        // The table has no line for a dielectric sheet, so only a named layer is looked for in the
        // whole output.
        let shown = |own: &str| {
            own.is_empty()
                || own == kicad
                || SHOWN_NAMES.iter().any(|(k, n)| *k == kicad && *n == own)
                || name.is_some() && output.contains(&format!("\"{kicad}\" user {}", quoted(own)))
        };
        if let Some(own) = layer.name.as_deref().filter(|own| !shown(own)) {
            let without_spaces = format!("\"{kicad}\" user {}", quoted(own.trim()));
            if name.is_some() && output.contains(&without_spaces) {
                trimmed.push(format!("{kicad} is {own:?}"));
                trimmed_paths.push(format!("{field}/name"));
            } else if layer.kind == LayerKind::Copper {
                renamed_copper.push(format!("{kicad} is {own:?}"));
                copper_paths.push(format!("{field}/name"));
            } else {
                renamed.push(format!("{kicad} is {own:?}"));
                renamed_paths.push(format!("{field}/name"));
            }
        }
        let source = layer.source_id.as_deref();
        if source.is_some_and(|own| !shown(own) && Some(own) != layer.name.as_deref()) {
            lost(
                notes,
                format!("{field}/source_id"),
                "The new file does not keep the ID the original gave a layer. The copper is not \
                 affected",
            );
        }
        // Every copper layer of our table is a signal layer, drawn as it is.
        let value = serde_json::to_value(layer).map_err(|_| refuse("Cannot inspect board"))?;
        for (key, usual) in [("copper_type", "signal"), ("polarity", "positive")] {
            let stated = value.get(key).and_then(Value::as_str);
            if stated.is_some_and(|stated| stated != usual) {
                lost(
                    notes,
                    format!("{field}/{key}"),
                    format!("Every layer gets the {key} {usual} in the new file"),
                );
            }
        }
        if let Some(other) = &layer.paired_layer {
            let pair = names.get(other.as_str());
            if !name.zip(pair).is_some_and(|(a, b)| opposite(a, b)) {
                lost(
                    notes,
                    format!("{field}/paired_layer"),
                    "KiCad pairs only the two sides of one kind of layer, so this pair is not \
                     written",
                );
            }
        }
        // The name a layer shows is in the layer table, after its kind.
        let mut value = value;
        let after = if layer.kind == LayerKind::Copper {
            "signal"
        } else {
            "user"
        };
        let own_name = layer
            .attributes
            .get("shown_name")
            .is_some_and(|own| output.contains(&format!("\"{kicad}\" {after} {})", quoted(own))));
        if own_name {
            if let Some(stated) = value.get_mut("attributes").and_then(Value::as_object_mut) {
                stated.remove("shown_name");
            }
        }
        let written_material = layer.kind == LayerKind::Silkscreen
            && layer
                .attributes
                .get("material")
                .is_some_and(|m| output.contains(&format!("(material {})", quoted(m))));
        if written_material {
            if let Some(stated) = value.get_mut("attributes").and_then(Value::as_object_mut) {
                stated.remove("material");
            }
        }
        rest(
            Ok(value),
            &[
                "name",
                "source_id",
                "kind",
                "side",
                "copper_type",
                "polarity",
                "paired_layer",
                // How the reader learned the kind says nothing of the board.
                "mapping_origin",
            ],
            &field,
            "layer",
            notes,
        )?;
        growth.report(notes)?;
    }
    lost_together(
        notes,
        copper_paths,
        format!(
            "KiCad's own names stand for these copper layers, so their names are not written: {}",
            renamed_copper.join("; ")
        ),
    );
    lost_together(
        notes,
        renamed_paths,
        format!(
            "KiCad's own names stand for these layers, so their names are not written: {}",
            renamed.join("; ")
        ),
    );
    lost_together(
        notes,
        trimmed_paths,
        format!(
            "These layer names are written without the spaces around them: {}",
            trimmed.join("; ")
        ),
    );
    lost_together(
        notes,
        absent_paths,
        format!(
            "KiCad's layer table does not get these layers: {}",
            absent.join("; ")
        ),
    );
    growth.report(notes)
}

/// The escaped names of the nets that written objects carry. A quotation mark inside a written
/// string is escaped, so the pattern matches tokens only.
fn written_nets(output: &str) -> BTreeSet<&str> {
    output
        .split("(net \"")
        .skip(1)
        .filter_map(|after| {
            let mut escape = false;
            let end = after.bytes().position(|byte| {
                let ends = byte == b'"' && !escape;
                escape = byte == b'\\' && !escape;
                ends
            })?;
            after.get(..end)
        })
        .collect()
}

/// KiCad 10 has no list of nets: it takes each name from the objects that carry it.
fn nets(
    board: &Board,
    output: &str,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    let written = written_nets(output);
    let used = used_nets(board);
    let mut names: BTreeMap<&str, usize> = BTreeMap::new();
    for net in board.nets.values() {
        let count = names.entry(net.net_name.as_str()).or_default();
        *count = count.saturating_add(1);
    }
    for (id, net) in &board.nets {
        let field = object_path(path, "nets", id);
        let token = quoted(&net.net_name);
        let token = token.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
        // A net with copper has a name of its own by now. One without copper can share the name
        // of another net, or have the empty name of the copper that is on no net.
        let shared = names
            .get(net.net_name.as_str())
            .is_some_and(|count| *count > 1);
        let gone = !token.is_some_and(|token| written.contains(token))
            || (!used.contains(id.as_str()) && (net.net_name.is_empty() || shared));
        let message = gone.then_some(
            "Nothing in the new file is on this net, and KiCad 10 keeps a net only on its \
             copper, so its name is gone",
        );
        if let Some(message) = message {
            lost(notes, format!("{field}/net_name"), message);
        }
        rest(
            serde_json::to_value(net),
            // The pads of the parts say which pins are on the net.
            &["net_name", "pins"],
            &field,
            "net",
            notes,
        )?;
        growth.report(notes)?;
    }
    Ok(())
}

/// Whether a part is written at all. One that is not has a note of its own.
fn placed(side: Side) -> bool {
    matches!(side, Side::Top | Side::Bottom)
}

/// What a footprint and its pads say. Each definition is noted once, however often it is placed.
fn footprints(
    board: &Board,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    let used: BTreeSet<&Id> = board
        .components
        .values()
        .filter(|c| placed(c.placement.side))
        .map(|c| &c.footprint)
        .collect();
    for (id, footprint) in &board.footprints {
        let field = object_path(path, "footprints", id);
        if !used.contains(id) {
            lost(
                notes,
                field,
                "No part in the new file uses this footprint, so it is left out",
            );
            growth.report(notes)?;
            continue;
        }
        let mut said = super::scan::footprint_value(footprint);
        // The library is written in front of the footprint's name.
        let attributes = said
            .as_mut()
            .ok()
            .and_then(|value| value.get_mut("attributes"));
        if let Some(attributes) = attributes.and_then(Value::as_object_mut) {
            attributes.remove(LIBRARY_ATTRIBUTE);
        }
        rest(
            said,
            &["name", "pads", "graphics", "texts", "net_tie_pad_groups"],
            &field,
            "footprint",
            notes,
        )?;
        for (pad_id, pad) in &footprint.pads {
            let field = object_path(&field, "pads", pad_id);
            let mut said = pad.clone();
            // `zone_connect` 3 is written from this attribute.
            if said
                .attributes
                .get("kicad.zone_connect")
                .is_some_and(|v| v == "3")
            {
                said.attributes.remove("kicad.zone_connect");
            }
            // The pad is written with this name of its layers, or with a note about its copper.
            if super::pad_shapes::names_outer_copper(pad) {
                said.attributes.remove("kicad.pad_layers");
            }
            rest(
                pad_value(said),
                &[
                    "number", "position", "rotation", "padstack", "drills", "locked",
                ],
                &field,
                "pad",
                notes,
            )?;
            paste_order(board, &pad.padstack, &format!("{field}/padstack"), notes);
            // What a pad's clearance and connection cannot say is noted where the pad is written.
            rest(
                padstack_value(&pad.padstack),
                &["layers", "margins", "tenting", "clearance", "thermal"],
                &format!("{field}/padstack"),
                "pad",
                notes,
            )?;
            for (i, drill) in pad.drills.iter().enumerate() {
                rest(
                    serde_json::to_value(drill),
                    &["id", "profile", "offset", "plating", "span", "backdrill"],
                    &format!("{field}/drills/{i}"),
                    "hole",
                    notes,
                )?;
            }
            growth.report(notes)?;
        }
        growth.report(notes)?;
    }
    Ok(())
}

// These views leave out the written padstack and drill geometry. The footprint view in `scan`
// also leaves out its pads, graphics, and texts.

fn pad_value(mut said: Pad) -> serde_json::Result<Value> {
    said.padstack = Default::default();
    said.drills.clear();
    serde_json::to_value(said)
}

fn padstack_value(padstack: &Padstack) -> serde_json::Result<Value> {
    let mut said = padstack.clone();
    said.layers.clear();
    serde_json::to_value(said)
}

/// Notes a stated order of a paste margin and its ratio. Only where both change the opening does
/// the order matter, and a KiCad pad has no place for it.
fn paste_order(board: &Board, stack: &Padstack, path: &str, notes: &mut Vec<Note>) {
    for (id, margin) in &stack.margins {
        let paste = board
            .layers
            .get(id)
            .is_some_and(|layer| layer.kind == LayerKind::Paste);
        let both = [margin.absolute, margin.ratio]
            .iter()
            .all(|value| value.is_some_and(|v| v != 0.0));
        let stated = matches!(
            margin.order,
            Some(MarginOrder::AbsoluteThenRatio | MarginOrder::RatioThenAbsolute)
        );
        if paste && both && stated {
            lost(
                notes,
                format!("{path}/margins/{id}/order"),
                "The new file does not say whether this paste margin or its ratio applies \
                 first; KiCad uses its own order. Check the paste opening",
            );
        }
    }
}

fn components(
    board: &Board,
    growth: &mut Growth,
    notes: &mut Vec<Note>,
    path: &str,
) -> Result<(), Refusal> {
    for (id, component) in &board.components {
        if !placed(component.placement.side) {
            continue;
        }
        let field = object_path(path, "components", id);
        let footprint = board.footprints.get(&component.footprint);
        let mut value = serde_json::to_value(component);
        if component.holds_only_pads_of_no_part(footprint)
            || component.holds_only_bodies_of_no_part(footprint)
        {
            // The footprint says it in its own marks.
            if let Some(fields) = value.as_mut().ok().and_then(Value::as_object_mut) {
                fields.remove("attributes");
            }
        }
        rest(
            value,
            &[
                "footprint",
                "designator",
                "value",
                "properties",
                "placement",
                "fitted",
                "exclude_from_bom",
                "exclude_from_position_files",
                "board_only",
                "allow_missing_courtyard",
                "allow_solder_mask_bridges",
                "locked",
                "pad_nets",
                // A part without a model shows none, and the models have their own notes.
                "body_mode",
                "models",
            ],
            &field,
            "part",
            notes,
        )?;
        if component.placement.z != 0.0 {
            lost(
                notes,
                format!("{field}/placement/z"),
                "The new file does not keep how high this part sits above the board",
            );
        }
        if component.placement.mirror == Some(true) {
            lost(
                notes,
                format!("{field}/placement/mirror"),
                "This part is mirrored. Its shapes are mirrored in the new file, but KiCad does \
                 not mark the part as mirrored",
            );
        }
        growth.report(notes)?;
    }
    Ok(())
}

/// What a written via says beyond its place, rings, hole, mask, protection, and net.
pub(super) fn via(
    via: &dutchman_board_model::Via,
    field: &str,
    notes: &mut Vec<Note>,
) -> Result<(), Refusal> {
    rest(
        serde_json::to_value(via),
        &[
            "net",
            "position",
            "via_type",
            "span",
            "padstack",
            "drills",
            "locked",
            "fill",
            "protection",
        ],
        field,
        "via",
        notes,
    )?;
    if via_protection::plugged_somewhere(via) {
        lost(
            notes,
            format!("{field}/fill"),
            "This via is plugged, but the original does not say from which side, and KiCad asks \
             for the side. The new file does not say that it is plugged. Set it there",
        );
    }
    rest(
        serde_json::to_value(&via.padstack),
        &["layers", "margins", "tenting"],
        &format!("{field}/padstack"),
        "via",
        notes,
    )?;
    for (i, drill) in via.drills.iter().enumerate() {
        rest(
            serde_json::to_value(drill),
            &["id", "profile", "offset", "plating", "span"],
            &format!("{field}/drills/{i}"),
            "hole",
            notes,
        )?;
    }
    Ok(())
}

/// The material values of one sheet or sublayer of the stack, as the tokens that follow its
/// thickness. Each value of its stratum that is not written gets a note. `further` marks a
/// sublayer after the first one. KiCad 10.0.9 drops the constants of such a sublayer when it names
/// no material (`tests/data/k10-sublayer-defaults.kicad_pcb`).
pub(super) fn sheet(
    name: &str,
    further: bool,
    kind: Option<&str>,
    i: usize,
    stratum: &Stratum,
    path: &str,
    notes: &mut Vec<Note>,
) -> Result<String, Refusal> {
    let dielectric = name.starts_with("dielectric ");
    let masked = name.ends_with(".Mask");
    // Dielectrics and masks hold a material and its two constants; copper sheets hold none.
    let holds = dielectric || masked;
    let own = stratum.material.as_deref().filter(|m| !m.is_empty());
    let material = own.filter(|_| holds);
    let unnamed = further && material.is_none();
    let constant = stratum.dielectric_constant.filter(|_| holds && !unnamed);
    let tangent = stratum.loss_tangent.filter(|_| holds && !unnamed);
    let mut tokens = String::new();
    if let Some(material) = material {
        tokens.push_str(&format!(" (material {})", quoted(material)));
    }
    if let Some(constant) = constant {
        tokens.push_str(&format!(" (epsilon_r {constant})"));
    }
    if let Some(tangent) = tangent {
        tokens.push_str(&format!(" (loss_tangent {tangent})"));
    }
    let field = format!("{path}/strata/{i}");
    // Copper as the material of a copper sheet says no more than the sheet does.
    let copper = name.ends_with(".Cu") && own.is_some_and(|m| m.eq_ignore_ascii_case("copper"));
    let typed = stratum.dielectric_type.as_deref();
    if typed.is_some_and(|t| !t.is_empty() && Some(t) != kind) {
        lost(
            notes,
            format!("{field}/dielectric_type"),
            "KiCad gives all parts of one insulating sheet one kind (core or prepreg), so this \
             kind is left out. Tell the board maker if it matters",
        );
    }
    for (key, left) in [
        ("material", own.is_some() && material.is_none() && !copper),
        (
            "dielectric_constant",
            stratum.dielectric_constant.is_some() && constant.is_none(),
        ),
        (
            "loss_tangent",
            stratum.loss_tangent.is_some() && tangent.is_none(),
        ),
    ] {
        if left {
            let why = if unnamed {
                ": KiCad keeps it on a further sublayer only with a material"
            } else {
                ""
            };
            lost(
                notes,
                format!("{field}/{key}"),
                format!("The {key} of this sheet of the stack is not written{why}"),
            );
        }
    }
    if stratum
        .name
        .as_deref()
        .is_some_and(|n| !n.is_empty() && n != name)
    {
        lost(
            notes,
            format!("{field}/name"),
            "KiCad names the sheets of the layer stack itself, so this sheet's own name is gone",
        );
    }
    // The color of a dielectric and the lock are written with the thickness.
    let mut said = stratum.clone();
    if dielectric && said.attributes.get("color").is_some_and(|c| !c.is_empty()) {
        said.attributes.remove("color");
    }
    rest(
        serde_json::to_value(said),
        &[
            "id",
            "name",
            "layer",
            "z_top",
            "z_bottom",
            "thickness",
            "material",
            "dielectric_type",
            "dielectric_constant",
            "loss_tangent",
            "finish",
            "locked",
        ],
        &field,
        "sheet of the stack",
        notes,
    )?;
    Ok(tokens)
}

/// The copper finish of the board, when both outer copper layers state the same one. Every other
/// stated finish gets a note, and so does a height that the thicknesses do not give.
pub(super) fn finish_and_heights(
    board: &Board,
    copper: &[(String, String)],
    path: &str,
    notes: &mut Vec<Note>,
) -> Option<String> {
    let strata = &board.stackup.as_ref()?.strata;
    let of = |end: Option<&(String, String)>| {
        let id = &end?.0;
        let stratum = strata.iter().find(|s| s.layer.as_ref() == Some(id))?;
        stratum.finish.as_deref().filter(|f| !f.is_empty())
    };
    let finish = of(copper.first()).filter(|f| of(copper.last()) == Some(*f));
    let outer = |s: &Stratum| {
        let ends = [copper.first(), copper.last()];
        ends.iter()
            .flatten()
            .any(|(id, _)| s.layer.as_ref() == Some(id))
    };
    // The datum is the top of the stack, the top of what lies under its mask, or the face of the
    // laminate under the top copper, where our KiCad reader puts it.
    let mask: f64 = strata
        .iter()
        .take_while(|s| {
            let layer = s.layer.as_ref().and_then(|id| board.layers.get(id));
            layer.is_some_and(|l| l.kind == LayerKind::SolderMask)
        })
        .filter_map(|s| s.thickness)
        .sum();
    let top_copper = strata
        .iter()
        .find(|s| {
            copper
                .first()
                .is_some_and(|(id, _)| s.layer.as_ref() == Some(id))
        })
        .and_then(|s| s.thickness)
        .unwrap_or(0.0);
    let first = strata.first().and_then(|s| s.z_top);
    let mut height = [mask, mask + top_copper]
        .into_iter()
        .find(|datum| first.is_some_and(|z| (z - datum).abs() <= SAME_HEIGHT))
        .unwrap_or(0.0);
    for (i, stratum) in strata.iter().enumerate() {
        let field = format!("{path}/strata/{i}");
        if stratum.finish.as_ref().is_some_and(|f| !f.is_empty())
            && !(finish.is_some() && outer(stratum) && stratum.finish.as_deref() == finish)
        {
            lost(
                notes,
                format!("{field}/finish"),
                "KiCad has one copper finish for both outer layers, so this one is not written",
            );
        }
        let below = height - stratum.thickness.unwrap_or(0.0);
        for (key, stated, derived) in [
            ("z_top", stratum.z_top, height),
            ("z_bottom", stratum.z_bottom, below),
        ] {
            if stated.is_some_and(|z| (z - derived).abs() > SAME_HEIGHT) {
                lost(
                    notes,
                    format!("{field}/{key}"),
                    "KiCad stacks the sheets by their thickness, so this height is not kept",
                );
            }
        }
        height = below;
    }
    finish.map(quoted)
}

/// Adds the copper finish after the last sheet of the written stack.
pub(super) fn write_finish(output: &mut String, finish: &str) {
    let Some(start) = output.find("(setup (stackup\n") else {
        return;
    };
    let end = output.get(start..).and_then(|stack| stack.find("\n))\n"));
    if let Some(end) = end {
        let at = start.saturating_add(end);
        output.insert_str(at, &format!("\n(copper_finish {finish})"));
    }
}

/// Adds what the stack asks of the board maker after its copper finish.
pub(super) fn write_marks(board: &Board, output: &mut String, notes: &mut Vec<Note>, path: &str) {
    let Some(stack) = &board.stackup else {
        return;
    };
    let mut marks = String::new();
    if let Some(asked) = stack.impedance_controlled {
        let word = if asked { "yes" } else { "no" };
        marks.push_str(&format!("\n(dielectric_constraints {word})"));
    }
    let bevelled = stack.bevelled_edge_connector == Some(true);
    if stack.edge_connector == Some(true) {
        let word = if bevelled { "bevelled" } else { "yes" };
        marks.push_str(&format!("\n(edge_connector {word})"));
    }
    if stack.castellated_pads == Some(true) {
        marks.push_str("\n(castellated_pads yes)");
    }
    if stack.edge_plating == Some(true) {
        marks.push_str("\n(edge_plating yes)");
    }
    let Some(start) = output.find(annotations::STACK_START) else {
        // Without a stack, the note on its sheets names these.
        return;
    };
    if bevelled && stack.edge_connector != Some(true) {
        lost(
            notes,
            format!("{path}/stackup/bevelled_edge_connector"),
            "KiCad bevels only an edge connector, and this board states none",
        );
    }
    let end = output
        .get(start..)
        .and_then(|sheets| sheets.find(annotations::STACK_END));
    if let Some(end) = end {
        output.insert_str(start.saturating_add(end), &marks);
    }
}

/// What the stack says that only a written stack holds, each in words.
fn said(stack: &Stackup) -> Vec<&'static str> {
    let any = |says: fn(&Stratum) -> bool| stack.strata.iter().any(says);
    let asked = |mark: Option<bool>| mark == Some(true);
    [
        (any(|s| s.thickness.is_some()), "thicknesses"),
        (any(|s| s.material.is_some()), "materials"),
        (
            any(|s| s.dielectric_type.is_some()),
            "core or prepreg kinds",
        ),
        (
            any(|s| s.dielectric_constant.is_some()),
            "dielectric constants",
        ),
        (any(|s| s.loss_tangent.is_some()), "loss tangents"),
        (any(|s| s.attributes.contains_key("color")), "colors"),
        (
            any(|s| s.name.as_ref().is_some_and(|n| !n.is_empty())),
            "names",
        ),
        (
            any(|s| s.attributes.keys().any(|k| k != "color") || s.source_ref.is_some()),
            "other settings",
        ),
        (any(|s| s.locked == Some(true)), "thickness locks"),
        (any(|s| s.copper_weight_oz.is_some()), "copper weights"),
        (any(|s| s.finish.is_some()), "copper finish"),
        (asked(stack.impedance_controlled), "impedance control"),
        (asked(stack.edge_connector), "edge connector"),
        (asked(stack.castellated_pads), "castellated pads"),
        (asked(stack.edge_plating), "edge plating"),
    ]
    .into_iter()
    .filter_map(|(said, word)| said.then_some(word))
    .collect()
}

/// Notes that the sheets of the stack, with all they say, are not written.
pub(super) fn no_stack(
    board: &Board,
    copper: &[(String, String)],
    path: &str,
    notes: &mut Vec<Note>,
) {
    let Some(stack) = &board.stackup else {
        return;
    };
    let said = said(stack);
    // Copper layers in order, with nothing said of them, are all in the layer table.
    if said.is_empty() && (stack.strata.is_empty() || !copper.is_empty()) {
        return;
    }
    let what = match said.split_last() {
        None => String::new(),
        Some((last, [])) => format!(", with their {last},"),
        Some((last, [first])) => format!(", with their {first} and {last},"),
        Some((last, rest)) => format!(", with their {}, and {last},", rest.join(", ")),
    };
    let why = if copper.is_empty() {
        "we cannot build a KiCad layer list for this number or order of copper layers"
    } else if stack.strata.iter().any(|s| s.thickness.is_none()) {
        "a sheet has no known thickness"
    } else {
        "we cannot place one of its sheets"
    };
    lost(
        notes,
        format!("{path}/stackup"),
        format!("The sheets of the stack{what} are not written: {why}"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_model::Footprint;
    use serde_json::json;

    #[test]
    fn the_shapes_of_a_footprint_are_not_turned_into_values() -> serde_json::Result<()> {
        let points: Vec<Value> = (0..1000).map(|i| json!({"x": i, "y": i * i})).collect();
        let pad = json!({
            "position": {"x": 0, "y": 0},
            "padstack": {"layers": {"top": {"state": "shape",
                "shape": {"type": "polygon", "points": points}}}}});
        let footprint: Footprint = serde_json::from_value(json!({"pads": {"p": pad.clone()}}))?;
        let pad: Pad = serde_json::from_value(pad)?;
        for value in [
            crate::scan::footprint_value(&footprint)?,
            padstack_value(&pad.padstack)?,
            pad_value(pad)?,
        ] {
            let text = value.to_string();
            assert!(text.len() < 300, "{text}");
        }
        Ok(())
    }
}
