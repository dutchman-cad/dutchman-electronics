//! Roles apply after board selection, by the rules that every reader shares ([`apply_roles`]).
use super::*;
use board_model::{apply_roles, DrawnAs, LayerListing, LayerMap, RoleRules};

/// The silkscreen layers: their names in the read board, and in the listing.
pub(super) const SILKSCREEN: [(&str, &str); 2] = [
    ("top silkscreen", "silkscreen-top"),
    ("bottom silkscreen", "silkscreen-bottom"),
];

pub(super) fn apply(
    out: &mut ReadOutcome,
    listed: &[LayerListing],
    map: &LayerMap,
) -> Result<(), ReadError> {
    let board = &mut out.board;
    let mut sources = board.layers.clone();
    for layer in &mut sources {
        if let Some((_, listed)) = SILKSCREEN.iter().find(|(read, _)| *read == layer.name) {
            layer.name = (*listed).into();
        }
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
    if map.names_by_name("outline") {
        return Err(outline_keeps_its_role());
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
    let mapped = resolved.iter().map(|(index, _)| *index).collect();
    for (index, target) in resolved {
        if let Some(layer) = board.layers.get_mut(index) {
            *layer = target;
        }
    }
    let rules = RoleRules {
        mapped,
        openings: board
            .mask_openings
            .iter()
            .map(|opening| {
                let name = DrawnAs::Mask(opening.side).name();
                sources.iter().position(|l| l.name == name)
            })
            .collect(),
        // The courtyards; `courtyard::recount` says which are drawn.
        keeps_drawings: (0..sources.len()).collect(),
        ..RoleRules::default()
    };
    apply_roles(board, &sources, &rules, &mut out.notes)?;
    let layers = &board.layers;
    board.graphics.retain(|g| {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = g;
        layers
            .get(*layer)
            .is_some_and(|l| l.kind != LayerKind::Other)
    });
    Ok(())
}

/// The refusal of an entry for the outline, the same for a package and a design.
pub(crate) fn outline_keeps_its_role() -> ReadError {
    ReadError::Invalid("layer mapping: outline is the board edge and keeps its role".into())
}
