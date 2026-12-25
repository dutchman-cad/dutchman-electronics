//! The physical stack: the board-context signal, dielectric and solder mask layers of the matrix,
//! top to bottom, each with its thickness in the layer's `attrlist` (`.layer_dielectric`, in the job's unit: the file states none).
//! See docs/odbpp/format-notes.md.
use super::*;
use board_model::{Layer, LayerKind, Side, Stack, StackPosition};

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
    pub notes: Vec<Note>,
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// The thickness a layer's `attrlist` gives, and how many of its other attributes we leave out.
fn read_thickness(bytes: &[u8], units: Units) -> Result<(f64, usize), ReadError> {
    let all = text_lines(bytes, MAX_ATTRLIST_BYTES, "an attrlist")?;
    if all.len() > MAX_ATTRIBUTES {
        return Err(bad("an attrlist has too many lines"));
    }
    let mut thickness = None;
    let mut other = 0usize;
    for line in all {
        match key_value(line) {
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
            }
            _ => other = other.saturating_add(1),
        }
    }
    thickness
        .map(|t| (t, other))
        .ok_or_else(|| bad("a layer has no .layer_dielectric"))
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

/// The thickness of each stack layer, or why one is not known.
fn thicknesses(
    tree: &dyn Tree,
    step: &str,
    units: Units,
    rows: &[&MatrixLayer],
) -> Result<(Vec<f64>, usize), ReadError> {
    let mut out = Vec::with_capacity(rows.len());
    let mut other = 0usize;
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
        let (t, o) = read_thickness(&bytes, units)
            .map_err(|e| bad(format!("layer {}: {}", l.name, reason(&e))))?;
        out.push(t);
        other = other.saturating_add(o);
    }
    Ok((out, other))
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
        thicknesses(tree, step, job.info.units, &rows).map_err(|e| reason(&e))
    };
    match measured {
        Ok((t, other)) => measured_stack(&rows, &t, other),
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

fn measured_stack(rows: &[&MatrixLayer], thick: &[f64], other: usize) -> Built {
    let mut notes = Vec::new();
    let first = rows.iter().position(|l| l.kind == "SIGNAL").unwrap_or(0);
    let last = rows.iter().rposition(|l| l.kind == "SIGNAL").unwrap_or(0);
    let at = |i: usize| thick.get(i).copied().unwrap_or(0.0);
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
    if other > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "ODB++: {other} stack attribute(s) (dielectric constant, loss tangent, material, \
                 copper weight) are omitted"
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
        notes: vec![note(
            Severity::Warning,
            format!(
                "ODB++: no stack-up ({why}): a default 1.6 mm stack-up is assumed; inner copper \
                 is placed evenly"
            ),
        )],
    }
}
