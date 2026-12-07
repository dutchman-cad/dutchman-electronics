//! Roles apply after board selection, using the same resolver and pad policy as our KiCad reader.
use super::*;
use board_model::{DrawnAs, LayerListing, LayerMap};

pub(super) fn apply(
    out: &mut ReadOutcome,
    listed: &[LayerListing],
    map: &LayerMap,
) -> Result<(), ReadError> {
    let board = &mut out.board;
    let original = board.layers.clone();
    let mut sources = original.clone();
    for layer in &mut sources {
        layer.name = match layer.name.as_str() {
            "top silkscreen" => "silkscreen-top".into(),
            "bottom silkscreen" => "silkscreen-bottom".into(),
            _ => layer.name.clone(),
        };
    }
    for row in listed {
        if !sources.iter().any(|l| l.name == row.name) {
            sources.push(Layer {
                name: row.name.clone(),
                kind: match row.drawn_as {
                    DrawnAs::Mask(_) => LayerKind::SolderMask,
                    _ => LayerKind::Outline,
                },
                side: row.side,
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            });
        }
    }
    let mut canonical = map.clone();
    for (name, role) in &mut canonical.0 {
        if !name.starts_with("purpose:") && !listed.iter().any(|r| r.name == *name) {
            return Err(ReadError::Invalid(format!(
                "layer mapping: no layer named {name}; available layers: {}",
                listed
                    .iter()
                    .map(|r| r.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        // The public listing calls an omitted layer left-out; the shared resolver calls it none.
        if role == "left-out" {
            *role = "none".into();
        }
    }
    let resolved = canonical.resolve(&sources, &mut out.notes)?;
    board.layers = sources.clone();
    for (index, target) in resolved {
        if let Some(layer) = board.layers.get_mut(index) {
            *layer = target;
        }
    }
    if map.names_by_name("outline") {
        if let Some(layer) = sources.iter().position(|l| l.name == "outline") {
            if board
                .layers
                .get(layer)
                .is_some_and(|l| l.kind != LayerKind::Outline)
            {
                board.graphics.push(Graphic::Path {
                    layer,
                    contour: std::mem::take(&mut board.outline.outer),
                    width: 0.1,
                    owner: None,
                });
            }
        }
    }
    // Mask openings become ordinary filled artwork so that they can move to any role.
    for opening in std::mem::take(&mut board.mask_openings) {
        let name = DrawnAs::Mask(opening.side).name();
        if let Some(layer) = sources
            .iter()
            .position(|l| l.name == name)
            .filter(|_| map.names_by_name(&name))
        {
            board.graphics.push(Graphic::Area {
                layer,
                contour: opening.contour,
                holes: opening.holes,
                owner: None,
            });
        } else {
            board.mask_openings.push(opening);
        }
    }
    board_model::map_pad_roles(
        &mut board.copper,
        &mut board.graphics,
        &original,
        &board.layers,
        &mut out.notes,
    )?;
    let mut retained = Vec::new();
    for item in std::mem::take(&mut board.copper) {
        let layer = match &item {
            CopperItem::Track { layer, .. }
            | CopperItem::TrackArc { layer, .. }
            | CopperItem::Region { layer, .. } => Some(*layer),
            _ => None,
        };
        if !layer.is_some_and(|i| {
            board
                .layers
                .get(i)
                .is_some_and(|l| !matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
        }) {
            retained.push(item);
            continue;
        }
        let graphic = match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => Graphic::Line {
                layer,
                from,
                to,
                width,
                owner: None,
            },
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner: None,
            },
            CopperItem::Region {
                layer,
                contour,
                holes,
            } => Graphic::Area {
                layer,
                contour,
                holes,
                owner: None,
            },
            _ => continue,
        };
        board.graphics.push(graphic);
    }
    board.copper = retained;
    board.graphics.retain(|g| {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = g;
        board
            .layers
            .get(*layer)
            .is_some_and(|l| l.kind != LayerKind::Other)
    });
    Ok(())
}
