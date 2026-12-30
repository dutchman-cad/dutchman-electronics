//! Explicit file roles in a listing, without assembling a board. Copper numbers name Gerber
//! layers directly, including a new layer or one that several source files claim.

use board_model::{DrawnAs, LayerListing, LayerMap, ReadError, Side};

pub(crate) fn mapped(
    mut listed: Vec<LayerListing>,
    files: &[crate::SetFile],
    mapping: &LayerMap,
) -> Result<Vec<LayerListing>, ReadError> {
    let checked = mapping.checked(&listed)?;
    for row in &mut listed {
        let Some((_, role)) = checked.0.iter().rev().find(|(name, _)| name == &row.name) else {
            continue;
        };
        if row.kind.as_deref() == Some("drill") {
            row.drawn_as = match role.as_str() {
                "plated-holes" => DrawnAs::PlatedHoles,
                "unplated-holes" => DrawnAs::UnplatedHoles,
                "none" | "mechanical" | "left-out" => DrawnAs::LeftOut,
                _ => {
                    return Err(ReadError::Invalid(format!(
                        "{} is a drill file; use plated-holes or unplated-holes",
                        row.name
                    )))
                }
            };
            continue;
        }
        if matches!(role.as_str(), "plated-holes" | "unplated-holes") {
            return Err(ReadError::Invalid(format!(
                "{} is not a drill file; hole roles require a drill file",
                row.name
            )));
        }
        // A courtyard has no Gerber file function; `courtyard_mapping` names it afterwards.
        if LayerMap::courtyard_side(role).is_some() {
            continue;
        }
        let function: Vec<String> = crate::function_of(role)?
            .split(',')
            .map(str::to_string)
            .collect();
        row.drawn_as = match crate::assemble::role(&function) {
            Some(crate::assemble::Role::Copper { number, .. }) => {
                DrawnAs::Copper(usize::try_from(number).ok())
            }
            Some(crate::assemble::Role::Mask(side)) => DrawnAs::Mask(side),
            Some(crate::assemble::Role::Legend(side)) => DrawnAs::Silkscreen(Some(side)),
            Some(crate::assemble::Role::Profile) => DrawnAs::Outline,
            _ => match role.as_str() {
                "paste-top" => DrawnAs::Paste(Side::Top),
                "paste-bottom" => DrawnAs::Paste(Side::Bottom),
                _ => DrawnAs::LeftOut,
            },
        };
        row.side = match row.drawn_as {
            DrawnAs::Mask(side) | DrawnAs::Paste(side) => Some(side),
            DrawnAs::Silkscreen(side) => side,
            _ => None,
        };
    }
    // As in a read: a keep-out file (`.gko`) without a role is the outline when nothing else is.
    if !listed.iter().any(|row| row.drawn_as == DrawnAs::Outline) {
        let mut named_so = listed.iter_mut().filter(|row| {
            row.kind.is_none()
                && row.role_source.is_none()
                && crate::assemble::is_keep_out_name(&row.name)
                && !checked.names_by_name(&row.name)
        });
        let closes = |name: &str| {
            files
                .iter()
                .any(|f| f.name == name && crate::assemble::gives_outline(&f.bytes))
        };
        if let (Some(row), None) = (named_so.next(), named_so.next()) {
            if closes(&row.name) {
                row.drawn_as = DrawnAs::Outline;
                row.role_source = Some("file name".into());
            }
        }
    }
    let bottom = listed
        .iter()
        .filter_map(|row| match row.drawn_as {
            DrawnAs::Copper(Some(n)) => Some(n),
            _ => None,
        })
        .max();
    for row in &mut listed {
        if checked.names_by_name(&row.name) {
            if let DrawnAs::Copper(Some(n)) = row.drawn_as {
                row.side = if n == 1 {
                    Some(Side::Top)
                } else if Some(n) == bottom {
                    Some(Side::Bottom)
                } else {
                    None
                };
            }
        }
    }
    Ok(listed)
}
