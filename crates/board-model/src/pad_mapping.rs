//! Pad artwork follows layer roles; physical drills retain their original plating.
use crate::{
    Contour, CopperItem, Graphic, Layer, LayerKind, Note, PadShape, Point, ReadError, Segment,
    Severity, Side,
};

fn copper(layer: &Layer) -> bool {
    matches!(layer.kind, LayerKind::Copper | LayerKind::Plane)
}

/// The outline of a pad `x` wide and `y` high about `at`, turned `turn` degrees counter-clockwise.
/// The sides of a round or oval pad have a radius of half its shorter side.
pub fn outline(shape: PadShape, x: f64, y: f64, at: Point, turn: f64) -> Contour {
    let r = match shape {
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::Rectangle => 0.0,
        PadShape::RoundedRectangle { radius_ratio } => x.min(y) * radius_ratio,
    };
    let (sin, cos) = turn.to_radians().sin_cos();
    let place = |x: f64, y: f64| Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    };
    let (hx, hy) = (x / 2.0, y / 2.0);
    let mut segments = Vec::new();
    for (cx, cy, start) in [
        (hx - r, hy - r, 0.0),
        (-hx + r, hy - r, 90.0),
        (-hx + r, -hy + r, 180.0),
        (hx - r, -hy + r, 270.0),
    ] {
        let (s, c) = f64::to_radians(start).sin_cos();
        let from = place(cx + r * c, cy + r * s);
        let to = place(cx - r * s, cy + r * c);
        if r > 0.0 {
            segments.push(Segment::Arc {
                center: place(cx, cy),
                radius: r,
                start_deg: start + turn,
                end_deg: start + turn + 90.0,
                clockwise: false,
            });
        }
        // The next corner starts at the end of this straight side.
        let next = match start as u16 {
            0 => place(-hx + r, hy),
            90 => place(-hx, -hy + r),
            180 => place(hx - r, -hy),
            _ => place(hx, hy - r),
        };
        let end = if r > 0.0 { to } else { from };
        if (end.x - next.x).hypot(end.y - next.y) > 1e-12 {
            segments.push(Segment::Line {
                from: end,
                to: next,
            });
        }
    }
    Contour { segments }
}

/// Applies resolved roles to pads, including each face of a through pad. Empty polygon pads
/// carry drills independently so artwork never duplicates or removes a physical hole.
pub fn map_pad_roles(
    items: &mut Vec<CopperItem>,
    graphics: &mut Vec<Graphic>,
    original: &[Layer],
    layers: &[Layer],
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    map_pad_roles_with_unplaced(items, graphics, original, layers, &[], notes)
}

/// [`map_pad_roles`] for a board with [`crate::Board::unplaced_copper`] layers, given as `unplaced`:
/// a pad on one of them is on that layer only.
pub fn map_pad_roles_with_unplaced(
    items: &mut Vec<CopperItem>,
    graphics: &mut Vec<Graphic>,
    original: &[Layer],
    layers: &[Layer],
    unplaced: &[usize],
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    mapped(items, graphics, original, layers, unplaced, notes).map(|_| ())
}

/// Where the items are after a mapping, as pairs of the index each had and the index it has now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MappedItems {
    /// The items the mapping left as they were.
    pub kept: Vec<(usize, usize)>,
    /// The pads without a hole that the mapping changed and that are still one pad, on their own
    /// index in the layer table: that layer now says which face the pad is on, if any.
    pub moved: Vec<(usize, usize)>,
    /// The parts of the pads on all copper, or with a hole, that the mapping split: the index the
    /// pad had, the index the part has, and the layer the part was on, whose artwork it is. A hole
    /// that is left on its own is not among them.
    pub pieces: Vec<(usize, usize, usize)>,
}

/// [`map_pad_roles`] that also says which items it left as they were: the index each had, and the
/// index it has now, so that what a reader keeps by index can follow.
pub fn map_pad_roles_tracked(
    items: &mut Vec<CopperItem>,
    graphics: &mut Vec<Graphic>,
    original: &[Layer],
    layers: &[Layer],
    notes: &mut Vec<Note>,
) -> Result<Vec<(usize, usize)>, ReadError> {
    mapped(items, graphics, original, layers, &[], notes).map(|m| m.kept)
}

/// [`map_pad_roles_tracked`] for a board with [`crate::Board::unplaced_copper`] layers, which also
/// says where the pads went that changed and stayed one pad.
pub fn map_pad_roles_tracked_with_unplaced(
    items: &mut Vec<CopperItem>,
    graphics: &mut Vec<Graphic>,
    original: &[Layer],
    layers: &[Layer],
    unplaced: &[usize],
    notes: &mut Vec<Note>,
) -> Result<MappedItems, ReadError> {
    mapped(items, graphics, original, layers, unplaced, notes)
}

fn mapped(
    items: &mut Vec<CopperItem>,
    graphics: &mut Vec<Graphic>,
    original: &[Layer],
    layers: &[Layer],
    unplaced: &[usize],
    notes: &mut Vec<Note>,
) -> Result<MappedItems, ReadError> {
    if items
        .len()
        .checked_mul(original.len().max(1))
        .is_none_or(|n| n > 10_000_000)
    {
        return Err(ReadError::Invalid(
            "mapped pad geometry exceeds the item limit".into(),
        ));
    }
    let mut result = Vec::new();
    let mut kept = Vec::new();
    let mut moved = Vec::new();
    let mut pieces = Vec::new();
    let mut changed = 0usize;
    for (from, item) in std::mem::take(items).into_iter().enumerate() {
        let (layer, at, front, back, inner, hole, plated, owner, tented, expansion, net, number) =
            match &item {
                CopperItem::Pad {
                    number,
                    net,
                    layer,
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                    bottom,
                    inner,
                    hole,
                    plated,
                    owner,
                    tented,
                    mask_expansion,
                } => (
                    *layer,
                    *at,
                    vec![outline(*shape, *size_x, *size_y, *at, *rotation_deg)],
                    bottom.map(|(s, x, y)| vec![outline(s, x, y, *at, *rotation_deg)]),
                    inner,
                    hole.map(|h| h.turned(*rotation_deg)),
                    *plated,
                    owner,
                    *tented,
                    *mask_expansion,
                    net,
                    number,
                ),
                CopperItem::PolygonPad {
                    number,
                    net,
                    layer,
                    at,
                    shapes,
                    bottom,
                    inner,
                    hole,
                    plated,
                    owner,
                    tented,
                    mask_expansion,
                } => (
                    *layer,
                    *at,
                    shapes.clone(),
                    bottom.clone(),
                    inner,
                    *hole,
                    *plated,
                    owner,
                    *tented,
                    *mask_expansion,
                    net,
                    number,
                ),
                _ => {
                    kept.push((from, result.len()));
                    result.push(item);
                    continue;
                }
            };
        // A layer the mapping added has no original; `layers` holds every unchanged one.
        let all = original
            .get(layer)
            .is_none_or(|l| Some(l) == layers.get(layer))
            && layers.get(layer).is_some_and(copper)
            && crate::all_copper(layers, unplaced, layer);
        let targets: Vec<_> = if all {
            original
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    l.kind == LayerKind::Copper && (l.position.is_some() || l.side.is_some())
                })
                .map(|(i, _)| i)
                .collect()
        } else {
            vec![layer]
        };
        if !targets.iter().any(|i| original.get(*i) != layers.get(*i)) {
            kept.push((from, result.len()));
            result.push(item);
            continue;
        }
        changed = changed.saturating_add(1);
        // A pad on one face becomes at most one pad, so what is kept of it can follow.
        let follows = !all && hole.is_none();
        for index in targets {
            let Some(target) = layers.get(index) else {
                continue;
            };
            let source = original.get(index).unwrap_or(target);
            let shapes = if all && source.side == Some(Side::Bottom) {
                back.as_ref().unwrap_or(&front)
            } else if all {
                inner
                    .iter()
                    .find(|(i, _)| *i == index)
                    .map(|(_, s)| s)
                    .unwrap_or(&front)
            } else {
                &front
            };
            if copper(source) && copper(target) {
                if follows {
                    moved.push((from, result.len()));
                } else {
                    pieces.push((from, result.len(), index));
                }
                let source_side = if source.side == Some(Side::Bottom) {
                    1
                } else {
                    0
                };
                if let CopperItem::Pad {
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                    bottom,
                    ..
                } = &item
                {
                    if !all || !inner.iter().any(|(i, _)| *i == index) {
                        let (shape, size_x, size_y) = if all && source.side == Some(Side::Bottom) {
                            bottom.unwrap_or((*shape, *size_x, *size_y))
                        } else {
                            (*shape, *size_x, *size_y)
                        };
                        result.push(CopperItem::Pad {
                            number: number.clone(),
                            net: net.clone(),
                            layer: index,
                            at,
                            shape,
                            size_x,
                            size_y,
                            rotation_deg: *rotation_deg,
                            bottom: None,
                            inner: vec![],
                            hole: None,
                            plated: false,
                            owner: owner.clone(),
                            tented: [tented.get(source_side).copied().flatten(); 2],
                            mask_expansion: [expansion.get(source_side).copied().flatten(); 2],
                        });
                        continue;
                    }
                }
                result.push(CopperItem::PolygonPad {
                    number: number.clone(),
                    net: net.clone(),
                    layer: index,
                    at,
                    shapes: shapes.clone(),
                    bottom: None,
                    inner: vec![],
                    hole: None,
                    plated: false,
                    owner: owner.clone(),
                    tented: [tented.get(source_side).copied().flatten(); 2],
                    mask_expansion: [expansion.get(source_side).copied().flatten(); 2],
                });
            } else {
                for contour in shapes {
                    graphics.push(Graphic::Area {
                        layer: index,
                        contour: contour.clone(),
                        holes: vec![],
                        owner: owner.clone(),
                    });
                }
                if target.kind == LayerKind::Other {
                    notes.push(Note {
                        severity: Severity::Dropped,
                        message: format!("pad artwork on {} left out (mapping)", target.name),
                    });
                }
            }
        }
        if let Some(hole) = hole {
            result.push(CopperItem::PolygonPad {
                number: number.clone(),
                net: net.clone(),
                layer,
                at,
                shapes: vec![],
                bottom: None,
                inner: vec![],
                hole: Some(hole),
                plated,
                owner: owner.clone(),
                tented: [Some(true); 2],
                mask_expansion: [None; 2],
            });
        }
    }
    if changed > 0 {
        notes.push(Note { severity: Severity::Info, message: format!("{changed} pad(s) follow layer roles; physical drills and their plating retained independently (mapping)") });
    }
    *items = result;
    Ok(MappedItems {
        kept,
        moved,
        pieces,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn through_pads_follow_face_roles_without_stack_depths() {
        let layer = |name: &str, side| Layer {
            name: name.into(),
            kind: LayerKind::Copper,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        };
        let original = vec![layer("top", Some(Side::Top)), layer("all", None)];
        let mut layers = original.clone();
        layers[0].kind = LayerKind::Other;
        layers[0].side = None;
        let mut items = vec![CopperItem::Pad {
            number: Some("7".into()),
            net: Some("GND".into()),
            layer: 1,
            at: Point::default(),
            shape: PadShape::Rectangle,
            size_x: 2.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            bottom: None,
            inner: vec![],
            hole: Some(crate::Hole::Round { diameter: 0.8 }),
            plated: true,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        }];
        let mut graphics = vec![];
        let mut notes = vec![];
        map_pad_roles(&mut items, &mut graphics, &original, &layers, &mut notes).unwrap();
        assert_eq!(items.first().and_then(CopperItem::net), Some("GND"));
        assert_eq!(items.first().and_then(CopperItem::pad_number), Some("7"));
        assert!(
            matches!(items.as_slice(),[CopperItem::PolygonPad { hole: Some(_), plated: true, shapes, .. }] if shapes.is_empty())
        );
        assert!(
            matches!(graphics.as_slice(),[Graphic::Area { layer: 0, contour, .. }] if contour.segments.len() == 4)
        );
    }

    #[test]
    fn a_pad_on_a_layer_with_no_known_place_stays_on_it() {
        let layer = |name: &str, side| Layer {
            name: name.into(),
            kind: LayerKind::Copper,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        };
        let original = vec![layer("top", Some(Side::Top)), layer("signal", None)];
        let mut layers = original.clone();
        layers[0].kind = LayerKind::Other;
        layers[0].side = None;
        let pad = CopperItem::Pad {
            number: None,
            net: None,
            layer: 1,
            at: Point::default(),
            shape: PadShape::Rectangle,
            size_x: 2.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            bottom: None,
            inner: vec![],
            hole: Some(crate::Hole::Round { diameter: 0.8 }),
            plated: true,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        };
        let mut items = vec![pad.clone()];
        let mut graphics = vec![];
        let mut notes = vec![];
        map_pad_roles_with_unplaced(
            &mut items,
            &mut graphics,
            &original,
            &layers,
            &[1],
            &mut notes,
        )
        .unwrap();
        // Not spread over the stack, so the mapping of the top layer does not touch it.
        assert_eq!(items, [pad]);
        assert!(graphics.is_empty() && notes.is_empty());
    }
}
