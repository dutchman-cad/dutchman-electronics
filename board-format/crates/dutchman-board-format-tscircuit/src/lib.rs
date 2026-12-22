//! Deterministic Circuit JSON geometry projection, derived from the vendored ISC definitions.
use dutchman_board_core::{Budget, Disposition, Note, Refusal, RefusalKind, Stage};
use dutchman_board_format_neutral::sha256_hex;
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::{btree_map::Entry, BTreeMap};

mod areas;
mod fit;
mod growth;
mod joined;
mod mask;
mod ports;
mod silk;
mod spans;
mod surface;
use growth::{least_bytes, Growth, POINT_BYTES};

/// Completed artifact and inherited and additional loss accounting.
#[derive(Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub notes: Vec<Note>,
}
/// Millimeters or degrees: values this close are one value written twice.
const SAME_POINT: f64 = 1e-6;
/// Copying this many bytes of a pad to look for losses costs one work unit: about one corner.
const COPIED_BYTES: u64 = 16;
/// The sum of two angles within one turn. It keeps its sign, so -90 stays -90, and 450 becomes 90.
/// We bring each angle into one turn first, which is exact, so finite angles have a finite sum.
fn one_turn(a: f64, b: f64) -> f64 {
    (a % 360.0 + b % 360.0) % 360.0
}
fn entries(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flat_map(|m| m.iter())
}
fn loss(notes: &mut Vec<Note>, path: &str) {
    notes.push(
        Note::new(
            "target.feature_dropped",
            Stage::Encode,
            "Content outside the Circuit JSON geometry envelope was omitted",
        )
        .with_path(path),
    );
}
fn extras(v: &Value, allowed: &[&str], path: &str, notes: &mut Vec<Note>) {
    for (key, value) in entries(v) {
        let empty = value.is_null()
            || value.as_array().is_some_and(Vec::is_empty)
            || value.as_object().is_some_and(|m| m.is_empty());
        if !allowed.contains(&key.as_str()) && !empty {
            loss(notes, &format!("{path}/{key}"));
        }
    }
}
fn polygon(path: &[CurveUse]) -> Option<Vec<Point>> {
    let mut points = Vec::new();
    for segment in path {
        if !matches!(segment.curve, Curve::Line { .. }) {
            return None;
        }
        points.push(segment.endpoints()?.0);
    }
    (points.len() >= 3).then_some(points)
}
fn layer(board: &Board, id: &str) -> Option<&'static str> {
    side(board.layers.get(id)?.side)
}
fn side(s: Side) -> Option<&'static str> {
    match s {
        Side::Top => Some("top"),
        Side::Bottom => Some("bottom"),
        _ => None,
    }
}
/// The circle a closed contour draws, whole or as arcs of one carrier that go round once.
fn full_circle(path: &[CurveUse]) -> Option<(Point, f64)> {
    let first = path.first()?;
    if let (1, None, Curve::Circle { center, radius }) = (path.len(), first.interval, &first.curve)
    {
        return Some((*center, *radius));
    }
    let Curve::Arc { center, radius, .. } = first.curve else {
        return None;
    };
    // Arcs of a drawing may lie apart, so together they are a circle only when each goes on where
    // the one before it ends.
    let mut turn = 0.0;
    let mut last: Option<Point> = None;
    for s in path {
        let Curve::Arc {
            center: c,
            radius: r,
            sweep,
            ..
        } = s.curve
        else {
            return None;
        };
        if c.distance(center) > SAME_POINT || (r - radius).abs() > SAME_POINT {
            return None;
        }
        let (a, b) = s.effective_interval()?;
        let (from, to) = s.endpoints()?;
        if last.is_some_and(|p| p.distance(from) > SAME_POINT) {
            return None;
        }
        last = Some(to);
        turn += sweep * (b - a) * if s.reversed { -1.0 } else { 1.0 };
    }
    ((turn.abs() - 360.0).abs() <= SAME_POINT).then_some((center, radius))
}
/// An arc as chords with sagitta at most 0.0001 mm, reported as an approximation.
fn arc_points(
    s: &CurveUse,
    radius: f64,
    sweep: f64,
    path: &str,
    notes: &mut Vec<Note>,
    work: &mut dutchman_board_core::WorkMeter,
) -> Result<Vec<Point>, Refusal> {
    // Bound work before allocating.
    let (a, b) = s.effective_interval().ok_or_else(|| {
        Refusal::new(RefusalKind::Invalid, "encode.curve", "invalid arc interval")
    })?;
    let angle = 2.0 * (1.0 - 0.0001 / radius).clamp(-1.0, 1.0).acos();
    let count = (sweep.to_radians().abs() * (b - a) / angle).ceil().max(1.0);
    if !count.is_finite() || count > 50_000.0 {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "encode.arc_budget",
            "arc point budget exceeded",
        ));
    }
    let mut note = Note::new(
        "geometry.approximated",
        Stage::Encode,
        "Arc rendered as chords with sagitta at most 0.0001 mm",
    )
    .with_path(path);
    note.method = Some("Uniform angular chords".into());
    note.error_bound = Some(0.0001);
    notes.push(note);
    work.spend(count as u64 + 1)?;
    Ok(s.sample(count as usize))
}
/// The corners of a closed contour of lines and arcs; `None` for any other curve.
fn contour_points(
    path: &[CurveUse],
    note_path: &str,
    notes: &mut Vec<Note>,
    work: &mut dutchman_board_core::WorkMeter,
    growth: &mut Growth,
) -> Result<Option<Vec<Point>>, Refusal> {
    if let Some(points) = polygon(path) {
        return Ok(Some(points));
    }
    if path
        .iter()
        .any(|s| !matches!(s.curve, Curve::Line { .. } | Curve::Arc { .. }))
    {
        return Ok(None);
    }
    let mut points = Vec::new();
    for s in path {
        let mut part = match s.curve {
            Curve::Arc { radius, sweep, .. } => {
                arc_points(s, radius, sweep, note_path, notes, work)?
            }
            _ => s.sample(1),
        };
        // The next piece starts where this one ends.
        part.pop();
        points.extend(part);
        growth.report(notes)?;
        growth.room((points.len() as u64).saturating_mul(POINT_BYTES))?;
    }
    Ok((points.len() >= 3).then_some(points))
}
/// The corners of a polygon pad: a polygon, or one custom contour of straight edges.
fn corners(shape: &Shape) -> Option<Vec<Point>> {
    match shape {
        Shape::Polygon { points } => Some(points.clone()),
        Shape::Custom { operations } => match operations.as_slice() {
            [only]
                if only.op == ShapeOp::Union
                    && only.region.holes.is_empty()
                    && only.region.fill_rule.is_none() =>
            {
                polygon(&only.region.outer)
            }
            _ => None,
        },
        _ => None,
    }
}
/// The width, height, and corner radius of a rectangle whose four corners are rounded alike.
fn rounded(shape: &Shape) -> Option<(f64, f64, f64)> {
    let Shape::RoundedRectangle {
        width,
        height,
        corner_radius,
        corner_radius_ratio,
        corners: None,
    } = shape
    else {
        return None;
    };
    let radius = corner_radius.or_else(|| corner_radius_ratio.map(|r| r * width.min(*height)))?;
    Some((*width, *height, radius))
}
fn drill(ds: &[Drill]) -> Option<&Drill> {
    let d = ds.first()?;
    (ds.len() == 1
        && d.span == DrillSpan::Through
        && d.plating == Plating::Plated
        && d.backdrill.is_none()
        && d.offset == Point::default())
    .then_some(d)
}
fn round_drill(ds: &[Drill]) -> Option<f64> {
    match drill(ds)?.profile {
        DrillProfile::Round { diameter } => Some(diameter),
        _ => None,
    }
}
fn serialized<T: serde::Serialize>(v: &T) -> Value {
    // Serialization is used only for loss accounting, never for geometry.
    serde_json::to_value(v).unwrap_or(Value::Null)
}
fn transform(p: Point, place: &Placement) -> Point {
    let (sn, cs) = (place.rotation % 360.0).to_radians().sin_cos();
    // Bottom-side placement flips local Y (docs/neutral-format/model.md, "Frames and sides").
    let y = if place.side == Side::Bottom {
        -p.y
    } else {
        p.y
    };
    Point::new(
        place.position.x + p.x * cs - y * sn,
        place.position.y + p.x * sn + y * cs,
    )
}
/// What every part that uses a footprint repeats: the paths of its fields that are not written,
/// and the work of copying its pads. We find both once.
fn shared(fp: &Footprint) -> (Vec<String>, u64) {
    let value = serialized(fp);
    let mut lost = Vec::new();
    extras(&value, &["pads"], "/footprint", &mut lost);
    let paths = lost.into_iter().flat_map(|note| note.field_paths).collect();
    (
        paths,
        value.get("pads").map_or(0, least_bytes) / COPIED_BYTES,
    )
}
fn pads(
    (copper, planes): (&areas::Copper, &joined::Joined),
    fp: &Footprint,
    component: &Component,
    (owner, source): (&str, &str),
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (growth, work): (&mut Growth, &mut dutchman_board_core::WorkMeter),
) -> Result<(), Refusal> {
    let place = &component.placement;
    for (id, p) in &fp.pads {
        growth.check(out, notes)?;
        let element = format!("{owner}/pads/{id}");
        let path = format!("{source}/pads/{id}");
        if areas::copperless_pad(copper, p, place, (owner, path.as_str()), out, notes) {
            continue;
        }
        if p.padstack.layers.values().any(|l| matches!(l, LayerShape::Shape {offset,rotation,..} if *offset != Point::default() || *rotation != 0.0)) {loss(notes,&path);continue;}
        let ls: Vec<_> = p
            .padstack
            .layers
            .iter()
            .filter(|(id, _)| copper.is_copper(id))
            .filter_map(|(id, l)| match l {
                LayerShape::Shape {
                    shape,
                    offset,
                    rotation,
                } if *offset == Point::default() && *rotation == 0.0 => Some((id, shape)),
                _ => None,
            })
            .collect();
        let Some((_, s)) = ls.first() else {
            loss(notes, &path);
            continue;
        };
        let bottom = place.side == Side::Bottom;
        let sign = if bottom { -1.0 } else { 1.0 };
        let angle = one_turn(place.rotation, sign * p.rotation);
        let pos = transform(p.position, place);
        let on_board = |pt: &Point| {
            let (sn, cs) = (p.rotation % 360.0).to_radians().sin_cos();
            transform(
                Point::new(
                    p.position.x + pt.x * cs - pt.y * sn,
                    p.position.y + pt.x * sn + pt.y * cs,
                ),
                place,
            )
        };
        // The number is the pad's port hint; a pad on a net also gets a port named by it.
        let written = ["number", "position", "rotation", "padstack", "drills"];
        if p.drills.is_empty() {
            let mut faces = Vec::new();
            for (lid, shape) in &ls {
                let (layer, local) = match copper.name(lid) {
                    Some("top") => (Some(if bottom { "bottom" } else { "top" }), Some(Side::Top)),
                    Some("bottom") => {
                        let layer = if bottom { "top" } else { "bottom" };
                        (Some(layer), Some(Side::Bottom))
                    }
                    // The model does not say which inner layer a bottom-side part's pad ends up on.
                    Some(_) if bottom => (None, None),
                    name => (name, None),
                };
                let Some(layer) = layer else {
                    loss(notes, &format!("{path}/padstack/layers/{lid}"));
                    continue;
                };
                faces.push(surface::Face {
                    id: lid,
                    shape,
                    layer,
                    local,
                    angle,
                });
            }
            surface::sort(&mut faces);
            let masks = mask::surface(copper.board, &p.padstack, &path, notes);
            let mut count = 0usize;
            for face in &faces {
                let Some(mut e) = surface::copper(face, on_board) else {
                    loss(notes, &format!("{path}/padstack/layers/{}", face.id));
                    continue;
                };
                mask::on_face(&masks, face.local, &mut e, &path, notes);
                let id = surface::id(&element, face.layer, count == 0);
                count += 1;
                if let Some(m) = e.as_object_mut() {
                    m.insert("pcb_smtpad_id".into(), json!(id));
                    m.insert("layer".into(), json!(face.layer));
                    m.insert("pcb_component_id".into(), json!(owner));
                    if let Some(number) = &p.number {
                        m.insert("port_hints".into(), json!([number]));
                    }
                    // A polygon has absolute coordinates; the schema has no center fields.
                    if corners(face.shape).is_none() {
                        m.insert("x".into(), json!(pos.x));
                        m.insert("y".into(), json!(pos.y));
                    }
                }
                let paste = surface::paste(copper.board, &p.padstack, face, &e, &path, notes);
                out.push(e);
                out.extend(paste);
            }
            surface::split(count, &path, notes);
            if count == 0 {
                loss(notes, &path);
                continue;
            }
            mask::off_face(&masks, &faces, &path, notes);
            surface::unheld(copper, &p.padstack, &faces, &path, notes);
            extras(&serialized(p), &written, &path, notes);
            extras(
                &serialized(&p.padstack),
                &["layers", "margins", "tenting"],
                &format!("{path}/padstack"),
                notes,
            );
            continue;
        }
        let mut e = {
            if ls.iter().any(|(_, other)| other != s) {
                loss(notes, &path);
                continue;
            }
            let Some(d) = drill(&p.drills) else {
                loss(notes, &path);
                continue;
            };
            match (s, &d.profile) {
                (Shape::Circle { diameter }, DrillProfile::Round { diameter: hole }) => {
                    json!({"type":"pcb_plated_hole","shape":"circle","outer_diameter":diameter,"hole_diameter":hole})
                }
                (Shape::Rectangle { width, height }, DrillProfile::Round { diameter }) => {
                    json!({"type":"pcb_plated_hole","shape":"circular_hole_with_rect_pad","hole_shape":"circle","pad_shape":"rect","rect_pad_width":width,"rect_pad_height":height,"hole_diameter":diameter,"hole_offset_x":0,"hole_offset_y":0,"rect_ccw_rotation":angle})
                }
                (
                    Shape::Oval { width, height },
                    DrillProfile::Slot {
                        width: hw,
                        length,
                        rotation,
                    },
                ) if areas::odd_quarter(*rotation).is_some() => {
                    // The slot has no turn of its own here, only a width and a height.
                    let (w, h) = if areas::odd_quarter(*rotation) == Some(true) {
                        (hw, length)
                    } else {
                        (length, hw)
                    };
                    json!({"type":"pcb_plated_hole","shape":"pill","outer_width":width,"outer_height":height,"hole_width":w,"hole_height":h,"ccw_rotation":angle})
                }
                (
                    Shape::Rectangle { width, height },
                    DrillProfile::Slot {
                        width: hw,
                        length,
                        rotation,
                    },
                ) => {
                    json!({"type":"pcb_plated_hole","shape":"rotated_pill_hole_with_rect_pad","hole_shape":"rotated_pill","pad_shape":"rect","rect_pad_width":width,"rect_pad_height":height,"rect_ccw_rotation":angle,"hole_width":length,"hole_height":hw,"hole_ccw_rotation":one_turn(angle, sign * rotation),"hole_offset_x":0,"hole_offset_y":0})
                }
                (Shape::RoundedRectangle { .. }, DrillProfile::Round { diameter }) => {
                    let Some((width, height, radius)) = rounded(s) else {
                        loss(notes, &path);
                        continue;
                    };
                    json!({"type":"pcb_plated_hole","shape":"circular_hole_with_rect_pad","hole_shape":"circle","pad_shape":"rect","rect_pad_width":width,"rect_pad_height":height,"rect_border_radius":radius,"hole_diameter":diameter,"hole_offset_x":0,"hole_offset_y":0,"rect_ccw_rotation":angle})
                }
                (
                    Shape::RoundedRectangle { .. },
                    DrillProfile::Slot {
                        width: hw,
                        length,
                        rotation,
                    },
                ) => {
                    let Some((width, height, radius)) = rounded(s) else {
                        loss(notes, &path);
                        continue;
                    };
                    json!({"type":"pcb_plated_hole","shape":"rotated_pill_hole_with_rect_pad","hole_shape":"rotated_pill","pad_shape":"rect","rect_pad_width":width,"rect_pad_height":height,"rect_border_radius":radius,"rect_ccw_rotation":angle,"hole_width":length,"hole_height":hw,"hole_ccw_rotation":one_turn(angle, sign * rotation),"hole_offset_x":0,"hole_offset_y":0})
                }
                (
                    Shape::Circle { diameter },
                    DrillProfile::Slot {
                        width: hw,
                        length,
                        rotation,
                    },
                ) => {
                    // A circle looks the same at any angle, so the pad takes the turn of its slot.
                    json!({"type":"pcb_plated_hole","shape":"pill","outer_width":diameter,"outer_height":diameter,"hole_width":length,"hole_height":hw,"ccw_rotation":one_turn(angle, sign * rotation)})
                }
                (shape, DrillProfile::Round { diameter }) => {
                    let Some(points) = corners(shape) else {
                        loss(notes, &path);
                        continue;
                    };
                    // The outline is given from the pad's own position, along the board's axes.
                    let outline: Vec<_> = points
                        .iter()
                        .map(on_board)
                        .map(|c| Point::new(c.x - pos.x, c.y - pos.y))
                        .collect();
                    json!({"type":"pcb_plated_hole","shape":"hole_with_polygon_pad","hole_shape":"circle","hole_diameter":diameter,"pad_outline":outline,"hole_offset_x":0,"hole_offset_y":0,"ccw_rotation":0})
                }
                _ => {
                    loss(notes, &path);
                    continue;
                }
            }
        };
        let stack = (&p.padstack, component.pad_nets.get(id));
        let joined = planes.layers(copper, stack, (pos, bottom), work)?;
        joined::note(&joined, &path, notes);
        let layers = copper.through(&p.padstack, bottom, &joined);
        copper.unheld(&p.padstack, s, &layers, bottom, &path, notes);
        copper.assumed(&p.padstack, &path, notes);
        mask::through_pad(copper.board, &p.padstack, &mut e, &path, notes);
        if let Some(m) = e.as_object_mut() {
            m.insert("pcb_plated_hole_id".into(), json!(element));
            m.insert("layers".into(), json!(layers));
            m.insert("pcb_component_id".into(), json!(owner));
            if let Some(number) = &p.number {
                m.insert("port_hints".into(), json!([number]));
            }
            m.insert("x".into(), json!(pos.x));
            m.insert("y".into(), json!(pos.y));
        }
        out.push(e);
        extras(&serialized(p), &written, &path, notes);
        extras(
            &serialized(&p.padstack),
            &["layers", "margins", "tenting"],
            &format!("{path}/padstack"),
            notes,
        );
        for (i, d) in p.drills.iter().enumerate() {
            extras(
                &serialized(d),
                &["id", "profile", "offset", "plating", "span"],
                &format!("{path}/drills/{i}"),
                notes,
            );
        }
    }
    Ok(())
}

/// What belongs to one net, each list in ID order.
#[derive(Default)]
struct Members<'a> {
    /// The component's ID, the component, and the pad's ID.
    pads: Vec<(&'a str, &'a Component, &'a str)>,
    routes: Vec<&'a str>,
    vias: Vec<&'a str>,
}
/// The members of every net, collected in one pass over the board.
fn members(b: &Board) -> BTreeMap<&str, Members<'_>> {
    let mut nets: BTreeMap<&str, Members> = BTreeMap::new();
    for (cid, c) in &b.components {
        for (pid, reference) in &c.pad_nets {
            if let NetRef::Net { id } = reference {
                nets.entry(id).or_default().pads.push((cid, c, pid));
            }
        }
    }
    for (id, route) in &b.routes {
        if let NetRef::Net { id: net } = &route.net {
            nets.entry(net).or_default().routes.push(id);
        }
    }
    for (id, via) in &b.vias {
        if let NetRef::Net { id: net } = &via.net {
            nets.entry(net).or_default().vias.push(id);
        }
    }
    nets
}
/// Where the first element with each value of an ID field is.
fn places(out: &[Value], id: impl Fn(&Value) -> Option<&Value>) -> BTreeMap<String, usize> {
    let mut places = BTreeMap::new();
    for (i, e) in out.iter().enumerate() {
        if let Some(id) = id(e).and_then(Value::as_str) {
            places.entry(id.to_string()).or_insert(i);
        }
    }
    places
}
fn connectivity(
    b: &Board,
    bid: &str,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    work: &mut dutchman_board_core::WorkMeter,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    let members = members(b);
    let mut names: BTreeMap<&str, BTreeMap<&str, String>> = BTreeMap::new();
    let none = Members::default();
    let pads = places(out, |e| {
        e.get("pcb_smtpad_id")
            .or_else(|| e.get("pcb_plated_hole_id"))
    });
    let traces = places(out, |e| e.get("pcb_trace_id"));
    let vias = places(out, |e| e.get("pcb_via_id"));
    for (nid, net) in &b.nets {
        let members = members.get(nid.as_str()).unwrap_or(&none);
        let net_id = format!("{bid}/nets/{nid}");
        let trace_id = format!("{net_id}/trace");
        let mut ports = Vec::new();
        for (cid, c, pid) in &members.pads {
            let pad_id = format!("{bid}/{cid}/pads/{pid}");
            let source = format!("/boards/{bid}/components/{cid}/pads/{pid}");
            let Some(footprint) = b.footprints.get(&c.footprint) else {
                continue;
            };
            let Some(pad) = footprint.pads.get(*pid) else {
                continue;
            };
            let Some(element) = pads.get(&pad_id).and_then(|i| out.get_mut(*i)) else {
                loss(notes, &source);
                growth.report(notes)?;
                continue;
            };
            let generated = match names.entry(c.footprint.as_str()) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(ports::generated(footprint, work)?),
            };
            let name = ports::name(generated, pid, pad, &source, notes);
            let port_id = format!("{pad_id}/port");
            element["pcb_port_id"] = json!(port_id);
            let mut layers = element
                .get("layers")
                .cloned()
                .unwrap_or_else(|| json!([element.get("layer")]));
            // A pad without a hole has one more element for each further copper layer.
            let shapes = pad.padstack.layers.len();
            if pad.drills.is_empty() && shapes > 1 {
                for layer in ["top", "bottom"].into_iter().chain(areas::INNER) {
                    let id = surface::id(&pad_id, layer, false);
                    let more = pads.get(&id).and_then(|i| out.get_mut(*i));
                    if let (Some(more), Some(layers)) = (more, layers.as_array_mut()) {
                        more["pcb_port_id"] = json!(port_id);
                        layers.push(json!(layer));
                    }
                }
            }
            let pos = transform(pad.position, &c.placement);
            out.push(json!({"type":"source_port","source_port_id":port_id,"source_component_id":format!("{bid}/{cid}"),"name":name}));
            out.push(json!({"type":"pcb_port","pcb_port_id":port_id,"source_port_id":port_id,"pcb_component_id":format!("{bid}/{cid}"),"x":pos.x,"y":pos.y,"layers":layers}));
            ports.push(port_id);
            growth.check(out, notes)?;
        }
        out.push(json!({"type":"source_net","source_net_id":net_id,"name":net.net_name,"member_source_group_ids":[]}));
        out.push(json!({"type":"source_trace","source_trace_id":trace_id,"connected_source_net_ids":[net_id],"connected_source_port_ids":ports}));
        extras(
            &serialized(net),
            &["net_name", "pins"],
            &format!("/boards/{net_id}"),
            notes,
        );
        growth.check(out, notes)?;
        for id in &members.routes {
            let path = format!("/boards/{bid}/routes/{id}");
            if let Some(e) = traces.get(&path).and_then(|i| out.get_mut(*i)) {
                e["source_trace_id"] = json!(trace_id);
                growth.add(&trace_id)?;
            }
        }
        for id in &members.vias {
            let path = format!("/boards/{bid}/vias/{id}");
            if let Some(e) = vias.get(&path).and_then(|i| out.get_mut(*i)) {
                e["source_net_id"] = json!(net_id);
                e["source_trace_id"] = json!(trace_id);
                growth.add(&net_id)?;
                growth.add(&trace_id)?;
            }
        }
    }
    Ok(())
}
fn text_elements(
    b: &Board,
    bp: &str,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    for (id, t) in &b.texts {
        growth.check(out, notes)?;
        let path = format!("{bp}/texts/{id}");
        let kind = match b.layers.get(&t.layer).map(|l| l.kind) {
            Some(LayerKind::Silkscreen) => "pcb_silkscreen_text",
            Some(LayerKind::Copper) => "pcb_copper_text",
            _ => {
                loss(notes, &path);
                continue;
            }
        };
        let Some(l) = layer(b, &t.layer) else {
            loss(notes, &path);
            continue;
        };
        let anchor = match t.anchor {
            Anchor::TopLeft => "top_left",
            Anchor::TopCenter => "top_center",
            Anchor::TopRight => "top_right",
            Anchor::MiddleLeft => "center_left",
            Anchor::Center => "center",
            Anchor::MiddleRight => "center_right",
            Anchor::BottomLeft => "bottom_left",
            Anchor::BottomCenter => "bottom_center",
            Anchor::BottomRight => "bottom_right",
        };
        let mut e = json!({"type":kind,"pcb_component_id":"","font":"tscircuit2024","text":t.text,"font_size":t.size,"layer":l,"anchor_position":t.position,"anchor_alignment":anchor,"ccw_rotation":t.rotation,"is_mirrored":t.mirror.unwrap_or(false),"is_knockout":t.knockout.unwrap_or(false)});
        if let Some(fields) = e.as_object_mut() {
            fields.insert(format!("{kind}_id"), json!(path));
        }
        out.push(e);
        extras(
            &serialized(t),
            &[
                "text", "size", "layer", "anchor", "position", "rotation", "mirror", "knockout",
            ],
            &path,
            notes,
        );
        // The target font is fixed, even when the source leaves its font unknown.
        loss(notes, &format!("{path}/font"));
    }
    Ok(())
}
/// The thickness the board states. A board that states none may still place its outer copper: the
/// distance between those faces then stands in for it, with a note.
fn thickness(board: &Board, path: &str, notes: &mut Vec<Note>) -> Option<f64> {
    let stackup = board.stackup.as_ref()?;
    if stackup.nominal_thickness.is_some() {
        return stackup.nominal_thickness;
    }
    let outer = |wanted: Side| {
        stackup.strata.iter().find(|s| {
            let layer = s.layer.as_ref().and_then(|id| board.layers.get(id));
            layer.is_some_and(|l| l.kind == LayerKind::Copper && l.side == wanted)
        })
    };
    let between = outer(Side::Top)?.z_top? - outer(Side::Bottom)?.z_bottom?;
    if !between.is_finite() || between <= 0.0 {
        return None;
    }
    notes.push(
        Note::new(
            "source.recovery_applied",
            Stage::Encode,
            format!("The board states no thickness; the {between:.3} mm between its outer copper faces is used"),
        )
        .with_disposition(Disposition::Substituted)
        .with_path(format!("{path}/stackup/nominal_thickness")),
    );
    Some(between)
}

/// Validates, plans losses, and encodes one array. Strict mode refuses any inherited or new loss.
pub fn encode(doc: &Document, budget: &Budget, strict: bool) -> Result<Encoded, Refusal> {
    let checked = dutchman_board_model::check(doc, budget)?;
    if !checked.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "encode.invalid_document",
            "the document has validation findings",
        ));
    }
    let mut notes = doc.notes.clone();
    notes.extend(checked.notes);
    let mut out = Vec::new();
    let mut work = dutchman_board_core::WorkMeter::new(budget);
    let mut growth = Growth::new(budget);
    extras(
        &serialized(doc),
        &[
            "format",
            "format_version",
            "units",
            "tolerances",
            "boards",
            "notes",
        ],
        "",
        &mut notes,
    );
    if doc.boards.len() > 1 {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "encode.multiple_boards",
            "the writer accepts at most one board",
        ));
    }
    for (bid, b) in &doc.boards {
        let bp = format!("/boards/{bid}");
        let copper = areas::Copper::new(b);
        let planes = joined::Joined::new(b, &mut work)?;
        extras(
            &serialized(b),
            &[
                "boundary",
                "stackup",
                "layers",
                "components",
                "footprints",
                "routes",
                "vias",
                "drills",
                "copper_regions",
                "zones",
                "graphics",
                "texts",
                "nets",
                "variants",
            ],
            &bp,
            &mut notes,
        );
        fit::variants(b, &bp, &mut notes, &mut growth)?;
        if let Some(region) = b.boundary.first() {
            if b.boundary.len() != 1 {
                loss(&mut notes, &format!("{bp}/boundary"));
            }
            let outer = format!("{bp}/boundary");
            if let Some(points) =
                contour_points(&region.outer, &outer, &mut notes, &mut work, &mut growth)?
            {
                let minx = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
                let maxx = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
                let miny = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
                let maxy = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
                let thickness = thickness(b, &bp, &mut notes).ok_or_else(|| {
                    Refusal::new(
                        RefusalKind::Unsupported,
                        "encode.thickness",
                        "board thickness must be known",
                    )
                })?;
                // A layer without a side stands for all copper; it is not in the stack.
                let copper_layers = b
                    .layers
                    .values()
                    .filter(|l| l.kind == LayerKind::Copper && l.side != Side::None)
                    .count();
                growth.points(out.len(), "outline", &points)?;
                out.push(json!({"type":"pcb_board","pcb_board_id":bid,"shape":"polygon","outline":[],"center":{"x":(minx+maxx)/2.0,"y":(miny+maxy)/2.0},"width":maxx-minx,"height":maxy-miny,"thickness":thickness,"num_layers":copper_layers}));
                for (i, h) in region.holes.iter().enumerate() {
                    let cutout = format!("{bid}/cutout/{i}");
                    let path = format!("{bp}/boundary/holes/{i}");
                    if let Some((center, radius)) = full_circle(h) {
                        out.push(json!({"type":"pcb_cutout","pcb_cutout_id":cutout,"shape":"circle","center":center,"radius":radius}));
                    } else if let Some(points) =
                        contour_points(h, &path, &mut notes, &mut work, &mut growth)?
                    {
                        growth.points(out.len(), "points", &points)?;
                        out.push(json!({"type":"pcb_cutout","pcb_cutout_id":cutout,"shape":"polygon","points":[]}));
                    } else {
                        loss(&mut notes, &path);
                    }
                    growth.check(&out, &notes)?;
                }
            } else {
                loss(&mut notes, &format!("{bp}/boundary"));
            }
        }
        extras(
            &serialized(&b.stackup),
            &["nominal_thickness"],
            &format!("{bp}/stackup"),
            &mut notes,
        );
        if !b.layers.is_empty() {
            loss(&mut notes, &format!("{bp}/layers"));
        }
        if !b.footprints.is_empty() {
            loss(&mut notes, &format!("{bp}/footprints"));
        }
        let mut footprints: BTreeMap<&str, (Vec<String>, u64)> = BTreeMap::new();
        for (id, c) in &b.components {
            growth.report(&notes)?;
            let owner = format!("{bid}/{id}");
            let source = format!("{bp}/components/{id}");
            let p = &c.placement;
            if p.transform.is_some() || p.mirror == Some(true) {
                loss(&mut notes, &source);
                continue;
            }
            let Some(l) = side(p.side) else {
                loss(&mut notes, &source);
                continue;
            };
            loss(&mut notes, &format!("{source}/package_bounds_and_kind"));
            out.push(json!({"type":"source_component","source_component_id":owner,"name":c.designator,"ftype":"simple_chip"}));
            let mut element = json!({"type":"pcb_component","pcb_component_id":owner,"source_component_id":owner,"center":p.position,"rotation":p.rotation,"layer":l,"width":0,"height":0});
            fit::mark(c, &mut element);
            out.push(element);
            if let Some(fp) = b.footprints.get(&c.footprint) {
                let (lost, copied) = footprints
                    .entry(c.footprint.as_str())
                    .or_insert_with(|| shared(fp));
                // Each pad looks at the named copper layers, and is copied to find its losses.
                let looked_at = (fp.pads.len() as u64).saturating_mul(copper.named());
                work.spend(looked_at.saturating_add(*copied))?;
                let paths = (owner.as_str(), source.as_str());
                let stack = (&copper, &planes);
                let limits = (&mut growth, &mut work);
                pads(stack, fp, c, paths, &mut out, &mut notes, limits)?;
                for field in lost.iter() {
                    loss(&mut notes, &format!("{source}{field}"));
                }
            }
            // At height 0 the part sits on the board, where every part of the target does.
            let placed: &[&str] = if p.z == 0.0 {
                &["position", "rotation", "side", "z"]
            } else {
                &["position", "rotation", "side"]
            };
            extras(
                &serialized(p),
                placed,
                &format!("{source}/placement"),
                &mut notes,
            );
            let unknown = c
                .pad_nets
                .iter()
                .filter(|(_, net)| matches!(net, NetRef::Unknown))
                .map(|(pad, _)| pad);
            // The net of a pad that `pad_nets` leaves out is unknown too.
            let left_out = b
                .footprints
                .get(&c.footprint)
                .into_iter()
                .flat_map(|fp| fp.pads.keys())
                .filter(|pad| !c.pad_nets.contains_key(*pad));
            for pad in unknown.chain(left_out) {
                loss(&mut notes, &format!("{source}/pad_nets/{pad}"));
                growth.report(&notes)?;
            }
            let mut kept = vec![
                "placement",
                "designator",
                "footprint",
                "pad_nets",
                "fitted",
                "properties",
            ];
            // A body that nothing is known about is not lost.
            if c.body_mode == BodyMode::Unknown {
                kept.push("body_mode");
            }
            extras(&serialized(c), &kept, &source, &mut notes);
            fit::properties(c, &source, &mut notes, &mut growth)?;
            growth.check(&out, &notes)?;
        }
        for (id, v) in &b.vias {
            let path = format!("{bp}/vias/{id}");
            work.spend(copper.named())?;
            let stack = (&v.padstack, Some(&v.net));
            let joined = planes.layers(&copper, stack, (v.position, false), &mut work)?;
            if spans::via(&copper, (v, joined.as_slice()), &path, &mut out, &mut notes) {
                growth.check(&out, &notes)?;
                continue;
            }
            let shapes: Vec<_> = v
                .padstack
                .layers
                .iter()
                .filter(|(id, _)| copper.is_copper(id))
                .filter_map(|(_, l)| match l {
                    LayerShape::Shape {
                        shape,
                        offset,
                        rotation,
                    } if *offset == Point::default() && *rotation == 0.0 => Some(shape),
                    _ => None,
                })
                .collect();
            if let (Some(hole), Some(Shape::Circle { diameter })) =
                (round_drill(&v.drills), shapes.first().copied())
            {
                if v.via_type == ViaType::Through
                    && shapes.iter().all(|s| Some(*s) == shapes.first().copied())
                {
                    let layers = copper.through(&v.padstack, false, &joined);
                    let mut e = json!({"type":"pcb_via","pcb_via_id":path,"x":v.position.x,"y":v.position.y,"outer_diameter":diameter,"hole_diameter":hole,"layers":layers,"through_hole":true});
                    let ring = Shape::Circle {
                        diameter: *diameter,
                    };
                    copper.unheld(&v.padstack, &ring, &layers, false, &path, &mut notes);
                    copper.assumed(&v.padstack, &path, &mut notes);
                    spans::details(&copper, (v, joined.as_slice()), &mut e, &path, &mut notes);
                    out.push(e);
                    growth.check(&out, &notes)?;
                    continue;
                }
            }
            loss(&mut notes, &path);
            growth.check(&out, &notes)?;
        }
        for (id, r) in &b.routes {
            growth.report(&notes)?;
            let path = format!("{bp}/routes/{id}");
            let (Some(l), Width::Fixed { width }) = (copper.name(&r.layer), &r.width) else {
                loss(&mut notes, &path);
                continue;
            };
            if r.path
                .iter()
                .any(|s| !matches!(s.curve, Curve::Line { .. } | Curve::Arc { .. }))
            {
                loss(&mut notes, &path);
                continue;
            }
            let mut route = Vec::new();
            let mut end: Option<Point> = None;
            for s in &r.path {
                let points = if let Curve::Arc { radius, sweep, .. } = s.curve {
                    arc_points(s, radius, sweep, &path, &mut notes, &mut work)?
                } else {
                    s.sample(1)
                };
                // A piece that starts where the last one ended adds no zero-length wire.
                let joined = points
                    .first()
                    .zip(end)
                    .is_some_and(|(p, end)| p.distance(end) <= SAME_POINT);
                end = points.last().copied();
                for p in points.into_iter().skip(usize::from(joined)) {
                    let wire = json!({"route_type":"wire","x":p.x,"y":p.y,"width":width,"layer":l});
                    growth.entry(&mut route, &wire)?;
                }
                growth.report(&notes)?;
            }
            growth.keep(out.len(), "route", route);
            out.push(json!({"type":"pcb_trace","pcb_trace_id":path,"route":[]}));
            if matches!(r.net, NetRef::Unknown) {
                loss(&mut notes, &format!("{path}/net"));
            }
            extras(
                &serialized(r),
                &["path", "layer", "width", "net"],
                &path,
                &mut notes,
            );
            growth.check(&out, &notes)?;
        }
        areas::holes(b, &bp, &mut out, &mut notes, &mut growth)?;
        areas::pours(&copper, bid, &mut out, &mut notes, &mut work, &mut growth)?;
        silk::graphics(b, &bp, &mut out, &mut notes, &mut work, &mut growth)?;
        growth.check(&out, &notes)?;
        connectivity(b, bid, &mut out, &mut notes, &mut work, &mut growth)?;
        text_elements(b, &bp, &mut out, &mut notes, &mut growth)?;
        growth.check(&out, &notes)?;
    }
    if strict
        && notes
            .iter()
            .any(|n| n.severity != dutchman_board_core::Severity::Info)
    {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "strict.loss",
            "strict mode refuses encode or inherited loss",
        ));
    }
    let bytes = growth.finish(out)?;
    Ok(Encoded {
        sha256: sha256_hex(&bytes),
        bytes,
        notes,
    })
}
