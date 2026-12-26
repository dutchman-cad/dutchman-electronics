//! Applies table colors after model lookup, with a byte budget for generated copies.
use crate::standard::{Bodies, Recognizer};
use board_model::{Color, EmbeddedModel, ModelRef, ModelSource, Note, ReadOutcome, Severity};
use sha2::{Digest, Sha256};

/// Rendering details that do not belong in the board model or in exported model files.
#[derive(Default)]
pub(crate) struct Styles(std::collections::BTreeMap<[u8; 32], (String, f64)>);

impl Styles {
    pub(crate) fn apply(self, package: &mut crate::package::Package) {
        if self.0.is_empty() {
            return;
        }
        let by_model: std::collections::BTreeMap<&str, &(String, f64)> = package
            .files
            .iter()
            .filter_map(|(file, bytes)| {
                let model = file.strip_suffix(".step")?;
                let digest: [u8; 32] = Sha256::digest(bytes).into();
                self.0.get(&digest).map(|look| (model, look))
            })
            .collect();
        let Some(parts) = package
            .manifest
            .get_mut("parts")
            .and_then(serde_json::Value::as_array_mut)
        else {
            return;
        };
        let mut used: std::collections::BTreeSet<String> = parts
            .iter()
            .filter_map(|p| {
                p.get("name")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        let limit = parts.len().saturating_add(1);
        for part in parts {
            let Some((label, roughness)) = part
                .get("model")
                .and_then(serde_json::Value::as_str)
                .and_then(|id| by_model.get(id).copied())
            else {
                continue;
            };
            let Some(object) = part.as_object_mut() else {
                continue;
            };
            object.insert("roughness".into(), serde_json::json!(roughness));
            if label == "body" || label.is_empty() {
                continue;
            }
            let Some((old, base)) = object
                .get("name")
                .and_then(serde_json::Value::as_str)
                .and_then(|name| {
                    name.rsplit_once(" body ")
                        .map(|(base, _)| (name.to_string(), base.to_string()))
                })
            else {
                continue;
            };
            used.remove(&old);
            for number in 1..=limit {
                let candidate = if number == 1 {
                    format!("{base} {label}")
                } else {
                    format!("{base} {label} ({number})")
                };
                if used.insert(candidate.clone()) {
                    object.insert("name".into(), serde_json::json!(candidate));
                    break;
                }
            }
        }
    }
}

pub(crate) struct Request {
    pub part: usize,
    pub model: usize,
    pub color: Color,
    pub line: usize,
}

pub(crate) fn parse(cell: &str) -> Result<Option<Color>, String> {
    if cell.is_empty() {
        return Ok(None);
    }
    let hex = cell
        .strip_prefix('#')
        .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("color must be #RRGGBB")?;
    let value = u32::from_str_radix(hex, 16).map_err(|_| "color must be #RRGGBB")?;
    let [_, r, g, b] = value.to_be_bytes();
    Ok(Some(Color {
        r,
        g,
        b,
        opacity: None,
    }))
}

fn reference(id: String, name: String) -> ModelRef {
    ModelRef {
        name,
        source: ModelSource::Embedded { id },
        offset: [0.0; 3],
        rotation_deg: [0.0; 3],
        scale: [1.0; 3],
        color: None,
        opacity: None,
    }
}

struct Materialized {
    pieces: Vec<(ModelRef, EmbeddedModel)>,
    retained: Vec<ModelRef>,
    looks: Vec<(String, f64)>,
    notes: Vec<Note>,
}

fn piece(
    request: &Request,
    index: usize,
    color: Color,
    text: &str,
) -> Result<(ModelRef, EmbeddedModel), String> {
    let id = format!("user-color-standard-{}-{index}", request.part);
    let name = format!("{id}.step");
    let step = crate::step_color::rewrite(text.as_bytes(), color)?;
    let mut model = reference(id.clone(), name.clone());
    model.color = Some(color);
    Ok((model, EmbeddedModel { id, name, step }))
}

/// Materializes only a selected standard body. Its metal and markings keep their own colors.
fn standard(
    outcome: &ReadOutcome,
    request: &Request,
    bodies: Bodies,
    format: &str,
) -> Result<Option<Materialized>, String> {
    let Some(part) = outcome.board.components.get(request.part) else {
        return Ok(None);
    };
    if request.model != 0 || part.models_hidden || bodies == Bodies::None {
        return Ok(None);
    }
    let missing = part.models.iter().all(|m| match &m.source {
        ModelSource::External { .. } => true,
        ModelSource::Embedded { id } => !outcome
            .models
            .iter()
            .any(|f| &f.id == id && crate::linked::is_step(&f.step)),
        _ => false,
    });
    let extruded = !part.models.is_empty()
        && part
            .models
            .iter()
            .all(|m| matches!(m.source, ModelSource::Extruded { .. }));
    let replaces = missing || (extruded && bodies == Bodies::Standard);
    if !replaces {
        return Ok(None);
    }
    let recognizer = Recognizer::new(&outcome.board)
        .with_kicad(format == "kicad_pcb")
        .with_tscircuit(format == "tscircuit_circuit_json");
    #[cfg(feature = "tscircuit")]
    if let Some(found) = recognizer.generic(part) {
        let mut pieces = Vec::new();
        for (index, group) in found.groups.iter().enumerate() {
            let color = if index == 0 {
                request.color
            } else {
                parse(&group.color)?.ok_or("the generic body has no color")?
            };
            let step = board_step::shapes(&group.shapes, "body", "Generic body")
                .map_err(|e| e.to_string())?;
            let (mut model, file) = piece(request, index, color, &step.text)?;
            model.rotation_deg = [
                0.0,
                0.0,
                match part.side {
                    board_model::Side::Top => -2.0 * part.rotation_deg,
                    board_model::Side::Bottom => 2.0 * part.rotation_deg - 180.0,
                },
            ];
            pieces.push((model, file));
        }
        return Ok(Some(Materialized {
            pieces,
            retained: Vec::new(),
            looks: found
                .groups
                .iter()
                .map(|g| (g.label.to_string(), g.roughness))
                .collect(),
            notes: found
                .notes
                .into_iter()
                .map(|message| Note {
                    severity: Severity::Info,
                    message,
                })
                .collect(),
        }));
    }
    let (found, height_note, _) = match crate::package::standard_body(&recognizer, part, extruded) {
        Some(found) => found,
        None => return Ok(None),
    };
    let mut pieces = vec![(
        &found.body,
        request.color,
        "body",
        found.body_look.roughness,
    )];
    let look_color = |look: crate::standard::Look| -> Result<Color, String> {
        parse(look.color)?.ok_or_else(|| "the standard body has no color".into())
    };
    if !found.leads.is_empty() {
        pieces.push((
            &found.leads,
            look_color(found.leads_look)?,
            "leads",
            found.leads_look.roughness,
        ));
    }
    for extra in &found.extras {
        if !extra.solids.is_empty() {
            pieces.push((
                &extra.solids,
                look_color(extra.look)?,
                extra.name,
                extra.look.roughness,
            ));
        }
    }
    let mut result = Materialized {
        pieces: Vec::new(),
        retained: Vec::new(),
        looks: Vec::new(),
        notes: Vec::new(),
    };
    for (index, (solids, color, what, roughness)) in pieces.into_iter().enumerate() {
        result.looks.push((what.to_string(), roughness));
        let step = board_step::solids(solids, "body", &format!("Standard {what}"))
            .map_err(|e| e.to_string())?;
        result
            .pieces
            .push(piece(request, index, color, &step.text)?);
    }
    result.notes.push(Note {
        severity: Severity::Info,
        message: format!(
            "{}: standard {} body with a color from the model map",
            part.designator, found.package
        ),
    });
    result.notes.extend(found.notes.iter().map(|message| Note {
        severity: Severity::Info,
        message: message.clone(),
    }));
    if let Some(note) = height_note {
        result.notes.push(Note {
            severity: Severity::Info,
            message: note
                .get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
        });
    }
    if let Some(main) = part.models.first() {
        let mut notes = Vec::new();
        result.retained = part
            .models
            .iter()
            .skip(1)
            .map(|extra| {
                crate::package::retained_body(extra, main, &found, &part.designator, &mut notes)
            })
            .collect();
        result.notes.extend(notes.into_iter().map(|note| {
            Note {
                severity: if note.get("severity").and_then(serde_json::Value::as_str)
                    == Some("Info")
                {
                    Severity::Info
                } else {
                    Severity::Warning
                },
                message: note
                    .get("message")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            }
        }));
    }
    Ok(Some(result))
}

pub(crate) fn apply(
    requests: Vec<Request>,
    outcome: &mut ReadOutcome,
    bodies: Bodies,
    format: &str,
) -> Styles {
    let mut styles = Styles::default();
    let mut left = board_model::MAX_INPUT_BYTES;
    let mut cache = std::collections::BTreeMap::new();
    for request in requests {
        if bodies == Bodies::None {
            continue;
        }
        let result = apply_one(
            outcome,
            &request,
            bodies,
            format,
            &mut left,
            &mut cache,
            &mut styles,
        );
        let name = outcome
            .board
            .components
            .get(request.part)
            .map_or("part", |p| p.designator.as_str());
        let (severity, message) = match result {
            Ok(()) => (
                Severity::Info,
                format!(
                    "model map line {}: {name}'s body color is {}",
                    request.line,
                    crate::colors::hex(&request.color)
                ),
            ),
            Err(why) => (
                Severity::Warning,
                format!(
                    "model map line {}: {name}'s body color was not changed: {why}",
                    request.line
                ),
            ),
        };
        outcome.notes.push(Note { severity, message });
    }
    styles
}

fn apply_one(
    outcome: &mut ReadOutcome,
    request: &Request,
    bodies: Bodies,
    format: &str,
    left: &mut usize,
    cache: &mut std::collections::BTreeMap<(String, String), String>,
    styles: &mut Styles,
) -> Result<(), String> {
    if let Some(generated) = standard(outcome, request, bodies, format)? {
        let pieces = generated.pieces;
        let bytes = pieces
            .iter()
            .try_fold(0usize, |n, (_, f)| n.checked_add(f.step.len()))
            .ok_or("the color copy size limit was reached")?;
        *left = left
            .checked_sub(bytes)
            .ok_or("the color copy size limit was reached")?;
        let part = outcome
            .board
            .components
            .get_mut(request.part)
            .ok_or("the part is missing")?;
        // Keep further bodies of the file, such as printed marks.
        part.models = pieces
            .iter()
            .map(|(m, _)| m.clone())
            .chain(generated.retained)
            .collect();
        outcome.notes.extend(generated.notes);
        for ((_, file), look) in pieces.iter().zip(generated.looks) {
            styles.0.insert(Sha256::digest(&file.step).into(), look);
        }
        outcome.models.extend(pieces.into_iter().map(|(_, f)| f));
        return Ok(());
    }
    let part = outcome
        .board
        .components
        .get_mut(request.part)
        .ok_or("the part is missing")?;
    let model = part
        .models
        .get_mut(request.model)
        .ok_or("the part has no body to color")?;
    match &model.source {
        ModelSource::Embedded { id } => {
            let key = (id.clone(), crate::colors::hex(&request.color));
            let new_id = if let Some(id) = cache.get(&key) {
                id.clone()
            } else {
                let file = outcome
                    .models
                    .iter()
                    .find(|m| &m.id == id)
                    .ok_or("the model was not found")?;
                if !crate::linked::is_step(&file.step) {
                    return Err("the model is not STEP".into());
                }
                let step = crate::step_color::rewrite(&file.step, request.color)?;
                *left = left
                    .checked_sub(step.len())
                    .ok_or("the color copy size limit was reached")?;
                let new_id = format!("user-color-{}-{}", request.part, outcome.models.len());
                let name = file.name.clone();
                outcome.models.push(EmbeddedModel {
                    id: new_id.clone(),
                    name,
                    step,
                });
                cache.insert(key, new_id.clone());
                new_id
            };
            model.source = ModelSource::Embedded { id: new_id };
        }
        ModelSource::External { .. } => return Err("the linked STEP model was not found".into()),
        ModelSource::Extruded { .. } | ModelSource::Sphere { .. } => {}
    }
    model.color = Some(Color {
        opacity: model.color.and_then(|c| c.opacity),
        ..request.color
    });
    Ok(())
}
