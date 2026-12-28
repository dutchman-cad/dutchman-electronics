//! What the document says about the project and the board beside their geometry: what a field of
//! the vendored `pcb_board.ts` holds, and one note at each exact field for the rest.
use super::areas::Copper;
use super::growth::Growth;
use super::{side, SAME_POINT};
use dutchman_board_core::{Note, Refusal, Stage};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A note at these fields, which are not in the file.
fn lost(
    notes: &mut Vec<Note>,
    growth: &mut Growth,
    paths: impl IntoIterator<Item = String>,
    message: String,
) -> Result<(), Refusal> {
    let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
    note.field_paths.extend(paths);
    notes.push(note);
    growth.report(notes)
}

/// `a`, `a and b`, or `a, b, and c`.
pub(super) fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// A map key as one step of a JSON pointer.
pub(super) fn step(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn named(name: &Option<String>) -> Option<&str> {
    name.as_deref().filter(|n| !n.is_empty())
}

/// The extension that names the document's pictures.
const PICTURES: &str = "board_neutral.pictures";

/// The resources that are picture files. Circuit JSON has no place for a picture, and the
/// reader's note says that the pictures are left out.
pub(super) fn picture_files(doc: &Document) -> BTreeSet<&str> {
    let records = doc.extensions.get(PICTURES);
    let records = records.and_then(|e| e.value.get("pictures")?.as_array());
    records
        .into_iter()
        .flatten()
        .filter_map(|record| record.get("resource")?.as_str())
        .collect()
}

/// Notes the project's name and attributes, and each extension. The IDs of a document are its own
/// handles, so the project's ID is not a loss.
pub(super) fn document(
    doc: &Document,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    if let Some(name) = named(&doc.project.name) {
        let message = format!("Circuit JSON has no place for the project's name, {name:?}");
        lost(notes, growth, ["/project/name".into()], message)?;
    }
    for key in doc.project.attributes.keys() {
        let path = format!("/project/attributes/{}", step(key));
        let message = format!("Circuit JSON has no place for the project attribute {key:?}");
        lost(notes, growth, [path], message)?;
    }
    // The lines and texts of the dimensions and of the tables are in the file, and the reader's
    // notes say the rest, also of the other four.
    let known = [
        "board_neutral.dimensions",
        "board_neutral.title_block",
        "board_neutral.variants",
        PICTURES,
        "board_neutral.tables",
        "board_neutral.barcodes",
    ];
    let keys = doc.extensions.keys();
    for key in keys.filter(|k| !known.contains(&k.as_str())) {
        let path = format!("/extensions/{}", step(key));
        let message = format!(
            "The extension {key:?} is not in the file: we do not know what it holds, and we have \
             no element for it"
        );
        lost(notes, growth, [path], message)?;
    }
    Ok(())
}

/// The most component classes one note names; it counts the rest.
const NAMED_CLASSES: usize = 8;

/// One note for the component classes, which the file has no place for. They get no second note as
/// groups.
pub(super) fn component_classes(
    board: &Board,
    path: &str,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    let classes: Vec<(&str, &str)> = (board.groups.iter())
        .filter_map(|(id, group)| Some((id.as_str(), group.component_class()?)))
        .collect();
    if classes.is_empty() {
        return Ok(());
    }
    let mut names: Vec<String> = (classes.iter().take(NAMED_CLASSES))
        .map(|(_, name)| format!("{name:?}"))
        .collect();
    let more = classes.len().saturating_sub(names.len());
    if more > 0 {
        names.push(format!("{more} more"));
    }
    let message = format!(
        "Circuit JSON has no component classes, so these are not in the file: {}",
        listed(&names)
    );
    let paths = classes
        .iter()
        .map(|(id, _)| format!("{path}/groups/{}", step(id)));
    lost(notes, growth, paths, message)?;
    // One note for all classes counts each of them.
    if let Some(note) = notes.last_mut() {
        note.count = classes.len() as u64;
    }
    Ok(())
}

/// A color as the file writes it: `#rrggbb` or `#rrggbbaa`, or else the source's own word for it.
fn color_text(color: &Color) -> Option<String> {
    let Some(rgba) = color.rgba else {
        let word = color.source.as_deref().filter(|s| !s.trim().is_empty());
        return word.map(str::to_string);
    };
    let [r, g, b, a] = rgba.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    Some(if a == u8::MAX {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    })
}

/// The one color the file holds for both sides: the top's, or else the bottom's.
fn one_color(colors: &BTreeMap<Side, Color>) -> Option<String> {
    [Side::Top, Side::Bottom]
        .iter()
        .filter_map(|side| colors.get(side))
        .find_map(color_text)
}

/// A material as `pcb_board.ts` names it, when it is one of the three it has.
fn board_material(material: &str) -> Option<&'static str> {
    let plain: String = material
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .collect();
    ["fr4", "fr1", "flex"]
        .into_iter()
        .find(|known| plain.eq_ignore_ascii_case(known))
}

fn kind_of(board: &Board, sheet: &Stratum) -> Option<LayerKind> {
    let id = sheet.layer.as_ref()?;
    board.layers.get(id).map(|l| l.kind)
}

/// Whether a sheet is part of the substrate: one without a layer, or with a dielectric one.
fn substrate(board: &Board, sheet: &Stratum) -> bool {
    matches!(kind_of(board, sheet), None | Some(LayerKind::Dielectric))
}

/// The one material of the substrate, when every sheet of it that states one states the same.
fn material(board: &Board) -> Option<&'static str> {
    let sheets = board.stackup.iter().flat_map(|s| &s.strata);
    let mut stated = sheets
        .filter(|s| substrate(board, s))
        .filter_map(|s| s.material.as_deref())
        .map(board_material);
    let first = stated.next()??;
    stated.all(|m| m == Some(first)).then_some(first)
}

/// The rule whose preferred track width the file holds: the only one for every object that
/// states such a width. With two, nothing says which one the field would mean.
fn track_width(board: &Board) -> Option<(&str, f64)> {
    let mut found = board.rules.iter().filter_map(|(id, rule)| {
        let Constraint::TrackWidth {
            preferred: Some(width),
            ..
        } = rule.constraint
        else {
            return None;
        };
        (rule.scope.contains(&Selector::All) && width > 0.0).then_some((id.as_str(), width))
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// Whether a via is plugged, on both sides where it speaks of sides.
fn plugged(via: &Via) -> bool {
    let sides = via.protection.plugged;
    let denied = sides.top == Some(false) || sides.bottom == Some(false);
    sides.both(true) || (via.fill == Some(ViaFill::Plugged) && !denied)
}

/// What the fields of `pcb_board` hold of the board beside its outline.
pub(super) struct Fields<'a> {
    solder_mask: Option<String>,
    silkscreen: Option<String>,
    material: Option<&'static str>,
    track_width: Option<(&'a str, f64)>,
    /// Every via of the board is plugged, and it has one.
    pub(super) plugged: bool,
}

impl<'a> Fields<'a> {
    pub(super) fn of(board: &'a Board) -> Self {
        Fields {
            solder_mask: one_color(&board.appearance.solder_mask),
            silkscreen: one_color(&board.appearance.silkscreen),
            material: material(board),
            track_width: track_width(board),
            plugged: !board.vias.is_empty() && board.vias.values().all(plugged),
        }
    }

    /// Adds the fields to a `pcb_board`.
    pub(super) fn mark(&self, element: &mut Value) {
        let Some(fields) = element.as_object_mut() else {
            return;
        };
        if let Some(color) = &self.solder_mask {
            fields.insert("solder_mask_color".into(), json!(color));
        }
        if let Some(color) = &self.silkscreen {
            fields.insert("silkscreen_color".into(), json!(color));
        }
        if let Some(material) = self.material {
            fields.insert("material".into(), json!(material));
        }
        if let Some((_, width)) = self.track_width {
            fields.insert("default_nominal_trace_width".into(), json!(width));
        }
        if self.plugged {
            fields.insert("default_via_plugged".into(), json!(true));
        }
    }

    /// Notes what the file does not hold of the board's name, frame, look, rules, layers, stack,
    /// and footprints. `written` says whether there is a `pcb_board`.
    pub(super) fn notes(
        &self,
        copper: &Copper,
        path: &str,
        written: bool,
        notes: &mut Vec<Note>,
        growth: &mut Growth,
    ) -> Result<(), Refusal> {
        let board = copper.board;
        if let Some(name) = named(&board.name) {
            let message = format!("Circuit JSON has no place for the board's name, {name:?}");
            lost(notes, growth, [format!("{path}/name")], message)?;
        }
        frame(&board.frame, path, notes, growth)?;
        self.appearance(&board.appearance, path, written, notes, growth)?;
        self.rules(board, path, written, notes, growth)?;
        layers(copper, path, notes, growth)?;
        self.stack(board, path, written, notes, growth)?;
        footprints(board, path, notes, growth)
    }

    fn appearance(
        &self,
        look: &Appearance,
        path: &str,
        written: bool,
        notes: &mut Vec<Note>,
        growth: &mut Growth,
    ) -> Result<(), Refusal> {
        let path = format!("{path}/appearance");
        for (field, what, colors, chosen) in [
            (
                "solder_mask",
                "solder mask",
                &look.solder_mask,
                &self.solder_mask,
            ),
            (
                "silkscreen",
                "silkscreen",
                &look.silkscreen,
                &self.silkscreen,
            ),
        ] {
            for (side, color) in colors {
                let Some(text) = color_text(color) else {
                    continue;
                };
                let (name, faced) = match side {
                    Side::Top => ("top", true),
                    Side::Bottom => ("bottom", true),
                    Side::Internal => ("internal", false),
                    Side::None => ("none", false),
                };
                let path = format!("{path}/{field}/{name}");
                if !written || !faced || chosen.as_ref() != Some(&text) {
                    let why = if written && faced {
                        ": Circuit JSON has one color for both sides, and it is the top's"
                    } else {
                        ""
                    };
                    let message =
                        format!("The {what} color of side {name} is not in the file{why}");
                    lost(notes, growth, [path], message)?;
                    continue;
                }
                let Some(rgba) = color.rgba else {
                    continue;
                };
                let name = color.source.as_deref().map(str::trim);
                if let Some(word) = name.filter(|s| !s.is_empty() && !s.starts_with('#')) {
                    let message = format!(
                        "The file holds the {what} color by its red, green, and blue, not by its \
                         name {word:?}"
                    );
                    lost(notes, growth, [format!("{path}/source")], message)?;
                }
                if rgba
                    .iter()
                    .any(|v| (v * 255.0 - (v * 255.0).round()).abs() > SAME_POINT)
                {
                    let message =
                        format!("The {what} color is rounded to the nearest of 256 steps");
                    let mut note = Note::new("numeric.quantized", Stage::Encode, message)
                        .with_path(format!("{path}/rgba"));
                    note.error_bound = Some(0.5 / 255.0);
                    notes.push(note);
                    growth.report(notes)?;
                }
            }
        }
        for (field, what, color) in [
            ("surface_finish", "surface finish", &look.surface_finish),
            ("board_edge", "color of the board's edge", &look.board_edge),
        ] {
            if color.as_ref().is_some_and(|c| *c != Color::default()) {
                let message = format!("Circuit JSON has no place for the {what}");
                lost(notes, growth, [format!("{path}/{field}")], message)?;
            }
        }
        Ok(())
    }

    fn rules(
        &self,
        board: &Board,
        path: &str,
        written: bool,
        notes: &mut Vec<Note>,
        growth: &mut Growth,
    ) -> Result<(), Refusal> {
        for (id, rule) in &board.rules {
            let path = format!("{path}/rules/{id}");
            let held = written && self.track_width.is_some_and(|(held, _)| held == id);
            if !held {
                let what = match rule.constraint {
                    Constraint::Clearance { .. } => "the smallest clearance",
                    Constraint::EdgeClearance { .. } => "the distance from copper to the edge",
                    Constraint::TrackWidth { .. } => "track widths",
                    Constraint::HoleSize { .. } => "hole sizes",
                    Constraint::Via { .. } => "via sizes",
                    Constraint::DifferentialPair { .. } => "a differential pair",
                    Constraint::Length { .. } => "track lengths",
                    Constraint::Opaque { .. } => match rule.constraint.as_board_minimum() {
                        Some((BoardMinimum::HoleToHole, _)) => "the distance between holes",
                        Some((BoardMinimum::AnnularRing, _)) => "the copper ring around holes",
                        None => "what only its source program reads",
                    },
                };
                let message = format!(
                    "The design rule for {what} is not in the file, so a program that opens it \
                     does not check this rule"
                );
                lost(notes, growth, [path], message)?;
                continue;
            }
            let (min, max) = match rule.constraint {
                Constraint::TrackWidth { min, max, .. } => (min, max),
                _ => (None, None),
            };
            let fields = [
                (min.is_some(), "constraint/min", "smallest width"),
                (max.is_some(), "constraint/max", "largest width"),
                (named(&rule.name).is_some(), "name", "name"),
                (rule.priority.is_some(), "priority", "priority"),
                (!rule.attributes.is_empty(), "attributes", "attributes"),
                (rule.source_ref.is_some(), "source_ref", "source reference"),
                (rule.locked.is_some(), "locked", "lock"),
            ];
            let stated: Vec<_> = fields.iter().filter(|f| f.0).collect();
            if stated.is_empty() {
                continue;
            }
            let words: Vec<String> = stated.iter().map(|f| f.2.to_string()).collect();
            let message = format!(
                "Of this track width rule, the file holds only the preferred width, as the \
                 board's default; not in it: {}",
                listed(&words)
            );
            let paths = stated.iter().map(|f| format!("{path}/{}", f.1));
            lost(notes, growth, paths, message)?;
        }
        Ok(())
    }

    /// One note for each sheet of the stack that says something the file does not hold.
    fn stack(
        &self,
        board: &Board,
        path: &str,
        written: bool,
        notes: &mut Vec<Note>,
        growth: &mut Growth,
    ) -> Result<(), Refusal> {
        let Some(stackup) = &board.stackup else {
            return Ok(());
        };
        let path = format!("{path}/stackup");
        if !written && stackup.nominal_thickness.is_some() {
            let paths = [format!("{path}/nominal_thickness")];
            let message = "The board's thickness is not in the file, which has no board".into();
            lost(notes, growth, paths, message)?;
        }
        for (i, sheet) in stackup.strata.iter().enumerate() {
            let held = self.material.filter(|_| written && substrate(board, sheet));
            // A copper sheet of copper says nothing that its layer does not.
            let copper = kind_of(board, sheet) == Some(LayerKind::Copper);
            let material = sheet.material.as_deref().filter(|m| {
                let implied = copper && m.eq_ignore_ascii_case("copper");
                !implied && (held.is_none() || board_material(m) != held)
            });
            let mut fields = Vec::new();
            let mut words = Vec::new();
            for (stated, field, word) in [
                (named(&sheet.name).is_some(), "name", "name"),
                (material.is_some(), "material", "material"),
                (
                    sheet.dielectric_type.is_some(),
                    "dielectric_type",
                    "core or prepreg",
                ),
                (
                    sheet.dielectric_constant.is_some(),
                    "dielectric_constant",
                    "dielectric constant",
                ),
                (sheet.loss_tangent.is_some(), "loss_tangent", "loss tangent"),
                (sheet.thickness.is_some(), "thickness", "thickness"),
                (sheet.z_top.is_some(), "z_top", "upper face"),
                (sheet.z_bottom.is_some(), "z_bottom", "lower face"),
                (
                    sheet.copper_weight_oz.is_some(),
                    "copper_weight_oz",
                    "copper weight",
                ),
                (sheet.finish.is_some(), "finish", "finish"),
                (!sheet.attributes.is_empty(), "attributes", "attributes"),
                (sheet.source_ref.is_some(), "source_ref", "source reference"),
                (sheet.locked.is_some(), "locked", "lock"),
            ] {
                if stated {
                    fields.push(format!("{path}/strata/{i}/{field}"));
                    words.push(word.to_string());
                }
            }
            if fields.is_empty() {
                continue;
            }
            let called = match named(&sheet.name) {
                Some(name) => format!("sheet {name:?}"),
                None => format!("sheet {}", i.saturating_add(1)),
            };
            let mut message = format!(
                "Circuit JSON lists no sheets of the stack, so the file does not hold this of \
                 {called}: {}",
                listed(&words)
            );
            if let Some(material) = material.filter(|_| written && !copper) {
                message.push_str(&format!(
                    ". Its material is {material:?}, and a program that opens the file takes \
                     the board as FR-4"
                ));
            }
            lost(notes, growth, fields, message)?;
        }
        let mut fields = Vec::new();
        let mut words = Vec::new();
        for (asked, field, word) in [
            (
                stackup.impedance_controlled,
                "impedance_controlled",
                "impedance control",
            ),
            (stackup.edge_connector, "edge_connector", "edge connector"),
            (
                stackup.bevelled_edge_connector,
                "bevelled_edge_connector",
                "beveled edge",
            ),
            (
                stackup.castellated_pads,
                "castellated_pads",
                "castellated pads",
            ),
            (stackup.edge_plating, "edge_plating", "edge plating"),
        ] {
            if asked == Some(true) {
                fields.push(format!("{path}/{field}"));
                words.push(word.to_string());
            }
        }
        if !fields.is_empty() {
            let message = format!(
                "Circuit JSON does not say what the board maker is asked for: {}",
                listed(&words)
            );
            lost(notes, growth, fields, message)?;
        }
        Ok(())
    }
}

fn frame(
    frame: &BoardFrame,
    path: &str,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    if frame.origin.distance(Point::default()) > SAME_POINT {
        let message =
            "The new file does not keep where the original board had its zero point".into();
        lost(notes, growth, [format!("{path}/frame/origin")], message)?;
    }
    if frame
        .source_transform
        .is_some_and(|t| t != Transform3::IDENTITY)
    {
        let paths = [format!("{path}/frame/source_transform")];
        let message =
            "The new file does not keep how the original board's positions were moved or turned"
                .into();
        lost(notes, growth, paths, message)?;
    }
    Ok(())
}

/// Circuit JSON has no list of layers: an element names its layer by side, or as `inner1` to
/// `inner8`. So a layer of such a name keeps its kind and side, and any other layer is not there.
fn layers(
    copper: &Copper,
    path: &str,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    let board = copper.board;
    let drawn = board.graphics.values().map(|g| g.layer.as_str());
    let written = board.texts.values().map(|t| t.layer.as_str());
    let used: BTreeSet<&str> = drawn.chain(written).collect();
    for (id, layer) in &board.layers {
        // A copper layer that the stack does not have is not part of the board. When it has
        // copper, its own note says so.
        // The layers below `inner8` share one note at the start of the report.
        if copper.is_outside(id) || copper.is_beyond(id) {
            continue;
        }
        let path = format!("{path}/layers/{id}");
        let faced = matches!(layer.side, Side::Top | Side::Bottom);
        let held = match layer.kind {
            // Without an order, an inner layer still counts in `num_layers`.
            LayerKind::Copper => {
                copper.is_listed(id) || !copper.has_order() && layer.side == Side::Internal
            }
            LayerKind::Silkscreen
            | LayerKind::SolderMask
            | LayerKind::Paste
            | LayerKind::Courtyard
            | LayerKind::Fabrication
            | LayerKind::Mechanical => faced,
            _ => false,
        };
        if !held {
            let why = match layer.kind {
                // Every other copper layer with a side is held, or has its note elsewhere.
                LayerKind::Copper => "which side of the board it is on is not known",
                LayerKind::Silkscreen
                | LayerKind::SolderMask
                | LayerKind::Paste
                | LayerKind::Courtyard
                | LayerKind::Fabrication
                | LayerKind::Mechanical => "it is on neither the top nor the bottom",
                _ => "Circuit JSON has no layer of its kind",
            };
            let called = named(&layer.name).unwrap_or(id);
            let message = format!("The layer {called:?} is not in the file: {why}");
            lost(notes, growth, [path], message)?;
            continue;
        }
        // Top and bottom already say that two such layers belong together.
        let implied = |other: &Id| {
            board.layers.get(other).is_some_and(|other| {
                let sides = (layer.side, other.side);
                other.kind == layer.kind
                    && matches!(sides, (Side::Top, Side::Bottom) | (Side::Bottom, Side::Top))
            })
        };
        let origin = layer.mapping_origin.as_ref();
        // A `pcb_note_*` element holds the name of its mechanical layer. `note_names` looks for it
        // once the drawings are written.
        let in_notes = layer.kind == LayerKind::Mechanical && used.contains(id.as_str());
        let fields = [
            (named(&layer.name).is_some() && !in_notes, "name", "name"),
            (layer.source_id.is_some(), "source_id", "source ID"),
            (!layer.roles.is_empty(), "roles", "roles"),
            (layer.copper_type.is_some(), "copper_type", "copper type"),
            (
                layer.polarity == Some(Polarity::Negative),
                "polarity",
                "negative polarity",
            ),
            (
                layer.paired_layer.as_ref().is_some_and(|p| !implied(p)),
                "paired_layer",
                "paired layer",
            ),
            (
                origin.is_some_and(|o| *o != MappingOrigin::Source),
                "mapping_origin",
                "mapping origin",
            ),
            (!layer.attributes.is_empty(), "attributes", "attributes"),
            (layer.source_ref.is_some(), "source_ref", "source reference"),
            (layer.locked.is_some(), "locked", "lock"),
        ];
        let stated: Vec<_> = fields.iter().filter(|f| f.0).collect();
        if stated.is_empty() {
            continue;
        }
        let words: Vec<String> = stated.iter().map(|f| f.2.to_string()).collect();
        let called = named(&layer.name).unwrap_or(id);
        let message = format!(
            "Circuit JSON has no list of layers, so the file does not hold this of layer \
             {called:?}: {}",
            listed(&words)
        );
        let paths = stated.iter().map(|f| format!("{path}/{}", f.1));
        lost(notes, growth, paths, message)?;
    }
    Ok(())
}

/// Notes the name of each mechanical layer with drawings or texts, none of which is written with
/// it. The names of the other layers have their notes from `layers`.
pub(super) fn note_names(
    board: &Board,
    path: &str,
    out: &[Value],
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    fn text<'a>(element: &'a Value, field: &str) -> Option<&'a str> {
        element.get(field).and_then(Value::as_str)
    }
    let kept: BTreeSet<(Option<&str>, Option<&str>)> = out
        .iter()
        .filter(|e| text(e, "type").is_some_and(|kind| kind.starts_with("pcb_note_")))
        .map(|e| (text(e, "layer"), text(e, "name")))
        .collect();
    let drawn = board.graphics.values().map(|g| g.layer.as_str());
    let used: BTreeSet<&str> = drawn
        .chain(board.texts.values().map(|t| t.layer.as_str()))
        .collect();
    for id in used {
        let Some(layer) = board.layers.get(id) else {
            continue;
        };
        let (Some(called), Some(side)) = (named(&layer.name), side(layer.side)) else {
            continue;
        };
        if layer.kind != LayerKind::Mechanical || kept.contains(&(Some(side), Some(called))) {
            continue;
        }
        let message = format!(
            "Circuit JSON has no list of layers, and nothing that is drawn on layer {called:?} is \
             written, so the file does not hold its name"
        );
        lost(notes, growth, [format!("{path}/layers/{id}/name")], message)?;
    }
    Ok(())
}

/// The file holds the pads of a footprint at each part that uses it, and what else a footprint
/// says has its note there. A footprint that no part uses is not there at all.
fn footprints(
    board: &Board,
    path: &str,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    let used: BTreeSet<&str> = board
        .components
        .values()
        .map(|c| c.footprint.as_str())
        .collect();
    let unused = board.footprints.iter();
    for (id, footprint) in unused.filter(|(id, _)| !used.contains(id.as_str())) {
        let called = named(&footprint.name).unwrap_or(id);
        let message = format!(
            "No part uses the footprint {called:?}, and the file holds footprints only as parts \
             of the board, so it is not there"
        );
        lost(notes, growth, [format!("{path}/footprints/{id}")], message)?;
    }
    Ok(())
}
