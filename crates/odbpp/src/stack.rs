//! The physical stack: the board-context signal, dielectric and solder mask layers of the matrix,
//! top to bottom, each with its thickness in the layer's `attrlist` (`.layer_dielectric`, in the job's unit: the file states none).
//! See docs/odbpp/format-notes.md.
use super::*;
use board_model::{Layer, LayerKind, Side, Stack, StackPosition, Stratum, StratumKind};

/// The most bytes of one layer's `attrlist` we read.
const MAX_ATTRLIST_BYTES: usize = 64 * 1024;
/// The thickest layer we accept, in mm.
const MAX_LAYER_MM: f64 = 100.0;
/// The most `attrlist` lines we read.
const MAX_ATTRIBUTES: usize = 1000;

/// What the stack gave the board.
#[derive(Debug)]
pub(super) struct Built {
    pub thickness: f64,
    pub stack: Stack,
    /// The signal layers, top to bottom, with their place in the stack.
    pub copper: Vec<Layer>,
    /// Every sheet, top to bottom, when the job says all of them; `layer` counts the signal
    /// layers.
    pub strata: Vec<Stratum>,
    pub notes: Vec<Note>,
}

/// What one layer's `attrlist` says of its sheet.
#[derive(Debug, Default)]
struct Sheet {
    thickness: f64,
    material: Option<String>,
    constant: Option<f64>,
    loss: Option<f64>,
    /// How many of these three it has, `.material=not_specified` among them.
    facts: usize,
    /// Its other attributes, which we leave out.
    other: usize,
}

/// The most characters of a material's name.
const MAX_MATERIAL_CHARS: usize = 256;
/// How far a copper weight can be from the thickness, in mm: an export with two decimals writes
/// 0.03 for 0.035.
const WEIGHT_WITHIN: f64 = 0.0051;

/// The thickness, in mm, of the copper that `.copper_weight` states: micrometers in a job in
/// millimeters, and 1.0 for 0.035 mm in a job in inches (`k10-four-layer-stackup` in both units:
/// 35.0 and 17.50, 1.0 and 0.50).
fn weight(text: &str, units: Units) -> Option<f64> {
    let value = text
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)?;
    Some(match units {
        Units::Mm => value / 1000.0,
        Units::Inch => value * 0.035,
    })
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// What a layer's `attrlist` says of its sheet.
fn read_sheet(bytes: &[u8], units: Units) -> Result<Sheet, ReadError> {
    let all = text_lines(bytes, MAX_ATTRLIST_BYTES, "an attrlist")?;
    if all.clone().count() > MAX_ATTRIBUTES {
        return Err(bad("an attrlist has too many lines"));
    }
    let mut thickness = None;
    let mut sheet = Sheet::default();
    let mut copper = None;
    let number = |text: &str, from: f64, to: f64| {
        let value = text.parse::<f64>().ok();
        value.filter(|v| (from..=to).contains(v))
    };
    for line in all {
        // Whether the line says something of the sheet that we keep.
        let kept = match key_value(line) {
            Some((".layer_dielectric", v)) => {
                let v = v
                    .parse::<f64>()
                    .ok()
                    .map(|v| units.length(v))
                    .filter(|v| v.is_finite() && (0.0..=MAX_LAYER_MM).contains(v))
                    .ok_or_else(|| bad("a layer thickness is not a number from 0 to 100 mm"))?;
                if thickness.replace(v).is_some() {
                    return Err(bad("an attrlist gives .layer_dielectric twice"));
                }
                continue;
            }
            Some((".copper_weight", v)) if copper.is_none() => {
                copper = weight(v, units);
                if copper.is_some() {
                    // Compared with the thickness below.
                    continue;
                }
                false
            }
            Some((".material", v)) if sheet.material.is_none() => {
                let named = !v.is_empty() && v.chars().count() <= MAX_MATERIAL_CHARS;
                if named && v != "not_specified" {
                    sheet.material = Some(v.to_string());
                }
                named
            }
            Some((".dielectric_constant", v)) if sheet.constant.is_none() => {
                sheet.constant = number(v, 1.0, 1e6);
                sheet.constant.is_some()
            }
            Some((".loss_tangent", v)) if sheet.loss.is_none() => {
                sheet.loss = number(v, 0.0, 1.0);
                sheet.loss.is_some()
            }
            _ => false,
        };
        let count = if kept {
            &mut sheet.facts
        } else {
            &mut sheet.other
        };
        *count = count.saturating_add(1);
    }
    sheet.thickness = thickness.ok_or_else(|| bad("a layer has no .layer_dielectric"))?;
    // A weight that is the thickness says nothing more.
    if copper.is_some_and(|c| (c - sheet.thickness).abs() > WEIGHT_WITHIN) {
        sheet.other = sheet.other.saturating_add(1);
    }
    Ok(sheet)
}

/// The layers of `matrix` that make up the stack, top to bottom: the board-context signal,
/// dielectric and solder mask layers.
fn stack_rows(matrix: &Matrix) -> Vec<&MatrixLayer> {
    matrix
        .layers
        .iter()
        .filter(|l| {
            l.context == "BOARD"
                && matches!(l.kind.as_str(), "SIGNAL" | "DIELECTRIC" | "SOLDER_MASK")
        })
        .collect()
}

/// What the job says of each stack layer, or why a thickness is not known.
fn sheets(
    tree: &dyn Tree,
    step: &str,
    units: Units,
    rows: &[&MatrixLayer],
) -> Result<Vec<Sheet>, ReadError> {
    let mut out = Vec::with_capacity(rows.len());
    for l in rows {
        let path = layer_path(step, &l.name, "attrlist").ok_or_else(|| {
            bad(format!(
                "layer {} has a name that is no folder name",
                l.name
            ))
        })?;
        let bytes = tree
            .file(&path, MAX_ATTRLIST_BYTES)?
            .ok_or_else(|| bad(format!("layer {} has no attrlist", l.name)))?;
        let sheet = read_sheet(&bytes, units)
            .map_err(|e| bad(format!("layer {}: {}", l.name, reason(&e))))?;
        out.push(sheet);
    }
    Ok(out)
}

/// The sheets of the board, top to bottom: all of them, or none when one between the first and
/// the last copper has no thickness.
fn strata(rows: &[&MatrixLayer], sheets: &[Sheet]) -> Option<Vec<Stratum>> {
    let mut out = Vec::with_capacity(rows.len());
    let mut copper = 0usize;
    for (row, sheet) in rows.iter().zip(sheets) {
        let kind = match row.kind.as_str() {
            "SIGNAL" => StratumKind::Copper,
            "SOLDER_MASK" => StratumKind::SolderMask,
            _ => StratumKind::Dielectric,
        };
        if sheet.thickness <= 0.0 {
            // A mask without a thickness adds nothing to the board's.
            if kind == StratumKind::SolderMask {
                continue;
            }
            return None;
        }
        let layer = (kind == StratumKind::Copper).then_some(copper);
        copper = copper.saturating_add(usize::from(layer.is_some()));
        // The matrix names a core and a prepreg in capitals (`k10-four-layer-stackup`).
        let sort = row.dielectric_type.as_ref().map(|t| match t.as_str() {
            "CORE" => "core".to_string(),
            "PREPREG" => "prepreg".to_string(),
            _ => t.clone(),
        });
        out.push(Stratum {
            kind,
            name: row.name.clone(),
            thickness: sheet.thickness,
            layer,
            material: sheet.material.clone(),
            dielectric_type: sort.filter(|t| kind == StratumKind::Dielectric && !t.is_empty()),
            dielectric_constant: sheet.constant,
            loss_tangent: sheet.loss,
            finish: None,
            color: None,
            locked: false,
        });
    }
    let insulated = out.iter().any(|s| s.kind == StratumKind::Dielectric);
    insulated.then_some(out)
}

fn reason(e: &ReadError) -> String {
    match e {
        ReadError::Invalid(s) | ReadError::NotYet(s) => s.clone(),
        ReadError::TooLarge { .. } => "it is too large".into(),
    }
}

/// Reads the stack. A stack that cannot be read (a missing or unreadable thickness, fewer than two
/// signal layers) gives the default one, 1.6 mm with 0.035 mm outer copper and 0.01 mm mask, and
/// a warning that says why.
pub(super) fn read(job: &Job, tree: &dyn Tree, step: &str) -> Built {
    let rows = stack_rows(&job.matrix);
    let signals: Vec<&&MatrixLayer> = rows.iter().filter(|l| l.kind == "SIGNAL").collect();
    let measured = if signals.len() < 2 {
        Err(format!(
            "the job has {} signal layer(s), not two or more",
            signals.len()
        ))
    } else {
        sheets(tree, step, job.info.units, &rows).map_err(|e| reason(&e))
    };
    match measured {
        Ok(sheets) => measured_stack(&rows, &sheets),
        Err(why) => default_stack(&signals, &why),
    }
}

fn copper_layer(l: &MatrixLayer, side: Option<Side>, depth: f64, thickness: f64) -> Layer {
    Layer {
        name: l.name.clone(),
        kind: LayerKind::Copper,
        side,
        position: Some(StackPosition { depth, thickness }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

fn measured_stack(rows: &[&MatrixLayer], sheets: &[Sheet]) -> Built {
    let mut notes = Vec::new();
    let first = rows.iter().position(|l| l.kind == "SIGNAL").unwrap_or(0);
    let last = rows.iter().rposition(|l| l.kind == "SIGNAL").unwrap_or(0);
    let at = |i: usize| sheets.get(i).map_or(0.0, |s| s.thickness);
    let (mut mask, mut outside) = ([0.0; 2], 0usize);
    let (mut body, mut total) = (0.0, 0.0);
    let mut copper = Vec::new();
    for (i, l) in rows.iter().enumerate() {
        let t = at(i);
        let outer = i < first || i > last;
        match (l.kind.as_str(), outer) {
            ("SOLDER_MASK", true) if i < first && mask[0] == 0.0 => mask[0] = t,
            ("SOLDER_MASK", true) if i > last && mask[1] == 0.0 => mask[1] = t,
            ("SIGNAL", _) if i == first => copper.push(copper_layer(l, Some(Side::Top), -t, t)),
            // The body's lower face is the upper face of the bottom copper.
            ("SIGNAL", _) if i == last => copper.push(copper_layer(l, Some(Side::Bottom), body, t)),
            ("SIGNAL", _) => {
                copper.push(copper_layer(l, None, body, t));
                body += t;
            }
            ("DIELECTRIC", false) => body += t,
            _ => {
                outside = outside.saturating_add(1);
                continue;
            }
        }
        total += t;
    }
    if outside > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "ODB++: {outside} dielectric or mask layer(s) lie outside the outer copper layers \
                 or are surplus, and are not part of the stack"
            ),
        ));
    }
    let strata = strata(rows, sheets).filter(|_| outside == 0);
    let other = sheets.iter().fold(0usize, |sum, sheet| {
        let facts = if strata.is_some() { 0 } else { sheet.facts };
        sum.saturating_add(sheet.other).saturating_add(facts)
    });
    if other > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "ODB++: {other} stack attribute(s) (dielectric constant, loss tangent, material, \
                 copper weight, or others) are omitted"
            ),
        ));
    }
    let copper_t = [at(first), at(last)];
    Built {
        thickness: total,
        stack: Stack {
            body_top: body,
            copper: copper_t,
            mask,
            part_plane: [body + copper_t[0] + 0.05, -(copper_t[1] + 0.05)],
            assumed: false,
        },
        copper,
        strata: strata.unwrap_or_default(),
        notes,
    }
}

fn default_stack(signals: &[&&MatrixLayer], why: &str) -> Built {
    let total = 1.6;
    let body = total - 0.09;
    let count = signals.len();
    let last = count.saturating_sub(1);
    let copper = if last == 0 {
        Vec::new()
    } else {
        signals
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let side = match k {
                    0 => Some(Side::Top),
                    k if k == last => Some(Side::Bottom),
                    _ => None,
                };
                let depth = -0.035 + k as f64 * (body + 0.035) / last as f64;
                copper_layer(l, side, depth, 0.035)
            })
            .collect()
    };
    Built {
        thickness: total,
        stack: Stack {
            body_top: body,
            copper: [0.035; 2],
            mask: [0.01; 2],
            part_plane: [body + 0.035 + 0.05, -(0.035 + 0.05)],
            assumed: true,
        },
        copper,
        strata: Vec::new(),
        notes: vec![note(
            Severity::Warning,
            format!(
                "ODB++: no stack-up ({why}): a default 1.6 mm stack-up is assumed; inner copper \
                 is placed evenly"
            ),
        )],
    }
}
