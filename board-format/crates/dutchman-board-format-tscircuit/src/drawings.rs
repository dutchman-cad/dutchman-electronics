//! Courtyard, fabrication, and mechanical drawings, from the vendored `pcb_courtyard_*.ts`,
//! `pcb_fabrication_note_*.ts`, and `pcb_note_*.ts`, and the counted notes for the drawings and
//! texts that are left out. A courtyard element has no pen width and needs a part. A fabrication
//! rectangle needs a part and cannot be turned. A note path cannot be filled. What no element
//! says is noted, not guessed.
use super::growth::Growth;
use super::silk::{is_one_element, rectangle};
use super::{arc_points, bare_graphic, contour_points, extras, full_circle, loss};
use dutchman_board_core::{Note, Refusal, RefusalKind, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The most paths that one counted note lists.
const MOST_PATHS: usize = 10;

pub(super) const OPENING: &str =
    "Circuit JSON cannot hold a drawn solder mask or paste opening, so it is left out";
pub(super) const NO_KIND: &str =
    "Circuit JSON cannot hold a drawing on such a layer, so it is left out";
pub(super) const NO_TEXT_KIND: &str =
    "Circuit JSON cannot hold a text on such a layer, so it is left out";
pub(super) const HIDDEN_TEXT: &str =
    "The source hides this text, and Circuit JSON shows every text \
    it holds, so it is left out";
pub(super) const NEGATIVE_TEXT: &str = "A text on a negative plane is a gap in its copper, which \
    Circuit JSON cannot hold, so it is left out";
pub(super) const NO_SIDE: &str = "Circuit JSON places it on the top or the bottom, and the layer \
    is on neither, so it is left out";
pub(super) const NOT_DRAWN: &str =
    "It has no line width, or has holes or curves that Circuit JSON cannot hold, so it is left out";
const NO_PART: &str = "A courtyard in Circuit JSON belongs to a part, and this one has none that \
    is written";
const NO_INK: &str =
    "It has no line width, and Circuit JSON cannot draw it without one, so it is left out";
const HOLES: &str = "Circuit JSON cannot hold a drawn area with holes, so it is left out";
const NO_CURVE: &str = "Circuit JSON cannot hold the curves of this drawing, so it is left out";
const NO_FILL: &str = "This is a filled shape with no outline, which Circuit JSON cannot hold here, so it is left out";
pub(super) const UNKNOWN_FILL: &str = "The source does not say whether this area is filled, and \
    the file holds it as not filled";
const CROSSING: &str =
    "The source says which parts inside this drawing are filled where its lines \
    cross, and Circuit JSON cannot say that, so the file holds its lines alone";
const NO_PEN: &str = "The pen width was omitted; a courtyard in Circuit JSON has none";

/// A layer, what kind of object, and the reason.
type Key = (String, &'static str, String);

/// Drawings and texts that are left out, and fields that many of them lose: the count and the
/// first paths.
#[derive(Default)]
pub(super) struct Counted(BTreeMap<Key, (u64, Vec<String>)>);

impl Counted {
    /// Counts one object, or one field of an object, of a layer.
    pub(super) fn add(&mut self, layer: &str, why: &str, path: &str) {
        let what = if path.contains("/graphics/") {
            "drawing(s)"
        } else if path.contains("/texts/") {
            "text(s)"
        } else {
            "object(s)"
        };
        let key = (layer.to_string(), what, why.to_string());
        let (count, paths) = self.0.entry(key).or_default();
        *count = count.saturating_add(1);
        if paths.len() < MOST_PATHS {
            paths.push(path.to_string());
        }
    }

    /// Counts each stated field of `value` that is not in `allowed`.
    pub(super) fn fields(
        &mut self,
        (layer, what): (&str, &str),
        value: &Value,
        allowed: &[&str],
        path: &str,
    ) {
        let mut lost = Vec::new();
        extras(value, allowed, path, &mut lost);
        for lost_path in lost.iter().flat_map(|note| &note.field_paths) {
            let field = lost_path.strip_prefix(path).unwrap_or(lost_path);
            let field = field.trim_start_matches('/').replace('_', " ");
            let why = if field == "wrap width" {
                format!(
                    "Circuit JSON cannot hold the {field} of {what}. The text no longer wraps \
                     by itself, so a long line can reach past its frame and over its neighbors"
                )
            } else {
                format!("Circuit JSON cannot hold the {field} of {what}, so it is left out")
            };
            self.add(layer, &why, lost_path);
        }
    }

    /// One note for each layer, kind of object, and reason.
    pub(super) fn notes(self, board: &Board, notes: &mut Vec<Note>) {
        for ((id, what, why), (count, paths)) in self.0 {
            let layer = board.layers.get(&id);
            let called = layer
                .and_then(|l| l.name.as_deref())
                .filter(|name| !name.is_empty())
                .unwrap_or(&id);
            let kind = layer.map_or("unknown", |l| kind_word(l.kind));
            let side = layer.map_or("unknown", |l| side_word(l.side));
            let message =
                format!("Layer {called:?} ({kind}, side {side}), {count} {what} in all: {why}");
            let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
            note.count = count;
            note.omitted_examples = count.saturating_sub(paths.len() as u64);
            note.field_paths = paths;
            notes.push(note);
        }
    }
}

fn kind_word(kind: LayerKind) -> &'static str {
    match kind {
        LayerKind::Copper => "copper",
        LayerKind::Dielectric => "dielectric",
        LayerKind::SolderMask => "solder mask",
        LayerKind::Paste => "paste",
        LayerKind::Silkscreen => "silkscreen",
        LayerKind::Fabrication => "fabrication",
        LayerKind::Courtyard => "courtyard",
        LayerKind::Outline => "outline",
        LayerKind::Mechanical => "mechanical",
        LayerKind::Unclassified => "unclassified",
    }
}

fn side_word(side: Side) -> &'static str {
    match side {
        Side::Top => "top",
        Side::Bottom => "bottom",
        Side::Internal => "internal",
        Side::None => "none",
    }
}

/// Where a courtyard, fabrication, or mechanical drawing lies.
pub(super) struct Sheet<'a> {
    pub(super) kind: LayerKind,
    pub(super) layer: &'a str,
    pub(super) side: &'static str,
    /// The layer's name, which only a `pcb_note_*` element has a field for.
    pub(super) name: Option<&'a str>,
    /// The written part that the drawing belongs to.
    pub(super) owner: Option<&'a str>,
}

/// What the elements are written into.
pub(super) struct Sink<'a, 'b> {
    pub(super) out: &'a mut Vec<Value>,
    pub(super) notes: &'a mut Vec<Note>,
    pub(super) work: &'a mut WorkMeter,
    pub(super) growth: &'a mut Growth<'b>,
}

impl Sink<'_, '_> {
    fn push(&mut self, kind: &str, id: &str, mut element: Value) {
        if let Some(fields) = element.as_object_mut() {
            fields.insert("type".into(), json!(kind));
            fields.insert(format!("{kind}_id"), json!(id));
        }
        self.out.push(element);
    }

    /// Pushes an element whose point list `field` is kept as text.
    fn listed(
        &mut self,
        (kind, id): (&str, &str),
        mut element: Value,
        field: &'static str,
        points: &[Point],
    ) -> Result<(), Refusal> {
        self.growth.points(self.out.len(), field, points)?;
        if let Some(fields) = element.as_object_mut() {
            fields.insert(field.into(), json!([]));
        }
        self.push(kind, id, element);
        Ok(())
    }

    /// The chords of an arc or a whole circle, or `None` for another curve and for one with too
    /// many chords.
    pub(super) fn piece(
        &mut self,
        s: &CurveUse,
        path: &str,
    ) -> Result<Option<Vec<Point>>, Refusal> {
        let (arc, radius, sweep) = match s.curve {
            Curve::Line { .. } => return Ok(s.endpoints().map(|(a, b)| vec![a, b])),
            Curve::Arc { radius, sweep, .. } => (s.clone(), radius, sweep),
            Curve::Circle { center, radius } if s.interval.is_none() => {
                let whole = Curve::Arc {
                    center,
                    radius,
                    start_angle: 0.0,
                    sweep: 360.0,
                };
                (CurveUse::new(whole), radius, 360.0)
            }
            _ => return Ok(None),
        };
        match arc_points(&arc, radius, sweep, path, self.notes, self.work) {
            Ok(points) => Ok(Some(points)),
            Err(e) if e.kind == RefusalKind::Unsupported => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The corners of a closed contour, without the first one again.
    fn closed(&mut self, segments: &[CurveUse], path: &str) -> Result<Option<Vec<Point>>, Refusal> {
        if let [only] = segments {
            if matches!(only.curve, Curve::Circle { .. }) {
                let mut points = self.piece(only, path)?;
                if let Some(points) = &mut points {
                    points.pop();
                }
                return Ok(points);
            }
        }
        match contour_points(segments, path, self.notes, self.work, self.growth) {
            Err(e) if e.kind == RefusalKind::Unsupported => Ok(None),
            other => other,
        }
    }
}

/// How a drawing is inked.
#[derive(Clone, Copy)]
struct Ink {
    width: Option<f64>,
    filled: bool,
    dashed: bool,
}

/// What of a written drawing is not in its elements.
#[derive(Default)]
struct Lost {
    fields: Vec<String>,
    /// The elements say that the stroke is dashed.
    dashes_held: bool,
}

/// Writes one drawing of a courtyard, fabrication, or mechanical layer, or counts why not.
pub(super) fn graphic(
    g: &Graphic,
    sheet: &Sheet,
    path: &str,
    sink: &mut Sink,
    counted: &mut Counted,
) -> Result<(), Refusal> {
    let courtyard = sheet.kind == LayerKind::Courtyard;
    if courtyard && sheet.owner.is_none() {
        counted.add(sheet.layer, NO_PART, path);
        return Ok(());
    }
    let ink = Ink {
        width: g.stroke.as_ref().map(|s| s.width).filter(|w| *w > 0.0),
        filled: g.filled == Some(true),
        dashed: g.stroke.as_ref().and_then(|s| s.style) == Some(StrokeStyle::Dashed),
    };
    let (segments, field, area) = match &g.geometry {
        GraphicGeometry::Path { path } => (path, "geometry/path", false),
        GraphicGeometry::Area { region } if region.holes.is_empty() => {
            (&region.outer, "geometry/region/outer", true)
        }
        GraphicGeometry::Area { .. } => {
            counted.add(sheet.layer, HOLES, path);
            return Ok(());
        }
    };
    if !courtyard && ink.width.is_none() && !(area && ink.filled) {
        counted.add(sheet.layer, NO_INK, path);
        return Ok(());
    }
    let start = sink.out.len();
    let mut lost = Lost::default();
    let why = if courtyard {
        if let Some((center, radius)) = full_circle(segments) {
            let element = json!({"center":center,"radius":radius});
            sink.push("pcb_courtyard_circle", path, element);
            if ink.filled {
                lost.fields.push("filled".into());
            }
            None
        } else if area {
            courtyard_area(segments, ink, path, sink, &mut lost)?
        } else {
            pieces(segments, (sheet.kind, field), ink, path, sink, &mut lost)?
        }
    } else if !area {
        pieces(segments, (sheet.kind, field), ink, path, sink, &mut lost)?
    } else if sheet.kind == LayerKind::Fabrication {
        fabrication_area(segments, ink, sheet.owner.is_some(), path, sink, &mut lost)?
    } else {
        note_area(segments, ink, path, sink, &mut lost)?
    };
    if let Some(why) = why {
        counted.add(sheet.layer, why, path);
        return Ok(());
    }
    // The owner and the name repeat on every element, and come after the element is counted.
    sink.growth.elements(sink.out)?;
    for element in sink.out.iter_mut().skip(start) {
        let Some(fields) = element.as_object_mut() else {
            continue;
        };
        fields.insert("layer".into(), json!(sheet.side));
        if let Some(owner) = sheet.owner {
            sink.growth.add(owner)?;
            fields.insert("pcb_component_id".into(), json!(owner));
        }
        if let Some(name) = sheet.name.filter(|_| sheet.kind == LayerKind::Mechanical) {
            sink.growth.add(name)?;
            fields.insert("name".into(), json!(name));
        }
    }
    for field in &lost.fields {
        loss(sink.notes, &format!("{path}/{field}"));
        sink.growth.report(sink.notes)?;
    }
    // The outline of a courtyard says nothing about a fill.
    if area && !courtyard && g.filled.is_none() {
        counted.add(sheet.layer, UNKNOWN_FILL, &format!("{path}/filled"));
    }
    if let GraphicGeometry::Area { region } = &g.geometry {
        let inside = courtyard || ink.filled;
        if inside && region.fill_rule.is_some() && !is_one_element(region) {
            let at = format!("{path}/geometry/region/fill_rule");
            counted.add(sheet.layer, CROSSING, &at);
        }
    }
    if courtyard && g.stroke.is_some() {
        counted.add(sheet.layer, NO_PEN, &format!("{path}/stroke"));
    } else if g
        .stroke
        .as_ref()
        .is_some_and(|s| s.style.is_some_and(|x| x != StrokeStyle::Solid) && !lost.dashes_held)
    {
        loss(sink.notes, &format!("{path}/stroke/style"));
    }
    counted.fields(
        (sheet.layer, "a drawing"),
        &bare_graphic(g),
        &["layer", "geometry", "stroke", "filled", "owner"],
        path,
    );
    if g.owner.is_some() && sheet.owner.is_none() {
        loss(sink.notes, &format!("{path}/owner"));
    }
    sink.growth.check(sink.out, sink.notes)
}

/// Writes one drawing of a paste layer as `pcb_solder_paste`, from the vendored
/// `pcb_solder_paste.ts`: a filled circle or rectangle, grown by half its stroke width if it has
/// one, or a filled polygon, with its holes, when it has no stroke. A stroked line is a pill. No
/// shape holds any other drawing, so it is counted.
pub(super) fn paste(
    g: &Graphic,
    (layer, side, owner): (&str, &str, Option<&str>),
    path: &str,
    sink: &mut Sink,
    counted: &mut Counted,
) -> Result<(), Refusal> {
    let width = g.stroke.as_ref().map_or(0.0, |s| s.width.max(0.0));
    let start = sink.out.len();
    let written = match &g.geometry {
        GraphicGeometry::Area { region } if g.filled == Some(true) => {
            paste_area(region, width, path, sink)?
        }
        GraphicGeometry::Path { path: open } if width > 0.0 => match open.as_slice() {
            [line] if matches!(line.curve, Curve::Line { .. }) => {
                line.endpoints().is_some_and(|(a, b)| {
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let element = json!({"shape":"rotated_pill","x":(a.x+b.x)/2.0,"y":(a.y+b.y)/2.0,"width":a.distance(b)+width,"height":width,"radius":width/2.0,"ccw_rotation":dy.atan2(dx).to_degrees()});
                    sink.push("pcb_solder_paste", path, element);
                    true
                })
            }
            _ => false,
        },
        _ => false,
    };
    if !written {
        counted.add(layer, OPENING, path);
        return Ok(());
    }
    for element in sink.out.iter_mut().skip(start) {
        let Some(fields) = element.as_object_mut() else {
            continue;
        };
        fields.insert("layer".into(), json!(side));
        if let Some(owner) = owner {
            fields.insert("pcb_component_id".into(), json!(owner));
        }
    }
    counted.fields(
        (layer, "a drawing"),
        &bare_graphic(g),
        &["layer", "geometry", "stroke", "filled", "owner"],
        path,
    );
    if g.owner.is_some() && owner.is_none() {
        loss(sink.notes, &format!("{path}/owner"));
    }
    sink.growth.check(sink.out, sink.notes)
}

/// The paste element of a filled area with a stroke `width` wide round it, or false when no shape
/// holds it.
fn paste_area(region: &Region, width: f64, path: &str, sink: &mut Sink) -> Result<bool, Refusal> {
    let whole = region.holes.is_empty();
    if let Some((center, radius)) = full_circle(&region.outer).filter(|_| whole) {
        let element = json!({"shape":"circle","x":center.x,"y":center.y,"radius":radius+width/2.0});
        sink.push("pcb_solder_paste", path, element);
        return Ok(true);
    }
    let corners = super::polygon(&region.outer).and_then(|points| rectangle(&points));
    if let Some(r) = corners.filter(|_| whole) {
        let mut element = json!({"shape":"rect","x":r.center.x,"y":r.center.y,"width":r.width+width,"height":r.height+width});
        if let Some(fields) = element.as_object_mut() {
            if let Some(turn) = r.turn {
                fields.insert("shape".into(), json!("rotated_rect"));
                fields.insert("ccw_rotation".into(), json!(turn));
            }
            // A round stroke rounds the corners it goes round.
            if width > 0.0 {
                fields.insert("corner_radius".into(), json!(width / 2.0));
            }
        }
        sink.push("pcb_solder_paste", path, element);
        return Ok(true);
    }
    // A stroke round another shape is not worked out, and no field holds a fill rule.
    if width > 0.0 || region.fill_rule.is_some() {
        return Ok(false);
    }
    let Some(points) = sink.closed(&region.outer, path)? else {
        return Ok(false);
    };
    let mut holes = Vec::new();
    for hole in &region.holes {
        let Some(corners) = sink.closed(hole, path)? else {
            return Ok(false);
        };
        holes.push(corners);
    }
    let mut element = json!({"shape":"polygon"});
    if let Some(fields) = element.as_object_mut().filter(|_| !holes.is_empty()) {
        fields.insert("holes".into(), json!([]));
        let mut list = Vec::new();
        for hole in &holes {
            let points = hole.iter().map(|p| json!(p));
            sink.growth.contour(&mut list, ("[", "]"), points)?;
        }
        sink.growth.keep(sink.out.len(), "holes", list);
    }
    let kind = "pcb_solder_paste";
    sink.listed((kind, path), element, "points", &points)?;
    Ok(true)
}

/// A courtyard area: a rectangle, a filled polygon, or a closed outline. Returns why nothing was
/// written.
fn courtyard_area(
    segments: &[CurveUse],
    ink: Ink,
    path: &str,
    sink: &mut Sink,
    lost: &mut Lost,
) -> Result<Option<&'static str>, Refusal> {
    if let Some(r) = super::polygon(segments).and_then(|points| rectangle(&points)) {
        let mut element = json!({"center":r.center,"width":r.width,"height":r.height});
        if let (Some(turn), Some(fields)) = (r.turn, element.as_object_mut()) {
            fields.insert("ccw_rotation".into(), json!(turn));
        }
        sink.push("pcb_courtyard_rect", path, element);
        if ink.filled {
            lost.fields.push("filled".into());
        }
        return Ok(None);
    }
    let Some(mut points) = sink.closed(segments, path)? else {
        return Ok(Some(NO_CURVE));
    };
    if ink.filled {
        let kind = "pcb_courtyard_polygon";
        sink.listed((kind, path), json!({}), "points", &points)?;
    } else {
        points.extend(points.first().copied());
        let kind = "pcb_courtyard_outline";
        sink.listed((kind, path), json!({}), "outline", &points)?;
    }
    Ok(None)
}

/// A fabrication area: an upright rectangle of a part, or else a closed path.
fn fabrication_area(
    segments: &[CurveUse],
    ink: Ink,
    owned: bool,
    path: &str,
    sink: &mut Sink,
    lost: &mut Lost,
) -> Result<Option<&'static str>, Refusal> {
    let width = ink.width.unwrap_or(0.0);
    let upright = super::polygon(segments)
        .and_then(|points| rectangle(&points))
        .filter(|r| owned && r.turn.is_none());
    if let Some(r) = upright {
        let element = json!({"center":r.center,"width":r.width,"height":r.height,"stroke_width":width,"has_stroke":ink.width.is_some(),"is_filled":ink.filled,"is_stroke_dashed":ink.dashed});
        sink.push("pcb_fabrication_note_rect", path, element);
        lost.dashes_held = ink.dashed;
        return Ok(None);
    }
    let Some(mut points) = sink.closed(segments, path)? else {
        return Ok(Some(NO_CURVE));
    };
    points.extend(points.first().copied());
    let element =
        json!({"stroke_width":width,"has_stroke":ink.width.is_some(),"is_filled":ink.filled});
    let kind = "pcb_fabrication_note_path";
    sink.listed((kind, path), element, "route", &points)?;
    Ok(None)
}

/// A mechanical area: an upright rectangle, or else its edge as a closed path without a fill.
fn note_area(
    segments: &[CurveUse],
    ink: Ink,
    path: &str,
    sink: &mut Sink,
    lost: &mut Lost,
) -> Result<Option<&'static str>, Refusal> {
    let upright = super::polygon(segments)
        .and_then(|points| rectangle(&points))
        .filter(|r| r.turn.is_none());
    if let Some(r) = upright {
        let element = json!({"center":r.center,"width":r.width,"height":r.height,"stroke_width":ink.width.unwrap_or(0.0),"has_stroke":ink.width.is_some(),"is_filled":ink.filled,"is_stroke_dashed":ink.dashed});
        sink.push("pcb_note_rect", path, element);
        lost.dashes_held = ink.dashed;
        return Ok(None);
    }
    let Some(width) = ink.width else {
        return Ok(Some(NO_FILL));
    };
    let Some(mut points) = sink.closed(segments, path)? else {
        return Ok(Some(NO_CURVE));
    };
    points.extend(points.first().copied());
    let element = json!({"stroke_width":width});
    sink.listed(("pcb_note_path", path), element, "route", &points)?;
    if ink.filled {
        lost.fields.push("filled".into());
    }
    Ok(None)
}

/// Writes each piece of an open path as one element, or for a courtyard arc one outline for each
/// chord, since an outline may be read as closed.
fn pieces(
    segments: &[CurveUse],
    (kind, field): (LayerKind, &str),
    ink: Ink,
    path: &str,
    sink: &mut Sink,
    lost: &mut Lost,
) -> Result<Option<&'static str>, Refusal> {
    let start = sink.out.len();
    let width = ink.width.unwrap_or(0.0);
    // Whether a piece is an element without a field for dashes.
    let mut solid = false;
    for (i, s) in segments.iter().enumerate() {
        let Some(points) = sink.piece(s, path)? else {
            lost.fields.push(format!("{field}/{i}"));
            continue;
        };
        let id = format!("{path}/{i}");
        let straight = matches!(s.curve, Curve::Line { .. });
        if kind == LayerKind::Courtyard {
            if straight {
                sink.push("pcb_courtyard_outline", &id, json!({"outline":points}));
            } else {
                for (j, chord) in points.windows(2).enumerate() {
                    let id = format!("{id}/{j}");
                    sink.push("pcb_courtyard_outline", &id, json!({"outline":chord}));
                    sink.growth.elements(sink.out)?;
                }
            }
        } else if kind == LayerKind::Fabrication {
            solid = true;
            let element = json!({"stroke_width":width});
            sink.listed(
                ("pcb_fabrication_note_path", &id),
                element,
                "route",
                &points,
            )?;
        } else if let (true, [a, b]) = (straight, points.as_slice()) {
            let element = json!({"x1":a.x,"y1":a.y,"x2":b.x,"y2":b.y,"stroke_width":width,"is_dashed":ink.dashed});
            sink.push("pcb_note_line", &id, element);
        } else {
            solid = true;
            let element = json!({"stroke_width":width});
            sink.listed(("pcb_note_path", &id), element, "route", &points)?;
        }
        sink.growth.check(sink.out, sink.notes)?;
    }
    if sink.out.len() == start {
        lost.fields.clear();
        return Ok(Some(NO_CURVE));
    }
    lost.dashes_held = ink.dashed && !solid;
    if ink.filled {
        lost.fields.push("filled".into());
    }
    Ok(None)
}
