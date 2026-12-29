//! Conversion from reader geometry to a validated neutral document.
use board_model as b;
use dutchman_board_core::{
    Budget, BudgetExceeded, Listed, Note, NoteMeter, Refusal, RefusalKind, Stage, WorkMeter,
};
use dutchman_board_model as n;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

mod bodies;
mod classes;
mod copper;
mod dimensions;
mod drawings;
pub use drawings::{leave_out_kept_purposes, PLACED_BY_BASELINE};
mod drawn;
mod fit;
mod graphic_build;
mod keepouts;
mod kept;
mod letters;
mod loose;
mod marks;
pub use marks::CopperPaths;
mod mask;
mod models;
mod paste;
mod plain;
mod pour_order;
mod pours;
mod repair;
mod stackup;
mod targeted;
mod widths;
pub use fit::SOURCE_KIND;

/// Millimeters: the distance within which the readers treat two outline ends as one point.
pub const READER_JOIN_TOLERANCE: f64 = 0.001;

/// The most validation findings one refusal names; it gives the exact number of all of them.
const MAX_NAMED_FINDINGS: usize = 8;

/// A board that has no valid neutral document.
fn invalid(message: impl std::fmt::Display) -> Refusal {
    Refusal::new(RefusalKind::Invalid, "convert.invalid", message.to_string())
}

/// What one conversion may still spend.
struct Limits<'a> {
    budget: &'a Budget,
    work: WorkMeter,
    notes: NoteMeter,
}

impl Limits<'_> {
    /// Spends `work` units on one object and counts the notes added since the last call.
    fn check(&mut self, work: usize, doc: &n::Document) -> Result<(), BudgetExceeded> {
        self.work.spend(work as u64)?;
        self.notes.check(self.budget, &doc.notes)
    }
}

/// What the pads and vias ask about the board, found once and not again for each of them.
struct Lookup<'a> {
    board: &'a b::Board,
    /// The copper layers from the top face down.
    stack: Vec<usize>,
    /// The place of each copper layer in the stack.
    places: BTreeMap<usize, usize>,
    /// The first component with each designator.
    components: BTreeMap<&'a str, usize>,
    /// The designators that more than one component has.
    repeated: BTreeSet<&'a str>,
    /// The solder mask layers that are on a side.
    masks: Vec<(usize, b::Side)>,
    /// The drilled pads that are drawn layer by layer.
    drawings: drawn::Drawings<'a>,
    /// The name of the stand-in part of each pad of no part.
    loose: BTreeMap<usize, String>,
}

impl<'a> Lookup<'a> {
    fn new(board: &'a b::Board) -> Lookup<'a> {
        let stack = copper_stack(board);
        let mut components = BTreeMap::new();
        let mut repeated = BTreeSet::new();
        for (i, c) in board.components.iter().enumerate() {
            let name = c.designator.as_str();
            if *components.entry(name).or_insert(i) != i {
                repeated.insert(name);
            }
        }
        let places: BTreeMap<usize, usize> =
            stack.iter().enumerate().map(|(p, l)| (*l, p)).collect();
        let drawings = drawn::Drawings::new(board, &places);
        Lookup {
            board,
            loose: loose::names(board, &components, &drawings.later),
            drawings,
            places,
            stack,
            components,
            repeated,
            masks: board
                .layers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.kind == b::LayerKind::SolderMask)
                .filter_map(|(i, l)| Some((i, l.side?)))
                .collect(),
        }
    }

    /// The component that owns a drawing, by its designator, or why it has no owner.
    fn owner(&self, designator: &str) -> Result<usize, String> {
        if self.repeated.contains(designator) {
            return Err(format!(
                "More than one part is named {designator:?}, and the source does not say which one \
                 this object belongs to."
            ));
        }
        self.components.get(designator).copied().ok_or_else(|| {
            format!("No part of the board is named {designator:?}, so this object has no owner.")
        })
    }

    /// Whether the source draws only the plane on this layer, and no ring for a hole. The
    /// clearance or thermal relief around the hole is already cut out of the plane.
    fn is_plane(&self, layer: usize) -> bool {
        let layer = self.board.layers.get(layer);
        layer.is_some_and(|l| l.kind == b::LayerKind::Plane)
    }

    /// The copper layer that takes the place of `layer` when the board is turned over.
    fn mirrored(&self, layer: usize) -> usize {
        let place = self.places.get(&layer);
        place
            .and_then(|p| self.stack.iter().rev().nth(*p))
            .copied()
            .unwrap_or(layer)
    }
}

fn point(p: b::Point) -> n::Point {
    n::Point::new(p.x, p.y)
}
/// Whether a segment ends where it starts without going anywhere. The document has no curve
/// without a length, and leaving one out changes no contour: its neighbors meet at that point.
fn no_length(s: &b::Segment) -> bool {
    match *s {
        b::Segment::Line { from, to } => from == to,
        b::Segment::Arc { radius, .. } => radius == 0.0,
    }
}
/// The circle that a pen of `width` leaves where it does not move.
fn dot(center: b::Point, width: f64) -> b::Contour {
    b::Contour {
        segments: vec![b::Segment::Arc {
            center,
            radius: width / 2.0,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    }
}
/// Whether contours draw nothing at all, like the outline of a pad with a size of zero.
fn draw_nothing(contours: &[b::Contour]) -> bool {
    contours.iter().all(|c| c.segments.iter().all(no_length))
}
/// The most degrees of an arc that stays one arc. Rounding the points of a half circle in a file
/// can leave it a little over 180 degrees.
const HALF_TURN: f64 = 180.01;
fn path(c: &b::Contour, ccw: Option<bool>) -> n::Path {
    let mut out = Vec::new();
    for s in c.segments.iter().filter(|s| !no_length(s)) {
        match *s {
            b::Segment::Line { from, to } => out.push(n::CurveUse::new(n::Curve::Line {
                start: point(from),
                end: point(to),
            })),
            b::Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0);
                let parts = if sweep.abs() > HALF_TURN { 2 } else { 1 };
                for i in 0..parts {
                    out.push(n::CurveUse::new(n::Curve::Arc {
                        center: point(center),
                        radius,
                        start_angle: start_deg + f64::from(i) * sweep / f64::from(parts),
                        sweep: sweep / f64::from(parts),
                    }));
                }
            }
        }
    }
    if let Some(ccw) = ccw {
        if (n::signed_area(&n::sample_path(&out, 32)) > 0.0) != ccw {
            out.reverse();
            for c in &mut out {
                c.reversed = !c.reversed;
            }
        }
    }
    out
}
/// The width of each piece [`path`] writes for a contour, from the widths of its segments.
fn path_widths(c: &b::Contour, widths: &[f64], ccw: bool) -> Vec<f64> {
    let mut out = Vec::new();
    for (s, width) in c.segments.iter().zip(widths).filter(|(s, _)| !no_length(s)) {
        let parts = match s {
            b::Segment::Arc { .. } if s.sweep_deg().unwrap_or(0.0).abs() > HALF_TURN => 2,
            _ => 1,
        };
        out.extend(std::iter::repeat_n(*width, parts));
    }
    // `path` turns a contour that winds the other way around, and its pieces with it.
    let first = path(c, None);
    if (n::signed_area(&n::sample_path(&first, 32)) > 0.0) != ccw {
        out.reverse();
    }
    out
}

/// The outline layer's `outline_widths` attribute: the widths of the region's outer path, then of
/// each hole, joined by `;`, with `,` between the pieces of one. `None` when the board has no
/// list for every contour.
fn outline_widths(board: &b::Board) -> Option<String> {
    let contours: Vec<&b::Contour> = std::iter::once(&board.outline.outer)
        .chain(&board.outline.cutouts)
        .collect();
    if board.outline_segment_widths.len() != contours.len() {
        return None;
    }
    let lists = contours
        .into_iter()
        .zip(&board.outline_segment_widths)
        .enumerate()
        .map(|(i, (c, widths))| {
            path_widths(c, widths, i == 0)
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        });
    Some(lists.collect::<Vec<_>>().join(";"))
}

fn region(c: &b::Contour, holes: &[b::Contour]) -> n::Region {
    n::Region {
        outer: path(c, Some(true)),
        holes: holes.iter().map(|h| path(h, Some(false))).collect(),
        fill_rule: None,
    }
}
fn dropped(doc: &mut n::Document, field: &str, message: impl Into<String>) {
    doc.notes
        .push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(field));
}

/// A note of the reader as a note of the document.
fn reader_note(note: &b::Note) -> Note {
    let code = match note.severity {
        b::Severity::Dropped => "source.unsupported_dropped",
        _ => "legacy.unclassified",
    };
    let mut converted = Note::new(code, Stage::Decode, note.message.clone());
    if note.severity == b::Severity::Warning {
        converted.severity = dutchman_board_core::Severity::Degraded;
        converted.disposition = dutchman_board_core::Disposition::Unresolved;
    }
    converted
}

/// The path of a text of the reader's board.
fn path_of(text: usize) -> String {
    format!("/texts/{text}")
}

/// The copper layers from the top face down, as indexes into [`b::Board::layers`]. The layer that
/// stands for all copper at once has neither a side nor a position, so it is not one of them.
fn copper_stack(board: &b::Board) -> Vec<usize> {
    let mut stack: Vec<_> = board
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            matches!(l.kind, b::LayerKind::Copper | b::LayerKind::Plane)
                && (l.side.is_some() || l.position.is_some())
        })
        .map(|(i, l)| {
            let side = match l.side {
                Some(b::Side::Top) => 0,
                None => 1,
                Some(b::Side::Bottom) => 2,
            };
            (side, l.position.map_or(0.0, |p| p.depth), i)
        })
        .collect();
    stack.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    stack.into_iter().map(|(_, _, i)| i).collect()
}

/// Whether the board has a via, or a pad on all copper at once.
fn goes_through(board: &b::Board) -> bool {
    board.copper.iter().any(|item| match item {
        b::CopperItem::Via { .. } => true,
        b::CopperItem::Pad { layer, .. } | b::CopperItem::PolygonPad { layer, .. } => {
            board.is_all_copper(*layer)
        }
        _ => false,
    })
}

/// The most bodies of no part on one stand-in: the most models that the KiCad writer puts on
/// one part.
const BODIES_PER_STAND_IN: usize = 64;

/// Puts the 3D bodies that belong to no part on stand-in parts at the board's origin, on top,
/// so that a model's offset is its place on the board. `named` holds the designators of the
/// board's parts.
fn free_bodies<'a>(
    board: &'a b::Board,
    named: &BTreeSet<&str>,
    models: &mut models::Models<'a>,
    out: &mut n::Board,
    doc: &mut n::Document,
    limits: &mut Limits<'_>,
) -> Result<(), Refusal> {
    let held = models.free(&board.free_models, doc);
    if held.is_empty() {
        return Ok(());
    }
    let hidden = held.iter().filter(|m| m.visible == Some(false)).count();
    for (i, some) in held.chunks(BODIES_PER_STAND_IN).enumerate() {
        let fid = format!("free-footprint-{i}");
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"attributes":{},"pads":{}})).map_err(invalid)?,
        );
        let holds = json!({(n::HOLDS_ATTRIBUTE): n::BODIES_OF_NO_PART});
        let name = format!("free-bodies-{i}");
        let designator = if named.contains(name.as_str()) {
            ""
        } else {
            name.as_str()
        };
        let mut part: n::Component = serde_json::from_value(json!({"attributes":holds,"footprint":fid,"designator":designator,"placement":{"position":{"x":0.0,"y":0.0},"side":"top"},"body_mode":"shown"})).map_err(invalid)?;
        part.models = some.to_vec();
        out.components.insert(format!("free-component-{i}"), part);
        limits.check(1, doc)?;
    }
    let mut message = format!(
        "3D shapes that belong to no part, such as a case: {}. They are in the new file, in an \
         added stand-in part. Do not count that part as a real one.",
        held.len()
    );
    if hidden > 0 {
        message.push_str(&format!(
            " Hidden, because the original board shows them fully see-through: {hidden}. You can \
             show them in the 3D model settings of that part."
        ));
    }
    doc.notes.push(
        Note::new("target.intent_flattened", Stage::Encode, message).with_path("/free_models"),
    );
    Ok(())
}

/// A drill through the pad's center. Its profile keeps the hole's own turn, in the pad's frame.
fn drill(hole: b::Hole, id: String, plated: bool) -> n::Drill {
    let profile = match hole {
        b::Hole::Round { diameter } => n::DrillProfile::Round { diameter },
        b::Hole::Square { side, rotation_deg } => n::DrillProfile::Square {
            size: side,
            rotation: rotation_deg,
        },
        b::Hole::Slot {
            width,
            length,
            rotation_deg,
        } => n::DrillProfile::Slot {
            width,
            length,
            rotation: rotation_deg,
        },
    };
    n::Drill {
        id,
        profile,
        offset: n::Point::default(),
        plating: if plated {
            n::Plating::Plated
        } else {
            n::Plating::Unplated
        },
        plating_thickness: None,
        size_meaning: None,
        span: n::DrillSpan::Through,
        backdrill: None,
    }
}

fn shape(s: b::PadShape, x: f64, y: f64) -> n::Shape {
    match s {
        b::PadShape::Round if (x - y).abs() <= f64::EPSILON => n::Shape::Circle { diameter: x },
        b::PadShape::Round | b::PadShape::Oval => n::Shape::Oval {
            width: x,
            height: y,
        },
        b::PadShape::Rectangle => n::Shape::Rectangle {
            width: x,
            height: y,
        },
        b::PadShape::RoundedRectangle { radius_ratio } => n::Shape::RoundedRectangle {
            width: x,
            height: y,
            corner_radius: None,
            corner_radius_ratio: Some(radius_ratio),
            corners: None,
        },
    }
}
/// For a named shape with a size of zero, whether both of its sizes are. Such a shape has no
/// copper. `None` for every other shape.
fn without_area(shape: &n::Shape) -> Option<bool> {
    let (x, y) = match *shape {
        n::Shape::Circle { diameter } => (diameter, diameter),
        n::Shape::Oval { width, height }
        | n::Shape::Rectangle { width, height }
        | n::Shape::RoundedRectangle { width, height, .. } => (width, height),
        _ => return None,
    };
    (x == 0.0 || y == 0.0).then_some(x == 0.0 && y == 0.0)
}
fn local(p: b::Point, origin: b::Point, angle: f64, flip: bool) -> b::Point {
    let (s, c) = angle.to_radians().sin_cos();
    let x = p.x - origin.x;
    let y = p.y - origin.y;
    b::Point {
        x: c * x + s * y,
        y: (-s * x + c * y) * if flip { -1.0 } else { 1.0 },
    }
}
/// A board contour in the frame of a pad at `at` that is turned by `angle`.
fn in_frame(contour: &b::Contour, at: b::Point, angle: f64, flip: bool) -> b::Contour {
    let mut c = contour.clone();
    for segment in &mut c.segments {
        match segment {
            b::Segment::Line { from, to } => {
                *from = local(*from, at, angle, flip);
                *to = local(*to, at, angle, flip);
            }
            b::Segment::Arc {
                center,
                start_deg,
                end_deg,
                clockwise,
                ..
            } => {
                *center = local(*center, at, angle, flip);
                *start_deg -= angle;
                *end_deg -= angle;
                if flip {
                    *start_deg = -*start_deg;
                    *end_deg = -*end_deg;
                    *clockwise = !*clockwise;
                }
            }
        }
    }
    c
}
fn custom(shapes: &[b::Contour], at: b::Point, angle: f64, flip: bool) -> n::Shape {
    let operations = shapes
        .iter()
        .map(|contour| n::CustomOperation {
            op: n::ShapeOp::Union,
            region: region(&in_frame(contour, at, angle, flip), &[]),
        })
        .collect();
    n::Shape::Custom { operations }
}

/// Work units for each line or arc of a drawn pad shape that one more layer of the pad holds: a
/// copy of it takes far more memory than one unit stands for.
const PIECE_WORK: usize = 8;

/// The work to copy the drawn shapes of a pad on all copper to each of `layers` copper layers. A
/// small file with one large shape and many layers would otherwise take gigabytes.
fn copies(board: &b::Board, item: &b::CopperItem, layers: usize) -> usize {
    let b::CopperItem::PolygonPad {
        layer,
        shapes,
        bottom,
        ..
    } = item
    else {
        return 0;
    };
    if !board.is_all_copper(*layer) {
        return 0;
    }
    let contours = shapes.iter().chain(bottom.iter().flatten());
    contours
        .fold(0_usize, |sum, c| sum.saturating_add(c.segments.len()))
        .saturating_mul(layers)
        .saturating_mul(PIECE_WORK)
}

fn pad(
    lookup: &Lookup,
    out: &mut n::Board,
    doc: &mut n::Document,
    (i, item): (usize, &b::CopperItem),
    net: n::NetRef,
    (masks, pastes): (&mut mask::Masks, &mut paste::Pastes),
) -> Result<(), Refusal> {
    let (board, stack) = (lookup.board, &lookup.stack);
    let (layer, at, owner, hole, plated, rotation, inner) = match item {
        b::CopperItem::Pad {
            layer,
            at,
            owner,
            hole,
            plated,
            rotation_deg,
            inner,
            ..
        } => (*layer, *at, owner, *hole, *plated, *rotation_deg, inner),
        b::CopperItem::PolygonPad {
            layer,
            at,
            owner,
            hole,
            plated,
            inner,
            ..
        } => (*layer, *at, owner, *hole, *plated, 0.0, inner),
        _ => return Ok(()),
    };
    let component = owner
        .as_ref()
        .and_then(|o| lookup.components.get(o.as_str()))
        .and_then(|j| Some((*j, board.components.get(*j)?)));
    let Some(source) = board.layers.get(layer) else {
        dropped(
            doc,
            &format!("/copper/{i}"),
            "This pad is on a layer that the board does not have, so it is left out.",
        );
        return Ok(());
    };
    let (fid, cid, position, angle, flip) = if let Some((j, c)) = component {
        (
            format!("footprint-{j}"),
            format!("component-{j}"),
            local(at, c.at, c.rotation_deg, c.side == b::Side::Bottom),
            c.rotation_deg,
            c.side == b::Side::Bottom,
        )
    } else {
        // The carrier sits at the board origin, on the side of a pad that is on one face only.
        let flip = source.side == Some(b::Side::Bottom);
        let side = if flip { "bottom" } else { "top" };
        let fid = format!("loose-footprint-{i}");
        let cid = format!("loose-component-{i}");
        let name = lookup.loose.get(&i).map_or("", String::as_str);
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"name":name,"attributes":{},"pads":{}}))
                .map_err(invalid)?,
        );
        let holds = json!({(n::HOLDS_ATTRIBUTE): n::PADS_OF_NO_PART});
        out.components.insert(cid.clone(),serde_json::from_value(json!({"attributes":holds,"footprint":fid,"designator":name,"placement":{"position":{"x":0.0,"y":0.0},"side":side},"body_mode":"unknown"})).map_err(invalid)?);
        dropped(
            doc,
            &format!("/copper/{i}/owner"),
            "This pad belongs to no part, so the new file puts it in an added stand-in part of \
             its own. Do not count that part as a real one.",
        );
        let position = local(at, b::Point::default(), 0.0, flip);
        (fid, cid, position, 0.0, flip)
    };
    let sign = if flip { -1.0 } else { 1.0 };
    // A plain pad's shapes and hole turn with the pad. A polygon pad is drawn in board
    // coordinates, so its pad has no turn and its contours and hole take the footprint's frame.
    let plain = matches!(item, b::CopperItem::Pad { .. });
    let frame = if plain { rotation } else { angle };
    let turn = if plain {
        (rotation - angle) * sign
    } else {
        0.0
    };
    // A footprint's layers are described as if it were placed on the top side.
    let placed = |j: usize| if flip { lookup.mirrored(j) } else { j };
    // The first contours a pad has for an inner layer count.
    let mut own_shapes = BTreeMap::new();
    let mut further = 0_usize;
    for (j, contours) in inner {
        if *own_shapes.entry(*j).or_insert(contours) != contours {
            further += 1;
        }
    }
    if further > 0 {
        dropped(
            doc,
            &format!("/copper/{i}/inner"),
            format!(
                "The source gives this pad {further} more shape(s) on a copper layer that has one \
                 already. The new file has the first one only."
            ),
        );
    }
    let all = board.is_all_copper(layer);
    let mut ps = n::Padstack::default();
    let drawings = lookup.drawings.first.get(&i);
    let only_a_hole = lookup.drawings.only_a_hole(i);
    // Layers where the pad has a width without a height, or the other way around.
    let mut lines = 0_usize;
    // On a plane a drilled pad has no copper of its own, plated or not, unless the source draws
    // some there.
    let drilled = all && hole.is_some();
    let targets: Vec<usize> = match drawings {
        _ if (all || only_a_hole) && !stack.is_empty() => stack.clone(),
        Some(on_layers) => on_layers.keys().copied().collect(),
        None => vec![layer],
    };
    for j in targets {
        let Some(l) = board.layers.get(j) else {
            continue;
        };
        let key = format!("layer-{}", placed(j));
        // A plated pad's copper on a plane is left out even where a drawing of this pad names
        // the layer; an unplated pad keeps what is drawn.
        let drawn_there = own_shapes.contains_key(&j)
            || (!plated && drawings.is_some_and(|d| d.contains_key(&j)));
        if only_a_hole || (drilled && lookup.is_plane(j) && !drawn_there) {
            ps.layers.insert(key, n::LayerShape::NoCopper);
            continue;
        }
        // The drawing on this layer, for a pad that is drawn layer by layer.
        let item = drawings.and_then(|d| d.get(&j).copied()).unwrap_or(item);
        let (copper, offset) = if let Some(contours) = own_shapes.get(&j) {
            if draw_nothing(contours) {
                ps.layers.insert(key, n::LayerShape::NoCopper);
                continue;
            }
            plain::drawn(contours, at, frame, flip)
        } else {
            match item {
                b::CopperItem::Pad {
                    shape: s,
                    size_x,
                    size_y,
                    bottom,
                    ..
                } => {
                    let (s, x, y) = if all && l.side == Some(b::Side::Bottom) {
                        bottom.unwrap_or((*s, *size_x, *size_y))
                    } else {
                        (*s, *size_x, *size_y)
                    };
                    // Rounded as the drawn shapes of the inner layers are, so that one size on
                    // two layers is exactly the same.
                    let (x, y) = if own_shapes.is_empty() {
                        (x, y)
                    } else {
                        (plain::size(x), plain::size(y))
                    };
                    (shape(s, x, y), n::Point::default())
                }
                b::CopperItem::PolygonPad { shapes, bottom, .. } => {
                    let contours = if all && l.side == Some(b::Side::Bottom) {
                        bottom.as_deref().unwrap_or(shapes)
                    } else {
                        shapes
                    };
                    // A pad that is only a hole draws nothing: a Gerber set's drill hits.
                    if draw_nothing(contours) {
                        ps.layers.insert(key, n::LayerShape::NoCopper);
                        continue;
                    }
                    plain::drawn(contours, at, frame, flip)
                }
                _ => continue,
            }
        };
        // A pad with a size of zero has no copper there; its hole and mask settings stay.
        if let Some(both) = without_area(&copper) {
            lines += usize::from(!both);
            ps.layers.insert(key, n::LayerShape::NoCopper);
            continue;
        }
        ps.layers.insert(
            key,
            n::LayerShape::Shape {
                shape: copper,
                offset,
                rotation: 0.0,
            },
        );
    }
    // A drilled pad that is not plated has copper only where the source draws it. Say so for
    // the other copper layers: without that, a writer cannot tell none from unknown.
    if hole.is_some() && !plated {
        for &j in stack {
            let key = format!("layer-{}", placed(j));
            ps.layers.entry(key).or_insert(n::LayerShape::NoCopper);
        }
    }
    if lines > 0 {
        dropped(
            doc,
            &format!("/copper/{i}/size"),
            format!(
                "On {lines} layer(s) this pad has a size of zero in one direction only. A line has \
                 no area, so the pad has no copper there."
            ),
        );
    }
    masks.pad(item, (flip, board.footprint_mask.contains(&i)), &mut ps);
    pours::pad_zone(board, i, &mut ps);
    let has_copper = |s: &n::LayerShape| matches!(s, n::LayerShape::Shape { .. });
    if ps.layers.values().any(has_copper) {
        pastes.pad(i, flip, &mut ps);
    }
    let drills = hole
        .map(|h| {
            let mut d = drill(h, format!("pad-drill-{i}"), plated);
            match &mut d.profile {
                n::DrillProfile::Slot { rotation, .. }
                | n::DrillProfile::Square { rotation, .. } => {
                    let from = if plain { 0.0 } else { angle };
                    *rotation = (*rotation - from) * sign;
                }
                _ => {}
            }
            d
        })
        .into_iter()
        .collect::<Vec<_>>();
    let pid = format!("pad-{i}");
    // An empty number is kept: the source states that the pad has none.
    let number = item.pad_number();
    let mut p: n::Pad = serde_json::from_value(
        json!({"attributes":pours::pad_attributes(board, i),"position":point(position),"number":number,"rotation":turn,"padstack":n::Padstack::default(),"drills":drills}),
    )
    .map_err(invalid)?;
    // Not by way of JSON values, which take many times the memory of the shapes.
    p.padstack = ps;
    if let Some(f) = out.footprints.get_mut(&fid) {
        f.pads.insert(pid.clone(), p);
    }
    if let Some(c) = out.components.get_mut(&cid) {
        c.pad_nets.insert(pid, net);
    }
    if let Some(name) = owner
        .as_deref()
        .filter(|name| component.is_some() && lookup.repeated.contains(name))
    {
        dropped(
            doc,
            &format!("/copper/{i}/owner"),
            format!("Several parts are named {name:?}, so we cannot tell which one this pad belongs to. It was \
                 given to the first."),
        );
    }
    if number.is_none() {
        dropped(
            doc,
            &format!("/copper/{i}/number"),
            "The original board gives this pad no number, so it has none in the new file. Type \
             one in if you need it.",
        );
    }
    Ok(())
}

pub use dimensions::DIMENSIONS;
pub use kept::{BARCODES, PICTURES, TABLES, TITLE_BLOCK, VARIANTS};

/// The document extension that holds every design rule as its source record.
pub const SOURCE_RULES: &str = "board_neutral.source_rules";

/// The most rules one note names; its count is exact, and it says how many names it left out.
const MAX_NAMED_RULES: usize = 64;

/// The path of the source record of a design rule, by the rule's place in the source.
fn rule_record(rule: usize) -> String {
    format!("/extensions/{SOURCE_RULES}/value/rules/{rule}")
}

/// One note for these rules, all kept as source records for the reason `message` gives. Each is
/// given by its place in the source and its name. The note lists the record of each, and the
/// first names.
fn retained(message: &str, rules: Vec<(usize, String)>) -> Option<Note> {
    if rules.is_empty() {
        return None;
    }
    let records: Listed = rules.iter().map(|(rule, _)| rule_record(*rule)).collect();
    let note = Note::new("rule.opaque_retained", Stage::Encode, message);
    let mut note = records.note(note);
    let names = rules.into_iter().map(|(_, name)| name);
    note.objects = names.take(MAX_NAMED_RULES).collect();
    Some(note)
}

/// The most kinds of rule that a note names.
const MAX_NAMED_KINDS: usize = 40;

/// A source's name for a kind of rule in plain words: `HoleToHoleClearance` is
/// "hole to hole clearance". A name that is not plain ASCII, or is too long, is "another kind".
fn plain_words(kind: &str) -> String {
    if kind.is_empty() || kind.len() > 48 || !kind.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return "another kind".into();
    }
    let mut out = String::new();
    let mut before = None;
    let mut rest = kind.chars().peekable();
    while let Some(c) = rest.next() {
        // A new word starts at a capital after a small letter, and at the last of several
        // capitals when a small letter follows.
        let starts = c.is_ascii_uppercase()
            && before.is_some_and(|b: char| {
                b.is_ascii_lowercase() || rest.peek().is_some_and(char::is_ascii_lowercase)
            });
        if starts {
            out.push(' ');
        }
        out.push(c.to_ascii_lowercase());
        before = Some(c);
    }
    out
}

/// The names as a list in a sentence.
fn listed(names: BTreeSet<String>) -> String {
    let more = names.len() > MAX_NAMED_KINDS;
    let mut names: Vec<String> = names.into_iter().take(MAX_NAMED_KINDS).collect();
    if more {
        names.push("others".into());
    }
    match names.as_mut_slice() {
        [] => String::new(),
        [one] => std::mem::take(one),
        [one, two] => format!("{one} and {two}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}

/// The neutral rule of a [`b::PREFERRED_WIDTH_RULE`], at its place `i` among the rules.
fn preferred_width(i: usize, constraint: b::RuleConstraint, out: &mut n::Board) {
    let b::RuleConstraint::TrackWidth {
        min,
        preferred,
        max,
    } = constraint
    else {
        return;
    };
    out.rules.insert(
        format!("rule-{i}"),
        n::Rule {
            name: None,
            attributes: Default::default(),
            source_ref: None,
            locked: None,
            scope: vec![n::Selector::All],
            priority: None,
            constraint: n::Constraint::TrackWidth {
                min,
                preferred,
                max,
            },
        },
    );
}

/// Writes the design rules. A rule that is on, applies to every object, and has values we
/// understand becomes a neutral rule. Every rule also keeps its source record, and notes name
/// those that have nothing else: a narrower scope never becomes a board-wide rule.
fn design_rules(board: &b::Board, out: &mut n::Board, doc: &mut n::Document) {
    if board.design_rules.is_empty() {
        return;
    }
    let mut records = Vec::new();
    let (mut off, mut beside, mut narrower, mut unread) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut unread_kinds = BTreeSet::new();
    let mut shadowed = Vec::new();
    // Rules whose neutral rule has only the values that hold on every layer.
    let mut by_layer = Vec::new();
    // The kinds with a neutral rule: another rule of such a kind may be an exception to it.
    let targeted = targeted::targeted(board, out);
    let typed: BTreeSet<&str> = board
        .design_rules
        .iter()
        .enumerate()
        .filter(|(i, r)| {
            r.enabled
                && r.constraint.is_some()
                && (r.board_wide || targeted.carried.contains_key(i))
        })
        .map(|(_, r)| r.kind.as_str())
        .collect();
    let mut outranked = Vec::new();
    // Of the rules for every object of a kind with one smallest size, only the highest ranked
    // applies.
    let mut first: BTreeMap<&str, Option<i32>> = BTreeMap::new();
    for rule in board
        .design_rules
        .iter()
        .filter(|r| r.enabled && r.board_wide)
    {
        let rank = first.entry(rule.kind.as_str()).or_insert(rule.priority);
        *rank = (*rank).max(rule.priority);
    }
    // A clearance rule that we cannot read may be for other pairs, so it hides none below it.
    let first_clearance = (board.design_rules.iter())
        .filter(|r| r.enabled && r.board_wide)
        .filter(|r| matches!(r.constraint, Some(b::RuleConstraint::Clearance { .. })))
        .filter_map(|r| r.priority)
        .max();
    for (i, rule) in board.design_rules.iter().enumerate() {
        // A preferred width is all that such a rule states: the neutral rule holds it whole, so
        // there is no source record to keep, and no value that differs by layer.
        if let Some(constraint @ b::RuleConstraint::TrackWidth { .. }) = rule.constraint {
            if rule.kind == b::PREFERRED_WIDTH_RULE && rule.enabled && rule.board_wide {
                preferred_width(i, constraint, out);
                continue;
            }
        }
        let mut record = json!({
            "name": rule.name,
            "kind": rule.kind,
            "scopes": rule.scopes,
            "enabled": rule.enabled,
            "fields": rule.fields,
        });
        let scopes = rule.scopes.join("; ");
        let label = (i, format!("{} ({}): {scopes}", rule.name, rule.kind));
        let below = rule.board_wide
            && matches!(
                rule.constraint,
                Some(
                    b::RuleConstraint::EdgeClearance { .. }
                        | b::RuleConstraint::HoleToHole { .. }
                        | b::RuleConstraint::AnnularRing { .. }
                )
            )
            && first
                .get(rule.kind.as_str())
                .is_some_and(|&rank| rank != rule.priority)
            || rule.board_wide
                && matches!(rule.constraint, Some(b::RuleConstraint::Clearance { .. }))
                && (rule.priority.zip(first_clearance)).is_some_and(|(own, first)| own < first);
        match rule.constraint {
            _ if !rule.enabled => off.push(label),
            _ if below => shadowed.push(label),
            Some(constraint) if rule.board_wide || targeted.carried.contains_key(&i) => {
                let selector = targeted.carried.get(&i).cloned();
                let id = format!("rule-{i}");
                if let Some(fields) = record.as_object_mut() {
                    fields.insert("rule".into(), json!(id));
                }
                if let b::RuleConstraint::TrackWidth {
                    min,
                    preferred,
                    max,
                } = constraint
                {
                    if min.is_none() || preferred.is_none() || max.is_none() {
                        by_layer.push(label);
                    }
                }
                let constraint = match constraint {
                    b::RuleConstraint::Clearance { min } => n::Constraint::Clearance { min },
                    b::RuleConstraint::EdgeClearance { min } => {
                        n::Constraint::EdgeClearance { min }
                    }
                    b::RuleConstraint::TrackWidth {
                        min,
                        preferred,
                        max,
                    } => n::Constraint::TrackWidth {
                        min,
                        preferred,
                        max,
                    },
                    b::RuleConstraint::HoleSize { min, max } => n::Constraint::HoleSize {
                        min: Some(min),
                        max: Some(max),
                    },
                    b::RuleConstraint::HoleToHole { min } => {
                        n::Constraint::board_minimum(n::BoardMinimum::HoleToHole, min)
                    }
                    b::RuleConstraint::AnnularRing { min } => {
                        n::Constraint::board_minimum(n::BoardMinimum::AnnularRing, min)
                    }
                };
                out.rules.insert(
                    id,
                    n::Rule {
                        name: Some(rule.name.clone()),
                        attributes: [
                            ("source_kind".to_string(), rule.kind.clone()),
                            ("source_scope".to_string(), scopes),
                        ]
                        .into_iter()
                        .collect(),
                        source_ref: None,
                        locked: None,
                        scope: vec![selector.unwrap_or(n::Selector::All)],
                        priority: rule.priority,
                        constraint,
                    },
                );
            }
            _ if targeted.outranked.contains(&i) => outranked.push(label),
            _ if typed.contains(rule.kind.as_str()) => beside.push(label),
            _ if !rule.board_wide => narrower.push(label),
            _ => {
                unread.push(label);
                unread_kinds.insert(plain_words(&rule.kind));
            }
        }
        records.push(record);
    }
    least_clearance(board, out, doc);
    if !records.is_empty() {
        doc.extensions.insert(
            SOURCE_RULES.into(),
            n::Extension {
                version: "1".into(),
                required: false,
                value: json!({ "rules": records }),
            },
        );
    }
    doc.notes.extend(retained(
        &format!(
            "Some design rules are of a kind, or have values, that we cannot read yet, so the \
             new file does not check them. Set them again in your design program. The kinds are: \
             {}.",
            listed(unread_kinds)
        ),
        unread,
    ));
    doc.notes.extend(retained(
        "Some design rules have different values on different layers. The new file loses those \
         values. Set them again in your design program.",
        by_layer,
    ));
    doc.notes.extend(retained(
        "Some design rules cover only some objects, so the new file does not check them. Set \
         them again in your design program.",
        narrower,
    ));
    doc.notes.extend(
        retained(
            "Some design rules change a board-wide rule for some objects only. The new file \
             checks only the board-wide values there, which may be wrong. Set these rules again \
             in your design program.",
            beside,
        )
        .map(|mut note| {
            note.severity = dutchman_board_core::Severity::Degraded;
            note
        }),
    );
    doc.notes.extend(
        retained(
            "Some design rules for one net or net class are omitted: a rule that ranks above \
             them covers the same objects, or may cover them. Check them in your design program.",
            outranked,
        )
        .map(|mut note| {
            note.severity = dutchman_board_core::Severity::Degraded;
            note
        }),
    );
    doc.notes.extend(retained(
        "Some design rules are omitted: a rule of the same kind, for every object, ranks above \
         them. You need to do nothing unless that rule is wrong.",
        shadowed,
    ));
    doc.notes.extend(retained(
        "Design rules that are switched off are not set in the new file. You need to do nothing \
         unless you want to switch one on again.",
        off,
    ));
}

/// The ID of the rule that [`least_clearance`] adds.
const LEAST_CLEARANCE: &str = "clearance-least";

/// A board without a clearance rule for every object that we can read would leave the clearance
/// unstated, and a program that checks the board would use a number of its own. When every
/// clearance rule that is on states a general number, no rule asks for less than the smallest of
/// them, so that one becomes a board-wide rule, with a note.
fn least_clearance(board: &b::Board, out: &mut n::Board, doc: &mut n::Document) {
    let on = || {
        let rules = board.design_rules.iter().enumerate();
        rules.filter(|(_, r)| r.enabled)
    };
    if on().any(|(_, r)| {
        r.board_wide && matches!(r.constraint, Some(b::RuleConstraint::Clearance { .. }))
    }) {
        return;
    }
    let mut least: Option<f64> = None;
    // The records of the rules whose own distances the new file does not have.
    let mut rules = Listed::default();
    for (i, rule) in on() {
        match rule.least_clearance {
            None => continue,
            Some(b::LeastClearance::Unknown) => return,
            Some(b::LeastClearance::Stated(min)) => {
                least = Some(least.map_or(min, |least| least.min(min)));
                rules.add(rule_record(i));
            }
        }
    }
    let Some(min) = least else {
        return;
    };
    out.rules.insert(
        LEAST_CLEARANCE.into(),
        n::Rule {
            name: None,
            attributes: [
                ("source_kind".to_string(), "Clearance".to_string()),
                (
                    "source_scope".to_string(),
                    "the least of the clearance rules that are on".to_string(),
                ),
            ]
            .into_iter()
            .collect(),
            source_ref: None,
            locked: None,
            scope: vec![n::Selector::All],
            priority: None,
            constraint: n::Constraint::Clearance { min },
        },
    );
    let note = Note::new(
        "target.intent_flattened",
        Stage::Encode,
        format!(
            "The original board has no one clearance rule for everything that we can read. The \
             new file uses {min} mm everywhere, the smallest clearance its rules give. It does \
             not ask for the larger distances that some rules or tables ask for. Check the \
             design rules there"
        ),
    );
    doc.notes.push(rules.note(note));
}

/// Converts a reader board and its decode notes into a valid document.
///
/// One object that is not valid does not stop the board. We repair a contour that crosses itself
/// where only one answer is possible, and leave out any other object that validation refuses,
/// each with a note. An outline, a layer, or a stack that is not valid returns an error, and
/// never an invalid document.
///
/// This knows no font files, so text on copper in a TrueType font is left out with a note, and the
/// size of another TrueType text is estimated. [`convert_read`] has them.
///
/// The limits are those of [`Budget::default`]. An error about one of them starts with its
/// stable code, such as `budget.max_work_units`.
pub fn convert(board: &b::Board, notes: &[b::Note]) -> Result<n::Document, b::ReadError> {
    convert_within(board, notes, &Budget::default()).map_err(read_error)
}

/// [`convert`] for everything a reader returns: with the fonts the board embeds, text on copper
/// becomes the exact outlines of its letters.
pub fn convert_read(read: &b::ReadOutcome) -> Result<n::Document, b::ReadError> {
    convert_read_within(read, &Budget::default()).map_err(read_error)
}

fn read_error(refusal: Refusal) -> b::ReadError {
    b::ReadError::Invalid(match refusal.kind {
        RefusalKind::Budget => refusal.to_string(),
        _ => refusal.message,
    })
}

/// [`convert`] with the caller's limits. The notes of the document count against
/// `max_output_bytes`. An exceeded limit refuses with `budget.` and the name of the limit, and
/// a board that has no valid neutral document with `convert.invalid`.
pub fn convert_within(
    board: &b::Board,
    notes: &[b::Note],
    budget: &Budget,
) -> Result<n::Document, Refusal> {
    build(board, notes, (&[], &[]), Options::default(), budget)
}

/// [`convert_read`] with the caller's limits, as [`convert_within`] has them.
pub fn convert_read_within(read: &b::ReadOutcome, budget: &Budget) -> Result<n::Document, Refusal> {
    build(
        &read.board,
        &read.notes,
        (&read.fonts, &read.models),
        Options::default(),
        budget,
    )
}

/// [`convert_read_within`] for a target that takes model files: a part body without one (an
/// outline with a height, or a ball) gets a STEP file that we make, as a resource of the
/// document.
pub fn convert_read_with_bodies(
    read: &b::ReadOutcome,
    budget: &Budget,
) -> Result<n::Document, Refusal> {
    build(
        &read.board,
        &read.notes,
        (&read.fonts, &read.models),
        Options {
            make_bodies: true,
            keep_links: false,
        },
        budget,
    )
}

/// [`convert_read_within`] for a KiCad board whose links to model files stay in the result: as
/// linked resources, which the KiCad writer writes as `model` lines. `make_bodies` is as in
/// [`convert_read_with_bodies`]. The links of other formats mean nothing to KiCad, so use this
/// for a KiCad source only.
pub fn convert_read_keeping_links(
    read: &b::ReadOutcome,
    budget: &Budget,
    make_bodies: bool,
) -> Result<n::Document, Refusal> {
    build(
        &read.board,
        &read.notes,
        (&read.fonts, &read.models),
        Options {
            make_bodies,
            keep_links: true,
        },
        budget,
    )
}

/// What a conversion does with 3D models.
#[derive(Clone, Copy, Default)]
struct Options {
    /// Make files for the bodies without one.
    make_bodies: bool,
    /// Keep the links to model files.
    keep_links: bool,
}

fn build(
    board: &b::Board,
    notes: &[b::Note],
    (fonts, files): (&[b::EmbeddedFont], &[b::EmbeddedModel]),
    options: Options,
    budget: &Budget,
) -> Result<n::Document, Refusal> {
    let mut limits = Limits {
        budget,
        work: WorkMeter::new(budget),
        notes: NoteMeter::default(),
    };
    let mut doc = n::Document::new("project");
    // The readers join outline pieces whose ends meet within 0.001 mm (the repository's
    // measurement tolerance), so a converted document cannot claim a finer one.
    doc.tolerances.linear = READER_JOIN_TOLERANCE;
    let mut out = n::Board {
        name: Some(board.name.clone()),
        ..n::Board::default()
    };
    if !board.outline.outer.segments.is_empty() {
        out.boundary
            .push(region(&board.outline.outer, &board.outline.cutouts));
        for further in &board.more_outlines {
            out.boundary.push(region(&further.outer, &further.cutouts));
        }
    } else if !board.outline.cutouts.is_empty() {
        dropped(
            &mut doc,
            "/outline/cutouts",
            format!(
                "{} cutout(s) of the board are missing from the new file, because the board has \
                 no outline that they could cut. Draw the outline and the cutouts there.",
                board.outline.cutouts.len()
            ),
        );
    }
    let lookup = Lookup::new(board);
    let stack = &lookup.stack;
    // The same for every outline layer, so it is worked out once.
    let has_outline = board.layers.iter().any(|l| l.kind == b::LayerKind::Outline);
    let widths = has_outline.then(|| outline_widths(board)).flatten();
    for (i, l) in board.layers.iter().enumerate() {
        let drawn = drawings::layer_kind(l);
        let kind = drawn.unwrap_or(match l.kind {
            b::LayerKind::Copper | b::LayerKind::Plane => "copper",
            b::LayerKind::Silkscreen => "silkscreen",
            b::LayerKind::SolderMask => "solder_mask",
            b::LayerKind::Paste => "paste",
            b::LayerKind::Outline => "outline",
            b::LayerKind::Other => "mechanical",
        });
        let side = match l.side {
            Some(b::Side::Top) => "top",
            Some(b::Side::Bottom) => "bottom",
            None if lookup.places.contains_key(&i) => "internal",
            None => "none",
        };
        let mut attributes = std::collections::BTreeMap::new();
        if let Some(shown) = board.shown_names.get(&l.name) {
            attributes.insert("shown_name", shown.clone());
        }
        if l.kind == b::LayerKind::Outline {
            if let Some(width) = board.outline_width {
                attributes.insert("outline_width", width.to_string());
            }
            if let Some(widths) = &widths {
                // Each such layer holds a copy.
                limits.work.spend(widths.len() as u64)?;
                attributes.insert("outline_widths", widths.clone());
            }
        }
        out.layers.insert(format!("layer-{i}"), serde_json::from_value(json!({"name":l.name,"kind":kind,"side":side,"roles":drawings::roles(l),"paired_layer":drawings::partner(board, i).map(|p| format!("layer-{p}")),"mapping_origin":{"origin":"source"},"attributes":attributes})).map_err(invalid)?);
        if let Some(message) = drawings::layer_losses(board, i, l) {
            dropped(&mut doc, &format!("/layers/{i}"), message);
        }
        if !stack.is_empty() && board.unplaced_copper.contains(&i) && goes_through(board) {
            dropped(
                &mut doc,
                &format!("/layers/{i}"),
                format!(
                    "We do not know where the copper layer {:?} lies between the other layers, \
                     so no pad or via that goes through the board has copper on it. Check that \
                     layer before you make the board.",
                    l.name
                ),
            );
        }
    }
    let mut named = BTreeSet::new();
    let mut models = models::Models::new(files, budget, options.make_bodies, options.keep_links);
    models.look(board);
    for (i, c) in board.components.iter().enumerate() {
        // A designator names one component of the document, and the first part keeps it.
        let repeated = !c.designator.is_empty() && !named.insert(c.designator.as_str());
        let designator = if repeated { "" } else { c.designator.as_str() };
        if repeated {
            dropped(
                &mut doc,
                &format!("/components/{i}/designator"),
                format!("An earlier part is already named {:?}.", c.designator),
            );
        }
        let fid = format!("footprint-{i}");
        let mut library = BTreeMap::new();
        if let Some(name) = &c.footprint_library {
            library.insert(n::LIBRARY_ATTRIBUTE, name);
        }
        out.footprints.insert(
            fid.clone(),
            serde_json::from_value(json!({"name":c.footprint,"attributes":library,"pads":{}}))
                .map_err(invalid)?,
        );
        out.components.insert(format!("component-{i}"), serde_json::from_value(json!({"attributes":{},"footprint":fid,"designator":designator,"value":if c.comment.is_empty() {None} else {Some(&c.comment)},"placement":{"position":point(c.at),"rotation":c.rotation_deg,"side":if c.side == b::Side::Top {"top"} else {"bottom"}},"body_mode":if c.models_hidden {"hidden"} else {"unknown"}})).map_err(invalid)?);
        if let Some(part) = out.components.get_mut(&format!("component-{i}")) {
            fit::part(c, part);
            models.part(c, part, &mut doc, &format!("/components/{i}"));
        }
        limits.check(1, &doc)?;
    }
    if models.takes_files() {
        free_bodies(board, &named, &mut models, &mut out, &mut doc, &mut limits)?;
    }
    models.finish(&mut doc);
    limits.check(board.strata.len(), &doc)?;
    stackup::write(board, &mut out, &mut doc)?;
    let mut widened = Vec::new();
    // The document has no line without a length. KiCad plots one as a dot of its pen, so each
    // becomes a filled circle of that size.
    let mut dots = Vec::new();
    for (i, g) in board.graphics.iter().enumerate() {
        if matches!(g, b::Graphic::Line { from, to, width, .. } if from == to && *width <= 0.0) {
            dropped(
                &mut doc,
                &format!("/graphics/{i}"),
                "A line that ends where it starts and has no width draws nothing, so it is \
                 omitted.",
            );
            continue;
        }
        let (layer, geometry, width, owner) = match g {
            b::Graphic::Area {
                layer,
                contour,
                holes,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Area {
                    region: region(contour, holes),
                },
                None,
                owner,
            ),
            b::Graphic::Path {
                layer,
                contour,
                width,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Path {
                    path: path(contour, None),
                },
                Some(*width),
                owner,
            ),
            b::Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            } if from == to => {
                dots.push(format!("/graphics/{i}"));
                let region = region(&dot(*from, *width), &[]);
                (*layer, n::GraphicGeometry::Area { region }, None, owner)
            }
            b::Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Path {
                    path: path(
                        &b::Contour {
                            segments: vec![b::Segment::Line {
                                from: *from,
                                to: *to,
                            }],
                        },
                        None,
                    ),
                },
                Some(*width),
                owner,
            ),
            b::Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner,
            } => (
                *layer,
                n::GraphicGeometry::Path {
                    path: path(
                        &b::Contour {
                            segments: vec![b::Segment::Arc {
                                center: *center,
                                radius: *radius,
                                start_deg: *start_deg,
                                end_deg: *end_deg,
                                clockwise: false,
                            }],
                        },
                        None,
                    ),
                },
                Some(*width),
                owner,
            ),
        };
        let width = match width {
            None => None,
            Some(w) => match widths::drawing(i, board.layers.get(layer), w, widths::start(g)) {
                widths::Drawn::As(w) => Some(w),
                widths::Drawn::Widened(w) => {
                    widened.push(format!("/graphics/{i}"));
                    Some(w)
                }
                widths::Drawn::Out(note) => {
                    doc.notes.push(*note);
                    limits.check(1, &doc)?;
                    continue;
                }
            },
        };
        let mut graphic = graphic_build::graphic_of(layer, geometry, width);
        if let (Some(style), Some(stroke)) = (
            board.appearance.line_styles.get(&i),
            graphic.stroke.as_mut(),
        ) {
            stroke.style = Some(match style {
                b::LineStyle::Dashed => n::StrokeStyle::Dashed,
                b::LineStyle::Dotted => n::StrokeStyle::Dotted,
                b::LineStyle::DashDot => n::StrokeStyle::DashDot,
                b::LineStyle::DashDotDot => n::StrokeStyle::DashDotDot,
            });
        }
        if let Some(name) = owner {
            match lookup.owner(name) {
                Ok(part) => graphic.owner = Some(drawings::part(part)),
                Err(reason) => dropped(&mut doc, &format!("/graphics/{i}/owner"), reason),
            }
        }
        out.graphics.insert(format!("graphic-{i}"), graphic);
        limits.check(1, &doc)?;
    }
    doc.notes.extend(widths::widened(widened));
    // What a piece of copper without a net name is on.
    let no_net = if board.nets_stated {
        n::NetRef::Unconnected
    } else {
        n::NetRef::Unknown
    };
    let mut zones = pours::Zones::new(board, &mut doc, &mut limits.work)?;
    let mut masks = mask::Masks::new(board, &mut out)?;
    let mut pastes = paste::Pastes::new(board, &mut out)?;
    // The drawings that became one more layer of a drilled pad.
    let mut merged = Vec::new();
    for (i, item) in board.copper.iter().enumerate() {
        limits.check(1, &doc)?;
        if matches!(item, b::CopperItem::Track { from, to, width, .. }
            if from == to && *width <= 0.0)
        {
            dropped(
                &mut doc,
                &format!("/copper/{i}"),
                "A track that ends where it starts and has no width makes no copper, so it is \
                 omitted.",
            );
            continue;
        }
        let id = format!("copper-{i}");
        let net = if let Some(name) = item.net() {
            let nid = format!("net-{}", name);
            out.nets.insert(
                nid.clone(),
                serde_json::from_value(json!({"net_name":name,"attributes":{}}))
                    .map_err(invalid)?,
            );
            n::NetRef::Net { id: nid }
        } else {
            no_net.clone()
        };
        if let b::CopperItem::Track {
            layer,
            from,
            to,
            width,
            ..
        } = item
        {
            if from == to {
                dots.push(format!("/copper/{i}"));
                out.copper_regions.insert(
                    id,
                    n::CopperRegion {
                        owner: None,
                        name: None,
                        attributes: Default::default(),
                        source_ref: None,
                        locked: None,
                        net,
                        layer: format!("layer-{layer}"),
                        regions: vec![region(&dot(*from, *width), &[])],
                    },
                );
                continue;
            }
        }
        let route = match item {
            b::CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => Some((
                *layer,
                b::Segment::Line {
                    from: *from,
                    to: *to,
                },
                *width,
            )),
            b::CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => Some((
                *layer,
                b::Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                },
                *width,
            )),
            _ => None,
        };
        if let Some((layer, segment, width)) = route {
            if width == 0.0 {
                let at = match segment {
                    b::Segment::Line { from, .. } => from,
                    b::Segment::Arc {
                        center,
                        radius,
                        start_deg,
                        ..
                    } => plain::on_circle(center, radius, start_deg),
                };
                doc.notes
                    .push(widths::track(i, board.layers.get(layer), at));
                continue;
            }
            out.routes.insert(
                id,
                n::Route {
                    name: None,
                    attributes: Default::default(),
                    source_ref: None,
                    locked: None,
                    net,
                    layer: format!("layer-{layer}"),
                    path: path(
                        &b::Contour {
                            segments: vec![segment],
                        },
                        None,
                    ),
                    width: n::Width::Fixed { width },
                    cap: None,
                    join: None,
                    owner: None,
                },
            );
            continue;
        }
        match item {
            b::CopperItem::Pad { .. } | b::CopperItem::PolygonPad { .. } => {
                // A pad may have a shape on each copper layer and settings for each mask.
                limits.check(stack.len() + lookup.masks.len(), &doc)?;
                limits.work.spend(copies(board, item, stack.len()) as u64)?;
                if lookup.drawings.later.contains_key(&i) {
                    // The layers of one pad of the file were never separate drawings.
                    if !board.further_layers.contains(&i) {
                        merged.push(format!("/copper/{i}"));
                    }
                    continue;
                }
                let settings = (&mut masks, &mut pastes);
                pad(&lookup, &mut out, &mut doc, (i, item), net, settings)?;
            }
            b::CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => {
                let areas = pours::areas(contour, holes, &mut limits.work)?;
                let Some(regions) = zones.take(i, &net, *layer, areas) else {
                    continue;
                };
                out.copper_regions.insert(
                    id,
                    n::CopperRegion {
                        owner: None,
                        name: None,
                        attributes: Default::default(),
                        source_ref: None,
                        locked: None,
                        net,
                        layer: format!("layer-{layer}"),
                        regions,
                    },
                );
            }
            b::CopperItem::Via {
                protection,
                at,
                diameter,
                drill,
                layers,
                ..
            } => {
                let place = |l: usize| lookup.places.get(&l).copied();
                let last = stack.len().checked_sub(1);
                let ends = match layers {
                    Some((a, z)) => place(*a).zip(place(*z)).map(|(a, z)| (a.min(z), a.max(z))),
                    None => last.map(|z| (0, z)),
                };
                let Some((from, to)) = ends else {
                    dropped(
                        &mut doc,
                        &format!("/copper/{i}"),
                        "This via joins layers that are not copper layers of the board, so it \
                         is missing from the new file. Add it there if you need it.",
                    );
                    continue;
                };
                let through = from == 0 && Some(to) == last;
                // The span alone tells these apart; a microvia reads as a blind via.
                let via_type = if through {
                    "through"
                } else if from == 0 || Some(to) == last {
                    "blind"
                } else {
                    "buried"
                };
                let count = to.saturating_sub(from).saturating_add(1);
                limits.check(count, &doc)?;
                let joined: Vec<_> = stack
                    .iter()
                    .skip(from)
                    .take(count)
                    .map(|l| format!("layer-{l}"))
                    .collect();
                let span = json!({"start":joined.first(),"end":joined.last()});
                let bore = if through {
                    json!({"type":"through"})
                } else {
                    json!({"type":"layers","start":joined.first(),"end":joined.last()})
                };
                // Where the file gives a layer's ring a size of its own.
                let rings = board.via_rings.get(&i);
                let shapes: serde_json::Map<String, serde_json::Value> = stack
                    .iter()
                    .skip(from)
                    .take(count)
                    .map(|l| {
                        let own = rings.and_then(|r| r.iter().find(|(layer, _)| layer == l));
                        let size = own.map_or(*diameter, |(_, size)| *size);
                        // No ring is left where the copper is no wider than the drill.
                        let ringless = rings.is_some() && size <= *drill;
                        let copper = if lookup.is_plane(*l) || ringless {
                            json!({"state":"no_copper"})
                        } else {
                            json!({"state":"shape","shape":{"type":"circle","diameter":size}})
                        };
                        (format!("layer-{l}"), copper)
                    })
                    .collect();
                let mut v: n::Via = serde_json::from_value(json!({"attributes":{},"net":net,"position":point(*at),"via_type":via_type,"span":span,"padstack":{"layers":shapes},"drills":[{"id":format!("drill-{i}"),"profile":{"type":"round","diameter":drill},"plating":"plated","span":bore}]})).map_err(invalid)?;
                masks.via(item, [from == 0, Some(to) == last], &mut v.padstack);
                v.protection = mask::protection(protection);
                out.vias.insert(id, v);
                if !through {
                    mask::unknown_kind(&mut doc, i);
                }
            }
            _ => dropped(
                &mut doc,
                &format!("/copper/{i}"),
                "This copper item is of a kind we cannot convert yet, so it and any hole in it \
                 are missing from the new file. Add it there by hand.",
            ),
        }
    }
    zones.finish(&mut out);
    if !dots.is_empty() {
        let count = dots.len();
        let message = format!(
            "{count} line(s) or track(s) end where they start. The new file holds each as a \
             filled circle as wide as the line, which is the same dot of ink or copper."
        );
        let mut note = Note::new("target.intent_flattened", Stage::Encode, message);
        note.count = count as u64;
        note.field_paths = dots;
        doc.notes.push(note);
    }
    if !merged.is_empty() {
        let count = merged.len();
        let message = format!(
            "{count} drawing(s) were one more layer of a drilled pad. The new file holds each as \
             part of its pad."
        );
        let mut note = Note::new("target.intent_flattened", Stage::Encode, message);
        note.count = count as u64;
        note.field_paths = merged;
        doc.notes.push(note);
    }
    // The pads of these that have a hole say it in an attribute.
    let apart: Vec<String> = board
        .outer_pads
        .iter()
        .filter(|i| {
            matches!(
                board.copper.get(**i),
                Some(
                    b::CopperItem::Pad { hole: None, .. }
                        | b::CopperItem::PolygonPad { hole: None, .. }
                )
            )
        })
        .map(|i| format!("/copper/{i}"))
        .collect();
    if !apart.is_empty() {
        let count = apart.len();
        let message = format!(
            "{count} pad(s) without a hole lie on both outer copper layers. The new file holds \
             each as two pads with the same number and net, one on each face."
        );
        let mut note = Note::new("target.intent_flattened", Stage::Encode, message);
        note.count = count as u64;
        note.field_paths = apart;
        doc.notes.push(note);
    }
    for (i, m) in board.mask_openings.iter().enumerate() {
        limits.check(lookup.masks.len(), &doc)?;
        let lid = if let Some((j, _)) = lookup.masks.iter().find(|(_, side)| *side == m.side) {
            format!("layer-{j}")
        } else {
            let id = format!("mask-{:?}", m.side);
            out.layers.insert(id.clone(),serde_json::from_value(json!({"attributes":{},"kind":"solder_mask","side":if m.side==b::Side::Top {"top"}else{"bottom"}})).map_err(invalid)?);
            id
        };
        out.graphics.insert(format!("mask-opening-{i}"),serde_json::from_value(json!({"attributes":{},"layer":lid,"filled":true,"geometry":{"type":"area","region":region(&m.contour,&m.holes)}})).map_err(invalid)?);
    }
    for (i, keepout) in board.keepouts.iter().enumerate() {
        limits.check(1, &doc)?;
        let part = keepout.owner.as_deref().map(|name| lookup.owner(name));
        keepouts::write(board, (i, keepout), part, &mut out, &mut doc);
    }
    let mut drawer = letters::Drawer::new(fonts);
    for (i, t) in board.texts.iter().enumerate() {
        // A text without letters draws nothing by itself. The readers use one to hold a knockout
        // symbol, such as a barcode whose caption is hidden.
        if t.content.trim().is_empty() {
            dropped(
                &mut doc,
                &path_of(i),
                "A text with no letters is missing from the new file. If it held a symbol cut \
                 out of copper or ink, such as a barcode, add that symbol there by hand.",
            );
            continue;
        }
        let kind = board.layers.get(t.layer).map(|l| l.kind);
        let copper = kind.filter(|k| matches!(k, b::LayerKind::Copper | b::LayerKind::Plane));
        if let Some(kind) = copper {
            match drawer.draw(t, kind, &mut limits)? {
                letters::Letters::Areas(regions, tolerance) => {
                    out.copper_regions.insert(
                        format!("copper-text-{i}"),
                        n::CopperRegion {
                            owner: None,
                            name: None,
                            attributes: Default::default(),
                            source_ref: None,
                            locked: None,
                            net: no_net.clone(),
                            layer: format!("layer-{}", t.layer),
                            regions,
                        },
                    );
                    doc.notes.push(letters::drawn_note(i, t, tolerance));
                    if t.component.is_some() {
                        // The letters are all there. Only their part is not.
                        let message = "This copper text was part of a footprint. Its letters are \
                                       copper of the board now, so moving the part does not move \
                                       them.";
                        doc.notes.push(
                            Note::new("target.intent_flattened", Stage::Encode, message).with_path(
                                format!("/boards/board/copper_regions/copper-text-{i}/owner"),
                            ),
                        );
                    }
                    limits.check(1, &doc)?;
                    continue;
                }
                letters::Letters::LeftOut(reason) => {
                    doc.notes.push(letters::left_out_note(i, t, &reason));
                    limits.check(1, &doc)?;
                    continue;
                }
                letters::Letters::Editable => {}
            }
        }
        let anchor = match (t.anchor.horizontal, t.anchor.vertical) {
            (b::HorizontalAnchor::Left, b::VerticalAnchor::Top) => "top_left",
            (b::HorizontalAnchor::Center, b::VerticalAnchor::Top) => "top_center",
            (b::HorizontalAnchor::Right, b::VerticalAnchor::Top) => "top_right",
            (b::HorizontalAnchor::Left, b::VerticalAnchor::Center) => "middle_left",
            (b::HorizontalAnchor::Center, b::VerticalAnchor::Center) => "center",
            (b::HorizontalAnchor::Right, b::VerticalAnchor::Center) => "middle_right",
            (b::HorizontalAnchor::Left, _) => "bottom_left",
            (b::HorizontalAnchor::Center, _) => "bottom_center",
            (b::HorizontalAnchor::Right, _) => "bottom_right",
        };
        let mut text: n::Text = serde_json::from_value(json!({"attributes":{},"text":t.content,"layer":format!("layer-{}",t.layer),"position":point(t.at),"rotation":t.rotation_deg,"size":t.height,"width":t.width,"mirror":t.mirrored,"anchor":anchor,"line_spacing":t.line_pitch,"wrap_width":t.wrap_width,"knockout":t.knockout})).map_err(invalid)?;
        drawings::set_font(&t.font, &mut text);
        if let Some(note) = drawings::set_size(i, t, fonts, &mut text) {
            doc.notes.push(note);
        }
        text.owner = t
            .component
            .filter(|c| *c < board.components.len())
            .map(drawings::part);
        doc.notes
            .extend(drawings::text_losses(i, t, copper.is_some()));
        out.texts.insert(format!("text-{i}"), text);
        // The font of each text is looked for among all fonts of the board.
        limits.check(fonts.len().saturating_add(1), &doc)?;
    }
    design_rules(board, &mut out, &mut doc);
    dimensions::extension(board, &out, &mut doc);
    classes::net_classes(board, &mut out, &mut doc, &mut limits)?;
    classes::differential_pairs(board, &mut out, &doc, &mut limits)?;
    classes::part_classes(board, &mut out, &mut doc, &mut limits)?;
    fit::variants(board, &mut out, &mut doc);
    kept::extensions(board, &out, budget, &mut doc);
    let lost_look = stackup::colors(board, &mut out);
    if !lost_look.is_empty() {
        dropped(
            &mut doc,
            "/appearance",
            format!(
                "Some details of how the board looks are missing from the new file: {}. Tell the \
                 board maker what you want.",
                b::english_list(&lost_look, b::Conjunction::And)
            ),
        );
    }
    if board.appearance.view_colors {
        let mut note = Note::new(
            "target.setting_derived",
            Stage::Encode,
            "The colors of the solder mask and silkscreen come from the design program's 3D view. \
             The original does not say that the board is ordered in them, and a board house may \
             read them from the new file: check them before you order.",
        );
        note.severity = dutchman_board_core::Severity::Info;
        doc.notes.push(note.with_path("/appearance"));
    }
    if !options.make_bodies && !board.free_models.is_empty() {
        dropped(
            &mut doc,
            "/free_models",
            "3D models that belong to no part are missing from the new file. The copper is not \
             affected.",
        );
    }
    masks.finish(&mut doc);
    pastes.finish(&mut doc);
    let carried = notes
        .iter()
        .filter(|note| !board.marks.read_notes.contains(&note.message));
    for note in carried
        .chain(&board.pour_notes)
        .chain(&board.marks.kept_notes)
    {
        if options.keep_links && models::kept_link_answers(&note.message) {
            continue;
        }
        if stackup::kept_field_answers(&note.message) {
            continue;
        }
        doc.notes.push(reader_note(note));
        limits.check(1, &doc)?;
    }
    doc.boards.insert("board".into(), out);
    limits.check(0, &doc)?;
    repair::settle(&mut doc, board, &mut limits)?;
    marks::write(board, &mut doc);
    pours::notes(board, &mut doc);
    doc.notes = dutchman_board_core::gather(std::mem::take(&mut doc.notes));
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(side: Option<b::Side>) -> b::Layer {
        b::Layer {
            name: "copper".into(),
            kind: b::LayerKind::Copper,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        }
    }

    /// A drawn pad on `layer` with a front shape of 100 lines and a bottom shape of 20.
    fn drawn_pad(layer: usize) -> b::CopperItem {
        let line = b::Segment::Line {
            from: b::Point { x: 0.0, y: 0.0 },
            to: b::Point { x: 1.0, y: 0.0 },
        };
        let shape = |lines: usize| b::Contour {
            segments: vec![line.clone(); lines],
        };
        b::CopperItem::PolygonPad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer,
            at: b::Point { x: 0.0, y: 0.0 },
            shapes: vec![shape(60), shape(40)],
            bottom: Some(vec![shape(20)]),
            hole: None,
            plated: false,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    #[test]
    fn a_drawn_pad_costs_its_lines_on_every_layer_that_gets_a_copy() {
        let board = b::Board {
            layers: vec![layer(Some(b::Side::Top)), layer(None)],
            ..b::Board::default()
        };
        // On all copper: 120 lines, 32 layers, 8 units each.
        assert_eq!(copies(&board, &drawn_pad(1), 32), 30_720);
        // On one face it is drawn once.
        assert_eq!(copies(&board, &drawn_pad(0), 32), 0);
    }
}
