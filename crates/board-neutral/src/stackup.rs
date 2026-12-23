//! The stack of the board: its thickness and its sheets from the top face down.
//!
//! A reader that knows every sheet lists them in `Board::strata`. The others know only where the
//! copper lies, so what fills the room between the copper stays unresolved.
use crate::{dropped, invalid, mask, READER_JOIN_TOLERANCE};
use board_model::{self as b, english_list, Conjunction};
use dutchman_board_core::Refusal;
use dutchman_board_model as n;
use serde_json::json;

/// Rounding of the summed thicknesses, millimeters: it must not fail a sum at the tolerance.
const ROUNDING: f64 = 1e-9;

/// Whether the KiCad reader's note on stack-up fields that its geometry does not use is answered:
/// the document keeps each of those fields, and a target that cannot hold one names it.
pub(crate) fn kept_field_answers(message: &str) -> bool {
    message.contains(" stack-up field(s) not used by the geometry model: ")
}

/// Writes the stackup of the board, with a layer for each solder mask sheet.
pub(crate) fn write(
    board: &b::Board,
    out: &mut n::Board,
    doc: &mut n::Document,
) -> Result<(), Refusal> {
    let whole = whole(board, doc);
    let strata = if whole {
        sheets(board, out, doc)?
    } else if board.stack.as_ref().is_some_and(|s| s.assumed) {
        unstated(board)?
    } else {
        copper_only(board)?
    };
    let lost = lost_masks(board, whole);
    if !lost.is_empty() {
        dropped(
            doc,
            "/stack",
            format!(
                "Thickness values of the layer stack are missing from the new file: {}. Tell the \
                 board maker if it matters.",
                english_list(&lost, Conjunction::And)
            ),
        );
    }
    silkscreen_materials(board, out, doc);
    let asked = &board.fabrication;
    let mark = |asked: bool| asked.then_some(true);
    out.stackup = Some(n::Stackup {
        nominal_thickness: board.thickness,
        strata,
        impedance_controlled: mark(asked.impedance_controlled),
        edge_connector: mark(asked.edge_connector),
        bevelled_edge_connector: mark(asked.bevelled_edge_connector),
        castellated_pads: mark(asked.castellated_pads),
        edge_plating: mark(asked.edge_plating),
    });
    Ok(())
}

/// The solder mask thicknesses that the source states and the written sheets do not have. The
/// copper keeps its thickness at its layers, and the other planes of the reader's stack follow
/// from these.
fn lost_masks(board: &b::Board, whole: bool) -> Vec<String> {
    let Some(stack) = board.stack.as_ref().filter(|s| !s.assumed) else {
        return Vec::new();
    };
    let sheets: &[b::Stratum] = if whole { &board.strata } else { &[] };
    let is_copper = |s: &b::Stratum| s.kind == b::StratumKind::Copper;
    let first = sheets.iter().position(is_copper);
    let last = sheets.iter().rposition(is_copper);
    let [top, bottom] = stack.mask;
    let mut lost = Vec::new();
    for (side, stated, above) in [("top", top, true), ("bottom", bottom, false)] {
        let kept = sheets
            .iter()
            .enumerate()
            .find(|(i, s)| {
                s.kind == b::StratumKind::SolderMask
                    && if above {
                        first.is_some_and(|f| *i < f)
                    } else {
                        last.is_some_and(|l| *i > l)
                    }
            })
            .map_or(0.0, |(_, s)| s.thickness);
        if (stated - kept).abs() > READER_JOIN_TOLERANCE {
            lost.push(format!("the {side} solder mask ({stated:.3} mm)"));
        }
    }
    lost
}

/// Keeps the material of each silkscreen at its layer.
fn silkscreen_materials(board: &b::Board, out: &mut n::Board, doc: &mut n::Document) {
    for (side, name, material) in [
        (
            n::Side::Top,
            "top",
            &board.fabrication.silkscreen_material[0],
        ),
        (
            n::Side::Bottom,
            "bottom",
            &board.fabrication.silkscreen_material[1],
        ),
    ] {
        let Some(material) = material else {
            continue;
        };
        let layer = out
            .layers
            .values_mut()
            .find(|l| l.kind == n::LayerKind::Silkscreen && l.side == side);
        match layer {
            Some(layer) => {
                layer
                    .attributes
                    .insert("material".to_string(), material.clone());
            }
            None => dropped(
                doc,
                "/stack",
                format!(
                    "The material of the {name} silkscreen ({material:?}) is missing from the new \
                     file, which has no such layer."
                ),
            ),
        }
    }
}

/// Writes each color of the solder mask and silkscreen that the source names, with its word.
/// Returns what else of the look is not kept, each named.
pub(crate) fn colors(board: &b::Board, out: &mut n::Board) -> Vec<String> {
    let look = &board.appearance;
    let words = &look.color_words;
    let mut lost = Vec::new();
    for (mask, side, name, word, color) in [
        (
            true,
            n::Side::Top,
            "top solder mask",
            &words.top_solder_mask,
            look.top_solder_mask,
        ),
        (
            true,
            n::Side::Bottom,
            "bottom solder mask",
            &words.bottom_solder_mask,
            look.bottom_solder_mask,
        ),
        (
            false,
            n::Side::Top,
            "top silkscreen",
            &words.top_silkscreen,
            look.top_silkscreen,
        ),
        (
            false,
            n::Side::Bottom,
            "bottom silkscreen",
            &words.bottom_silkscreen,
            look.bottom_silkscreen,
        ),
    ] {
        match word {
            Some(word) => {
                let colors = if mask {
                    &mut out.appearance.solder_mask
                } else {
                    &mut out.appearance.silkscreen
                };
                colors.insert(side, stated(word, color));
            }
            // A color without a word may be the reader's own default, which the file lacks.
            None if color.is_some() && !look.default_colors => {
                lost.push(format!("the color of the {name}"));
            }
            None => {}
        }
    }
    // The finish stands in the stack.
    for finish in [&look.top_finish, &look.bottom_finish] {
        let Some(finish) = finish else {
            continue;
        };
        let kept = finish.color.is_none()
            && finish.thickness.is_none()
            && out.stackup.as_ref().is_some_and(|stack| {
                stack
                    .strata
                    .iter()
                    .any(|s| s.finish.as_ref() == Some(&finish.material))
            });
        // "None" is the word for bare copper, which a file without a finish also shows.
        if kept || finish.material == "None" {
            continue;
        }
        let named = match finish.material.as_str() {
            "" => "the look of the copper finish".to_string(),
            material => format!("the copper finish {material:?}"),
        };
        if !lost.contains(&named) {
            lost.push(named);
        }
    }
    if [
        look.top_mask_over_copper,
        look.bottom_mask_over_copper,
        look.top_mask_over_pour,
        look.bottom_mask_over_pour,
    ]
    .iter()
    .any(Option::is_some)
    {
        lost.push("the color of the solder mask over copper".to_string());
    }
    if look.board_edge.is_some() {
        lost.push("the color of the board edge".to_string());
    }
    lost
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
        let mut attributes = std::collections::BTreeMap::new();
        if let Some(color) = &sheet.color {
            attributes.insert("color".to_string(), color.clone());
        }
        strata.push(n::Stratum {
            name: Some(sheet.name.clone()),
            attributes,
            source_ref: None,
            locked: sheet.locked.then_some(true),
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

/// The copper of a board whose file states no stack: its order, with no thickness, because the
/// reader's thicknesses are its own defaults.
fn unstated(board: &b::Board) -> Result<Vec<n::Stratum>, Refusal> {
    let mut strata: Vec<n::Stratum> = Vec::new();
    for (i, l) in board.layers.iter().enumerate() {
        if l.position.is_some() {
            strata.push(serde_json::from_value(json!({"id":format!("stratum-{i}"),"attributes":{},"layer":format!("layer-{i}")})).map_err(invalid)?);
        }
    }
    if !strata.is_empty() {
        strata.push(
            serde_json::from_value(json!({"id":"unresolved-interior","attributes":{}}))
                .map_err(invalid)?,
        );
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
