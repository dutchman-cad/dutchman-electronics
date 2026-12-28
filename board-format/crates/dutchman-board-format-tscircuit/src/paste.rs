//! The solder paste of a pad, from the vendored `pcb_solder_paste.ts`. Paste is a margin
//! around the copper, or an opening of its own shape. A margin moves every edge of the pad by its
//! length: a rounded corner's radius changes by the margin, and a sharp corner stays sharp.
use super::growth::Growth;
use super::surface::{self, Face};
use super::{corners, loss, one_turn, pieces, polygon, shapes, SAME_POINT};
use dutchman_board_core::{not_written, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};

/// A polygon with more corners than this gets no margin, which bounds the work.
const MOST_CORNERS: usize = 2000;

/// The fields that give one paste element its shape, and the corners of a polygon, which are not in
/// the fields: as JSON values they would take many times the room of their text.
pub(super) type Drawn = (Value, Vec<Point>);

/// The paste of one face of a pad.
pub(super) enum Paste {
    None,
    /// The paste is the copper of the polygon pads, so each of them gets its own.
    Copper,
    /// The paste of the whole face, one entry for each of its elements.
    Whole(Vec<Drawn>),
}

impl Paste {
    /// Writes the paste elements that follow the pad element `pad`, which is piece `piece` of its
    /// face and has these corners.
    pub(super) fn write(
        &self,
        (pad, corners): (&Value, &[Point]),
        piece: usize,
        out: &mut Vec<Value>,
        growth: &mut Growth,
    ) -> Result<(), Refusal> {
        let copper;
        let shapes: &[Drawn] = match self {
            Paste::Copper => {
                copper = [(json!({"shape":"polygon","points":[]}), corners.to_vec())];
                &copper
            }
            Paste::Whole(shapes) if piece == 0 => shapes,
            _ => &[],
        };
        let Some(id) = pad.get("pcb_smtpad_id").and_then(Value::as_str) else {
            return Ok(());
        };
        for (i, (shape, points)) in shapes.iter().enumerate() {
            let mut shape = shape.clone();
            let own = if i == 0 {
                format!("{id}/paste")
            } else {
                format!("{id}/paste/{i}")
            };
            if let Some(fields) = shape.as_object_mut() {
                fields.insert("type".into(), json!("pcb_solder_paste"));
                fields.insert("pcb_solder_paste_id".into(), json!(own));
                fields.insert("pcb_smtpad_id".into(), json!(id));
                for key in ["layer", "pcb_component_id"] {
                    if let Some(value) = pad.get(key) {
                        fields.insert(key.into(), value.clone());
                    }
                }
                push(shape, points, out, growth)?;
            }
        }
        Ok(())
    }
}

/// Writes one element, with the corners of a polygon kept as text.
fn push(
    element: Value,
    corners: &[Point],
    out: &mut Vec<Value>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    if !corners.is_empty() {
        growth.points(out.len(), "points", corners)?;
    }
    out.push(element);
    growth.elements(out)
}

/// Whether this layer is the paste of the top or the bottom.
fn outer_paste(board: &Board, id: &str) -> bool {
    board
        .layers
        .get(id)
        .is_some_and(|l| l.kind == LayerKind::Paste && matches!(l.side, Side::Top | Side::Bottom))
}

/// `stack` without the openings it draws on the paste of the top and the bottom, or `None` when
/// it draws none. `holed` writes them or says why not.
pub(super) fn without_openings(board: &Board, stack: &Padstack) -> Option<Padstack> {
    let opening = |id: &str, shape: &LayerShape| {
        matches!(shape, LayerShape::Shape { .. }) && outer_paste(board, id)
    };
    if !stack.layers.iter().any(|(id, s)| opening(id, s)) {
        return None;
    }
    let mut without = stack.clone();
    without.layers.retain(|id, shape| !opening(id, shape));
    Some(without)
}

/// The paste of a plated pad with a hole (pin in paste), on each face that states it. Each element
/// belongs to the pad's part and to no surface pad. `element` is the ID of the pad's element, and
/// `angle` the pad's turn on the board, where `mirrored` says that the part is on the bottom.
pub(super) fn holed(
    board: &Board,
    stack: &Padstack,
    (on_board, angle, mirrored): (impl Fn(&Point) -> Point, f64, bool),
    (element, owner): (&str, &str),
    (path, notes): (&str, &mut Vec<Note>),
    (growth, work): (&mut Growth, &mut WorkMeter),
    out: &mut Vec<Value>,
) -> Result<(), Refusal> {
    for side in [Side::Top, Side::Bottom] {
        let on = |id: &String, kind: LayerKind| {
            board
                .layers
                .get(id)
                .is_some_and(|l| l.kind == kind && l.side == side)
        };
        let pasted = stack.layers.iter().any(|(id, shape)| {
            matches!(shape, LayerShape::Shape { .. }) && on(id, LayerKind::Paste)
        });
        if !pasted && !stack.margins.keys().any(|id| on(id, LayerKind::Paste)) {
            continue;
        }
        let copper = stack.layers.iter().find_map(|(id, drawn)| match drawn {
            LayerShape::Shape {
                shape,
                offset,
                rotation,
            } if on(id, LayerKind::Copper) => Some((id, shape, *offset, *rotation)),
            _ => None,
        });
        let Some((id, shape, offset, rotation)) = copper else {
            lost(notes, path);
            continue;
        };
        let layer = if (side == Side::Top) != mirrored {
            "top"
        } else {
            "bottom"
        };
        let face = surface::Face {
            id,
            shape,
            layer,
            local: Some(side),
            angle,
        };
        let solder = plan(
            board,
            stack,
            &face,
            (&on_board, mirrored),
            (path, &mut *notes),
            (&mut *growth, &mut *work),
            Some((offset, rotation)),
        )?;
        let Paste::Whole(shapes) = solder else {
            continue;
        };
        for (i, (mut shape, points)) in shapes.into_iter().enumerate() {
            let own = if i == 0 {
                format!("{element}/paste/{layer}")
            } else {
                format!("{element}/paste/{layer}/{i}")
            };
            if let Some(fields) = shape.as_object_mut() {
                fields.insert("type".into(), json!("pcb_solder_paste"));
                fields.insert("pcb_solder_paste_id".into(), json!(own));
                fields.insert("layer".into(), json!(layer));
                fields.insert("pcb_component_id".into(), json!(owner));
                push(shape, &points, out, growth)?;
            }
        }
    }
    // A margin on paste of neither the top nor the bottom has no face to be written on.
    for (id, margin) in &stack.margins {
        let beside = board.layers.get(id).is_some_and(|l| {
            l.kind == LayerKind::Paste && !matches!(l.side, Side::Top | Side::Bottom)
        });
        // The rule of the board says nothing about such a layer.
        if beside && margin.inherited_from != Some(Inheritance::BoardRule) {
            loss(notes, &object_path(path, "padstack/margins", id));
        }
    }
    Ok(())
}

/// Notes that the paste of a pad is not written. What the document says about paste is among the
/// layers and the margins of the padstack.
fn lost(notes: &mut Vec<Note>, path: &str) {
    let message = not_written("the Circuit JSON file", &format!("{path}/paste"));
    notes.push(
        Note::new("target.feature_dropped", Stage::Encode, message)
            .with_path(format!("{path}/padstack")),
    );
}

/// What the document says about the paste of a face on one paste layer.
#[derive(PartialEq)]
enum Stated<'s> {
    Margin(f64),
    /// An opening of its own shape, with its offset and rotation in the pad's frame.
    Opening(&'s Shape, Point, f64),
}

/// What each paste layer of the face says, with a note for what we cannot write. A layer that says
/// nothing, or that the pad has no paste, is not in the list.
fn stated<'s>(
    board: &Board,
    stack: &'s Padstack,
    face: &Face,
    copper_at: (Point, f64),
    path: &str,
    notes: &mut Vec<Note>,
) -> Vec<Stated<'s>> {
    let on_face = |id: &str| {
        board
            .layers
            .get(id)
            .is_some_and(|l| l.kind == LayerKind::Paste && Some(l.side) == face.local)
    };
    let mut all: Vec<Stated> = Vec::new();
    for (id, drawn) in stack.layers.iter().filter(|(id, _)| on_face(id)) {
        let LayerShape::Shape {
            shape,
            offset,
            rotation,
        } = drawn
        else {
            continue;
        };
        // A drawn opening is the paste, so a margin of the pad's own beside it is not applied.
        let own = stack.margins.get(id).is_some_and(|m| {
            m.inherited_from != Some(Inheritance::BoardRule)
                && [m.absolute, m.ratio]
                    .iter()
                    .any(|v| v.is_some_and(|v| v != 0.0))
        });
        if own {
            loss(notes, &object_path(path, "padstack/margins", id));
        }
        let copper = shape == face.shape && (*offset, *rotation) == copper_at;
        all.push(if copper {
            Stated::Margin(0.0)
        } else {
            Stated::Opening(shape, *offset, *rotation)
        });
    }
    let mut unknown = false;
    for (id, margin) in stack.margins.iter().filter(|(id, _)| on_face(id)) {
        if stack.layers.contains_key(id) {
            continue;
        }
        // The neutral model does not say which length of a pad a ratio is a share of.
        match (margin.absolute, margin.ratio) {
            (absolute, ratio)
                if (absolute.is_some() || ratio.is_some()) && ratio.is_none_or(|r| r == 0.0) =>
            {
                all.push(Stated::Margin(absolute.unwrap_or(0.0)));
            }
            _ => unknown = true,
        }
    }
    if unknown {
        lost(notes, path);
    }
    // Two layers that say the same are one paste. Only neighbors are compared, which is fast.
    all.dedup();
    all
}

/// The paste on one face. `on_board` places a point of the pad's frame, and `mirrored` says that
/// the part is on the bottom. Paste that shrinks to nothing is not written, and paste that we
/// cannot work out gets a note. A pad with a hole gives the offset and rotation of its copper on
/// this face as `holed`, and its paste is always shapes of its own.
pub(super) fn plan(
    board: &Board,
    stack: &Padstack,
    face: &Face,
    (on_board, mirrored): (impl Fn(&Point) -> Point, bool),
    (path, notes): (&str, &mut Vec<Note>),
    (growth, work): (&mut Growth, &mut WorkMeter),
    holed: Option<(Point, f64)>,
) -> Result<Paste, Refusal> {
    let layers = stack.layers.len().saturating_add(stack.margins.len());
    work.spend(layers as u64)?;
    let all = stated(board, stack, face, holed.unwrap_or_default(), path, notes);
    let at = format!("{path}/padstack");
    let alone = all.len() == 1;
    let (mut drawn, mut unknown) = (Vec::new(), false);
    for one in all {
        let place = (&on_board, mirrored);
        let told = (at.as_str(), &mut *notes);
        let limits = (&mut *growth, &mut *work);
        match layer((one, alone), face, place, told, limits, holed)? {
            Some(Paste::None) => {}
            Some(Paste::Copper) => return Ok(Paste::Copper),
            Some(Paste::Whole(shapes)) => drawn.extend(shapes),
            None => unknown = true,
        }
    }
    // One note for the face, on however many layers.
    if unknown {
        lost(notes, path);
    }
    Ok(if drawn.is_empty() {
        Paste::None
    } else {
        Paste::Whole(drawn)
    })
}

/// The paste of one paste layer of a face, or `None` when we cannot work it out. Only the paste
/// that is `alone` on its face can be the copper of the polygon pads.
fn layer(
    (stated, alone): (Stated, bool),
    face: &Face,
    (on_board, mirrored): (impl Fn(&Point) -> Point, bool),
    (at, notes): (&str, &mut Vec<Note>),
    (growth, work): (&mut Growth, &mut WorkMeter),
    holed: Option<(Point, f64)>,
) -> Result<Option<Paste>, Refusal> {
    let (at_copper, turned) = holed.unwrap_or_default();
    let (shape, offset, rotation) = match stated {
        Stated::Margin(margin) => {
            let fields = match face.shape {
                Shape::Circle { .. } | Shape::Rectangle { .. } | Shape::Oval { .. } => true,
                Shape::RoundedRectangle { corners, .. } => {
                    corners.as_ref().is_none_or(|c| c.len() == 4)
                }
                _ => false,
            };
            let own = holed.is_some() || !alone;
            if margin == 0.0 && !fields && !own {
                return Ok(Some(Paste::Copper));
            }
            // A drawn shape without a margin is kept as it is.
            let grew = if margin == 0.0 && own {
                Grown::Shape(face.shape.clone())
            } else {
                grown(face.shape, margin, work)?
            };
            match grew {
                Grown::Nothing => return Ok(Some(Paste::None)),
                Grown::Shape(shape) => (shape, at_copper, turned),
                Grown::Unknown => return Ok(None),
            }
        }
        Stated::Opening(shape, offset, rotation) => (shape.clone(), offset, rotation),
    };
    let center = on_board(&offset);
    let sign = if mirrored { -1.0 } else { 1.0 };
    let angle = one_turn(face.angle, sign * rotation);
    let circle =
        |diameter: f64| json!({"shape":"circle","radius":diameter/2.0,"x":center.x,"y":center.y});
    // A shape with fields of its own has no corners.
    let plain = |fields: Value| Ok(Some(Paste::Whole(vec![(fields, Vec::new())])));
    let rectangle = |width: f64, height: f64| json!({"shape":"rotated_rect","width":width,"height":height,"ccw_rotation":angle,"x":center.x,"y":center.y});
    let pill = |width: f64, height: f64| json!({"shape":"rotated_pill","width":width,"height":height,"radius":width.min(height)/2.0,"ccw_rotation":angle,"x":center.x,"y":center.y});
    match &shape {
        Shape::Circle { diameter } => return plain(circle(*diameter)),
        Shape::Rectangle { width, height } => {
            return plain(rectangle(*width, *height));
        }
        Shape::Oval { width, height } => return plain(pill(*width, *height)),
        Shape::RoundedRectangle {
            width,
            height,
            corner_radius,
            corner_radius_ratio,
            corners,
        } => {
            let half = width.min(*height) / 2.0;
            let radius =
                corner_radius.or_else(|| corner_radius_ratio.map(|r| r * width.min(*height)));
            if let Some(radius) = radius {
                if radius <= SAME_POINT || corners.as_ref().is_some_and(|c| c.is_empty()) {
                    return plain(rectangle(*width, *height));
                }
                if corners.as_ref().is_none_or(|c| c.len() == 4) {
                    let element = if radius >= half - SAME_POINT {
                        pill(*width, *height)
                    } else {
                        let mut element = rectangle(*width, *height);
                        super::areas::set(&mut element, "corner_radius", json!(radius));
                        element
                    };
                    return plain(element);
                }
            }
        }
        _ => {}
    }
    // Every other shape is one polygon for each of its pieces.
    let Some(drawing) = pieces::drawing(&shape, at, notes, (growth, work))? else {
        return Ok(None);
    };
    notes.extend(drawing.chords);
    let (sin, cos) = (rotation % 360.0).to_radians().sin_cos();
    let place = |p: &Point| {
        on_board(&Point::new(
            p.x * cos - p.y * sin + offset.x,
            p.x * sin + p.y * cos + offset.y,
        ))
    };
    let elements = drawing.pieces.iter().map(|points| {
        let points: Vec<_> = points.iter().map(&place).collect();
        (json!({"shape":"polygon","points":[]}), points)
    });
    Ok(Some(Paste::Whole(elements.collect())))
}

/// A pad's shape with a margin around it.
enum Grown {
    Nothing,
    Shape(Shape),
    Unknown,
}

fn grown(shape: &Shape, margin: f64, work: &mut WorkMeter) -> Result<Grown, Refusal> {
    let size = |width: f64, height: f64| {
        let size = (width + 2.0 * margin, height + 2.0 * margin);
        (size.0 > SAME_POINT && size.1 > SAME_POINT).then_some(size)
    };
    Ok(match shape {
        Shape::Circle { diameter } => match size(*diameter, *diameter) {
            Some((diameter, _)) => Grown::Shape(Shape::Circle { diameter }),
            None => Grown::Nothing,
        },
        Shape::Rectangle { width, height } => match size(*width, *height) {
            Some((width, height)) => Grown::Shape(Shape::Rectangle { width, height }),
            None => Grown::Nothing,
        },
        Shape::Oval { width, height } => match size(*width, *height) {
            Some((width, height)) => Grown::Shape(Shape::Oval { width, height }),
            None => Grown::Nothing,
        },
        Shape::RoundedRectangle {
            width,
            height,
            corner_radius,
            corner_radius_ratio,
            corners,
        } => {
            let shorter = width.min(*height);
            let radius = corner_radius.or_else(|| corner_radius_ratio.map(|r| r * shorter));
            match (size(*width, *height), radius) {
                (None, _) => Grown::Nothing,
                (Some(_), None) => Grown::Unknown,
                (Some((width, height)), Some(radius)) => {
                    let radius = radius.min(shorter / 2.0);
                    // A sharp corner stays sharp, and a radius does not go below zero.
                    let radius = if radius > SAME_POINT {
                        (radius + margin).max(0.0)
                    } else {
                        0.0
                    };
                    Grown::Shape(Shape::RoundedRectangle {
                        width,
                        height,
                        corner_radius: Some(radius.min(width.min(height) / 2.0)),
                        corner_radius_ratio: None,
                        corners: corners.clone(),
                    })
                }
            }
        }
        // Two cuts that meet on one side: the copper is not written either.
        Shape::ChamferedRectangle {
            width,
            height,
            chamfer,
            ..
        } if *chamfer > width.min(*height) / 2.0 => Grown::Unknown,
        Shape::ChamferedRectangle { .. } | Shape::Trapezoid { .. } => {
            match shapes::paths(shape).first().and_then(|p| polygon(p)) {
                Some(points) => offset(&points, margin, work)?,
                None => Grown::Unknown,
            }
        }
        _ => match corners(shape) {
            Some(points) => offset(&points, margin, work)?,
            None => Grown::Unknown,
        },
    })
}

/// The way from one point to another, one long.
fn direction(a: Point, b: Point) -> (f64, f64) {
    let length = a.distance(b);
    ((b.x - a.x) / length, (b.y - a.y) / length)
}

/// The corners of a closed contour without repeated ones and those in the middle of a straight
/// side.
fn simplified(points: &[Point]) -> Vec<Point> {
    let mut ring = points.to_vec();
    ring.dedup_by(|a, b| a.distance(*b) <= SAME_POINT);
    if matches!((ring.first(), ring.last()), (Some(a), Some(b)) if ring.len() > 1 && a.distance(*b) <= SAME_POINT)
    {
        ring.pop();
    }
    let before = ring.iter().cycle().skip(ring.len().saturating_sub(1));
    let after = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(before.zip(after))
        .filter(|(p, (a, b))| {
            let (u, v) = (direction(**a, **p), direction(**p, **b));
            (u.0 * v.1 - u.1 * v.0).abs() > 1e-9 || u.0 * v.0 + u.1 * v.1 < 0.0
        })
        .map(|(p, _)| *p)
        .collect()
}

fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let ends = ring.iter().cycle().skip(1);
    ring.iter().zip(ends).map(|(a, b)| (*a, *b))
}

/// Whether two segments cross or touch.
fn meet((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let apart = a.x.max(b.x) < c.x.min(d.x)
        || c.x.max(d.x) < a.x.min(b.x)
        || a.y.max(b.y) < c.y.min(d.y)
        || c.y.max(d.y) < a.y.min(b.y);
    !apart && side(c, d, a) * side(c, d, b) <= 0.0 && side(a, b, c) * side(a, b, d) <= 0.0
}

/// The part of a convex contour that lies at least `inset` inside the line through `a` and `b`,
/// which has the contour on its left.
fn clipped(ring: &[Point], (a, b): (Point, Point), inset: f64) -> Vec<Point> {
    let (dx, dy) = direction(a, b);
    let out = |p: Point| (p.x - a.x) * dy - (p.y - a.y) * dx + inset;
    let mut kept = Vec::new();
    for (p, q) in edges(ring) {
        let (from, to) = (out(p), out(q));
        if from <= 0.0 {
            kept.push(p);
        }
        if (from < 0.0 && to > 0.0) || (from > 0.0 && to < 0.0) {
            let t = from / (from - to);
            kept.push(Point::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t));
        }
    }
    kept
}

/// The polygon whose edges lie `margin` outside those of this one, or inside when it is negative.
/// The corners are where the moved edges meet. It is exact, or `Unknown`: a contour that is not
/// convex may only keep all of its edges.
fn offset(points: &[Point], margin: f64, work: &mut WorkMeter) -> Result<Grown, Refusal> {
    if points.len() > MOST_CORNERS {
        return Ok(Grown::Unknown);
    }
    let count = points.len() as u64;
    work.spend(count.saturating_mul(count).saturating_add(1))?;
    let mut ring = simplified(points);
    if ring.len() < 3 {
        return Ok(Grown::Unknown);
    }
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let bounds = Bounds::around(ring.iter().copied());
    let narrow = bounds.right - bounds.left + 2.0 * margin <= SAME_POINT
        || bounds.top - bounds.bottom + 2.0 * margin <= SAME_POINT;
    if narrow {
        return Ok(Grown::Nothing);
    }
    let ways: Vec<_> = edges(&ring).map(|(a, b)| direction(a, b)).collect();
    let before = ways.iter().cycle().skip(ways.len().saturating_sub(1));
    let convex = before
        .clone()
        .zip(&ways)
        .all(|(u, v)| u.0 * v.1 - u.1 * v.0 > 0.0);
    if convex && margin < 0.0 {
        let mut left = ring.clone();
        for edge in edges(&ring) {
            work.spend(left.len() as u64 + 1)?;
            left = clipped(&left, edge, -margin);
        }
        left.dedup_by(|a, b| a.distance(*b) <= SAME_POINT);
        let left = simplified(&left);
        return Ok(if left.len() < 3 || signed_area(&left) <= pieces::NO_AREA {
            Grown::Nothing
        } else {
            Grown::Shape(Shape::Polygon { points: left })
        });
    }
    let mut moved = Vec::new();
    for (p, (u, v)) in ring.iter().zip(before.zip(&ways)) {
        // The outward normals of the two edges are (u.1, -u.0) and (v.1, -v.0).
        let spread = 1.0 + u.0 * v.0 + u.1 * v.1;
        if spread < 1e-6 {
            return Ok(Grown::Unknown);
        }
        let far = margin / spread;
        moved.push(Point::new(p.x + far * (u.1 + v.1), p.y - far * (u.0 + v.0)));
    }
    let kept = edges(&moved)
        .zip(&ways)
        .all(|((a, b), way)| (b.x - a.x) * way.0 + (b.y - a.y) * way.1 > SAME_POINT);
    if !kept || signed_area(&moved) <= pieces::NO_AREA {
        return Ok(Grown::Unknown);
    }
    let last = moved.len().saturating_sub(1);
    for (i, a) in edges(&moved).enumerate() {
        // Edges next to each other share a corner.
        let others = edges(&moved).enumerate().skip(i.saturating_add(2));
        for (j, b) in others {
            if !(i == 0 && j == last) && meet(a, b) {
                return Ok(Grown::Unknown);
            }
        }
    }
    Ok(Grown::Shape(Shape::Polygon { points: moved }))
}
