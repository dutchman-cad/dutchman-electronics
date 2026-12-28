//! What only a design file shows, read by [`CircuitJson::read_design`]: courtyards, fabrication
//! and other notes, solder paste, copper text, and drilled holes without plating. The element
//! and field names are those of `third_party/circuit-json`.
use super::*;
use board_model::{
    HorizontalAnchor, LayerPurpose, PadPaste, StrokeFont, Text, TextAnchor, TextFont,
    VerticalAnchor,
};

/// The pen of a note or fabrication drawing that states none, in mm: the definitions' default.
const PEN: f64 = 0.1;
/// The height of a note or fabrication text that states none, in mm: the definitions' default.
const TEXT_SIZE: f64 = 1.0;
/// Millimeters and degrees: how close a paste opening must be to its pad to be that pad's own.
const SAME: f64 = 1e-6;

/// The note for each text of [`knockout`].
pub(super) const KNOCKOUT: &str = "knockout silkscreen text(s) kept as texts: another program draws them in its own letters, which can be wider or narrower, and their knockout_padding is omitted";

/// A silkscreen text cut out of a filled box, from a `pcb_silkscreen_text` that [`silk_text`] can
/// read: `is_knockout`, `font_size`, `anchor_position`, `anchor_alignment`, `ccw_rotation`, and
/// `is_mirrored` of `pcb_silkscreen_text.ts`. The board model has no box with a padding of its own
/// on each side. A height there is the capitals' height, and `font_size` is not: our letters have
/// capitals of [`SILK_CAPITAL`] of it, and lines [`SILK_LINE`] of it apart.
pub(super) fn knockout(e: &Value, layer: usize, bottom: bool) -> Text {
    let size = length(e, "font_size").unwrap_or(0.2);
    let align = text(e, "anchor_alignment")
        .filter(|a| ANCHORS.contains(a))
        .unwrap_or("center");
    let horizontal = if align.ends_with("left") {
        HorizontalAnchor::Left
    } else if align.ends_with("right") {
        HorizontalAnchor::Right
    } else {
        HorizontalAnchor::Center
    };
    let vertical = if align.starts_with("top") {
        VerticalAnchor::Top
    } else if align.starts_with("bottom") {
        VerticalAnchor::Bottom
    } else {
        VerticalAnchor::Center
    };
    let content = text(e, "text").unwrap_or_default();
    Text {
        knockout: true,
        knockout_margin: None,
        knockout_shape: None,
        knockout_frame: None,
        layer,
        at: point(e, "anchor_position").unwrap_or_default(),
        content: content.replace("\\n", "\n").replace("\r\n", "\n"),
        height: size * SILK_CAPITAL,
        width: None,
        rotation_deg: angle(e, "ccw_rotation").unwrap_or(0.0),
        mirrored: e
            .get("is_mirrored")
            .and_then(Value::as_bool)
            .unwrap_or(bottom),
        anchor: TextAnchor {
            horizontal,
            vertical,
        },
        line_pitch: Some(SILK_LINE / SILK_CAPITAL),
        wrap_width: None,
        font: TextFont::Stroke {
            width: size * SILK_PEN,
            font: StrokeFont::Default,
        },
        component: None,
    }
}

/// Whether [`add`] reads elements of this type.
pub(super) fn takes(kind: &str) -> bool {
    kind.starts_with("pcb_courtyard_")
        || kind.starts_with("pcb_fabrication_note_")
        || kind.starts_with("pcb_note_")
        || matches!(kind, "pcb_solder_paste" | "pcb_copper_text")
}

/// The parts of the board that [`add`] reads and writes.
pub(super) struct Parts<'a, 'e> {
    /// The designator of each part, by `pcb_component_id`.
    pub(super) owners: &'a BTreeMap<&'e str, &'e str>,
    /// Each SMT pad's element ID and its place in `copper`.
    pub(super) smt_pads: &'a [(Option<&'e str>, usize)],
    /// The layer that stands for all copper.
    pub(super) multi: usize,
    pub(super) layers: &'a mut Vec<Layer>,
    pub(super) copper: &'a mut Vec<CopperItem>,
    pub(super) graphics: &'a mut Vec<Graphic>,
    pub(super) pad_paste: &'a mut BTreeMap<usize, PadPaste>,
}

/// The layer of this name, added after all others when it is new.
fn layer(
    layers: &mut Vec<Layer>,
    name: &str,
    kind: LayerKind,
    side: Side,
    purpose: Option<LayerPurpose>,
) -> usize {
    if let Some(index) = layers.iter().position(|l| l.name == name) {
        return index;
    }
    layers.push(Layer {
        name: name.into(),
        kind,
        side: Some(side),
        position: None,
        purpose,
        pair: None,
        counts: None,
    });
    layers.len().saturating_sub(1)
}

pub(super) fn add(
    reader: &mut Reader,
    elements: &[Value],
    mut parts: Parts<'_, '_>,
) -> Result<(), ReadError> {
    let (courtyards, total) = courtyard::read(elements);
    for _ in courtyards.len()..total {
        reader.skip("courtyard(s) with an unusable shape, layer, or size, omitted");
    }
    if !courtyards.is_empty() {
        reader.notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} courtyard outline(s) read, drawn with a 0.1 mm line",
                courtyards.len()
            ),
        });
    }
    courtyard::add(
        parts.layers,
        parts.graphics,
        &courtyards,
        &mut reader.copied,
    )?;

    let pads: BTreeMap<&str, usize> = parts
        .smt_pads
        .iter()
        .filter_map(|(id, index)| Some(((*id)?, *index)))
        .collect();
    let mut pasted = false;
    for e in elements {
        let Some(kind) = text(e, "type") else {
            continue;
        };
        match kind {
            "pcb_hole" => hole(reader, e, &mut parts)?,
            "pcb_solder_paste" => {
                pasted = true;
                paste(reader, e, &pads, &mut parts)?;
            }
            "pcb_copper_text" => copper_text(reader, e, &mut parts)?,
            k if k.starts_with("pcb_fabrication_note_") || k.starts_with("pcb_note_") => {
                drawing(reader, e, k, &mut parts)?;
            }
            _ => {}
        }
    }
    // A file that lists its paste openings gives an SMT pad no paste but those.
    if pasted {
        for (_, index) in parts.smt_pads {
            parts.pad_paste.entry(*index).or_insert(PadPaste::Off);
        }
    }
    Ok(())
}

/// The drill of a round or slotted hole without plating. `None` for a square or rectangular one,
/// which a router makes, so it stays a cutout.
pub(super) fn drill(e: &Value) -> Option<Hole> {
    match text(e, "hole_shape").unwrap_or("circle") {
        "circle" => length(e, "hole_diameter")
            .filter(|d| *d > 0.0)
            .map(|diameter| Hole::Round { diameter }),
        "oval" | "pill" | "rotated_pill" => {
            match (length(e, "hole_width"), length(e, "hole_height")) {
                (Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
                    Some(Hole::slot(h, w, angle(e, "ccw_rotation").unwrap_or(0.0)).0)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A drilled hole without plating, as a pad without copper.
fn hole(reader: &mut Reader, e: &Value, parts: &mut Parts<'_, '_>) -> Result<(), ReadError> {
    let (Some(at), Some(hole), Some(_)) = (xy(e), drill(e), hole_contour(e, 0.0)) else {
        return Ok(());
    };
    let owner = owner(reader, e, parts, 1)?;
    let open = !covered(e);
    parts.copper.push(CopperItem::PolygonPad {
        number: Some(String::new()),
        net: None,
        inner: Vec::new(),
        layer: parts.multi,
        at,
        shapes: Vec::new(),
        bottom: None,
        hole: Some(hole),
        plated: false,
        owner,
        tented: [Some(!open); 2],
        mask_expansion: [open.then_some(0.0); 2],
    });
    Ok(())
}

fn side_of(e: &Value) -> Option<Side> {
    match layer_name(e) {
        Some("top") => Some(Side::Top),
        Some("bottom") => Some(Side::Bottom),
        _ => None,
    }
}

/// The part that an element names, for the given number of items that will carry its name.
fn owner(
    reader: &mut Reader,
    e: &Value,
    parts: &Parts<'_, '_>,
    items: usize,
) -> Result<Option<String>, ReadError> {
    let name = text(e, "pcb_component_id").and_then(|id| parts.owners.get(id).copied());
    reader.copied.add(name.unwrap_or_default(), items)?;
    Ok(name.map(str::to_string))
}

/// One paste opening. An opening on the pad it names, of the pad's shape, becomes that pad's own
/// paste margin; any other is drawn on the paste layer of its side.
fn paste(
    reader: &mut Reader,
    e: &Value,
    pads: &BTreeMap<&str, usize>,
    parts: &mut Parts<'_, '_>,
) -> Result<(), ReadError> {
    let Some(side) = side_of(e) else {
        reader.skip("solder paste opening(s) on neither the top nor the bottom, omitted");
        return Ok(());
    };
    let Some((contour, holes)) = opening(reader, e) else {
        reader.bad("pcb_solder_paste");
        return Ok(());
    };
    let pad = text(e, "pcb_smtpad_id").and_then(|id| pads.get(id).copied());
    if let Some(index) = pad.filter(|i| !parts.pad_paste.contains_key(i)) {
        if let Some(own) = parts.copper.get(index).and_then(|item| {
            let face = match item {
                CopperItem::Pad { layer, .. } => parts.layers.get(*layer)?.side,
                _ => None,
            };
            (face == Some(side)).then(|| own_paste(e, item))?
        }) {
            parts.pad_paste.insert(index, own);
            return Ok(());
        }
    }
    let (name, side) = match side {
        Side::Top => ("top paste", Side::Top),
        Side::Bottom => ("bottom paste", Side::Bottom),
    };
    let index = layer(parts.layers, name, LayerKind::Paste, side, None);
    let owner = owner(reader, e, parts, 1)?;
    parts.graphics.push(Graphic::Area {
        layer: index,
        contour,
        holes,
        owner,
    });
    Ok(())
}

/// The paste opening as the margin of this pad: the same center, turn, and shape, and either one
/// margin on every side or one ratio of the pad's size.
fn own_paste(e: &Value, pad: &CopperItem) -> Option<PadPaste> {
    let CopperItem::Pad {
        at,
        shape,
        size_x,
        size_y,
        rotation_deg,
        ..
    } = pad
    else {
        return None;
    };
    let center = xy(e)?;
    if (center.x - at.x).abs() > SAME || (center.y - at.y).abs() > SAME {
        return None;
    }
    let plain = length(e, "corner_radius").is_none_or(|r| r <= 0.0);
    let (w, h, turn) = match (text(e, "shape")?, shape) {
        ("circle", PadShape::Round) => {
            let d = 2.0 * length(e, "radius")?;
            (d, d, *rotation_deg)
        }
        ("rect", PadShape::Rectangle) if plain => (length(e, "width")?, length(e, "height")?, 0.0),
        ("rotated_rect", PadShape::Rectangle) if plain => (
            length(e, "width")?,
            length(e, "height")?,
            angle(e, "ccw_rotation")?,
        ),
        _ => return None,
    };
    let off = (turn - rotation_deg).rem_euclid(180.0);
    if off.min(180.0 - off) > SAME || *size_x <= 0.0 || *size_y <= 0.0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (x, y) = ((w - size_x) / 2.0, (h - size_y) / 2.0);
    if (x - y).abs() <= SAME {
        return Some(PadPaste::Own(x));
    }
    let (x, y) = ((w / size_x - 1.0) / 2.0, (h / size_y - 1.0) / 2.0);
    ((x - y).abs() <= SAME).then_some(PadPaste::Scaled {
        expansion: 0.0,
        ratio: x,
        ruled: false,
    })
}

/// The outline of a paste opening and the holes in it.
fn opening(reader: &mut Reader, e: &Value) -> Option<(Contour, Vec<Contour>)> {
    let shape = text(e, "shape")?;
    if shape == "polygon" {
        let p = points(e, "points")?;
        if p.len() < 3 {
            return None;
        }
        let holes = match given(e, "holes") {
            Some(list) => {
                let list = list.as_array()?;
                if list.len() > MAX_POINTS {
                    return None;
                }
                list.iter()
                    .map(|ring| {
                        let ring = ring.as_array()?;
                        if ring.len() < 3 || ring.len() > MAX_POINTS {
                            return None;
                        }
                        let ring = ring.iter().map(point_of).collect::<Option<Vec<_>>>()?;
                        Some(polygon(&ring))
                    })
                    .collect::<Option<Vec<_>>>()?
            }
            None => Vec::new(),
        };
        return Some((polygon(&p), holes));
    }
    let at = xy(e)?;
    let turn = angle(e, "ccw_rotation").unwrap_or(0.0);
    let size = || {
        let (w, h) = (length(e, "width")?, length(e, "height")?);
        (w > 0.0 && h > 0.0).then_some((w, h))
    };
    let contour = match shape {
        "circle" => circle(at, length(e, "radius").filter(|r| *r > 0.0)?),
        "rect" | "rotated_rect" => {
            let (w, h) = size()?;
            rect(at, w, h, turn, length(e, "corner_radius").unwrap_or(0.0))
        }
        "pill" | "rotated_pill" => {
            let (w, h) = size()?;
            rect(
                at,
                w,
                h,
                turn,
                length(e, "radius").unwrap_or(w.min(h) / 2.0),
            )
        }
        "oval" => {
            let (w, h) = size()?;
            reader.assume("oval solder paste opening(s): approximated by pill contours");
            pill(at, w, h, turn)
        }
        _ => return None,
    };
    Some((contour, Vec::new()))
}

/// Text on copper, drawn with the strokes of the silkscreen alphabet as lines without a net.
fn copper_text(reader: &mut Reader, e: &Value, parts: &mut Parts<'_, '_>) -> Result<(), ReadError> {
    let index = layer_name(e).and_then(|name| {
        parts
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Copper && l.name == name)
    });
    let Some(index) = index else {
        reader.skip("copper text(s) on no copper layer of the board, omitted");
        return Ok(());
    };
    if e.get("is_knockout").and_then(Value::as_bool) == Some(true) {
        reader.skip("knockout copper text(s) omitted: plain strokes would be their opposite");
        return Ok(());
    }
    let bottom = layer_name(e) == Some("bottom");
    let at = point(e, "anchor_position").unwrap_or_default();
    text_strokes(reader, e, (at, 0.2), (index, bottom), parts)
}

fn text_strokes(
    reader: &mut Reader,
    e: &Value,
    (at, size): (Point, f64),
    (index, bottom): (usize, bool),
    parts: &mut Parts<'_, '_>,
) -> Result<(), ReadError> {
    if !reader.text_fits(e) {
        reader.skip("texts on copper or in notes past the stroke budget, omitted");
        return Ok(());
    }
    let Some((mut drawn, missing)) = stroke_text(e, at, size, index, bottom) else {
        reader.skip("text(s) on copper or in a note with an unusable field, omitted");
        return Ok(());
    };
    if !drawn.assumed.is_empty() {
        reader
            .assume("text(s) on copper or in notes with an unusable field: drawn with the default");
    }
    reader.skip_many(
        "character(s) of copper or note texts without a glyph, omitted (left blank)",
        missing,
    );
    // The same stroke budget as the silkscreen texts have, for these together.
    if parts.graphics.len().saturating_add(drawn.graphics.len()) > MAX_TEXT_STROKES {
        reader.skip("texts on copper or in notes past the stroke budget, omitted");
        return Ok(());
    }
    let owner = owner(reader, e, parts, 1)?;
    set_owner(&mut reader.copied, &mut drawn.graphics, owner.as_deref())?;
    parts.graphics.extend(drawn.graphics);
    Ok(())
}

/// A fabrication note or a note: on the fabrication layer of its side, or on a layer of notes.
fn drawing(
    reader: &mut Reader,
    e: &Value,
    kind: &str,
    parts: &mut Parts<'_, '_>,
) -> Result<(), ReadError> {
    let fabrication = kind.starts_with("pcb_fabrication_note_");
    // `pcb_note_*` defaults to the top.
    let side = match given(e, "layer") {
        None => Side::Top,
        Some(_) => match side_of(e) {
            Some(side) => side,
            None => {
                reader.skip("note drawing(s) on neither the top nor the bottom, omitted");
                return Ok(());
            }
        },
    };
    let name = match (fabrication, side) {
        (true, Side::Top) => "fabrication-top",
        (true, Side::Bottom) => "fabrication-bottom",
        (false, Side::Top) => "notes-top",
        (false, Side::Bottom) => "notes-bottom",
    };
    let purpose = fabrication.then_some(LayerPurpose::Assembly);
    let index = layer(parts.layers, name, LayerKind::Other, side, purpose);
    if given(e, "color").is_some() {
        reader.skip("color(s) of note drawings, omitted");
    }
    if kind.ends_with("_text") {
        if given(e, "text").is_none() {
            return Ok(());
        }
        let mut element = e.clone();
        if let Some(mirrored) = e.get("is_mirrored_from_top_view").cloned() {
            if let Some(fields) = element.as_object_mut() {
                fields.insert("is_mirrored".into(), mirrored);
            }
        }
        let at = point(e, "anchor_position").unwrap_or_default();
        let bottom = side == Side::Bottom;
        return text_strokes(reader, &element, (at, TEXT_SIZE), (index, bottom), parts);
    }
    let width = match given(e, "stroke_width") {
        Some(value) => length_of(value).filter(|w| *w > 0.0),
        None => Some(PEN),
    };
    let stroked = e.get("has_stroke").and_then(Value::as_bool) != Some(false);
    let filled = e.get("is_filled").and_then(Value::as_bool) == Some(true);
    if ["is_dashed", "is_stroke_dashed"]
        .iter()
        .any(|k| e.get(*k).and_then(Value::as_bool) == Some(true))
    {
        reader.assume("dashed note drawing(s): drawn solid");
    }
    // Each segment of a path carries the name; a rectangle is a few lines and arcs.
    let segments = e.get("route").and_then(Value::as_array).map_or(0, Vec::len);
    let owner = owner(reader, e, parts, segments.saturating_add(10))?;
    let line = |from: Point, to: Point, width: f64| Graphic::Line {
        layer: index,
        from,
        to,
        width,
        owner: owner.clone(),
    };
    let area = |contour: Contour| Graphic::Area {
        layer: index,
        contour,
        holes: Vec::new(),
        owner: owner.clone(),
    };
    let mut out = Vec::new();
    let usable = match kind {
        "pcb_fabrication_note_rect" | "pcb_note_rect" => {
            match (point(e, "center"), length(e, "width"), length(e, "height")) {
                (Some(center), Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
                    let corner = length(e, "corner_radius").unwrap_or(0.0);
                    let contour = rect(center, w, h, 0.0, corner);
                    if let Some(width) = width.filter(|_| stroked) {
                        let mut strokes = contour_graphics(&contour, index, width);
                        set_owner(&mut reader.copied, &mut strokes, owner.as_deref())?;
                        out.extend(strokes);
                    }
                    if filled {
                        out.push(area(contour));
                    }
                    true
                }
                _ => false,
            }
        }
        "pcb_note_line" => {
            let at = |x: &str, y: &str| {
                Some(Point {
                    x: length(e, x)?,
                    y: length(e, y)?,
                })
            };
            match (at("x1", "y1"), at("x2", "y2"), width) {
                (Some(from), Some(to), Some(width)) => {
                    out.push(line(from, to, width));
                    true
                }
                _ => false,
            }
        }
        "pcb_fabrication_note_path" | "pcb_note_path" => {
            match points(e, "route").filter(|r| r.len() >= 2) {
                Some(route) => {
                    if let Some(width) = width.filter(|_| stroked) {
                        out.extend(
                            route
                                .iter()
                                .zip(route.iter().skip(1))
                                .map(|(a, b)| line(*a, *b, width)),
                        );
                    }
                    if filled && route.len() >= 3 {
                        out.push(area(polygon(&route)));
                    }
                    true
                }
                None => false,
            }
        }
        _ => false,
    };
    if !usable {
        reader.bad(kind);
    } else if out.is_empty() {
        reader.skip("note drawing(s) with neither a usable stroke nor a fill, omitted");
    }
    parts.graphics.extend(out);
    Ok(())
}
