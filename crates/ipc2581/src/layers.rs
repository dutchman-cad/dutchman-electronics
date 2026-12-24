//! Inventory measured from our eleven CC0 exports, after the reader validates the XML.
use super::*;

/// The most bytes of layer names copied onto the layers that pair with them.
const MAX_COPIED_PAIR_BYTES: usize = 64 * 1024 * 1024;

pub(super) fn inventory(
    bytes: &[u8],
    out: &mut ReadOutcome,
) -> Result<Vec<LayerListing>, ReadError> {
    let mut r = Reader::from_reader(bytes);
    let mut declarations = Vec::new();
    let mut functions = BTreeMap::new();
    let mut stack = BTreeMap::new();
    // The counts of each layer, and where a layer's counts are: `feature` is that place, so an
    // element of the layer neither copies nor looks up its name.
    let mut counts = Vec::<LayerCounts>::new();
    let mut places = BTreeMap::<String, usize>::new();
    let mut feature = None::<usize>;
    let mut via = false;
    let mut user = None;
    let mut shapes = BTreeMap::new();
    let mut path = Vec::<String>::new();
    loop {
        match r.read_event().map_err(bad)? {
            ev @ (Event::Start(_) | Event::Empty(_)) => {
                // Only a start tag has an end tag to pop it from the path.
                let (e, empty) = match ev {
                    Event::Start(e) => (e, false),
                    Event::Empty(e) => (e, true),
                    _ => continue,
                };
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let a = attrs(&e, r.decoder())?;
                if tag == "EntryUser" {
                    user = Some(get(&a, "id")?.to_string());
                }
                if let Some(id) = &user {
                    match tag.as_str() {
                        "RectRound" => {
                            shapes.insert(id.clone(), (4usize, 0usize, 0usize));
                        }
                        "Circle" => {
                            shapes.insert(id.clone(), (0, 1, 0));
                        }
                        "Polygon" => {
                            shapes.insert(id.clone(), (0, 0, 1));
                        }
                        _ => (),
                    }
                }
                if tag == "Layer" {
                    let name = get(&a, "name")?.to_string();
                    declarations.push(name.clone());
                    functions.insert(name, get(&a, "layerFunction")?.to_string());
                }
                if tag == "StackupLayer" {
                    stack.insert(
                        get(&a, "layerOrGroupRef")?.to_string(),
                        get(&a, "sequence")?.parse::<usize>().map_err(bad)?,
                    );
                }
                if tag == "LayerFeature" {
                    let next = counts.len();
                    let place = *places
                        .entry(get(&a, "layerRef")?.to_string())
                        .or_insert(next);
                    if place == next {
                        counts.push(LayerCounts::default());
                    }
                    feature = Some(place);
                }
                if tag == "Set" {
                    via = a.get("padUsage").is_some_and(|v| v == "VIA");
                }
                if let Some(c) = feature.and_then(|place| counts.get_mut(place)) {
                    // Contour/Polygon and Pad/reference children describe a single object.
                    let nested = path
                        .iter()
                        .any(|p| matches!(p.as_str(), "Pad" | "Contour" | "Polygon" | "Polyline"));
                    if !nested && tag == "UserPrimitiveRef" {
                        let (lines, arcs, areas) =
                            shapes.get(get(&a, "id")?).copied().unwrap_or((0, 0, 1));
                        c.lines = c
                            .lines
                            .checked_add(lines)
                            .ok_or_else(|| bad("layer count overflow"))?;
                        c.arcs = c
                            .arcs
                            .checked_add(arcs)
                            .ok_or_else(|| bad("layer count overflow"))?;
                        c.areas = c
                            .areas
                            .checked_add(areas)
                            .ok_or_else(|| bad("layer count overflow"))?;
                    }
                    if !nested {
                        let count = match tag.as_str() {
                            "Line" => Some(&mut c.lines),
                            "Arc" => Some(&mut c.arcs),
                            "Contour" | "Polygon" | "Polyline" => Some(&mut c.areas),
                            "Pad" if via => Some(&mut c.vias),
                            "Pad" | "Hole" => Some(&mut c.pads),
                            "Text" => Some(&mut c.texts),
                            _ => None,
                        };
                        if let Some(n) = count {
                            *n = n
                                .checked_add(1)
                                .ok_or_else(|| bad("layer count overflow"))?;
                        }
                    }
                }
                if !empty {
                    path.push(tag);
                } else if tag == "LayerFeature" {
                    feature = None;
                }
            }
            Event::End(_) => {
                let ended = path.pop();
                if ended.as_deref() == Some("EntryUser") {
                    user = None;
                }
                if ended.as_deref() == Some("LayerFeature") {
                    feature = None;
                }
            }
            Event::Eof => break,
            _ => (),
        }
    }
    declarations.sort_by_key(|n| stack.get(n).copied().unwrap_or(usize::MAX));
    let model: BTreeMap<_, _> = out
        .board
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| (l.name.clone(), i))
        .collect();
    let mut pairs = BTreeMap::new();
    for l in &out.board.layers {
        if let Some(side) = l.side {
            let key = (
                functions.get(&l.name).cloned().unwrap_or_default(),
                side == Side::Top,
            );
            pairs.entry(key).or_insert_with(|| l.name.clone());
        }
    }
    let copper: BTreeMap<_, _> = copper_stack(&out.board.layers)
        .into_iter()
        .enumerate()
        .map(|(i, l)| (l.name.clone(), i.saturating_add(1)))
        .collect();
    let mut listed = Vec::new();
    // Many layers of one side can all pair with one layer of the other side.
    let mut names = Budget::new(MAX_COPIED_PAIR_BYTES, "copied layer name limit");
    for name in declarations {
        let function = functions.get(&name).cloned().unwrap_or_default();
        let layer = model.get(&name).and_then(|i| out.board.layers.get(*i));
        let side = layer.and_then(|l| l.side);
        let drawn_as = match layer.map(|l| l.kind) {
            Some(LayerKind::Copper) => DrawnAs::Copper(copper.get(&name).copied()),
            Some(LayerKind::Silkscreen) => DrawnAs::Silkscreen(side),
            Some(LayerKind::SolderMask) if side.is_some() => {
                side.map(DrawnAs::Mask).unwrap_or(DrawnAs::LeftOut)
            }
            Some(LayerKind::Outline) => DrawnAs::Outline,
            _ if function == "DRILL" => DrawnAs::PlatedHoles,
            _ => DrawnAs::LeftOut,
        };
        let pair =
            names.copy_some(side.and_then(|s| pairs.get(&(function.clone(), s != Side::Top))))?;
        let purpose = layer.and_then(|l| l.purpose.clone());
        let count = places
            .get(&name)
            .and_then(|place| counts.get(*place))
            .copied()
            .unwrap_or_default();
        if let Some(l) = model.get(&name).and_then(|i| out.board.layers.get_mut(*i)) {
            l.counts = Some(count);
            l.pair = pair.as_ref().and_then(|n| model.get(n)).copied();
        }
        listed.push(LayerListing {
            name, drawn_as, side, kind: Some(function.clone()), pair, user_name: None, purpose,
            role_source: Some(if drawn_as == DrawnAs::LeftOut {
                format!("layerFunction={function}; not drawn: this function has no supported drawing representation")
            } else if function == "DRILL" {
                "layerFunction=DRILL; round holes drawn with individual plating; pads counts hole records".into()
            } else { format!("layerFunction={function}") }),
            counts: count,
        });
    }
    Ok(listed)
}
