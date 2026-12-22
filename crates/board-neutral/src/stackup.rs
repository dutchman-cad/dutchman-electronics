//! The stack of the board: its thickness and its sheets from the top face down.
//!
//! A reader that knows every sheet lists them in `Board::strata`. The others know only where the
//! copper lies, so what fills the room between the copper stays unresolved.
use crate::{dropped, invalid, mask, READER_JOIN_TOLERANCE};
use board_model as b;
use dutchman_board_core::Refusal;
use dutchman_board_model as n;
use serde_json::json;

/// Rounding of the summed thicknesses, millimeters: it must not fail a sum at the tolerance.
const ROUNDING: f64 = 1e-9;

/// Writes the stackup of the board, with a layer for each solder mask sheet.
pub(crate) fn write(
    board: &b::Board,
    out: &mut n::Board,
    doc: &mut n::Document,
) -> Result<(), Refusal> {
    let strata = if whole(board, doc) {
        sheets(board, out, doc)?
    } else {
        copper_only(board)?
    };
    out.stackup = Some(n::Stackup {
        nominal_thickness: board.thickness,
        strata,
    });
    Ok(())
}

/// Whether the board lists its sheets and they fill its thickness. A document whose sheets and
/// thickness disagree is not valid, and nothing says which of the two is right.
fn whole(board: &b::Board, doc: &mut n::Document) -> bool {
    if board.strata.is_empty() {
        return false;
    }
    let total: f64 = board.strata.iter().map(|s| s.thickness).sum();
    match board.thickness {
        Some(t) if (total - t).abs() > READER_JOIN_TOLERANCE + ROUNDING => {
            dropped(
                doc,
                "/strata",
                format!(
                    "The sheets of the stack add up to {total:.3} mm and the board is {t:.3} mm \
                     thick; only its copper is kept in the stack."
                ),
            );
            false
        }
        _ => true,
    }
}

/// Every sheet, each touching the next.
fn sheets(
    board: &b::Board,
    out: &mut n::Board,
    doc: &mut n::Document,
) -> Result<Vec<n::Stratum>, Refusal> {
    let is_copper = |s: &b::Stratum| s.kind == b::StratumKind::Copper;
    let first = board.strata.iter().position(is_copper);
    let last = board.strata.iter().rposition(is_copper);
    // The copper positions give the height that depths count from.
    let mut above = 0.0;
    let mut depth = 0.0;
    for sheet in &board.strata {
        let layer = sheet.layer.and_then(|j| board.layers.get(j));
        if let Some(position) = layer.and_then(|l| l.position) {
            depth = position.depth - above;
            break;
        }
        above += sheet.thickness;
    }
    let mut masked = Vec::new();
    let mut strata = Vec::with_capacity(board.strata.len());
    for (i, sheet) in board.strata.iter().enumerate() {
        let layer = match sheet.kind {
            b::StratumKind::Copper => sheet.layer.map(|j| format!("layer-{j}")),
            b::StratumKind::Dielectric => None,
            b::StratumKind::SolderMask => {
                let side = if first.is_some_and(|f| i < f) {
                    Some(b::Side::Top)
                } else if last.is_some_and(|l| i > l) {
                    Some(b::Side::Bottom)
                } else {
                    None
                };
                match side.filter(|side| !masked.contains(side)) {
                    Some(side) => {
                        masked.push(side);
                        Some(mask::layer(board, side, out)?)
                    }
                    None => {
                        dropped(
                            doc,
                            &format!("/strata/{i}/kind"),
                            "A solder mask that is not the one mask of a face is kept as a sheet \
                             without a layer.",
                        );
                        None
                    }
                }
            }
        };
        let bottom = depth + sheet.thickness;
        strata.push(n::Stratum {
            name: Some(sheet.name.clone()),
            attributes: Default::default(),
            source_ref: None,
            locked: None,
            id: format!("stratum-{i}"),
            layer,
            z_top: Some(0.0 - depth),
            z_bottom: Some(0.0 - bottom),
            thickness: Some(sheet.thickness),
            material: sheet.material.clone(),
            dielectric_constant: sheet.dielectric_constant,
            loss_tangent: sheet.loss_tangent,
            copper_weight_oz: None,
            finish: sheet.finish.clone(),
        });
        depth = bottom;
    }
    Ok(strata)
}

/// The copper with a known place, and one sheet of unknown thickness for all the rest.
fn copper_only(board: &b::Board) -> Result<Vec<n::Stratum>, Refusal> {
    let mut strata: Vec<n::Stratum> = Vec::new();
    for (i, l) in board.layers.iter().enumerate() {
        if let Some(p) = l.position {
            strata.push(serde_json::from_value(json!({"id":format!("stratum-{i}"),"attributes":{},"layer":format!("layer-{i}"),"z_top":-p.depth,"z_bottom":-p.depth-p.thickness,"thickness":p.thickness})).map_err(invalid)?);
        }
    }
    if !strata.is_empty() {
        strata.push(
            serde_json::from_value(json!({"id":"unresolved-interior","attributes":{}}))
                .map_err(invalid)?,
        );
    }
    strata.sort_by(|a, b| {
        b.z_top
            .partial_cmp(&a.z_top)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(strata)
}
