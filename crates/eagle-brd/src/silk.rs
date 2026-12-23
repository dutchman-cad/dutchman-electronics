//! Legend interpretation from the pinned SparkFun boards; see format-notes.md.
use super::*;
use copper::{point, rot, transform, Attrs};
type Shape = (String, Attrs, Vec<Attrs>);
// Names and values are useful in a mechanical view; the board does not save CAM selection.
const DRAW_NAMES_VALUES: bool = true;
pub(super) fn layer(
    a: &Attrs,
    mirror: bool,
    ids: &[u8],
    out: &mut ReadOutcome,
) -> Result<usize, ReadError> {
    let mut id: u8 = a
        .get("layer")
        .ok_or_else(|| invalid("missing layer"))?
        .parse()
        .map_err(invalid)?;
    if mirror {
        id = layers::paired(id).unwrap_or(id);
    }
    if let Some(i) = ids.iter().position(|v| *v == id) {
        if out.board.layers.get(i).is_some_and(|l| {
            (l.kind == LayerKind::Other && l.purpose != Some(LayerPurpose::Assembly))
                || l.kind == LayerKind::Outline
                || (l.kind == LayerKind::Copper && l.position.is_none())
        }) {
            return Err(invalid("omitted layer role"));
        }
        return Ok(i);
    }
    let side = match id {
        21 => Side::Top,
        22 => Side::Bottom,
        25 | 27 if DRAW_NAMES_VALUES => Side::Top,
        26 | 28 if DRAW_NAMES_VALUES => Side::Bottom,
        29 => Side::Top,
        30 => Side::Bottom,
        31 => Side::Top,
        32 => Side::Bottom,
        _ => return Err(invalid("unsupported layer")),
    };
    let kind = if matches!(id, 29 | 30) {
        LayerKind::SolderMask
    } else if matches!(id, 31 | 32) {
        LayerKind::Paste
    } else {
        LayerKind::Silkscreen
    };
    if let Some(i) = out
        .board
        .layers
        .iter()
        .position(|l| l.kind == kind && l.side == Some(side))
    {
        return Ok(i);
    }
    out.board.layers.push(Layer {
        name: if kind == LayerKind::SolderMask {
            format!("{side:?} solder mask")
        } else if kind == LayerKind::Paste {
            format!("{side:?} solder paste")
        } else {
            format!("{side:?} silkscreen")
        },
        kind,
        side: Some(side),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
    Ok(out.board.layers.len() - 1)
}
#[allow(clippy::too_many_arguments)]
fn draw_one(
    tag: &str,
    a: &Attrs,
    vertices: &[Attrs],
    ids: &[u8],
    origin: Point,
    angle: f64,
    mirror: bool,
    owner: Option<usize>,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    if a.get("display").is_some_and(|v| v == "off") {
        return Ok(());
    }
    let layer = layer(a, mirror, ids, out)?;
    let number = |key: &str| {
        num(a
            .get(key)
            .ok_or_else(|| invalid(format!("missing {key}")))?)
    };
    if tag == "text" || tag == "attribute" {
        if out
            .board
            .layers
            .get(layer)
            .is_some_and(|l| l.kind == LayerKind::SolderMask)
        {
            return Err(invalid("mask text unsupported"));
        }
        if a.get("font").is_some_and(|v| v == "fixed") {
            return Err(invalid("fixed font"));
        }
        let height = number("size")?;
        let ratio = a.get("ratio").map(|v| num(v)).transpose()?.unwrap_or(8.0);
        if height <= 0.0 || !(0.0..=100.0).contains(&ratio) {
            return Err(invalid("invalid text dimensions"));
        }
        let align = a.get("align").map(String::as_str).unwrap_or("bottom-left");
        let (v, h) = if align == "center" {
            ("center", "center")
        } else {
            align.split_once('-').ok_or_else(|| invalid("alignment"))?
        };
        let horizontal = match h {
            "left" => HorizontalAnchor::Left,
            "center" => HorizontalAnchor::Center,
            "right" => HorizontalAnchor::Right,
            _ => return Err(invalid("alignment")),
        };
        let vertical = match v {
            "bottom" => VerticalAnchor::Bottom,
            "center" => VerticalAnchor::Center,
            "top" => VerticalAnchor::Top,
            _ => return Err(invalid("alignment")),
        };
        let (m, r) = rot(a)?;
        out.board.texts.push(Text {
            layer,
            at: transform(point(a)?, origin, angle, mirror),
            content: a.get("content").cloned().unwrap_or_default(),
            height,
            width: None,
            rotation_deg: text_turn(angle, mirror, r, m),
            mirrored: mirror ^ m,
            anchor: TextAnchor {
                horizontal,
                vertical,
            },
            font: TextFont::Stroke {
                width: height * ratio / 100.0,
                font: StrokeFont::Default,
            },
            component: owner,
            knockout: false,
            knockout_margin: None,
            knockout_shape: None,
            knockout_frame: None,
            line_pitch: None,
            wrap_width: None,
        });
        return Ok(());
    }
    let name = owner
        .and_then(|i| out.board.components.get(i))
        .map(|p| p.designator.clone());
    let mut graphics = if tag == "circle" {
        let center = transform(point(a)?, origin, angle, mirror);
        let radius = number("radius")?;
        let width = number("width")?;
        if radius <= 0.0 || width < 0.0 {
            return Err(invalid("circle dimensions"));
        }
        let contour = Contour {
            segments: vec![Segment::Arc {
                center,
                radius,
                start_deg: 0.0,
                end_deg: 360.0,
                clockwise: false,
            }],
        };
        if width == 0.0 {
            vec![Graphic::Area {
                layer,
                contour,
                holes: Vec::new(),
                owner: name.clone(),
            }]
        } else {
            vec![Graphic::Path {
                layer,
                contour,
                width,
                owner: name.clone(),
            }]
        }
    } else {
        copper::shape(
            tag,
            a,
            vertices,
            layer,
            origin,
            angle,
            mirror,
            name.as_deref().unwrap_or(""),
        )?
    };
    for g in &mut graphics {
        match g {
            Graphic::Area { owner, .. } | Graphic::Path { owner, .. } => *owner = name.clone(),
            _ => {}
        }
    }
    if out
        .board
        .layers
        .get(layer)
        .is_some_and(|l| l.kind == LayerKind::SolderMask)
    {
        let side = out
            .board
            .layers
            .get(layer)
            .and_then(|l| l.side)
            .ok_or_else(|| invalid("mask side"))?;
        let mut openings = Vec::new();
        for graphic in graphics {
            match graphic {
                Graphic::Area { contour, holes, .. } => openings.push(MaskOpening {
                    side,
                    contour,
                    holes,
                }),
                Graphic::Path { contour, width, .. } => {
                    for segment in contour.segments {
                        openings.extend(MaskOpening::stroke(side, segment, width)?);
                    }
                }
                _ => return Err(invalid("unsupported mask graphic")),
            }
        }
        out.board.mask_openings.extend(openings);
    } else {
        out.board.graphics.extend(graphics);
    }
    Ok(())
}
pub(super) fn draw(
    plain: &[Shape],
    packages: &BTreeMap<(String, String), Vec<Shape>>,
    elements: &[Attrs],
    attributes: &BTreeMap<usize, Vec<Attrs>>,
    ids: &[u8],
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    let mut dropped = BTreeMap::<String, usize>::new();
    let mut work = 0usize;
    let mut mask_work = 0usize;
    let mut emit = |tag: &str,
                    a: &Attrs,
                    vertices: &[Attrs],
                    origin,
                    angle,
                    mirror,
                    owner,
                    out: &mut ReadOutcome|
     -> Result<(), ReadError> {
        work = work.saturating_add(vertices.len().saturating_add(1));
        if work > 200_000 {
            return Err(invalid("expanded legend limit exceeded"));
        }
        let before = out.board.mask_openings.len();
        if draw_one(tag, a, vertices, ids, origin, angle, mirror, owner, out).is_err() {
            *dropped
                .entry(format!(
                    "{tag} on layer {}",
                    a.get("layer").map(String::as_str).unwrap_or("invalid")
                ))
                .or_default() += 1;
        }
        mask_work = out
            .board
            .mask_openings
            .iter()
            .skip(before)
            .fold(mask_work, |sum, opening| {
                opening.holes.iter().fold(
                    sum.saturating_add(opening.contour.segments.len()),
                    |n, hole| n.saturating_add(hole.segments.len()),
                )
            });
        if mask_work > 400_000 {
            return Err(invalid("expanded mask limit exceeded"));
        }
        Ok(())
    };
    let mut cutouts = 0usize;
    let mut hatched = 0usize;
    let mut count_hatch = |tag: &str, a: &Attrs| {
        let copper = a
            .get("layer")
            .and_then(|v| v.parse::<u8>().ok())
            .is_some_and(|v| (1..=16).contains(&v));
        if tag == "polygon" && copper && a.get("pour").is_some_and(|v| v == "hatch") {
            hatched = hatched.saturating_add(1);
        }
    };
    for (tag, a, v) in plain {
        // A Dimension circle that is a board cut-out is read with the outline.
        if tag == "circle"
            && a.get("layer").is_some_and(|l| l == "20")
            && crate::dimension_circle(a).is_ok()
        {
            continue;
        }
        if copper::cuts_out(tag, a) {
            cutouts = cutouts.saturating_add(1);
            continue;
        }
        count_hatch(tag, a);
        emit(tag, a, v, Point { x: 0.0, y: 0.0 }, 0.0, false, None, out)?;
    }
    for (index, el) in elements.iter().enumerate() {
        let (Ok(origin), Ok((mirror, angle))) = (point(el), rot(el)) else {
            continue;
        };
        let key = (
            crate::library_key(el, "library", "library_urn"),
            el.get("package").cloned().unwrap_or_default(),
        );
        let owner = out
            .board
            .components
            .iter()
            .position(|p| Some(&p.designator) == el.get("name") && p.at == origin);
        let smashed = el.get("smashed").is_some_and(|v| v == "yes");
        let substitute = |a: &Attrs, field: &str| {
            let mut a = a.clone();
            a.insert("content".into(), el.get(field).cloned().unwrap_or_default());
            a
        };
        if let Some(shapes) = packages.get(&key) {
            for (tag, a, v) in shapes {
                if !matches!(
                    tag.as_str(),
                    "text" | "circle" | "wire" | "rectangle" | "polygon"
                ) {
                    continue;
                }
                // Copper wires and filled shapes of a package are read with its pads, in
                // `copper.rs`. Its texts and circles are read here.
                if !matches!(tag.as_str(), "text" | "circle")
                    && a.get("layer")
                        .and_then(|s| s.parse::<u8>().ok())
                        .is_some_and(|n| n <= 16)
                {
                    count_hatch(tag, a);
                    continue;
                }
                let content = a.get("content").map(String::as_str).unwrap_or("");
                if matches!(content, ">NAME" | ">VALUE") {
                    let field = if content == ">NAME" { "name" } else { "value" };
                    // A smashed part saves its own name/value text as attributes, drawn below. An
                    // unsmashed part uses the package text, unless its attribute is switched off.
                    let hidden = attributes
                        .get(&index.saturating_add(1))
                        .is_some_and(|attrs| {
                            attrs.iter().any(|x| {
                                x.get("name").is_some_and(|n| n.eq_ignore_ascii_case(field))
                                    && x.get("display").is_some_and(|d| d == "off")
                            })
                        });
                    if smashed || hidden {
                        continue;
                    }
                    emit(
                        tag,
                        &substitute(a, field),
                        v,
                        origin,
                        angle,
                        mirror,
                        owner,
                        out,
                    )?;
                } else {
                    let before = out.board.graphics.len();
                    emit(tag, a, v, origin, angle, mirror, owner, out)?;
                    let copper = a
                        .get("layer")
                        .and_then(|s| s.parse::<u8>().ok())
                        .is_some_and(|n| (1..=16).contains(&n));
                    // Copper of a part belongs to it, as its wires and filled shapes do in
                    // `copper.rs`. The parts are not listed yet here, so the element names it.
                    if tag == "circle" && copper {
                        for g in out.board.graphics.iter_mut().skip(before) {
                            if let Graphic::Area { owner, .. } | Graphic::Path { owner, .. } = g {
                                *owner = el.get("name").cloned();
                            }
                        }
                    }
                }
            }
        }
        if let Some(attrs) = attributes.get(&index.saturating_add(1)) {
            for a in attrs {
                if a.get("display").is_some_and(|s| s == "off") {
                    continue;
                }
                let text = match a.get("name").map(String::as_str) {
                    // Placed with the package text instead when the part is not smashed.
                    Some("NAME" | "VALUE") if !smashed => continue,
                    Some("NAME") => substitute(a, "name"),
                    Some("VALUE") => substitute(a, "value"),
                    // Any other attribute shows its value, its name, or both, as saved.
                    name => {
                        let value = a.get("value").cloned().unwrap_or_default();
                        let name = name.unwrap_or_default();
                        let mut a = a.clone();
                        let content = match a.get("display").map(String::as_str) {
                            Some("name") => name.to_string(),
                            Some("both") => format!("{name}={value}"),
                            _ => value,
                        };
                        a.insert("content".into(), content);
                        a
                    }
                };
                // Attribute positions and turns are in board coordinates.
                emit(
                    "attribute",
                    &text,
                    &[],
                    Point { x: 0.0, y: 0.0 },
                    0.0,
                    false,
                    owner,
                    out,
                )?;
            }
        }
    }
    if hatched > 0 {
        note(
            &mut out.notes,
            Severity::Warning,
            format!("{hatched} hatched copper polygon(s) of no signal drawn solid: their hatch was omitted"),
        );
    }
    if cutouts > 0 {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{cutouts} copper polygon(s) that cut out a pour omitted: they are no copper"),
        );
    }
    for (kind, n) in dropped {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{n} {kind} omitted: unsupported layer, font, or invalid geometry"),
        );
    }
    if !out.board.texts.is_empty() {
        note(&mut out.notes,Severity::Info,"We substitute Roman Simplex stroke text; glyph widths, anchors, and automatic orientation are approximate; absent ratio uses an unverified 8 percent stroke. Spin keeps the saved rotation.");
    }
    if DRAW_NAMES_VALUES {
        note(&mut out.notes,Severity::Info,"We draw name/value layers 25–28 as silkscreen of their side; the board does not record the fabricator's CAM selection.");
    }
    Ok(())
}

/// The model's turn for a text: its frame is mirrored, then turned. Eagle turns, then mirrors
/// X, for the part (`angle`, `mirror`) and for the text inside it (`r`, `m`). Turning past a
/// mirror reverses the turn: Mx R(a) = R(-a) Mx, so part and text compose to Mx^(mirror^m)
/// R(t) with t = angle + r, or r - angle when the text is mirrored. A mirrored result reports
/// -t because the model mirrors first.
fn text_turn(angle: f64, mirror: bool, r: f64, m: bool) -> f64 {
    let t = if m { r - angle } else { angle + r };
    let t = if mirror ^ m { -t } else { t };
    t.rem_euclid(360.0)
}
