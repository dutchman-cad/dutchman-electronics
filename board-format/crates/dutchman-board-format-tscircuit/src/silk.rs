//! Silkscreen drawings, from the vendored `pcb_silkscreen_line.ts`, `pcb_silkscreen_path.ts`,
//! `pcb_silkscreen_circle.ts`, and `pcb_silkscreen_rect.ts`.
use super::growth::Growth;
use super::{arc_points, extras, full_circle, layer, loss, polygon, serialized};
use dutchman_board_core::{Note, Refusal, RefusalKind, WorkMeter};
use dutchman_board_model::*;
use serde_json::json;

/// Writes the drawings of the silkscreen layers. A drawing on another layer gets a note.
pub(super) fn graphics(
    b: &Board,
    bp: &str,
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    work: &mut WorkMeter,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    for (id, g) in &b.graphics {
        growth.check(out, notes)?;
        let path = format!("{bp}/graphics/{id}");
        let silk = b
            .layers
            .get(&g.layer)
            .is_some_and(|l| l.kind == LayerKind::Silkscreen);
        let side = layer(b, &g.layer).filter(|_| silk);
        let drawn = match side {
            Some(side) => graphic(g, side, &path, out, notes, work, growth)?,
            None => false,
        };
        if !drawn || !one_ink(g) {
            loss(notes, &path);
            continue;
        }
        extras(
            &serialized(g),
            &["layer", "geometry", "stroke", "filled"],
            &path,
            notes,
        );
        let style = g.stroke.as_ref().and_then(|s| s.style);
        if matches!(style, Some(StrokeStyle::Dashed | StrokeStyle::Dotted)) {
            loss(notes, &format!("{path}/stroke/style"));
        }
    }
    Ok(())
}

/// Whether a drawing is either a line of known width or a filled area. An area that is both, or
/// does not say whether it is filled, has more to it than the elements say.
fn one_ink(g: &Graphic) -> bool {
    let line = matches!(g.geometry, GraphicGeometry::Path { .. });
    match g.filled {
        Some(filled) => filled != g.stroke.is_some(),
        None => line && g.stroke.is_some(),
    }
}

/// Writes one drawing. Returns whether every piece of it was written with its ink.
fn graphic(
    g: &Graphic,
    l: &str,
    path: &str,
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    work: &mut WorkMeter,
    growth: &mut Growth,
) -> Result<bool, Refusal> {
    let (segments, area) = match &g.geometry {
        GraphicGeometry::Path { path } => (path, false),
        GraphicGeometry::Area { region } if region.holes.is_empty() => (&region.outer, true),
        _ => return Ok(false),
    };
    let filled = g.filled == Some(true);
    let width = g.stroke.as_ref().map_or(0.0, |s| s.width);
    if let Some((center, radius)) = full_circle(segments) {
        out.push(json!({"type":"pcb_silkscreen_circle","pcb_silkscreen_circle_id":path,"pcb_component_id":"","layer":l,"center":center,"radius":radius,"stroke_width":width,"is_filled":filled}));
        return Ok(true);
    }
    if let Some(points) = polygon(segments).filter(|p| p.len() == 4 && area) {
        let minx = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let maxx = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let miny = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let maxy = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        let upright = points
            .iter()
            .all(|p| (p.x == minx || p.x == maxx) && (p.y == miny || p.y == maxy));
        if upright {
            out.push(json!({"type":"pcb_silkscreen_rect","pcb_silkscreen_rect_id":path,"pcb_component_id":"","layer":l,"center":{"x":(minx+maxx)/2.0,"y":(miny+maxy)/2.0},"width":maxx-minx,"height":maxy-miny,"stroke_width":width,"has_stroke":g.stroke.is_some(),"is_filled":filled}));
        }
        return Ok(upright);
    }
    let straight = |s: &CurveUse| matches!(s.curve, Curve::Line { .. });
    if segments.len() > 1 && segments.iter().all(straight) {
        // Separate runs preserve disconnected paths without inventing joins.
        let mut whole = !filled;
        for (i, s) in segments.iter().enumerate() {
            if let Some((a, b)) = s.endpoints() {
                out.push(json!({"type":"pcb_silkscreen_path","pcb_silkscreen_path_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"route":[a,b],"stroke_width":width}));
                growth.elements(out)?;
            } else {
                whole = false;
            }
        }
        return Ok(whole);
    }
    let Some(stroke) = g.stroke.as_ref().filter(|_| !area) else {
        return Ok(false);
    };
    let mut whole = !segments.is_empty() && !filled;
    for (i, s) in segments.iter().enumerate() {
        let mut written = false;
        if straight(s) {
            if let Some((a, b)) = s.endpoints() {
                out.push(json!({"type":"pcb_silkscreen_line","pcb_silkscreen_line_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"stroke_width":stroke.width,"x1":a.x,"y1":a.y,"x2":b.x,"y2":b.y}));
                written = true;
            }
        } else if let Curve::Arc { radius, sweep, .. } = s.curve {
            match arc_points(s, radius, sweep, path, notes, work) {
                Ok(route) => {
                    growth.points(out.len(), "route", &route)?;
                    out.push(json!({"type":"pcb_silkscreen_path","pcb_silkscreen_path_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"route":[],"stroke_width":stroke.width}));
                    written = true;
                }
                // Too many chords for one drawing: only this arc is left out.
                Err(e) if e.kind == RefusalKind::Unsupported => {}
                Err(e) => return Err(e),
            }
        }
        whole = whole && written;
        growth.check(out, notes)?;
    }
    Ok(whole)
}
