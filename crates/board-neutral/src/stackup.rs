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
        copper_only(board, doc)?
    };
    out.stackup = Some(n::Stackup {
        nominal_thickness: board.thickness,
        strata,
    });
    Ok(())
}

/// Writes each color of the solder mask and silkscreen that the source names, with its word.
/// Returns whether nothing else of the look is left to keep.
pub(crate) fn colors(board: &b::Board, out: &mut n::Board) -> bool {
    let look = &board.appearance;
    let words = &look.color_words;
    if words.is_empty() {
        return *look == b::Appearance::default();
    }
    for (side, word, color) in [
        (n::Side::Top, &words.top_solder_mask, look.top_solder_mask),
        (
            n::Side::Bottom,
            &words.bottom_solder_mask,
            look.bottom_solder_mask,
        ),
    ] {
        if let Some(word) = word {
            out.appearance.solder_mask.insert(side, stated(word, color));
        }
    }
    for (side, word, color) in [
        (n::Side::Top, &words.top_silkscreen, look.top_silkscreen),
        (
            n::Side::Bottom,
            &words.bottom_silkscreen,
            look.bottom_silkscreen,
        ),
    ] {
        if let Some(word) = word {
            out.appearance.silkscreen.insert(side, stated(word, color));
        }
    }
    // A color without a word is the reader's default, and the finish stands in the stack.
    let mut rest = look.clone();
    rest.color_words = Default::default();
    rest.top_solder_mask = None;
    rest.bottom_solder_mask = None;
    rest.top_silkscreen = None;
    rest.bottom_silkscreen = None;
    for finish in [&mut rest.top_finish, &mut rest.bottom_finish] {
        let kept = finish.as_ref().is_some_and(|f| {
            f.color.is_none()
                && f.thickness.is_none()
                && board
                    .strata
                    .iter()
                    .any(|s| s.finish.as_ref() == Some(&f.material))
        });
        if kept && out.stackup.is_some() {
            *finish = None;
        }
    }
    rest == b::Appearance::default()
}

fn stated(word: &str, color: Option<b::Color>) -> n::Color {
    n::Color {
        source: Some(word.to_string()),
        rgba: color.map(|c| {
            [
                f64::from(c.r) / 255.0,
                f64::from(c.g) / 255.0,
                f64::from(c.b) / 255.0,
                c.opacity.unwrap_or(1.0),
            ]
        }),
    }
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

/// The thickness of copper as the document takes it. No copper is 0 mm thick, so such a number says
/// that the source does not know: the document leaves it open, with a note.
fn known(doc: &mut n::Document, path: &str, name: &str, thickness: f64) -> Option<f64> {
    if thickness != 0.0 {
        return Some(thickness);
    }
    dropped(
        doc,
        path,
        format!(
            "The source gives the copper layer {name:?} a thickness of 0 mm, so its \
             thickness is unknown in the new file. Set it in the layer stack there."
        ),
    );
    None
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
                            "The board has more than one solder mask sheet on a side. The extra \
                             one is in the layer stack but belongs to no layer. Check the \
                             layer stack there.",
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
            dielectric_type: sheet.dielectric_type.clone(),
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
fn copper_only(board: &b::Board, doc: &mut n::Document) -> Result<Vec<n::Stratum>, Refusal> {
    let mut strata: Vec<n::Stratum> = Vec::new();
    for (i, l) in board.layers.iter().enumerate() {
        if let Some(p) = l.position {
            let path = format!("/layers/{i}/position/thickness");
            let thickness = known(doc, &path, &l.name, p.thickness);
            let bottom = thickness.map(|t| -p.depth - t);
            strata.push(serde_json::from_value(json!({"id":format!("stratum-{i}"),"attributes":{},"layer":format!("layer-{i}"),"z_top":-p.depth,"z_bottom":bottom,"thickness":thickness})).map_err(invalid)?);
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
