//! Silkscreen drawings, from the vendored `pcb_silkscreen_line.ts`, `pcb_silkscreen_path.ts`,
//! `pcb_silkscreen_circle.ts`, and `pcb_silkscreen_rect.ts`.
use super::growth::Growth;
use super::{arc_points, extras, full_circle, layer, loss, polygon, serialized, SAME_POINT};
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
        let owner = super::silk_owner(g.owner.as_ref(), bp, out);
        let start = out.len();
        let lost = match side {
            Some(side) => graphic(g, side, &path, out, notes, work, growth)?,
            None => None,
        };
        let Some(lost) = lost else {
            loss(notes, &path);
            continue;
        };
        for element in out.iter_mut().skip(start) {
            if let Some(fields) = element.as_object_mut() {
                fields.insert(
                    "pcb_component_id".into(),
                    json!(owner.as_deref().unwrap_or("")),
                );
            }
        }
        for field in lost {
            loss(notes, &format!("{path}/{field}"));
        }
        extras(
            &serialized(g),
            &["layer", "geometry", "stroke", "filled", "owner"],
            &path,
            notes,
        );
        if g.owner.is_some() && owner.is_none() {
            loss(notes, &format!("{path}/owner"));
        }
        let style = g.stroke.as_ref().and_then(|s| s.style);
        if matches!(style, Some(StrokeStyle::Dashed | StrokeStyle::Dotted)) {
            loss(notes, &format!("{path}/stroke/style"));
        }
    }
    Ok(())
}

/// A rectangle at any turn.
struct Rectangle {
    center: Point,
    width: f64,
    height: f64,
    /// Degrees; `None` for an upright one.
    turn: Option<f64>,
}

/// The rectangle that four corners in order draw.
fn rectangle(corners: &[Point]) -> Option<Rectangle> {
    let &[a, b, c, d] = corners else {
        return None;
    };
    // The diagonals of a parallelogram share their middle, and those of a rectangle are equal.
    let middle = |p: Point, q: Point| Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
    let center = middle(a, c);
    let (width, height) = (a.distance(b), b.distance(c));
    let square = center.distance(middle(b, d)) <= SAME_POINT
        && (a.distance(c) - b.distance(d)).abs() <= SAME_POINT;
    if !square || width <= SAME_POINT || height <= SAME_POINT {
        return None;
    }
    let level = |p: Point, q: Point| (p.y - q.y).abs() <= SAME_POINT;
    let plumb = |p: Point, q: Point| (p.x - q.x).abs() <= SAME_POINT;
    let upright = (level(a, b) && plumb(b, c)) || (plumb(a, b) && level(b, c));
    if upright {
        let (minx, maxx) = (a.x.min(c.x), a.x.max(c.x));
        let (miny, maxy) = (a.y.min(c.y), a.y.max(c.y));
        return Some(Rectangle {
            center: Point::new((minx + maxx) / 2.0, (miny + maxy) / 2.0),
            width: maxx - minx,
            height: maxy - miny,
            turn: None,
        });
    }
    Some(Rectangle {
        center,
        width,
        height,
        turn: Some((b.y - a.y).atan2(b.x - a.x).to_degrees()),
    })
}

/// Writes one drawing. Returns the fields that are left out of what was written, or `None` when
/// nothing was written.
fn graphic(
    g: &Graphic,
    l: &str,
    path: &str,
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    work: &mut WorkMeter,
    growth: &mut Growth,
) -> Result<Option<Vec<String>>, Refusal> {
    let (segments, field) = match &g.geometry {
        GraphicGeometry::Path { path } => (path, "geometry/path"),
        GraphicGeometry::Area { region } if region.holes.is_empty() => {
            (&region.outer, "geometry/region/outer")
        }
        _ => return Ok(None),
    };
    let area = matches!(g.geometry, GraphicGeometry::Area { .. });
    let filled = g.filled == Some(true);
    if g.stroke.is_none() && !filled {
        // Nothing says that it has any ink.
        return Ok(None);
    }
    let mut lost = Vec::new();
    if area && g.filled.is_none() {
        lost.push("filled".to_string());
    }
    let width = g.stroke.as_ref().map_or(0.0, |s| s.width);
    if let Some((center, radius)) = full_circle(segments) {
        out.push(json!({"type":"pcb_silkscreen_circle","pcb_silkscreen_circle_id":path,"pcb_component_id":"","layer":l,"center":center,"radius":radius,"stroke_width":width,"is_filled":filled}));
        // A circle has no `has_stroke`, so a filled one cannot say that its edge has a stroke.
        if filled && g.stroke.is_some() {
            lost.push("stroke".to_string());
        }
        return Ok(Some(lost));
    }
    if let Some(r) = polygon(segments)
        .filter(|_| area)
        .and_then(|points| rectangle(&points))
    {
        let mut e = json!({"type":"pcb_silkscreen_rect","pcb_silkscreen_rect_id":path,"pcb_component_id":"","layer":l,"center":r.center,"width":r.width,"height":r.height,"stroke_width":width,"has_stroke":g.stroke.is_some(),"is_filled":filled});
        if let (Some(turn), Some(fields)) = (r.turn, e.as_object_mut()) {
            fields.insert("ccw_rotation".into(), json!(turn));
        }
        out.push(e);
        return Ok(Some(lost));
    }
    // No other element says that it is filled. Its edge alone is not written: an edge needs a
    // stroke width, and the drawing states none.
    let Some(stroke) = &g.stroke else {
        return Ok(None);
    };
    if filled {
        lost.push("filled".to_string());
    }
    let straight = |s: &CurveUse| matches!(s.curve, Curve::Line { .. });
    // Separate runs preserve disconnected paths without inventing joins.
    let runs = segments.len() > 1 && segments.iter().all(straight);
    let mut written = 0usize;
    for (i, s) in segments.iter().enumerate() {
        let before = out.len();
        if straight(s) {
            if let Some((a, b)) = s.endpoints() {
                out.push(if runs {
                    json!({"type":"pcb_silkscreen_path","pcb_silkscreen_path_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"route":[a,b],"stroke_width":stroke.width})
                } else {
                    json!({"type":"pcb_silkscreen_line","pcb_silkscreen_line_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"stroke_width":stroke.width,"x1":a.x,"y1":a.y,"x2":b.x,"y2":b.y})
                });
            }
        } else if let Curve::Arc { radius, sweep, .. } = s.curve {
            match arc_points(s, radius, sweep, path, notes, work) {
                Ok(route) => {
                    growth.points(out.len(), "route", &route)?;
                    out.push(json!({"type":"pcb_silkscreen_path","pcb_silkscreen_path_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"route":[],"stroke_width":stroke.width}));
                }
                // Too many chords for one drawing: only this arc is left out.
                Err(e) if e.kind == RefusalKind::Unsupported => {}
                Err(e) => return Err(e),
            }
        }
        if out.len() > before {
            written = written.saturating_add(1);
        } else {
            lost.push(format!("{field}/{i}"));
        }
        growth.check(out, notes)?;
    }
    Ok((written > 0).then_some(lost))
}
