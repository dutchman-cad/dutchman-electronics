//! Geometry observed in the original F3–F8 and F11 exports.
use super::*;

fn size(a: &Attrs, key: &str) -> Result<f64, ReadError> {
    let v = num(get(a, key)?)?;
    if v <= 0.0 || v > 10_000.0 {
        return Err(bad("size outside limits"));
    }
    Ok(v)
}
#[derive(Default)]
struct Pad {
    stack: String,
    shape: String,
    at: Point,
    rotation: f64,
}
/// The first pass has already bounded bytes, tokens, depth and events.
pub(super) fn read(bytes: &[u8], out: &mut ReadOutcome) -> Result<(), ReadError> {
    let mut r = Reader::from_reader(bytes);
    let mut path = Vec::<String>::new();
    let mut shapes = BTreeMap::<String, (PadShape, f64, f64)>::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut entry = String::new();
    let mut stacks = BTreeMap::<String, Option<(f64, String)>>::new();
    let mut stack = String::new();
    let mut layer = None;
    let mut layer_name = String::new();
    let mut declared_layer = String::new();
    let mut spans = BTreeMap::<String, (String, String)>::new();
    let mut net = None;
    let mut geometry = String::new();
    let mut pad: Option<Pad> = None;
    let mut pads = Vec::new();
    let mut holes = BTreeMap::new();
    let mut line: Option<(String, Attrs)> = None;
    let mut contours: Vec<Vec<Point>> = Vec::new();
    let mut contour_points = 0usize;
    let mut vias = 0usize;
    loop {
        let ev = r.read_event().map_err(bad)?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(ev, Event::Empty(_));
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(bad)?
                    .to_string();
                let a = attrs(e, r.decoder())?;
                match name.as_str() {
                    "EntryStandard" | "EntryUser" => {
                        entry = get(&a, "id")?.into();
                        if ids.len() >= 100_000 || !ids.insert(entry.clone()) {
                            return Err(bad("duplicate or excessive dictionary ids"));
                        }
                    }
                    "Circle" | "Oval" | "RectCenter" | "RectRound"
                        if path
                            .iter()
                            .any(|p| p == "EntryStandard" || p == "EntryUser") =>
                    {
                        let (shape, x, y) = if name == "Circle" {
                            let d = size(&a, "diameter")?;
                            (PadShape::Round, d, d)
                        } else {
                            let x = size(&a, "width")?;
                            let y = size(&a, "height")?;
                            let shape = if name == "Oval" {
                                PadShape::Oval
                            } else if name == "RectRound" {
                                let radius = num(get(&a, "radius")?)?;
                                if radius < 0.0 || radius > x.min(y) / 2.0 {
                                    return Err(bad("invalid corner radius"));
                                }
                                PadShape::RoundedRectangle {
                                    radius_ratio: radius / x.min(y),
                                }
                            } else {
                                PadShape::Rectangle
                            };
                            (shape, x, y)
                        };
                        shapes.insert(entry.clone(), (shape, x, y));
                    }
                    "PadStackDef" => {
                        stack = get(&a, "name")?.into();
                        if stacks.len() >= 100_000 || stacks.insert(stack.clone(), None).is_some() {
                            return Err(bad("duplicate or excessive padstacks"));
                        }
                    }
                    "PadstackHoleDef" => {
                        let hole = (size(&a, "diameter")?, get(&a, "platingStatus")?.to_string());
                        *stacks
                            .get_mut(&stack)
                            .ok_or_else(|| bad("hole outside padstack"))? = Some(hole);
                    }
                    "Layer" => {
                        declared_layer = get(&a, "name")?.into();
                        if a.get("polarity").is_some_and(|p| p != "POSITIVE") {
                            return Err(ReadError::NotYet("negative layer polarity".into()));
                        }
                    }
                    "Span" => {
                        spans.insert(
                            declared_layer.clone(),
                            (get(&a, "fromLayer")?.into(), get(&a, "toLayer")?.into()),
                        );
                    }
                    "LayerFeature" => {
                        layer_name = get(&a, "layerRef")?.into();
                        layer = out
                            .board
                            .layers
                            .iter()
                            .position(|l| l.name == layer_name && l.kind == LayerKind::Copper);
                    }
                    "Set" => {
                        net = a.get("net").cloned();
                        geometry = a.get("geometry").cloned().unwrap_or_default();
                        if a.get("polarity").is_some_and(|p| p != "POSITIVE") {
                            return Err(ReadError::NotYet("negative feature polarity".into()));
                        }
                    }
                    "Pad" if layer.is_some() => {
                        pad = Some(Pad {
                            stack: get(&a, "padstackDefRef")?.into(),
                            ..Pad::default()
                        });
                    }
                    "Location" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            p.at = point(&a, "x", "y")?;
                        }
                    }
                    "Xform" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            p.rotation = num(get(&a, "rotation")?)?;
                        }
                    }
                    "StandardPrimitiveRef" | "UserPrimitiveRef" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            p.shape = get(&a, "id")?.into();
                        }
                    }
                    "Line" | "Arc" if layer.is_some() => {
                        line = Some((name.clone(), a.clone()));
                    }
                    "LineDesc" if line.is_some() => {
                        let (kind, b) = line.take().ok_or_else(|| bad("missing line"))?;
                        let width = size(&a, "lineWidth")?;
                        if a.get("lineEnd").is_some_and(|s| s != "ROUND") {
                            return Err(ReadError::NotYet("non-round copper line ends".into()));
                        }
                        let from = point(&b, "startX", "startY")?;
                        let to = point(&b, "endX", "endY")?;
                        let layer = layer.ok_or_else(|| bad("missing copper layer"))?;
                        if kind == "Line" {
                            out.board.copper.push(CopperItem::Track {
                                layer,
                                from,
                                to,
                                width,
                                net: net.clone(),
                            });
                        } else {
                            let center = point(&b, "centerX", "centerY")?;
                            let mut start_deg =
                                (from.y - center.y).atan2(from.x - center.x).to_degrees();
                            let mut end_deg = (to.y - center.y).atan2(to.x - center.x).to_degrees();
                            if get(&b, "clockwise")? == "true" {
                                std::mem::swap(&mut start_deg, &mut end_deg);
                            }
                            out.board.copper.push(CopperItem::TrackArc {
                                layer,
                                center,
                                radius: (from.x - center.x).hypot(from.y - center.y),
                                start_deg,
                                end_deg,
                                width,
                                net: net.clone(),
                            });
                        }
                    }
                    "Polygon" | "Cutout" if layer.is_some() => {
                        if contours.len() >= 4096 {
                            return Err(bad("copper contour limit"));
                        }
                        contours.push(Vec::new());
                    }
                    "PolyBegin" | "PolyStepSegment" if layer.is_some() => {
                        if let Some(c) = contours.last_mut() {
                            contour_points += 1;
                            if contour_points > 400_000 {
                                return Err(bad("copper point limit"));
                            }
                            c.push(point(&a, "x", "y")?);
                        }
                    }
                    "Hole" => {
                        if holes.len() >= 20_000 {
                            return Err(bad("drill matching limit"));
                        }
                        let at = point(&a, "x", "y")?;
                        let key = (geometry.clone(), at.x.to_bits(), at.y.to_bits());
                        if holes
                            .insert(
                                key,
                                (
                                    size(&a, "diameter")?,
                                    get(&a, "platingStatus")?.to_string(),
                                    layer_name.clone(),
                                ),
                            )
                            .is_some()
                        {
                            return Err(bad("duplicate drill"));
                        }
                    }
                    _ => (),
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::End(e) => {
                match e.name().as_ref() {
                    b"Pad" => {
                        if let Some(p) = pad.take() {
                            if pads.len() >= 20_000 {
                                return Err(bad("pad matching limit"));
                            }
                            pads.push((layer.ok_or_else(|| bad("pad layer"))?, p));
                        }
                    }
                    b"Contour" if layer.is_some() => {
                        let mut cs = contours
                            .iter()
                            .map(|p| polygon(p))
                            .collect::<Result<Vec<_>, _>>()?;
                        if !cs.is_empty() {
                            let contour = cs.remove(0);
                            out.board.copper.push(CopperItem::Region {
                                layer: layer.ok_or_else(|| bad("region layer"))?,
                                contour,
                                holes: cs,
                            });
                        }
                        contours.clear();
                    }
                    b"LayerFeature" => {
                        layer = None;
                    }
                    _ => (),
                }
                path.pop();
            }
            Event::Eof => break,
            _ => (),
        }
        if out.board.copper.len() > 1_000_000 {
            return Err(bad("copper object limit"));
        }
    }
    let mut emitted = std::collections::BTreeSet::new();
    for (layer, p) in pads {
        let stack = stacks
            .get(&p.stack)
            .ok_or_else(|| bad("unresolved padstack"))?;
        let (shape, x, y) = shapes
            .get(&p.shape)
            .cloned()
            .ok_or_else(|| bad("unresolved pad shape"))?;
        let key = (p.stack.clone(), p.at.x.to_bits(), p.at.y.to_bits());
        let hole = holes.get(&key);
        if stack.as_ref().is_some_and(|(_, s)| s == "VIA") {
            if !emitted.insert(key.clone()) {
                continue;
            }
            let (drill, _, span) = hole.ok_or_else(|| bad("via without drill"))?;
            let (a, b) = spans
                .get(span)
                .ok_or_else(|| bad("unresolved drill span"))?;
            let index = |n: &String| {
                out.board
                    .layers
                    .iter()
                    .position(|l| &l.name == n && l.kind == LayerKind::Copper)
                    .ok_or_else(|| bad("unresolved span endpoint"))
            };
            out.board.copper.push(CopperItem::Via {
                at: p.at,
                diameter: x,
                drill: *drill,
                tented: [None; 2],
                mask_expansion: [None; 2],
                layers: Some((index(a)?, index(b)?)),
            });
            vias += 1;
        } else {
            out.board.copper.push(CopperItem::Pad {
                inner: Vec::new(),
                layer,
                at: p.at,
                shape,
                size_x: x,
                size_y: y,
                bottom: None,
                rotation_deg: p.rotation,
                hole: hole.map(|(d, _, _)| Hole::Round { diameter: *d }),
                plated: hole.is_some_and(|(_, s, _)| s == "PLATED"),
                owner: None,
                tented: [None; 2],
                mask_expansion: [None; 2],
            });
        }
    }
    for ((_, x, y), (d, status, _)) in holes {
        if status == "NONPLATED" {
            let layer = out
                .board
                .layers
                .iter()
                .position(|l| l.kind == LayerKind::Copper)
                .ok_or_else(|| bad("hole without copper layer"))?;
            out.board.copper.push(CopperItem::Pad {
                inner: Vec::new(),
                layer,
                at: Point {
                    x: f64::from_bits(x),
                    y: f64::from_bits(y),
                },
                shape: PadShape::Round,
                size_x: d,
                size_y: d,
                bottom: None,
                rotation_deg: 0.0,
                hole: Some(Hole::Round { diameter: d }),
                plated: false,
                owner: None,
                tented: [None; 2],
                mask_expansion: [None; 2],
            });
        }
    }
    if vias > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{vias} via tenting states unavailable; mask interpretation deferred"),
        });
    }
    Ok(())
}
