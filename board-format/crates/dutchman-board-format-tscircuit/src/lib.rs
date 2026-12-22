//! Deterministic Circuit JSON geometry projection, derived from the vendored ISC definitions.
use dutchman_board_core::{Budget, Disposition, Note, Refusal, RefusalKind, Stage};
use dutchman_board_format_neutral::sha256_hex;
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};

mod areas;
mod beyond;
mod drawings;
mod envelope;
mod fit;
mod growth;
mod joined;
mod keepouts;
mod loose;
mod mask;
mod models;
mod parts;
mod paste;
mod pieces;
mod plated;
mod ports;
mod reach;
mod shapes;
mod silk;
mod spans;
mod surface;
mod union;
use growth::{least_bytes, Growth, POINT_BYTES};

pub use dutchman_board_model::{ModelFile, MODEL_FOLDER};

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
            dutchman_board_core::not_written("the Circuit JSON file", path),
        )
        .with_path(path),
    );
}
const CROSSING_BOARD: &str = "The source says which parts inside the outlines of the board are \
    board where their lines cross, and Circuit JSON cannot say that, so the file holds the lines \
    alone. Compare the outline with the original board";
/// The most characters of a font name that a note repeats.
const MAX_FONT_NAME: usize = 40;
/// Why a text's font is lost, which names the font.
fn font_lost(font: &FontRef) -> String {
    let (FontRef::Stroke { name, .. } | FontRef::TrueType { name, .. }) = font;
    let name: String = name.chars().take(MAX_FONT_NAME).collect();
    format!("The font {name:?} was omitted; Circuit JSON text has one font of its own")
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
/// Notes the parts of a document that we do not write. Every field is named, so that a new one
/// is not overlooked, and nothing is serialized to find them. With models, the resources get their
/// notes once we know which files go with the array.
fn unheld_document(doc: &Document, with_models: bool, notes: &mut Vec<Note>) {
    let Document {
        format: _,
        format_version: _,
        units: _,
        tolerances: _,
        project: _,
        boards: _,
        resources,
        source_fidelity,
        extensions: _,
        notes: _,
    } = doc;
    for (key, present) in [
        ("resources", !with_models && !resources.is_empty()),
        ("source_fidelity", !source_fidelity.is_empty()),
    ] {
        if present {
            loss(notes, &format!("/{key}"));
        }
    }
}
/// The same for the collections of a board that we do not write, in name order.
/// [`envelope::component_classes`] has said what becomes of the groups that are classes.
fn unheld_board(board: &Board, path: &str, notes: &mut Vec<Note>) {
    let Board {
        name: _,
        frame: _,
        boundary: _,
        layers: _,
        stackup: _,
        appearance: _,
        nets: _,
        netclasses,
        differential_pairs,
        rules: _,
        footprints: _,
        components: _,
        variants: _,
        groups,
        routes: _,
        vias: _,
        zones: _,
        copper_regions: _,
        keepouts: _,
        drills: _,
        texts: _,
        graphics: _,
        frames,
        tables,
        barcodes,
        dimensions,
        bodies,
    } = board;
    for (key, present) in [
        ("barcodes", !barcodes.is_empty()),
        ("bodies", !bodies.is_empty()),
        ("differential_pairs", !differential_pairs.is_empty()),
        ("dimensions", !dimensions.is_empty()),
        ("frames", !frames.is_empty()),
        (
            "groups",
            groups.values().any(|g| g.component_class().is_none()),
        ),
        ("netclasses", !netclasses.is_empty()),
        ("tables", !tables.is_empty()),
    ] {
        if present {
            loss(notes, &format!("{path}/{key}"));
        }
    }
}
/// A drawing without its geometry, for [`extras`]: what we write of it includes the geometry, so
/// there is no need to copy it.
fn bare_graphic(g: &Graphic) -> Value {
    serialized(&Graphic {
        name: g.name.clone(),
        attributes: g.attributes.clone(),
        source_ref: g.source_ref.clone(),
        locked: g.locked,
        layer: g.layer.clone(),
        geometry: GraphicGeometry::Path { path: Vec::new() },
        stroke: g.stroke.clone(),
        filled: g.filled,
        owner: g.owner.clone(),
    })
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
        "An arc becomes short straight lines, at most 0.0001 mm from the true curve",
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
/// Adds each note of `more` that says something new: neither the notes from `start` on nor the ones
/// before it in `more` say it.
fn add_new(notes: &mut Vec<Note>, start: usize, more: Vec<Note>) {
    fn said(note: &Note) -> (&str, &str, &[String]) {
        (&note.code, &note.message, &note.field_paths)
    }
    let new: Vec<bool> = {
        let mut known: BTreeSet<_> = notes.iter().skip(start).map(said).collect();
        more.iter().map(|note| known.insert(said(note))).collect()
    };
    let more = more.into_iter().zip(new);
    notes.extend(more.filter_map(|(note, new)| new.then_some(note)));
}
fn pads<'a>(
    (copper, planes, others, tally, elements): (
        &areas::Copper,
        &joined::Joined,
        &mut reach::Others,
        &mut beyond::Tally<'a>,
        &mut ports::Elements<'a>,
    ),
    fp: &'a Footprint,
    (cid, component): (&'a str, &'a Component),
    (owner, source): (&str, &str),
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (growth, work): (&mut Growth, &mut dutchman_board_core::WorkMeter),
) -> Result<(), Refusal> {
    let place = &component.placement;
    for (id, p) in &fp.pads {
        growth.check(out, notes)?;
        let told_before = notes.len();
        let id_of_pad = id.as_str();
        let element = format!("{owner}/pads/{id}");
        let path = format!("{source}/pads/{id}");
        if areas::copperless_pad(copper, p, place, (owner, path.as_str()), out, notes) {
            continue;
        }
        // The clearance check below knows the pad by the one the footprint holds.
        let stated = p;
        // A plated hole off the middle of its pad becomes the middle.
        let shifted = shapes::on_hole(stated);
        let own = shifted.as_ref().unwrap_or(stated);
        let centered = shapes::centered(own, |id| copper.is_copper(id));
        let p = centered.as_ref().unwrap_or(own);
        let ls: Vec<_> = p
            .padstack
            .layers
            .iter()
            .filter(|(id, _)| copper.in_stack(id))
            .filter_map(|(id, l)| match l {
                LayerShape::Shape {
                    shape,
                    offset,
                    rotation,
                } if *offset == Point::default() && *rotation == 0.0 => Some((id, shape)),
                _ => None,
            })
            .collect();
        // A plated hole without copper still has its wall.
        let walled = ls.is_empty() && plated::without_copper(copper, &p.padstack);
        if ls.is_empty() && !(walled && drill(&p.drills).is_some()) {
            // No copper we can write, but a hole without plating is still drilled.
            if !areas::lost_copper_pad(copper, p, place, (owner, path.as_str()), out, notes) {
                loss(notes, &path);
            }
            continue;
        }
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
        let kept = ["number", "position", "rotation", "padstack", "drills"];
        // A hole without a wall is a hole of its own, and the copper around it is surface pads.
        let bare = areas::drill_holes(p, place, (owner, path.as_str()), out, notes);
        if p.drills.is_empty() || bare {
            let net = component.pad_nets.get(id);
            let lost = |lid: &str| copper.is_beyond(copper.placed(lid, bottom));
            let gone = !bare && ls.iter().all(|(lid, _)| lost(lid));
            if gone {
                tally.pad(path, net);
                continue;
            }
            let mut faces = Vec::new();
            for (lid, shape) in &ls {
                let drawn = p.padstack.layers.get(*lid);
                if bare && drawn.is_some_and(|l| areas::no_copper_left(l, &p.drills)) {
                    continue;
                }
                if lost(lid) {
                    let at = format!("{path}/padstack/layers/{lid}");
                    tally.add(beyond::Lost::Face, at, net);
                    continue;
                }
                // The footprint's own side of an outer layer is the other one on the bottom.
                let (layer, local) = match copper.placed_name(lid, bottom) {
                    Some("top") => (
                        Some("top"),
                        Some(if bottom { Side::Bottom } else { Side::Top }),
                    ),
                    Some("bottom") => (
                        Some("bottom"),
                        Some(if bottom { Side::Top } else { Side::Bottom }),
                    ),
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
            // Copper that could not be drawn about the pad's middle is not among the faces.
            for (lid, drawn) in &p.padstack.layers {
                let off = matches!(drawn, LayerShape::Shape { offset, rotation, .. }
                    if *offset != Point::default() || *rotation != 0.0);
                if off && copper.in_stack(lid) && !lost(lid) {
                    loss(notes, &format!("{path}/padstack/layers/{lid}"));
                }
            }
            let masks = mask::surface(copper.board, &p.padstack, &path, notes);
            let (mut count, mut layers, mut chords) = (0usize, 0usize, None);
            for face in &faces {
                let limits = (&mut *growth, &mut *work);
                let told = (path.as_str(), &mut *notes);
                let Some(written) = surface::copper(face, on_board, told, limits)? else {
                    loss(notes, &format!("{path}/padstack/layers/{}", face.id));
                    continue;
                };
                // One note says that the pad has chords, on however many layers.
                chords = chords.or(written.chords);
                let solder = paste::plan(
                    copper.board,
                    &p.padstack,
                    face,
                    (&on_board, bottom),
                    (path.as_str(), &mut *notes),
                    (&mut *growth, &mut *work),
                    None,
                )?;
                for (piece, (mut e, points)) in written.elements.into_iter().enumerate() {
                    // The mask of each piece is looked up among all layers of the pad.
                    work.spend(own.padstack.layers.len() as u64)?;
                    // Every piece has the mask and paste of its face. The first one says what of
                    // them is lost.
                    let mut again = Vec::new();
                    let told = if piece == 0 { &mut *notes } else { &mut again };
                    mask::on_face(&masks, face.local, &mut e, &path, told);
                    let side = face.local.as_slice();
                    mask::openings(copper.board, &own.padstack, side, &mut e, &path, told);
                    let id = surface::id(&element, face.layer, layers == 0, piece);
                    let id = elements.take((cid, id_of_pad), out.len(), id, work)?;
                    count += 1;
                    let drawn = e.get("shape") == Some(&json!("polygon"));
                    if let Some(m) = e.as_object_mut() {
                        m.insert("pcb_smtpad_id".into(), json!(id));
                        m.insert("layer".into(), json!(face.layer));
                        m.insert("pcb_component_id".into(), json!(owner));
                        if let Some(number) = &p.number {
                            m.insert("port_hints".into(), json!([number]));
                        }
                        // A polygon has absolute coordinates; the schema has no center fields.
                        if !drawn {
                            m.insert("x".into(), json!(pos.x));
                            m.insert("y".into(), json!(pos.y));
                        }
                    }
                    if drawn {
                        growth.points(out.len(), "points", &points)?;
                    }
                    out.push(e.clone());
                    solder.write((&e, &points), piece, out, growth)?;
                }
                layers += 1;
                growth.elements(out)?;
            }
            notes.extend(chords);
            surface::split((count, layers), bare, &path, notes);
            if count == 0 {
                // The hole is there, but a hole has no number.
                if !bare {
                    loss(notes, &path);
                    continue;
                }
                if p.number.as_deref().is_some_and(|n| !n.is_empty()) {
                    loss(notes, &format!("{path}/number"));
                }
                // No face was written, so no note says yet that this copper is gone.
                for (lid, drawn) in &p.padstack.layers {
                    if copper.is_unsided(lid) && !areas::no_copper_left(drawn, &p.drills) {
                        loss(notes, &format!("{path}/padstack/layers/{lid}"));
                    }
                }
                continue;
            }
            mask::off_face(&masks, &faces, &path, notes);
            if bare {
                mask::beside_copper(&masks, &faces, &path, notes);
            }
            surface::unheld(copper, &p.padstack, &faces, &path, notes);
            extras(&serialized(p), &kept, &path, notes);
            extras(
                &serialized(&p.padstack),
                &["layers", "margins", "tenting"],
                &format!("{path}/padstack"),
                notes,
            );
            continue;
        }
        let Some(d) = drill(&p.drills) else {
            loss(notes, &path);
            continue;
        };
        let net = component.pad_nets.get(id);
        // A shape of a layer that the file lacks must not choose the pad's one shape.
        let held: Vec<_> = ls
            .iter()
            .filter(|(lid, _)| !copper.is_beyond(copper.placed(lid, bottom)))
            .copied()
            .collect();
        let ls = if held.is_empty() { ls } else { held };
        let spot = plated::Spot {
            at: pos,
            angle,
            sign,
            on_board: &on_board,
        };
        let clear = |layer: &str, edge: &[Point], work: &mut dutchman_board_core::WorkMeter| {
            others.clear(
                copper,
                (layer, bottom),
                edge,
                ((component, stated), net),
                work,
            )
        };
        // A surface pad needs a layer we can name.
        let stackable = |id: &str| copper.placed_name(id, bottom).is_some();
        let limits = (&mut *growth, &mut *work);
        let Some(written) = plated::pad(
            &ls,
            &d.profile,
            &spot,
            clear,
            stackable,
            (path.as_str(), &mut *notes),
            limits,
        )?
        else {
            loss(notes, &path);
            continue;
        };
        let mut e = written.element;
        let stack = (&p.padstack, net);
        let joined = planes.layers(copper, stack, (pos, bottom), work)?;
        // A ring that the plane covers whole adds no copper, so only one that reaches past it is
        // noted. A pad that is only the wall of its hole keeps the note.
        let past = if walled || joined.is_empty() {
            joined.clone()
        } else {
            let mut ring = shapes::sampled_within(&written.shape, joined::CHORD_ERROR);
            for point in ring.iter_mut().flatten() {
                *point = on_board(point);
            }
            planes.past(copper, (&joined, net), (pos, &mut ring), work)?
        };
        joined::note(&past, &path, notes);
        let layers = if walled {
            plated::wall_layers(copper, bottom, &joined, &path, notes)
        } else {
            copper.through(&p.padstack, bottom, &joined)
        };
        let before = notes.len();
        // The mask openings have their own notes, from `mask::openings`.
        let unmasked = mask::without_openings(copper.board, &p.padstack);
        let masked = unmasked.as_ref().unwrap_or(&p.padstack);
        // The paste openings have their own notes, from `paste::holed`.
        let unpasted = paste::without_openings(copper.board, masked);
        let mut held = unpasted.as_ref().unwrap_or(masked).clone();
        // The surface pads hold these.
        held.layers.retain(|lid, _| !written.over.contains(lid));
        copper.unheld(&held, &written.shape, &layers, bottom, &path, notes);
        plated::explain(&written.why, &path, notes, before);
        if !walled {
            copper.assumed(&p.padstack, &path, notes);
        }
        mask::through_pad(copper.board, &p.padstack, &mut e, &path, notes);
        let sides = [Side::Top, Side::Bottom];
        mask::openings(copper.board, &own.padstack, &sides, &mut e, &path, notes);
        let hole = elements.take((cid, id_of_pad), out.len(), element.clone(), work)?;
        if let Some(m) = e.as_object_mut() {
            m.insert("pcb_plated_hole_id".into(), json!(hole));
            m.insert("layers".into(), json!(layers));
            m.insert("pcb_component_id".into(), json!(owner));
            if let Some(number) = &p.number {
                m.insert("port_hints".into(), json!([number]));
            }
            m.insert("x".into(), json!(pos.x));
            m.insert("y".into(), json!(pos.y));
        }
        if !written.outline.is_empty() {
            growth.points(out.len(), "pad_outline", &written.outline)?;
        }
        out.push(e);
        let mut faces: Vec<_> = ls
            .iter()
            .filter(|(lid, _)| written.over.contains(*lid))
            .filter_map(|(lid, shape)| {
                let (layer, local) = match copper.placed_name(lid, bottom)? {
                    "top" if bottom => ("top", Some(Side::Bottom)),
                    "top" => ("top", Some(Side::Top)),
                    "bottom" if bottom => ("bottom", Some(Side::Top)),
                    "bottom" => ("bottom", Some(Side::Bottom)),
                    name => (name, None),
                };
                Some(surface::Face {
                    id: lid,
                    shape,
                    layer,
                    local,
                    angle,
                })
            })
            .collect();
        surface::sort(&mut faces);
        // The plated hole has said what is lost of the pad's mask; each loss is noted once.
        let mut again = Vec::new();
        let masks = mask::surface(copper.board, &p.padstack, &path, &mut again);
        for face in &faces {
            let limits = (&mut *growth, &mut *work);
            let told = (path.as_str(), &mut *notes);
            let Some(more) = surface::copper(face, on_board, told, limits)? else {
                loss(notes, &format!("{path}/padstack/layers/{}", face.id));
                continue;
            };
            notes.extend(more.chords);
            for (piece, (mut e, points)) in more.elements.into_iter().enumerate() {
                // The mask of each piece is looked up among all layers of the pad.
                work.spend(own.padstack.layers.len() as u64)?;
                mask::on_face(&masks, face.local, &mut e, &path, &mut again);
                let side = face.local.as_slice();
                mask::openings(copper.board, &own.padstack, side, &mut e, &path, &mut again);
                let drawn = e.get("shape") == Some(&json!("polygon"));
                let id = surface::id(&element, face.layer, false, piece);
                let id = elements.take((cid, id_of_pad), out.len(), id, work)?;
                if let Some(m) = e.as_object_mut() {
                    m.insert("pcb_smtpad_id".into(), json!(id));
                    m.insert("layer".into(), json!(face.layer));
                    m.insert("pcb_component_id".into(), json!(owner));
                    if let Some(number) = &p.number {
                        m.insert("port_hints".into(), json!([number]));
                    }
                    // A polygon has absolute coordinates; the schema has no center fields.
                    if !drawn {
                        m.insert("x".into(), json!(pos.x));
                        m.insert("y".into(), json!(pos.y));
                    }
                }
                if drawn {
                    growth.points(out.len(), "points", &points)?;
                }
                out.push(e);
            }
            growth.elements(out)?;
        }
        // Every note about this pad names it, so no note from before the pad says the same.
        add_new(notes, told_before, again);
        surface::stacked(faces.len(), &path, notes);
        paste::holed(
            copper.board,
            &p.padstack,
            (&on_board, angle, bottom),
            (&hole, owner),
            (path.as_str(), &mut *notes),
            (&mut *growth, &mut *work),
            out,
        )?;
        tally.ring(copper, (&p.padstack, bottom), &path);
        extras(&serialized(p), &kept, &path, notes);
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

/// A via element has one size. A via whose rings differ is written with the smallest of them on
/// every layer that has one, so that no copper appears where the board has none.
fn one_ring<'a>(
    copper: &areas::Copper<'_>,
    via: &'a Via,
    path: &str,
    notes: &mut Vec<Note>,
) -> Cow<'a, Via> {
    // An opening in the solder mask is no ring, and a ring of a layer that the file lacks must
    // not decide the via's one ring.
    let copper = |id: &str| {
        let kind = copper.board.layers.get(id).map(|l| l.kind);
        kind == Some(LayerKind::Copper) && !copper.is_beyond(id)
    };
    let sizes = via
        .padstack
        .layers
        .iter()
        .filter_map(|(id, shape)| match shape {
            LayerShape::Shape {
                shape: Shape::Circle { diameter },
                ..
            } if copper(id) => Some(*diameter),
            _ => None,
        });
    let (least, most) = sizes.fold((f64::INFINITY, 0.0_f64), |(least, most), size| {
        (least.min(size), most.max(size))
    });
    if least >= most {
        return Cow::Borrowed(via);
    }
    let mut via = via.clone();
    for (id, shape) in &mut via.padstack.layers {
        if let LayerShape::Shape {
            shape: Shape::Circle { diameter },
            ..
        } = shape
        {
            if copper(id) {
                *diameter = least;
            }
        }
    }
    let message = "This via has rings of different sizes on its layers. The Circuit JSON file \
                   has one size for a via, so it has the smallest of them";
    notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    Cow::Owned(via)
}

/// Takes the part off each element that names a component which only holds pads of no part. The
/// definitions make both part IDs optional.
fn unname(out: &mut [Value], holders: &BTreeSet<String>) {
    for element in out.iter_mut().filter_map(Value::as_object_mut) {
        for key in ["pcb_component_id", "source_component_id"] {
            let named = element.get(key).and_then(Value::as_str);
            if named.is_some_and(|id| holders.contains(id)) {
                element.remove(key);
            }
        }
    }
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
    // The paths of pads that are left out and counted, without a note of their own.
    gone: BTreeSet<String>,
    elements: &ports::Elements,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut dutchman_board_core::WorkMeter, &mut Growth),
) -> Result<(), Refusal> {
    let members = members(b);
    let mut names: BTreeMap<&str, BTreeMap<&str, String>> = BTreeMap::new();
    let none = Members::default();
    let traces = places(out, |e| e.get("pcb_trace_id"));
    let vias = places(out, |e| e.get("pcb_via_id"));
    // The pads that are left out have their note already.
    let omitted: BTreeSet<String> = notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped")
        .flat_map(|n| n.field_paths.iter().cloned())
        .chain(gone)
        .collect();
    for (nid, net) in &b.nets {
        let members = members.get(nid.as_str()).unwrap_or(&none);
        let net_id = format!("{bid}/nets/{nid}");
        let trace_id = format!("{net_id}/trace");
        let mut ports = Vec::new();
        for (cid, c, pid) in &members.pads {
            let source = format!("/boards/{bid}/components/{cid}/pads/{pid}");
            let Some(footprint) = b.footprints.get(&c.footprint) else {
                continue;
            };
            let Some(pad) = footprint.pads.get(*pid) else {
                continue;
            };
            let own = elements.of((cid, pid));
            let first = own.first().and_then(|i| out.get_mut(*i));
            let named = first.and_then(|element| {
                let id = element.get("pcb_smtpad_id");
                let id = id.or_else(|| element.get("pcb_plated_hole_id"))?;
                Some((format!("{}/port", id.as_str()?), element))
            });
            let Some((port_id, element)) = named else {
                // What is there without a port, such as a hole without copper, loses its net.
                if !omitted.contains(&source) {
                    loss(notes, &format!("{source}/net"));
                    growth.report(notes)?;
                }
                continue;
            };
            let generated = match names.entry(c.footprint.as_str()) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(ports::generated(footprint, work)?),
            };
            let name = ports::name(generated, pid, pad, &source, notes);
            element["pcb_port_id"] = json!(port_id);
            let mut layers = element
                .get("layers")
                .cloned()
                .unwrap_or_else(|| json!([element.get("layer")]));
            // A surface pad has one element for each piece of its copper on each layer. A plated
            // pad may have surface pads over it, on layers that it lists itself.
            let surface = element.get("type") == Some(&json!("pcb_smtpad"));
            let mut last = element.get("layer").cloned();
            for i in own.iter().skip(1) {
                let Some(more) = out.get_mut(*i) else {
                    continue;
                };
                more["pcb_port_id"] = json!(port_id);
                growth.add(&port_id)?;
                // The pieces on one layer follow each other.
                let layer = more.get("layer").cloned();
                if layer == last {
                    continue;
                }
                if let (true, Some(layer), Some(layers)) = (surface, &layer, layers.as_array_mut())
                {
                    layers.push(layer.clone());
                }
                last = layer;
            }
            let pos = transform(shapes::middle(pad), &c.placement);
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
/// The components of the file, by their ID in the document. A drawing or text can only name one of
/// these as its part; it keeps its board coordinates, because only the name is new.
struct Parts<'b>(BTreeMap<&'b str, String>);

impl<'b> Parts<'b> {
    fn written(b: &'b Board, bid: &str, out: &[Value]) -> Parts<'b> {
        let places = places(out, |e| {
            e.get("pcb_component_id")
                .filter(|_| e.get("type").and_then(Value::as_str) == Some("pcb_component"))
        });
        let ids = b
            .components
            .keys()
            .map(|id| (id.as_str(), format!("{bid}/{id}")));
        Parts(ids.filter(|(_, id)| places.contains_key(id)).collect())
    }

    fn of(&self, owner: Option<&ObjectRef>) -> Option<&str> {
        let owner = owner.filter(|o| o.kind == ObjectKind::Component)?;
        self.0.get(owner.id.as_str()).map(String::as_str)
    }
}
fn text_elements(
    b: &Board,
    (bp, parts): (&str, &Parts),
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
    counted: &mut drawings::Counted,
) -> Result<(), Refusal> {
    for (id, t) in &b.texts {
        growth.check(out, notes)?;
        let path = format!("{bp}/texts/{id}");
        let on = b.layers.get(&t.layer);
        let kind = match on.map(|l| l.kind) {
            Some(LayerKind::Silkscreen) => "pcb_silkscreen_text",
            Some(LayerKind::Copper) => "pcb_copper_text",
            Some(LayerKind::Fabrication) => "pcb_fabrication_note_text",
            Some(LayerKind::Mechanical) => "pcb_note_text",
            _ => {
                counted.add(&t.layer, drawings::NO_TEXT_KIND, &path);
                continue;
            }
        };
        let Some(l) = layer(b, &t.layer) else {
            counted.add(&t.layer, drawings::NO_SIDE, &path);
            continue;
        };
        if t.visible == Some(false) {
            counted.add(&t.layer, drawings::HIDDEN_TEXT, &path);
            continue;
        }
        if on.is_some_and(|l| l.kind == LayerKind::Copper && l.polarity == Some(Polarity::Negative))
        {
            counted.add(&t.layer, drawings::NEGATIVE_TEXT, &path);
            continue;
        }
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
        let owner = parts.of(t.owner.as_ref());
        let note = matches!(kind, "pcb_fabrication_note_text" | "pcb_note_text");
        let held = !matches!(
            t.anchor,
            Anchor::TopCenter | Anchor::MiddleLeft | Anchor::MiddleRight | Anchor::BottomCenter
        );
        if note && !held {
            let why = "A note text in Circuit JSON is anchored at a corner or its center";
            counted.add(&t.layer, why, &path);
            continue;
        }
        // A text that is written is shown, so `visible` is no loss here.
        let mut allowed = vec![
            "text", "size", "layer", "anchor", "position", "owner", "font", "visible",
        ];
        let mut e = json!({"type":kind,"font":"tscircuit2024","text":t.text,"font_size":t.kicad_size(),"layer":l,"anchor_position":t.position,"anchor_alignment":anchor});
        if let Some(fields) = e.as_object_mut() {
            fields.insert(format!("{kind}_id"), json!(path));
            if !note {
                fields.insert("pcb_component_id".into(), json!(owner.unwrap_or("")));
                fields.insert("ccw_rotation".into(), json!(t.rotation));
                fields.insert("is_mirrored".into(), json!(t.mirror.unwrap_or(false)));
                fields.insert("is_knockout".into(), json!(t.knockout.unwrap_or(false)));
                allowed.extend(["rotation", "mirror", "knockout"]);
            } else {
                if let Some(owner) = owner {
                    fields.insert("pcb_component_id".into(), json!(owner));
                }
                // A turn of zero, no mirror, and no knockout are not lost.
                if t.knockout != Some(true) {
                    allowed.push("knockout");
                }
                if kind == "pcb_fabrication_note_text" {
                    fields.insert("ccw_rotation".into(), json!(t.rotation));
                    allowed.push("rotation");
                    if t.mirror != Some(true) {
                        allowed.push("mirror");
                    }
                } else {
                    if let Some(mirror) = t.mirror {
                        fields.insert("is_mirrored_from_top_view".into(), json!(mirror));
                    }
                    allowed.push("mirror");
                    if t.rotation == 0.0 {
                        allowed.push("rotation");
                    }
                    let name = on.and_then(|l| l.name.as_deref());
                    if let Some(name) = name.filter(|name| !name.is_empty()) {
                        fields.insert("name".into(), json!(name));
                    }
                }
            }
        }
        out.push(e);
        counted.fields(
            (t.layer.as_str(), "a text"),
            &serialized(t),
            &allowed,
            &path,
        );
        if t.owner.is_some() && owner.is_none() {
            loss(notes, &format!("{path}/owner"));
        }
        // Only a stated, different font is lost.
        if let Some(font) = &t.font {
            if !matches!(font, FontRef::Stroke { name, namespace: None, version: None } if name == "tscircuit2024")
            {
                counted.add(&t.layer, &font_lost(font), &format!("{path}/font"));
            }
        }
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
/// The array alone has no 3D models, and notes say so. Use [`encode_with_models`] to get them.
pub fn encode(doc: &Document, budget: &Budget, strict: bool) -> Result<Encoded, Refusal> {
    Ok(write(doc, budget, strict, None)?.0)
}

/// The array of [`encode`] with its parts' 3D models, and the STEP files it links by paths from
/// its own folder. The caller puts each file at its path beside the array. The files count
/// against `max_output_bytes` with it.
pub fn encode_with_models(
    doc: &Document,
    budget: &Budget,
    strict: bool,
) -> Result<(Encoded, Vec<ModelFile>), Refusal> {
    write(doc, budget, strict, Some(models::Models::new()))
}

fn write(
    doc: &Document,
    budget: &Budget,
    strict: bool,
    mut models: Option<models::Models>,
) -> Result<(Encoded, Vec<ModelFile>), Refusal> {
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
    // A connection in Circuit JSON goes by ID, but what reads the file back knows a net by its
    // name, as our own reader does.
    let (named, renamed) = dutchman_board_model::name_nets(doc);
    let doc: &Document = &named;
    notes.extend(renamed);
    let mut out = Vec::new();
    let mut work = dutchman_board_core::WorkMeter::new(budget);
    let mut growth = Growth::new(budget);
    // Whole layers that are left out come before the notes about single objects.
    for (bid, b) in &doc.boards {
        beyond::layers(
            &areas::Copper::new(b),
            &format!("/boards/{bid}"),
            &mut notes,
        );
    }
    unheld_document(doc, models.is_some(), &mut notes);
    envelope::document(doc, &mut notes, &mut growth)?;
    if doc.boards.len() > 1 {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "encode.multiple_boards",
            "the writer accepts at most one board",
        ));
    }
    // The components that only hold pads of no part.
    let mut holders = BTreeSet::new();
    for (bid, b) in &doc.boards {
        let bp = format!("/boards/{bid}");
        let mut copper = areas::Copper::new(b);
        let planes = joined::Joined::new(b, &mut work)?;
        let mut others = reach::Others::new(b);
        let mut tally = beyond::Tally::default();
        let mut elements = ports::Elements::default();
        envelope::component_classes(b, &bp, &mut notes, &mut growth)?;
        unheld_board(b, &bp, &mut notes);
        fit::variants(b, &bp, &mut notes, &mut growth)?;
        let fields = envelope::Fields::of(b);
        // The thickness of a written board, which places a part's body on its face.
        let mut surface = None;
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
                surface = Some(thickness);
                let copper_layers = copper.count();
                growth.points(out.len(), "outline", &points)?;
                let mut element = json!({"type":"pcb_board","pcb_board_id":bid,"shape":"polygon","outline":[],"center":{"x":(minx+maxx)/2.0,"y":(miny+maxy)/2.0},"width":maxx-minx,"height":maxy-miny,"thickness":thickness,"num_layers":copper_layers});
                fields.mark(&mut element);
                out.push(element);
                if region.fill_rule.is_some() {
                    let at = format!("{bp}/boundary/fill_rule");
                    let note = Note::new("target.feature_dropped", Stage::Encode, CROSSING_BOARD);
                    notes.push(note.with_path(at));
                }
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
        // Without a board element, each via's filling is noted.
        copper.plugged = fields.plugged && surface.is_some();
        fields.notes(&copper, &bp, surface.is_some(), &mut notes, &mut growth)?;
        copper.outside_stack(&bp, &mut notes);
        growth.report(&notes)?;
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
            let footprint = b.footprints.get(&c.footprint);
            // No part of the design: its pads are written, and it is not. The part ID that the
            // pads name is taken off them once all elements are there.
            let holder = c.holds_only_pads_of_no_part(footprint);
            let mut part = json!({"type":"source_component","source_component_id":owner,"name":c.designator,"ftype":"simple_chip"});
            let written = parts::describe(c, &mut part);
            let mut element = json!({"type":"pcb_component","pcb_component_id":owner,"source_component_id":owner,"center":p.position,"rotation":p.rotation,"layer":l,"width":0,"height":0});
            fit::mark(c, &mut element);
            let named = parts::footprint_name(footprint, &mut element);
            // Whether each model of the part is written or has a note of its own.
            let mut modelled = false;
            if holder {
                holders.insert(owner.clone());
            } else {
                out.push(part);
                out.push(element);
                let mut count = 0;
                if let (Some(models), Some(thickness)) = (&mut models, surface) {
                    let at = models::Part {
                        owner: &owner,
                        path: &source,
                        half: thickness / 2.0,
                    };
                    let limits = (budget, &mut growth);
                    count = models.part(doc, c, &at, &mut out, &mut notes, limits)?;
                    modelled = !c.models.is_empty();
                }
                // tscircuit's viewer draws the generated body and not the model when both are
                // named, so a part with a model gets no generated body.
                if count == 0 {
                    out.extend(parts::body(c, footprint, &owner, l, surface));
                }
            }
            if let Some(fp) = footprint {
                let (lost, copied) = footprints
                    .entry(c.footprint.as_str())
                    .or_insert_with(|| shared(fp));
                // Each pad looks at the named copper layers, and is copied to find its losses.
                let looked_at = (fp.pads.len() as u64).saturating_mul(copper.named());
                work.spend(looked_at.saturating_add(*copied))?;
                let paths = (owner.as_str(), source.as_str());
                let stack = (&copper, &planes, &mut others, &mut tally, &mut elements);
                let limits = (&mut growth, &mut work);
                pads(stack, fp, (id, c), paths, &mut out, &mut notes, limits)?;
                for field in lost.iter() {
                    let path = format!("{source}{field}");
                    if field != "/footprint/name" {
                        loss(&mut notes, &path);
                    } else if !named {
                        notes.push(parts::name_left_out(&path));
                    }
                }
            }
            // At height 0 the part sits on the board, where every part of the target does. A
            // mirrored part is left out above, so a `mirror` here says that there is none.
            let placed: &[&str] = if p.z == 0.0 {
                &["position", "rotation", "side", "mirror", "z"]
            } else {
                &["position", "rotation", "side", "mirror"]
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
                "value",
                "footprint",
                "pad_nets",
                "fitted",
                "properties",
            ];
            // A body that nothing is known about is not lost.
            if c.body_mode == BodyMode::Unknown {
                kept.push("body_mode");
            }
            if modelled {
                kept.push("models");
                if c.body_mode == BodyMode::Shown {
                    kept.push("body_mode");
                }
            }
            if holder {
                // The mark says what is written: the pads alone.
                kept.push("attributes");
            }
            extras(&serialized(c), &kept, &source, &mut notes);
            fit::properties(c, &written, &source, &mut notes, &mut growth)?;
            growth.check(&out, &notes)?;
        }
        for (id, via) in &b.vias {
            let path = format!("{bp}/vias/{id}");
            work.spend(copper.named())?;
            let held = one_ring(&copper, via, &path, &mut notes);
            let v: &Via = &held;
            // The file cannot name the end of this span, so it cannot show the via.
            let ends_beyond =
                |s: &LayerSpan| copper.is_beyond(&s.start) || copper.is_beyond(&s.end);
            if v.via_type != ViaType::Through && v.span.as_ref().is_some_and(ends_beyond) {
                tally.add(beyond::Lost::Via, path, Some(&via.net));
                continue;
            }
            let stack = (&v.padstack, Some(&v.net));
            let joined = planes.layers(&copper, stack, (v.position, false), &mut work)?;
            if spans::via(&copper, (v, joined.as_slice()), &path, &mut out, &mut notes) {
                let told = (path.as_str(), &mut notes);
                planes.note_via(&copper, &joined, v, out.last(), told, &mut work)?;
                tally.ring(&copper, (&v.padstack, false), &path);
                growth.check(&out, &notes)?;
                continue;
            }
            let drawn: Vec<_> = v
                .padstack
                .layers
                .iter()
                .filter(|(id, _)| copper.in_stack(id))
                .filter_map(|(id, l)| match l {
                    // A turned circle is the same circle.
                    LayerShape::Shape {
                        shape,
                        offset,
                        rotation,
                    } if *offset == Point::default()
                        && (*rotation == 0.0 || matches!(shape, Shape::Circle { .. })) =>
                    {
                        Some((id, shape))
                    }
                    _ => None,
                })
                .collect();
            // A ring of a layer that the file lacks must not decide the via's one ring.
            let lacks = drawn.iter().all(|(id, _)| copper.is_beyond(id));
            let shapes: Vec<_> = drawn
                .into_iter()
                .filter(|(id, _)| lacks || !copper.is_beyond(id))
                .map(|(_, shape)| shape)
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
                    spans::details(&copper, v, &mut e, &path, &mut notes);
                    let told = (path.as_str(), &mut notes);
                    planes.note_via(&copper, &joined, v, Some(&e), told, &mut work)?;
                    out.push(e);
                    tally.ring(&copper, (&v.padstack, false), &path);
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
            if copper.is_beyond(&r.layer) {
                tally.add(beyond::Lost::Track, path, Some(&r.net));
                continue;
            }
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
        let parts = Parts::written(b, bid, &out);
        let mut counted = drawings::Counted::default();
        let mut sink = drawings::Sink {
            out: &mut out,
            notes: &mut notes,
            work: &mut work,
            growth: &mut growth,
        };
        let on = (bp.as_str(), &parts);
        loose::traces(&copper, on, &mut tally, &mut sink, &mut counted)?;
        let limits = (&mut work, &mut growth);
        let exposed = areas::pours(&copper, bid, &mut tally, &mut out, &mut notes, limits)?;
        tally.notes(b, bid, &mut notes);
        growth.report(&notes)?;
        let limits = (&mut work, &mut growth);
        keepouts::write(&copper, &bp, &mut out, &mut notes, limits)?;
        silk::graphics(
            b,
            (&bp, &parts),
            &mut out,
            &mut notes,
            (&mut work, &mut growth),
            &mut counted,
            &exposed,
        )?;
        growth.check(&out, &notes)?;
        let limits = (&mut work, &mut growth);
        connectivity(b, bid, tally.gone, &elements, &mut out, &mut notes, limits)?;
        let parts = (bp.as_str(), &parts);
        text_elements(b, parts, &mut out, &mut notes, &mut growth, &mut counted)?;
        envelope::note_names(b, &bp, &out, &mut notes, &mut growth)?;
        counted.notes(b, &mut notes);
        areas::missing_holes(b, &bp, &out, &mut notes);
        growth.check(&out, &notes)?;
    }
    let files = match models {
        Some(models) => models.finish(doc, &mut notes, &mut growth)?,
        None => Vec::new(),
    };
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
    unname(&mut out, &holders);
    let bytes = growth.finish(out)?;
    let beside: u64 = files.iter().map(|file| file.bytes.len() as u64).sum();
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        (bytes.len() as u64).saturating_add(beside),
    )?;
    let encoded = Encoded {
        sha256: sha256_hex(&bytes),
        bytes,
        notes: dutchman_board_core::gather(notes),
    };
    Ok((encoded, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bound itself, not the time: a note is compared only with those from `start` on.
    #[test]
    fn a_new_note_is_compared_with_the_notes_of_its_pad_only() {
        let note = |path: &str| {
            Note::new(
                "target.feature_dropped",
                dutchman_board_core::Stage::Encode,
                "x",
            )
            .with_path(path)
        };
        let mut notes = vec![note("/a"), note("/b")];
        add_new(
            &mut notes,
            1,
            vec![note("/a"), note("/b"), note("/c"), note("/c")],
        );
        // The one before `start` is not looked at, so it is said again.
        assert_eq!(notes, vec![note("/a"), note("/b"), note("/a"), note("/c")]);
    }
}
