//! A courtyard is an explicit drawing destination, never a guessed Gerber file function.
use crate::{assemble, design_mapping::Plan, SetFile};
use board_model::{DrawnAs, LayerMap, LayerPurpose, ReadError};

/// Read courtyard artwork before applying its destination to the finished board. We keep the
/// file's own attributes so this cannot create a second legend file or change net inference.
pub(super) fn plan(
    files: &[SetFile],
    entries: &[(&String, &String)],
    plan: &mut Plan,
) -> Result<(), ReadError> {
    for (name, role) in entries {
        if LayerMap::courtyard_side(role).is_none() {
            continue;
        }
        let file = files
            .iter()
            .find(|file| file.name == **name)
            .ok_or_else(|| ReadError::Invalid(format!("unknown layer {name}")))?;
        if assemble::looks(&file.bytes) != assemble::Looks::Layer {
            return Err(ReadError::Invalid(format!(
                "{name} is not an artwork layer"
            )));
        }
        plan.later.insert(name.to_string());
        plan.drawn.insert(name.to_string(), false);
    }
    Ok(())
}

/// The listing keeps its source counts but reports the explicitly assigned purpose and side.
pub(super) fn listing(rows: &mut [board_model::LayerListing], map: &LayerMap) {
    for row in rows {
        let role = map.0.iter().rev().find(|(name, _)| *name == row.name);
        let side = role.and_then(|(_, role)| LayerMap::courtyard_side(role));
        if let Some(side) = side {
            row.drawn_as = DrawnAs::LeftOut;
            row.purpose = Some(LayerPurpose::Courtyard);
            row.side = side;
            row.role_source = Some("mapping".into());
            row.pair = None;
        }
    }
}
