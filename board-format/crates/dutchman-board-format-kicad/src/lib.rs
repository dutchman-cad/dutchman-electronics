//! Deterministic KiCad 10 board output. Unsupported fields receive encode notes.
use dutchman_board_core::{Budget, Note, Refusal, RefusalKind, Stage};
use dutchman_board_model::{check, Curve, CurveUse, Document, Point};
use serde_json::Value;

/// A staged artifact and the additional encode losses.
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub notes: Vec<Note>,
}

fn refuse(message: &str) -> Refusal {
    Refusal::new(RefusalKind::Unsupported, "kicad.envelope", message)
}
fn dropped(notes: &mut Vec<Note>, path: &str) {
    notes.push(
        Note::new(
            "target.feature_dropped",
            Stage::Encode,
            "Outside the KiCad board writer envelope",
        )
        .with_path(path),
    );
}
fn meaningful(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => o.values().any(meaningful),
        _ => true,
    }
}
fn point(p: Point) -> String {
    format!(
        "{} {}",
        if p.x == 0.0 { 0.0 } else { p.x },
        if p.y == 0.0 { 0.0 } else { -p.y }
    )
}
fn curve(c: &CurveUse) -> Option<Vec<String>> {
    let (a, b) = c.effective_interval()?;
    let start = c.curve.point_at(a)?;
    let end = c.curve.point_at(b)?;
    match &c.curve {
        Curve::Line { .. } => Some(vec![format!(
            "(gr_line (start {}) (end {})",
            point(start),
            point(end)
        )]),
        Curve::Circle { center, radius } if c.interval.is_none() => Some(vec![format!(
            "(gr_circle (center {}) (end {})",
            point(*center),
            point(Point::new(center.x + radius, center.y))
        )]),
        Curve::Arc { sweep, .. } | Curve::Circle { radius: sweep, .. } => {
            let sweep = if matches!(c.curve, Curve::Circle { .. }) {
                360.0 * (b - a)
            } else {
                *sweep * (b - a)
            };
            let parts = if sweep.abs() > 180.0 { 2 } else { 1 };
            let mut out = Vec::new();
            for i in 0..parts {
                let t = a + (b - a) * f64::from(i) / f64::from(parts);
                let u = a + (b - a) * f64::from(i + 1) / f64::from(parts);
                out.push(format!(
                    "(gr_arc (start {}) (mid {}) (end {})",
                    point(c.curve.point_at(t)?),
                    point(c.curve.point_at((t + u) / 2.0)?),
                    point(c.curve.point_at(u)?)
                ));
            }
            Some(out)
        }
        _ => None,
    }
}

/// Validates and stages one board. Strict mode refuses any inherited or additional loss.
/// No project file, resource loading, or destination I/O is performed.
pub fn encode(document: &Document, budget: &Budget, strict: bool) -> Result<Encoded, Refusal> {
    let checked = check(document, budget)?;
    if !checked.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "check.invalid",
            "Invalid neutral document",
        ));
    }
    if document.boards.len() != 1 {
        return Err(refuse("Select exactly one board"));
    }
    let (id, board) = document
        .boards
        .iter()
        .next()
        .ok_or_else(|| refuse("Missing board"))?;
    let mut notes = Vec::new();
    // Report every excluded field, including metadata; no native opaque data is replayed.
    let value = serde_json::to_value(document).map_err(|_| refuse("Cannot inspect document"))?;
    if let Some(fields) = value.as_object() {
        for (key, v) in fields {
            if !matches!(
                key.as_str(),
                "format" | "format_version" | "units" | "tolerances" | "boards" | "notes"
            ) && meaningful(v)
            {
                dropped(&mut notes, &format!("/{key}"));
            }
        }
    }
    let value = serde_json::to_value(board).map_err(|_| refuse("Cannot inspect board"))?;
    if let Some(fields) = value.as_object() {
        for (key, v) in fields {
            if key != "boundary" && meaningful(v) {
                dropped(&mut notes, &format!("/boards/{id}/{key}"));
            }
        }
    }
    let mut output=String::from("(kicad_pcb (version 20260206) (generator \"neutral\")\n(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n");
    for (i, region) in board.boundary.iter().enumerate() {
        let contours = std::iter::once(&region.outer).chain(region.holes.iter());
        let mut geometry = Vec::new();
        let mut supported = region.fill_rule.is_none();
        for contour in contours {
            for c in contour {
                match curve(c) {
                    Some(parts) => geometry.extend(parts),
                    None => supported = false,
                }
            }
        }
        if supported {
            for part in geometry {
                output.push_str(&part);
                output.push_str(" (stroke (width 0.1) (type default)) (layer \"Edge.Cuts\"))\n");
            }
        } else {
            dropped(&mut notes, &format!("/boards/{id}/boundary/{i}"));
        }
        budget.check(
            "max_output_bytes",
            budget.max_output_bytes,
            output.len() as u64,
        )?;
    }
    if strict
        && (notes
            .iter()
            .chain(document.notes.iter())
            .any(|n| n.severity != dutchman_board_core::Severity::Info))
    {
        return Err(refuse("Strict mode refuses encode or inherited losses"));
    }
    output.push_str(")\n");
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        output.len() as u64,
    )?;
    Ok(Encoded {
        bytes: output.into_bytes(),
        notes,
    })
}
