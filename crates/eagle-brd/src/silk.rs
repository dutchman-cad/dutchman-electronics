//! Legend interpretation from the pinned SparkFun boards; see format-notes.md.
use super::*;
use board_model::crossings::CrossingBudget;
use copper::{point, rot, transform, Attrs};
type Shape = (String, Attrs, Vec<Attrs>);
/// Why a shape or text is not drawn.
enum Why {
    /// A text with an empty value: there is nothing to draw.
    Empty,
    Layer,
    Font,
    Geometry(&'static str),
}
/// What was not drawn, counted for the notes. A layer is the one the shape would lie on, after
/// its part is mirrored.
#[derive(Default)]
struct Tally {
    /// By shape tag, layer, and reason.
    omitted: BTreeMap<(String, Option<u8>, &'static str), usize>,
    keepouts: BTreeMap<u8, usize>,
    cuts: BTreeMap<u8, usize>,
    empty: usize,
    /// Drawings of mirrored parts on a user layer whose name states a side.
    unpaired: BTreeMap<u8, usize>,
}
fn count<K: Ord>(counts: &mut BTreeMap<K, usize>, key: K) {
    let n = counts.entry(key).or_default();
    *n = n.saturating_add(1);
}
impl Tally {
    fn add(&mut self, tag: &str, id: Option<u8>, why: Why) {
        let reason = match why {
            Why::Empty => {
                self.empty = self.empty.saturating_add(1);
                return;
            }
            Why::Layer => match id {
                Some(id @ 39..=43) => return count(&mut self.keepouts, id),
                Some(id @ (20 | 46)) => return count(&mut self.cuts, id),
                _ => "we do not draw this layer",
            },
            Why::Font => "we do not read the fixed font",
            Why::Geometry(what) => what,
        };
        count(&mut self.omitted, (tag.to_string(), id, reason));
    }
    fn notes(self, ids: &[u8], out: &mut ReadOutcome) {
        let layer = |id: u8| {
            let name = ids
                .iter()
                .position(|v| *v == id)
                .and_then(|i| out.board.layers.get(i))
                .map(|l| l.name.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or("no name in the file");
            format!("layer {id} ({name})")
        };
        let mut notes = Vec::new();
        for ((tag, id, reason), n) in self.omitted {
            let place = id.map_or_else(|| "an unreadable layer".to_string(), layer);
            note(
                &mut notes,
                Severity::Dropped,
                format!("{n} {tag} on {place} omitted: {reason}"),
            );
        }
        for (id, n) in self.keepouts {
            // The pours are computed without the areas of the two copper restriction layers.
            let poured = if matches!(id, 41 | 42) {
                " A copper pour may cover these areas: compare them with the original board."
            } else {
                ""
            };
            note(
                &mut notes,
                Severity::Dropped,
                format!("{n} drawings on {} omitted: it is a keepout layer. What it keeps out is not written in any source we have, so nothing is checked there.{poured}", layer(id)),
            );
        }
        for (id, n) in self.cuts {
            note(
                &mut notes,
                Severity::Warning,
                format!("{n} drawings on {} omitted: they may cut the board, and we cut nothing there. Compare the slots and cutouts of the new board with the original.", layer(id)),
            );
        }
        for (id, n) in self.unpaired {
            note(
                &mut notes,
                Severity::Warning,
                format!("{n} drawings of bottom parts stay on {}: whether a mirrored part moves them to a layer of the other side is not known", layer(id)),
            );
        }
        if self.empty > 0 {
            note(
                &mut notes,
                Severity::Info,
                format!("{} texts have an empty value in the file, such as the value of a part that has none. They are not written, and nothing is missing.", self.empty),
            );
        }
        out.notes.append(&mut notes);
    }
}
pub(super) fn layer(
    a: &Attrs,
    mirror: bool,
    ids: &[u8],
    drawings: &BTreeSet<usize>,
    out: &mut ReadOutcome,
) -> Result<usize, ReadError> {
    let id = placed_on(a, mirror).ok_or_else(|| invalid("missing layer"))?;
    if let Some(i) = ids.iter().position(|v| *v == id) {
        if out.board.layers.get(i).is_some_and(|l| {
            (l.kind == LayerKind::Other && !drawings.contains(&i))
                || l.kind == LayerKind::Outline
                || (l.kind == LayerKind::Copper && l.position.is_none() && !drawings.contains(&i))
        }) {
            return Err(invalid("omitted layer role"));
        }
        return Ok(i);
    }
    let side = match id {
        21 => Side::Top,
        22 => Side::Bottom,
        25 | 27 => Side::Top,
        26 | 28 => Side::Bottom,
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
/// The layer number a shape lies on, after a bottom part is mirrored.
pub(super) fn placed_on(a: &Attrs, mirror: bool) -> Option<u8> {
    let id: u8 = a.get("layer")?.parse().ok()?;
    Some(if mirror {
        layers::paired(id).unwrap_or(id)
    } else {
        id
    })
}
#[allow(clippy::too_many_arguments)]
fn draw_one(
    tag: &str,
    a: &Attrs,
    vertices: &[Attrs],
    ids: &[u8],
    drawings: &BTreeSet<usize>,
    origin: Point,
    angle: f64,
    mirror: bool,
    owner: Option<usize>,
    out: &mut ReadOutcome,
) -> Result<(), Why> {
    if a.get("display").is_some_and(|v| v == "off") {
        return Ok(());
    }
    let is_text = tag == "text" || tag == "attribute";
    if is_text && a.get("content").is_none_or(|v| v.trim().is_empty()) {
        return Err(Why::Empty);
    }
    let layer = layer(a, mirror, ids, drawings, out).map_err(|_| Why::Layer)?;
    if is_text {
        if out
            .board
            .layers
            .get(layer)
            .is_some_and(|l| l.kind == LayerKind::SolderMask)
        {
            return Err(Why::Layer);
        }
        if a.get("font").is_some_and(|v| v == "fixed") {
            return Err(Why::Font);
        }
    }
    draw_on(layer, tag, a, vertices, origin, angle, mirror, owner, out).map_err(|_| {
        Why::Geometry(if is_text {
            "its size, stroke, alignment, place, or turn is missing or cannot be read"
        } else if tag == "rectangle" && a.contains_key("rot") {
            "its rectangle turn is unreadable or uses an unmeasured mirror flag"
        } else if tag == "wire" && a.get("width").and_then(|v| num(v).ok()) == Some(0.0) {
            "its line has no width"
        } else {
            "its geometry is broken or not one we can draw"
        })
    })
}
#[allow(clippy::too_many_arguments)]
fn draw_on(
    layer: usize,
    tag: &str,
    a: &Attrs,
    vertices: &[Attrs],
    origin: Point,
    angle: f64,
    mirror: bool,
    owner: Option<usize>,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    let number = |key: &str| {
        num(a
            .get(key)
            .ok_or_else(|| invalid(format!("missing {key}")))?)
    };
    if tag == "text" || tag == "attribute" {
        let height = number("size")?;
        let ratio = a.get("ratio").map(|v| num(v)).transpose()?.unwrap_or(8.0);
        if height <= 0.0 || !(0.0..100.0).contains(&ratio) || ratio == 0.0 {
            return Err(invalid("invalid text dimensions"));
        }
        let pen = height * ratio / 100.0;
        if pen <= 0.0 || height <= pen {
            return Err(invalid("invalid text stroke"));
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
        let mut text = Text {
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
                width: pen,
                font: StrokeFont::Default,
            },
            component: owner,
            knockout: false,
            knockout_margin: None,
            knockout_shape: None,
            knockout_frame: None,
            line_pitch: None,
            wrap_width: None,
        };
        let spin = a.get("rot").is_some_and(|v| v.starts_with('S'));
        crate::text_readability::adjust(&mut text, spin);
        crate::text_metrics::calibrate(&mut text);
        out.board.texts.push(text);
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
pub(super) struct Artwork<'a> {
    pub plain: &'a [Shape],
    pub packages: &'a BTreeMap<(String, String), Vec<Shape>>,
    pub elements: &'a [Attrs],
    /// The part and line of each Dimension line that the board edge took from a part.
    pub outline: &'a BTreeSet<(usize, usize)>,
    pub owners: &'a [Option<usize>],
    pub attributes: &'a BTreeMap<usize, Vec<Attrs>>,
}

pub(super) fn draw(
    artwork: Artwork<'_>,
    layers: (&[u8], &BTreeSet<usize>),
    print: (&crate::ReadOptions, &mut Vec<Graphic>, &BTreeSet<usize>),
    effects: (
        &mut copper::Unkept,
        &mut copper::Hatches,
        &mut crate::NameCopies,
    ),
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    let Artwork {
        plain,
        packages,
        elements,
        outline,
        owners,
        attributes,
    } = artwork;
    let (ids, drawings) = layers;
    let (unkept, hatches, copied) = effects;
    let (options, body_graphics, mapped) = print;
    let part_text = options.part_text;
    let mut selection = crate::made_silk::Selection::new(ids, mapped, out);
    let mut tally = Tally::default();
    let mut omitted = [
        crate::part_text::Omitted::default(),
        crate::part_text::Omitted::default(),
    ];
    let mut candidate_errors = Vec::new();
    let mut work = 0usize;
    let mut mask_work = 0usize;
    let mut mask_crossings = CrossingBudget::default();
    let mut twice = 0usize;
    let mut emit = |tag: &str,
                    a: &Attrs,
                    vertices: &[Attrs],
                    origin,
                    angle,
                    mirror,
                    owner: Option<usize>,
                    out: &mut ReadOutcome|
     -> Result<(), ReadError> {
        work = work.saturating_add(vertices.len().saturating_add(1));
        if work > 200_000 {
            return Err(invalid("expanded legend limit exceeded"));
        }
        let id = placed_on(a, mirror);
        let side = id.and_then(crate::made_silk::normal_side).unwrap_or(0);
        let skip = !selection.candidate(id)
            && omitted
                .get_mut(side)
                .is_some_and(|o| o.skip(part_text, tag, a));
        // What is drawn takes the part's name along, and a text its content.
        let part = owner
            .and_then(|i| out.board.components.get(i))
            .map_or(0, |p| p.designator.len());
        copied.add(
            a.values()
                .fold(part, |n, value| n.saturating_add(value.len())),
        )?;
        let before = out.board.mask_openings.len();
        let graphics_before = out.board.graphics.len();
        let texts_before = out.board.texts.len();
        let drawn = draw_one(
            tag, a, vertices, ids, drawings, origin, angle, mirror, owner, out,
        );
        if a.get("display").is_none_or(|v| v != "off")
            && (!matches!(tag, "text" | "attribute")
                || a.get("content").is_some_and(|v| !v.trim().is_empty()))
        {
            selection.observe(
                (id, tag),
                owner,
                mirror,
                (
                    graphics_before..out.board.graphics.len(),
                    texts_before..out.board.texts.len(),
                ),
                out,
            );
        }
        if skip {
            body_graphics.extend(out.board.graphics.drain(graphics_before..));
            out.board.texts.truncate(texts_before);
            out.board.mask_openings.truncate(before);
            return Ok(());
        }
        if drawn.is_ok() {
            copper::count_unkept(tag, a, unkept);
            // The copper polygons of parts are drawn, and counted, in `copper.rs`.
            hatches.add(
                tag,
                a,
                vertices,
                (origin, angle, mirror),
                "a drawing of the board",
                ids,
                &out.board,
            );
        }
        match (drawn, placed_on(a, mirror)) {
            (Err(Why::Empty), id) => tally.add(tag, id, Why::Empty),
            (Err(why), id) if selection.candidate(id) => {
                candidate_errors.push((tag.to_string(), id, why));
            }
            (Err(why), id) => tally.add(tag, id, why),
            (Ok(()), Some(id))
                if mirror
                    && !selection.candidate(Some(id))
                    && id > layers::LAST_STANDARD
                    && a.get("display").is_none_or(|v| v != "off")
                    && ids
                        .iter()
                        .position(|v| *v == id)
                        .and_then(|i| out.board.layers.get(i))
                        .is_some_and(|l| l.side.is_some()) =>
            {
                count(&mut tally.unpaired, id)
            }
            _ => {}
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
        let drawn: Vec<MaskOpening> = out.board.mask_openings.drain(before..).collect();
        for opening in drawn {
            let filled =
                crate::pour::twice_around(&opening.contour, &opening.holes, &mut mask_crossings);
            let Some(pieces) = filled else {
                out.board.mask_openings.push(opening);
                continue;
            };
            twice = twice.saturating_add(1);
            let side = opening.side;
            out.board
                .mask_openings
                .extend(pieces.into_iter().map(|(contour, holes)| MaskOpening {
                    side,
                    contour,
                    holes,
                }));
        }
        Ok(())
    };
    let mut looked_at = crate::PlacedItems::default();
    let mut cutouts = 0usize;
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
        let owner = owners.get(index).copied().flatten();
        let smashed = el.get("smashed").is_some_and(|v| v == "yes");
        let substitute = |a: &Attrs, field: &str| {
            let mut a = a.clone();
            a.insert("content".into(), el.get(field).cloned().unwrap_or_default());
            a
        };
        if let Some(shapes) = packages.get(&key) {
            looked_at.add(shapes.len())?;
            for (shape, (tag, a, v)) in shapes.iter().enumerate() {
                // A line that is part of the board edge is read with the outline.
                if outline.contains(&(index, shape)) {
                    continue;
                }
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
                    continue;
                }
                let content = a.get("content").map(String::as_str).unwrap_or("");
                // Eagle takes `>Name` for the name too: see "Silkscreen and text" in format-notes.md.
                let field = ["name", "value"].into_iter().find(|field| {
                    content
                        .strip_prefix('>')
                        .is_some_and(|word| word.eq_ignore_ascii_case(field))
                });
                if let Some(field) = field {
                    // A smashed part saves its own name/value text as attributes, drawn below. An
                    // unsmashed part uses the package text, unless its attribute is switched off.
                    let own = attributes.get(&index.saturating_add(1));
                    looked_at.add(own.map_or(0, Vec::len))?;
                    let hidden = own.is_some_and(|attrs| {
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
                    emit(tag, a, v, origin, angle, mirror, owner, out)?;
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
    if cutouts > 0 {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{cutouts} copper polygon(s) that cut out a pour omitted: they are no copper. They belong to no signal, and no test board shows what such a cutout removes, so a pour may cover their areas"),
        );
    }
    if twice > 0 {
        note(
            &mut out.notes,
            Severity::Warning,
            format!(
                "{twice} solder mask opening(s) whose outline goes around some area twice: we open \
                 that area too, with straight edges in place of arcs. No test board shows what \
                 Eagle does there: check the mask"
            ),
        );
    }
    let selected = selection.finish(options, body_graphics, out);
    for (tag, id, why) in candidate_errors {
        tally.add(
            &tag,
            id,
            if selection.selected(id) {
                why
            } else {
                Why::Layer
            },
        );
    }
    let mut omissions = crate::part_text::Omitted::default();
    for (side, omitted) in omitted.into_iter().enumerate() {
        if !selected.get(side).copied().unwrap_or(false) {
            omissions.merge(omitted);
        }
    }
    tally.notes(ids, out);
    if !out.board.texts.is_empty() {
        note(&mut out.notes,Severity::Info,"We substitute Roman Simplex stroke text; glyph widths and anchors are approximate; oblique automatic orientation is unverified; saved size includes the stroke; absent ratio uses an approximate 8 percent stroke. Spin keeps the saved rotation.");
    }
    if !omissions.note(out) && !selected.iter().any(|selected| *selected) {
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
