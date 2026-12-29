//! Plated pads, from the vendored `pcb_plated_hole.ts`. An element has one shape for all layers.
//! Where one of the pad's shapes lies inside all the others, it is written, and each layer with
//! more copper gets a surface pad over it. A pad that this does not hold still keeps its hole: we
//! write the copper that is right on the most layers, or only the wall of the hole, and a note at
//! each layer that differs.
use super::areas::{odd_quarter, Copper};
use super::common_ring;
use super::growth::Growth;
use super::pieces::{self, NO_AREA};
use super::reach::from_line;
use super::shapes::{paths, sampled, ROUGH};
use super::union::{self, Step};
use super::{corners, full_circle, one_turn, rounded, SAME_POINT};
use dutchman_board_core::{BudgetExceeded, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// How a pad lies on the board.
pub(super) struct Spot<'f> {
    pub(super) at: Point,
    pub(super) angle: f64,
    /// Which way angles of the pad run on the board: -1 for a part on the bottom side.
    pub(super) sign: f64,
    pub(super) on_board: &'f dyn Fn(&Point) -> Point,
}

impl Spot<'_> {
    /// The board angle of something that is turned in the pad.
    fn turned(&self, own: f64) -> f64 {
        one_turn(self.angle, self.sign * own)
    }
}

/// One element for a pad.
pub(super) struct Written {
    pub(super) element: Value,
    /// The entries of the element's `pad_outline`, which is empty in it: as JSON values they would
    /// take many times the room of their text.
    pub(super) outline: Vec<Point>,
    /// The copper the element draws. It is the pad's own shape where that is written as it is.
    pub(super) shape: Shape,
    /// What to say at each layer whose copper differs.
    pub(super) why: BTreeMap<String, String>,
    /// The layers whose copper is larger than the element's and holds all of it. Each is written
    /// as a surface pad over the element.
    pub(super) over: Vec<String>,
}

/// An element for the shape of some of the layers.
struct Held<'s> {
    element: Value,
    outline: Vec<Point>,
    /// The shape on those layers, and how many they are.
    source: &'s Shape,
    count: usize,
    shape: Shape,
    /// The edge of the written copper in the pad's own frame.
    edge: Vec<Point>,
    /// Whether the element draws all of `source` and nothing else.
    exact: bool,
    notes: Vec<Note>,
}

/// A rectangular pad, whose corners may be rounded, around a round hole or a slot.
fn rectangle(
    (width, height): (f64, f64),
    radius: Option<f64>,
    profile: &DrillProfile,
    spot: &Spot,
) -> Option<Value> {
    let angle = spot.angle;
    let mut element = match profile {
        DrillProfile::Round { diameter } => {
            json!({"type":"pcb_plated_hole","shape":"circular_hole_with_rect_pad","hole_shape":"circle","pad_shape":"rect","rect_pad_width":width,"rect_pad_height":height,"hole_diameter":diameter,"hole_offset_x":0,"hole_offset_y":0,"rect_ccw_rotation":angle})
        }
        DrillProfile::Slot {
            width: across,
            length,
            rotation,
        } => {
            json!({"type":"pcb_plated_hole","shape":"rotated_pill_hole_with_rect_pad","hole_shape":"rotated_pill","pad_shape":"rect","rect_pad_width":width,"rect_pad_height":height,"rect_ccw_rotation":angle,"hole_width":length,"hole_height":across,"hole_ccw_rotation":spot.turned(*rotation),"hole_offset_x":0,"hole_offset_y":0})
        }
        _ => return None,
    };
    if let (Some(radius), Some(fields)) = (radius, element.as_object_mut()) {
        fields.insert("rect_border_radius".into(), json!(radius));
    }
    Some(element)
}

/// The width and height of a slot whose axis goes along the X axis, or across it when `odd`.
fn sides(width: f64, length: f64, odd: bool) -> (f64, f64) {
    if odd {
        (width, length)
    } else {
        (length, width)
    }
}

/// The element for a shape that has fields of its own.
fn plain(shape: &Shape, profile: &DrillProfile, spot: &Spot) -> Option<Value> {
    match (shape, profile) {
        (Shape::Circle { diameter }, DrillProfile::Round { diameter: hole }) => Some(
            json!({"type":"pcb_plated_hole","shape":"circle","outer_diameter":diameter,"hole_diameter":hole}),
        ),
        (
            Shape::Circle { diameter },
            DrillProfile::Slot {
                width,
                length,
                rotation,
            },
        ) => {
            // A circle looks the same at any angle, so the pad takes the turn of its slot.
            Some(
                json!({"type":"pcb_plated_hole","shape":"pill","outer_width":diameter,"outer_height":diameter,"hole_width":length,"hole_height":width,"ccw_rotation":spot.turned(*rotation)}),
            )
        }
        (Shape::Oval { width, height }, _) => {
            if let DrillProfile::Slot {
                width: across,
                length,
                rotation,
            } = profile
            {
                if let Some(odd) = odd_quarter(*rotation) {
                    // The slot has no turn of its own here, only a width and a height.
                    let (w, h) = sides(*across, *length, odd);
                    return Some(
                        json!({"type":"pcb_plated_hole","shape":"pill","outer_width":width,"outer_height":height,"hole_width":w,"hole_height":h,"ccw_rotation":spot.angle}),
                    );
                }
            }
            // An oval is a rectangle with corners of half its shorter side. This keeps a round
            // hole round, and a slot at its own angle.
            let radius = width.min(*height) / 2.0;
            rectangle((*width, *height), Some(radius), profile, spot)
        }
        (Shape::Rectangle { width, height }, _) => {
            rectangle((*width, *height), None, profile, spot)
        }
        (Shape::RoundedRectangle { .. }, _) => {
            let (width, height, radius) = rounded(shape)?;
            rectangle((width, height), Some(radius), profile, spot)
        }
        (Shape::Custom { operations }, _) => {
            let [only] = operations.as_slice() else {
                return None;
            };
            let region = &only.region;
            if only.op != ShapeOp::Union || !region.holes.is_empty() || region.fill_rule.is_some() {
                return None;
            }
            let (center, radius) = full_circle(&region.outer)?;
            let diameter = 2.0 * radius;
            if center.distance(Point::default()) > SAME_POINT || !diameter.is_finite() {
                return None;
            }
            plain(&Shape::Circle { diameter }, profile, spot)
        }
        _ => None,
    }
}

/// The element with an outline of its own, and that outline, which is given from the middle of the
/// hole.
fn polygon(points: &[Point], profile: &DrillProfile, spot: &Spot) -> Option<(Value, Vec<Point>)> {
    let from_hole = |p: &Point| {
        let p = (spot.on_board)(p);
        Point::new(p.x - spot.at.x, p.y - spot.at.y)
    };
    let mut outline: Vec<Point> = points.iter().map(from_hole).collect();
    let (hole, turn) = match profile {
        DrillProfile::Round { diameter } => {
            (json!({"hole_shape":"circle","hole_diameter":diameter}), 0.0)
        }
        DrillProfile::Slot {
            width,
            length,
            rotation,
        } => {
            let turn = spot.turned(*rotation);
            if let Some(odd) = odd_quarter(turn) {
                let (w, h) = sides(*width, *length, odd);
                let hole = json!({"hole_shape":"pill","hole_width":w,"hole_height":h});
                (hole, 0.0)
            } else {
                let hole =
                    json!({"hole_shape":"rotated_pill","hole_width":length,"hole_height":width});
                (hole, turn)
            }
        }
        _ => return None,
    };
    if turn != 0.0 {
        // The element has one turn, for its hole and its outline, so we turn the outline back.
        let (sn, cs) = turn.to_radians().sin_cos();
        for p in &mut outline {
            *p = Point::new(p.x * cs + p.y * sn, p.y * cs - p.x * sn);
        }
    }
    let mut element = hole;
    let fields = element.as_object_mut()?;
    fields.insert("type".into(), json!("pcb_plated_hole"));
    fields.insert("shape".into(), json!("hole_with_polygon_pad"));
    fields.insert("pad_outline".into(), json!([]));
    fields.insert("hole_offset_x".into(), json!(0));
    fields.insert("hole_offset_y".into(), json!(0));
    // Without a turn this is a whole number, as in the exports we have.
    let turn = if turn == 0.0 { json!(0) } else { json!(turn) };
    fields.insert("ccw_rotation".into(), turn);
    Some((element, outline))
}

/// The corners of the copper around the hole, and whether they are all there is of the shape.
fn outline(
    shape: &Shape,
    path: &str,
    notes: &mut Vec<Note>,
    (growth, work): (&mut Growth, &mut WorkMeter),
) -> Result<Option<(Vec<Point>, bool)>, Refusal> {
    if let Some(points) = corners(shape) {
        return Ok(Some((points, true)));
    }
    let mut whole = true;
    if let Shape::Custom { operations } = shape {
        let plain = |o: &CustomOperation| o.op == ShapeOp::Union && o.region.fill_rule.is_none();
        if !operations.iter().all(plain) {
            return Ok(None);
        }
        whole = operations.iter().all(|o| o.region.holes.is_empty());
    }
    let mut contours = Vec::new();
    for contour in paths(shape) {
        let limits = (&mut *growth, &mut *work);
        // Without this copper the hole is still written.
        let Some(points) = pieces::contour(&contour, path, notes, limits)? else {
            return Ok(None);
        };
        contours.push(points);
    }
    if contours.len() < 2 {
        return Ok(contours.pop().map(|points| (points, whole)));
    }
    let step = |points| Step {
        adds: true,
        contours: vec![points],
    };
    let steps: Vec<Step> = contours.into_iter().map(step).collect();
    let Some(loops) = union::loops(&steps, work)? else {
        return Ok(None);
    };
    let real: Vec<Vec<Point>> = loops
        .into_iter()
        .filter(|points| signed_area(points).abs() > NO_AREA)
        .collect();
    let whole = whole && real.len() == 1;
    let around = |points: &Vec<Point>| {
        signed_area(points) > 0.0 && point_in_polygon(Point::default(), points)
    };
    // A ring around the pad holds the hole too, so the smallest contour is the one it goes through.
    let nearest = real
        .into_iter()
        .filter(around)
        .min_by(|a, b| signed_area(a).total_cmp(&signed_area(b)));
    Ok(nearest.map(|points| (points, whole)))
}

/// The element for one shape of the pad; `None` when there is none.
fn hold<'s>(
    (source, count): (&'s Shape, usize),
    profile: &DrillProfile,
    spot: &Spot,
    (path, notes): (&str, &mut Vec<Note>),
    (growth, work): (&mut Growth, &mut WorkMeter),
) -> Result<Option<Held<'s>>, Refusal> {
    if let Some(element) = plain(source, profile, spot) {
        return Ok(Some(Held {
            element,
            outline: Vec::new(),
            source,
            count,
            shape: source.clone(),
            edge: sampled(source).into_iter().next().unwrap_or_default(),
            exact: true,
            notes: Vec::new(),
        }));
    }
    // The notes of the arcs go on the list only to be counted.
    let before = notes.len();
    let found = outline(source, path, notes, (growth, work))?;
    let mut notes = notes.split_off(before);
    let Some((points, exact)) = found else {
        return Ok(None);
    };
    // One note says that the pad has chords, however many arcs it has.
    notes.truncate(1);
    Ok(
        polygon(&points, profile, spot).map(|(element, outline)| Held {
            element,
            outline,
            source,
            count,
            shape: if exact {
                source.clone()
            } else {
                Shape::Polygon {
                    points: points.clone(),
                }
            },
            edge: points,
            exact,
            notes,
        }),
    )
}

/// Only the wall of the hole: copper no wider than the hole itself.
fn wall(profile: &DrillProfile, spot: &Spot) -> Option<(Value, Shape)> {
    let shape = match profile {
        DrillProfile::Round { diameter } => Shape::Circle {
            diameter: *diameter,
        },
        DrillProfile::Slot { width, length, .. } => Shape::Oval {
            width: *length,
            height: *width,
        },
        _ => return None,
    };
    let element = match profile {
        DrillProfile::Slot {
            width,
            length,
            rotation,
        } => {
            json!({"type":"pcb_plated_hole","shape":"pill","outer_width":length,"outer_height":width,"hole_width":length,"hole_height":width,"ccw_rotation":spot.turned(*rotation)})
        }
        _ => plain(&shape, profile, spot)?,
    };
    Some((element, shape))
}

/// Whether a contour lies inside a shape, as far as our chords tell. It only chooses the words of a
/// note.
fn within(edge: &[Point], shape: &Shape, work: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
    let contours = sampled(shape);
    let size: usize = contours.iter().map(Vec::len).sum();
    work.spend((edge.len() as u64).saturating_mul(size as u64))?;
    let inside = |p: Point| {
        contours.iter().any(|c| {
            let mut sides = c.iter().zip(c.iter().cycle().skip(1));
            point_in_polygon(p, c) || sides.any(|(a, b)| from_line(p, *a, *b) <= 2.0 * ROUGH)
        })
    };
    let mut ends = edge.iter().zip(edge.iter().cycle().skip(1));
    Ok(ends.all(|(a, b)| inside(*a) && inside(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))))
}

/// How far past the edge of a shape a point may lie and still count as on it, in millimeters: only
/// what the arithmetic itself rounds, for shapes that touch.
pub(super) const ON_EDGE: f64 = 0.000_001;

/// Whether every point of `edge`, around the pad's middle, lies on or inside the shape. `None` for
/// any shape but a circle, an oval, or a rectangle with one corner radius or none, which we can
/// tell exactly.
fn inside_box(edge: &[Point], shape: &Shape) -> Option<bool> {
    let (width, height, radius) = match shape {
        Shape::Circle { diameter } => (*diameter, *diameter, diameter / 2.0),
        Shape::Rectangle { width, height } => (*width, *height, 0.0),
        Shape::Oval { width, height } => (*width, *height, width.min(*height) / 2.0),
        Shape::RoundedRectangle { .. } => rounded(shape)?,
        _ => return None,
    };
    let (x, y) = (width / 2.0 - radius, height / 2.0 - radius);
    Some(edge.iter().all(|p| {
        // The distance from the box of the corner centers, less the radius.
        let (dx, dy) = (p.x.abs() - x, p.y.abs() - y);
        let past = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0);
        past - radius <= ON_EDGE
    }))
}

/// Whether every other shape of the pad holds all of this one's copper and can be a surface pad.
fn lies_under(
    held: &Held,
    groups: &[(&Shape, Vec<&str>)],
    stackable: &impl Fn(&str) -> bool,
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    for (shape, ids) in groups {
        if *shape == held.source {
            continue;
        }
        work.spend(
            (held.edge.len() as u64)
                .saturating_add(corner_count(shape))
                .saturating_add(corner_count(&held.shape)),
        )?;
        let inside =
            common_ring::contains(shape, &held.shape).or_else(|| inside_box(&held.edge, shape));
        if !ids.iter().all(|id| stackable(id)) || inside != Some(true) {
            return Ok(false);
        }
    }
    Ok(!held.edge.is_empty())
}

/// A length for a note, to a thousandth of a millimeter.
fn length(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// A shape in plain words, with its size.
fn described(shape: &Shape) -> String {
    let sized = |what: &str, width: f64, height: f64| {
        format!("{what} of {} by {} mm", length(width), length(height))
    };
    match shape {
        Shape::Circle { diameter } => format!("a circle {} mm across", length(*diameter)),
        Shape::Rectangle { width, height } => sized("a rectangle", *width, *height),
        Shape::RoundedRectangle { width, height, .. } => {
            sized("a rounded rectangle", *width, *height)
        }
        Shape::Oval { width, height } => sized("an oval", *width, *height),
        _ => {
            let mut low = Point::new(f64::INFINITY, f64::INFINITY);
            let mut high = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
            for p in sampled(shape).iter().flatten() {
                low = Point::new(low.x.min(p.x), low.y.min(p.y));
                high = Point::new(high.x.max(p.x), high.y.max(p.y));
            }
            sized("a drawn outline", high.x - low.x, high.y - low.y)
        }
    }
}

/// The words of a note at a layer whose copper differs: why, and what differs.
fn differs(why: &str, source: &Shape, written: &Shape) -> String {
    format!(
        "{why}. The source has {} on this layer, and the file has {}",
        described(source),
        described(written)
    )
}

const SMALLER: &str = "Circuit JSON gives a plated pad one shape on all layers, so this layer has \
                       the copper of another one, which reaches no farther than its own";
const LARGER: &str = "Circuit JSON gives a plated pad one shape on all layers, so this layer has \
                      the copper of another one; it reaches farther than its own, but not to \
                      copper of another net";
const PART: &str =
    "Circuit JSON gives a plated pad one outline without gaps, so only the piece of \
                    copper around the hole is written, with its gaps filled; it reaches no copper \
                    of another net";
const WALL: &str = "No plated pad of Circuit JSON holds this copper, so the hole is written with \
                    its wall only";

/// About how many corners a shape has, at least one.
fn corner_count(shape: &Shape) -> u64 {
    let count: usize = match shape {
        Shape::Polygon { points } => points.len(),
        Shape::Custom { operations } => {
            let regions = operations.iter().map(|o| &o.region);
            let contours = regions.flat_map(|r| std::iter::once(&r.outer).chain(&r.holes));
            contours.map(Vec::len).sum()
        }
        _ => 1,
    };
    count.max(1) as u64
}

/// The layers of a pad by their shape, each shape once, in the order of the first layer with it.
fn by_shape<'a>(
    stack: &[(&'a String, &'a Shape)],
    work: &mut WorkMeter,
) -> Result<Vec<(&'a Shape, Vec<&'a str>)>, BudgetExceeded> {
    let mut groups: Vec<(&Shape, Vec<&str>)> = Vec::new();
    for (id, shape) in stack {
        // The shape is compared with each one that differs from those before it.
        work.spend(corner_count(shape).saturating_mul(groups.len() as u64))?;
        if let Some((_, ids)) = groups.iter_mut().find(|(known, _)| *known == *shape) {
            ids.push(id.as_str());
        } else {
            groups.push((*shape, vec![id.as_str()]));
        }
    }
    Ok(groups)
}

/// Chooses the element of a plated pad from its copper on each layer. `clear` says whether an edge
/// in board coordinates stays clear of other nets where the pad has this layer, and `stackable`
/// whether a layer can have a surface pad over the hole. `None` when no element has such a hole.
pub(super) fn pad(
    stack: &[(&String, &Shape)],
    profile: &DrillProfile,
    spot: &Spot,
    mut clear: impl FnMut(&str, &[Point], &mut WorkMeter) -> Result<bool, BudgetExceeded>,
    stackable: impl Fn(&str) -> bool,
    (path, notes): (&str, &mut Vec<Note>),
    (growth, work): (&mut Growth, &mut WorkMeter),
) -> Result<Option<Written>, Refusal> {
    let groups = by_shape(stack, work)?;
    let mut held = Vec::new();
    for (shape, ids) in &groups {
        let limits = (&mut *growth, &mut *work);
        let told = (path, &mut *notes);
        held.extend(hold((*shape, ids.len()), profile, spot, told, limits)?);
    }
    // Copper that is right somewhere comes first, then what is right on more layers, then the
    // smaller one.
    let area = |h: &Held| signed_area(&h.edge).abs();
    held.sort_by(|a, b| {
        let right = b.exact.cmp(&a.exact).then(b.count.cmp(&a.count));
        right.then(area(a).total_cmp(&area(b)))
    });
    if groups.len() > 1 {
        let mut under = None;
        for (i, h) in held.iter().enumerate() {
            if h.exact
                && lies_under(h, &groups, &stackable, work)?
                && under
                    .and_then(|previous| held.get(previous))
                    .is_none_or(|previous| area(h) < area(previous))
            {
                under = Some(i);
            }
        }
        if let Some(i) = under {
            let h = held.remove(i);
            let larger = groups.iter().filter(|(shape, _)| *shape != h.source);
            let over = larger.flat_map(|(_, ids)| ids.iter().map(|id| id.to_string()));
            let over = over.collect();
            notes.extend(h.notes);
            return Ok(Some(Written {
                element: h.element,
                outline: h.outline,
                shape: h.shape,
                why: BTreeMap::new(),
                over,
            }));
        }
        // Shapes can cross without either fitting inside the other. A common circular ring
        // still lets every layer retain its own complete copper as a surface element.
        let size = stack.iter().fold(0_u64, |size, (_, shape)| {
            size.saturating_add(corner_count(shape))
        });
        work.spend(size)?;
        if stack.iter().all(|(id, _)| stackable(id)) {
            if let Some(shape) = common_ring::circle(stack.iter().map(|(_, s)| *s), profile) {
                if let Some(element) = plain(&shape, profile, spot) {
                    return Ok(Some(Written {
                        element,
                        outline: Vec::new(),
                        shape,
                        why: BTreeMap::new(),
                        over: stack.iter().map(|(id, _)| id.to_string()).collect(),
                    }));
                }
            }
        }
    }
    for h in held {
        let edge: Vec<Point> = h.edge.iter().map(|p| (spot.on_board)(p)).collect();
        let mut why = BTreeMap::new();
        let mut safe = true;
        for (shape, ids) in &groups {
            if h.exact && *shape == h.source {
                continue;
            }
            let message = if !h.exact {
                PART
            } else if within(&h.edge, shape, work)? {
                SMALLER
            } else {
                LARGER
            };
            // The words of the note give the size of both shapes.
            work.spend(corner_count(shape).saturating_add(corner_count(&h.shape)))?;
            let message = differs(message, shape, &h.shape);
            for id in ids {
                safe = safe && clear(id, &edge, work)?;
                why.insert(id.to_string(), message.clone());
            }
        }
        if safe {
            notes.extend(h.notes);
            return Ok(Some(Written {
                element: h.element,
                outline: h.outline,
                shape: h.shape,
                why,
                over: Vec::new(),
            }));
        }
    }
    Ok(wall(profile, spot).map(|(element, shape)| {
        let ids = stack
            .iter()
            .map(|(id, own)| (id.to_string(), differs(WALL, own, &shape)));
        Written {
            element,
            outline: Vec::new(),
            why: ids.collect(),
            shape,
            over: Vec::new(),
        }
    }))
}

/// Whether the pad says of every copper layer it names that it has no copper there.
pub(super) fn without_copper(copper: &Copper, stack: &Padstack) -> bool {
    let stated = stack.layers.iter().filter(|(id, _)| copper.is_copper(id));
    let mut shapes = stated.map(|(_, drawn)| drawn).peekable();
    shapes.peek().is_some() && shapes.all(|drawn| *drawn == LayerShape::NoCopper)
}

/// The layers of a pad that is only the wall of its hole: both outer ones, where the hole opens,
/// and the inner ones where copper of its net joins it.
pub(super) fn wall_layers(
    copper: &Copper,
    bottom: bool,
    joined: &[&str],
    path: &str,
    notes: &mut Vec<Note>,
) -> Vec<&'static str> {
    let message = "The source gives this plated hole no copper of its own, so it is written with \
                   its wall only: a pad as wide as the hole";
    notes.push(
        Note::new("target.intent_flattened", Stage::Encode, message)
            .with_path(format!("{path}/padstack/layers")),
    );
    copper.through(&Padstack::default(), bottom, joined)
}

/// One loss note per pad, whose text names every side that differs and whose paths name the pad.
/// The text holds no path, so the writer gathers pads with the same loss into one note.
pub(super) fn explain(
    why: &BTreeMap<String, String>,
    (copper, bottom): (&Copper, bool),
    differing: bool,
    path: &str,
    notes: &mut Vec<Note>,
    before: usize,
) {
    if !differing {
        for note in notes.iter_mut().skip(before) {
            let message = note.field_paths.iter().find_map(|field| {
                let id = field
                    .strip_prefix(path)?
                    .strip_prefix("/padstack/layers/")?;
                why.get(id)
            });
            if let Some(message) = message {
                note.message.clone_from(message);
            }
        }
        return;
    }
    let mut paths = Vec::new();
    let mut details = BTreeMap::new();
    let after = notes.split_off(before);
    for note in after {
        let layer = note.field_paths.iter().find_map(|field| {
            let id = field
                .strip_prefix(path)?
                .strip_prefix("/padstack/layers/")?;
            Some((id, why.get(id)?))
        });
        if let Some((id, message)) = layer {
            let side = copper.placed_name(id, bottom).unwrap_or(id);
            details.insert(side.to_string(), message.clone());
            paths.extend(note.field_paths);
        } else {
            notes.push(note);
        }
    }
    if !paths.is_empty() {
        let details: Vec<_> = details
            .iter()
            .map(|(side, why)| format!("{side}: {why}"))
            .collect();
        let mut note = Note::new(
            "target.feature_dropped",
            Stage::Encode,
            format!(
                "The copper of this plated pad differs between layers in a way that Circuit JSON \
                 cannot hold: {}",
                details.join("; ")
            ),
        );
        note.count = paths.len() as u64;
        note.field_paths = paths;
        notes.push(note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_core::Budget;

    /// The count of the work, not the time: each shape is charged for the shapes it is compared
    /// with, and the limit stops a pad of many shapes.
    #[test]
    fn comparing_the_shapes_of_a_pad_is_counted() {
        let ids: Vec<String> = (0..4).map(|i| i.to_string()).collect();
        let shapes: Vec<Shape> = (1..5)
            .map(|i| Shape::Circle {
                diameter: f64::from(i),
            })
            .collect();
        let stack: Vec<(&String, &Shape)> = ids.iter().zip(&shapes).collect();
        let mut work = WorkMeter::new(&Budget::default());
        assert_eq!(by_shape(&stack, &mut work).map(|g| g.len()).ok(), Some(4));
        // Nothing for the first, then one, two, and three.
        assert_eq!(work.used(), 6);
        let mut tiny = WorkMeter::new(&Budget {
            max_work_units: 5,
            ..Budget::default()
        });
        assert!(by_shape(&stack, &mut tiny).is_err());
    }
}
