//! Part courtyards. Like KiCad's courtyard layers, they are listed by `layers` but left out of a
//! plain read; a layer mapping reads them as outlines owned by their part.
//! Field evidence: our components and feature-sweep Circuit JSON fixtures.
use super::*;
use board_model::LayerPurpose;

/// The pen the outlines are drawn with, in mm: Circuit JSON gives a courtyard none.
const PEN: f64 = 0.1;
/// The note for courtyards a read leaves out, after their count.
pub(super) const LEFT_OUT: &str = "courtyards (not part of the board model)";

pub(super) struct Courtyard<'a> {
    pub(super) side: Side,
    pub(super) contour: Contour,
    owner: Option<&'a str>,
}

pub(super) fn name(side: Side) -> &'static str {
    match side {
        Side::Top => "courtyard-top",
        Side::Bottom => "courtyard-bottom",
    }
}

fn is_courtyard(e: &Value) -> bool {
    matches!(
        text(e, "type"),
        Some(
            "pcb_courtyard_rect"
                | "pcb_courtyard_outline"
                | "pcb_courtyard_circle"
                | "pcb_courtyard_polygon"
                | "pcb_courtyard_pill"
        )
    )
}

/// The closed outline of a courtyard shape our boards show; `None` for another shape or an
/// unusable field.
fn contour(e: &Value) -> Option<Contour> {
    match text(e, "type")? {
        "pcb_courtyard_rect" => {
            let (w, h) = (length(e, "width")?, length(e, "height")?);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let turn = angle(e, "ccw_rotation").unwrap_or(0.0);
            Some(rect(point(e, "center")?, w, h, turn, 0.0))
        }
        "pcb_courtyard_circle" => {
            let radius = length(e, "radius")?;
            if radius <= 0.0 {
                return None;
            }
            Some(circle(point(e, "center")?, radius))
        }
        "pcb_courtyard_outline" => {
            let mut p = points(e, "outline")?;
            // tscircuit repeats points; a repeat would be an edge of no length.
            p.dedup();
            if p.len() > 1 && p.first() == p.last() {
                p.pop();
            }
            // Two points are one straight edge, which there and back would draw twice.
            if let [from, to] = *p.as_slice() {
                let segments = vec![Segment::Line { from, to }];
                return Some(Contour { segments });
            }
            (p.len() >= 3).then(|| polygon(&p))
        }
        "pcb_courtyard_polygon" => {
            let p = points(e, "points")?;
            (p.len() >= 3).then(|| polygon(&p))
        }
        _ => None,
    }
}

/// The courtyards that can be read, and the number of courtyard elements.
pub(super) fn read(elements: &[Value]) -> (Vec<Courtyard<'_>>, usize) {
    let names: BTreeMap<_, _> = elements
        .iter()
        .filter(|e| text(e, "type") == Some("source_component"))
        .filter_map(|e| Some((text(e, "source_component_id")?, text(e, "name")?)))
        .collect();
    let owners: BTreeMap<_, _> = elements
        .iter()
        .filter(|e| text(e, "type") == Some("pcb_component"))
        .filter_map(|e| {
            Some((
                text(e, "pcb_component_id")?,
                *names.get(text(e, "source_component_id")?)?,
            ))
        })
        .collect();
    let mut total = 0usize;
    let mut found = Vec::new();
    for e in elements.iter().filter(|e| is_courtyard(e)) {
        total = total.saturating_add(1);
        let side = match layer_name(e) {
            Some("top") => Side::Top,
            Some("bottom") => Side::Bottom,
            _ => continue,
        };
        if let Some(contour) = contour(e) {
            found.push(Courtyard {
                side,
                contour,
                owner: text(e, "pcb_component_id").and_then(|id| owners.get(id).copied()),
            });
        }
    }
    (found, total)
}

/// Adds a left-out layer for each side that has courtyards, with their outlines, for a layer
/// mapping to resolve. The layers follow all others, so no earlier layer index changes.
pub(super) fn add(
    layers: &mut Vec<Layer>,
    graphics: &mut Vec<Graphic>,
    found: &[Courtyard<'_>],
    copied: &mut NameCopies,
) -> Result<(), ReadError> {
    for side in [Side::Top, Side::Bottom] {
        let index = layers.len();
        let mut used = false;
        for courtyard in found.iter().filter(|c| c.side == side) {
            used = true;
            copied.add(
                courtyard.owner.unwrap_or_default(),
                courtyard.contour.segments.len().saturating_add(1),
            )?;
            let owner = courtyard.owner.map(str::to_string);
            graphics.extend(courtyard.contour.segments.iter().map(|s| match *s {
                Segment::Line { from, to } => Graphic::Line {
                    layer: index,
                    from,
                    to,
                    width: PEN,
                    owner: owner.clone(),
                },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    ..
                } => Graphic::Arc {
                    layer: index,
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    width: PEN,
                    owner: owner.clone(),
                },
            }));
        }
        if used {
            layers.push(Layer {
                name: name(side).into(),
                kind: LayerKind::Other,
                side: Some(side),
                position: None,
                purpose: Some(LayerPurpose::Courtyard),
                pair: None,
                counts: None,
            });
        }
    }
    Ok(())
}

/// After a mapping, counts only the courtyards it did not draw.
pub(super) fn recount(out: &mut ReadOutcome, found: &[Courtyard<'_>], total: usize) {
    let drawn = found
        .iter()
        .filter(|c| {
            out.board
                .layers
                .iter()
                .any(|l| l.name == name(c.side) && l.kind != LayerKind::Other)
        })
        .count();
    if drawn == 0 {
        return;
    }
    out.notes
        .retain(|n| n.severity != Severity::Dropped || !n.message.ends_with(LEFT_OUT));
    let left = total.saturating_sub(drawn);
    if left > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{left} {LEFT_OUT}"),
        });
    }
    out.notes.push(Note {
        severity: Severity::Info,
        message: format!("{drawn} courtyard outline(s) read, drawn with a {PEN} mm line"),
    });
}
