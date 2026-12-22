//! Silkscreen drawings, from the vendored `pcb_silkscreen_line.ts`, `pcb_silkscreen_path.ts`,
//! `pcb_silkscreen_circle.ts`, and `pcb_silkscreen_rect.ts`. None of them has a field for a hole,
//! so a filled area with holes becomes filled rectangles that share their sides.
use super::growth::Growth;
use super::{arc_points, extras, full_circle, layer, loss, polygon, serialized, SAME_POINT};
use dutchman_board_core::{Note, Refusal, RefusalKind, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::json;

/// The most corners of a filled area with holes that we cut into rectangles.
const MOST_CORNERS: usize = 2_000;
/// The most rectangles that one filled area with holes becomes.
const MOST_RECTANGLES: usize = 1_024;

const STROKED: &str = "A filled area with holes and a stroke was left out: we write the fill \
    of an area with holes only when it has no stroke";
const NOT_SQUARE: &str = "Circuit JSON fills only rectangles and circles, and neither has a hole. \
    Rectangles cover an area exactly only when all its edges are straight and parallel or square \
    to one another, so this filled area with holes was left out";
const TOO_LARGE: &str = "A filled area with holes was left out: it has more than 2,000 corners, \
    or needs more than 1,024 rectangles";
const UNJOINED: &str = "A filled area with holes was left out: we cannot join its contours into \
    pieces of material";
const EMPTY: &str = "A filled area was left out: its holes leave nothing of it to fill";

/// Writes the drawings of the silkscreen layers. A drawing on another layer gets a note.
pub(super) fn graphics(
    b: &Board,
    (bp, parts): (&str, &super::Parts),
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
        let owner = parts.of(g.owner.as_ref());
        let start = out.len();
        let holed = match &g.geometry {
            GraphicGeometry::Area { region } if g.filled == Some(true) => {
                Some(region).filter(|r| !r.holes.is_empty())
            }
            _ => None,
        };
        let lost = match (side, holed) {
            (Some(side), Some(region)) => {
                if let Some(why) = around_holes(g, region, side, &path, out, work)? {
                    notes.push(
                        Note::new("target.feature_dropped", Stage::Encode, why).with_path(&path),
                    );
                    continue;
                }
                Some(Vec::new())
            }
            (Some(side), None) => graphic(g, side, &path, out, notes, work, growth)?,
            (None, _) => None,
        };
        let Some(lost) = lost else {
            loss(notes, &path);
            continue;
        };
        for element in out.iter_mut().skip(start) {
            if let Some(fields) = element.as_object_mut() {
                fields.insert("pcb_component_id".into(), json!(owner.unwrap_or("")));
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

/// Writes a filled area with holes as filled rectangles without a stroke. Returns why nothing was
/// written, or `None` when the rectangles are written.
fn around_holes(
    g: &Graphic,
    region: &Region,
    l: &str,
    path: &str,
    out: &mut Vec<serde_json::Value>,
    work: &mut WorkMeter,
) -> Result<Option<&'static str>, Refusal> {
    if g.stroke.as_ref().is_some_and(|s| s.width > 0.0) {
        return Ok(Some(STROKED));
    }
    let paths: Vec<_> = std::iter::once(&region.outer)
        .chain(&region.holes)
        .collect();
    let corners = paths
        .iter()
        .fold(0usize, |sum, p| sum.saturating_add(p.len()));
    if corners > MOST_CORNERS {
        return Ok(Some(TOO_LARGE));
    }
    work.spend(corners as u64)?;
    let Some(mut contours) = paths
        .iter()
        .map(|p| polygon(p))
        .collect::<Option<Vec<Vec<Point>>>>()
    else {
        return Ok(Some(NOT_SQUARE));
    };
    // The turn of the first edge, from -45 to 45 degrees. All edges must go with it or across it.
    let first = contours.first().and_then(|outer| {
        let mut ends = outer.iter().zip(outer.iter().skip(1));
        ends.find(|(a, b)| a.distance(**b) > SAME_POINT)
    });
    let Some((a, b)) = first else {
        return Ok(Some(NOT_SQUARE));
    };
    let angle = (b.y - a.y).atan2(b.x - a.x).to_degrees();
    let mut turn = angle - 90.0 * (angle / 90.0).round();
    if turn.abs() <= 1e-9 {
        turn = 0.0;
    } else {
        for point in contours.iter_mut().flatten() {
            *point = turned(*point, -turn);
        }
    }
    let square = contours.iter().all(|c| {
        let mut ends = c.iter().zip(c.iter().cycle().skip(1));
        ends.all(|(a, b)| (a.x - b.x).abs() <= SAME_POINT || (a.y - b.y).abs() <= SAME_POINT)
    });
    if !square {
        return Ok(Some(NOT_SQUARE));
    }
    let Some(pieces) = merge_contours(&contours, region.fill_rule, work)? else {
        return Ok(Some(UNJOINED));
    };
    let mut boxes = Vec::new();
    for piece in &pieces {
        let rings: Vec<&[Point]> = std::iter::once(&piece.outer)
            .chain(&piece.holes)
            .filter_map(|ring| match ring {
                MergedRing::Input(i) => contours.get(*i).map(Vec::as_slice),
                MergedRing::Traced(points) => Some(points.as_slice()),
            })
            .collect();
        if !cut(&rings, &mut boxes, work)? {
            return Ok(Some(TOO_LARGE));
        }
    }
    if boxes.is_empty() {
        return Ok(Some(EMPTY));
    }
    for (i, [left, bottom, right, top]) in boxes.into_iter().enumerate() {
        let middle = Point::new((left + right) / 2.0, (bottom + top) / 2.0);
        let center = if turn == 0.0 {
            middle
        } else {
            turned(middle, turn)
        };
        let mut e = json!({"type":"pcb_silkscreen_rect","pcb_silkscreen_rect_id":format!("{path}/{i}"),"pcb_component_id":"","layer":l,"center":center,"width":right - left,"height":top - bottom,"stroke_width":0.0,"has_stroke":false,"is_filled":true});
        if let Some(fields) = e.as_object_mut().filter(|_| turn != 0.0) {
            fields.insert("ccw_rotation".into(), json!(turn));
        }
        out.push(e);
    }
    Ok(None)
}

/// A point turned around the origin, counterclockwise.
fn turned(p: Point, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos)
}

/// Cuts one piece of material, with level and plumb edges only, at the height of every corner,
/// and adds the rectangles as `[left, bottom, right, top]`. Rectangles with the same sides that
/// lie on one another are one. `false` when there are too many.
fn cut(
    rings: &[&[Point]],
    boxes: &mut Vec<[f64; 4]>,
    work: &mut WorkMeter,
) -> Result<bool, Refusal> {
    let mut levels: Vec<f64> = rings.iter().flat_map(|r| r.iter()).map(|p| p.y).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= SAME_POINT);
    // Each plumb edge, as its place and its lower and upper end.
    let mut sides = Vec::new();
    for ring in rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if (a.y - b.y).abs() > SAME_POINT && (a.x - b.x).abs() < (a.y - b.y).abs() {
                sides.push((a.x, a.y.min(b.y), a.y.max(b.y)));
            }
        }
    }
    // The rectangles that reach the level we are at, and may go on.
    let mut open: Vec<[f64; 4]> = Vec::new();
    for (&bottom, &top) in levels.iter().zip(levels.iter().skip(1)) {
        work.spend(sides.len() as u64 + 1)?;
        let middle = (bottom + top) / 2.0;
        let mut at: Vec<f64> = sides
            .iter()
            .filter(|(_, low, high)| *low < middle && middle < *high)
            .map(|side| side.0)
            .collect();
        at.sort_by(f64::total_cmp);
        let mut next = Vec::new();
        // Material lies between the first and second side, the third and fourth, and so on.
        for pair in at.chunks_exact(2) {
            let &[left, right] = pair else {
                continue;
            };
            if right - left <= SAME_POINT {
                continue;
            }
            work.spend(open.len() as u64 + 1)?;
            let same = |r: &[f64; 4]| {
                (r[0] - left).abs() <= SAME_POINT && (r[2] - right).abs() <= SAME_POINT
            };
            next.push(match open.iter().position(same) {
                Some(i) => {
                    let [x0, y0, x1, _] = open.swap_remove(i);
                    [x0, y0, x1, top]
                }
                None => [left, bottom, right, top],
            });
        }
        boxes.append(&mut open);
        open = next;
        if boxes.len().saturating_add(open.len()) > MOST_RECTANGLES {
            return Ok(false);
        }
    }
    boxes.append(&mut open);
    Ok(true)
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
