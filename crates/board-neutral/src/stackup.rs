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
        copper_only(board, doc)?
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
    let [top_mask_name, bottom_mask_name, top_silk_name, bottom_silk_name] = words.names_only;
    for (mask, side, word, name_only, color) in [
        (
            true,
            n::Side::Top,
            &words.top_solder_mask,
            top_mask_name,
            look.top_solder_mask,
        ),
        (
            true,
            n::Side::Bottom,
            &words.bottom_solder_mask,
            bottom_mask_name,
            look.bottom_solder_mask,
        ),
        (
            false,
            n::Side::Top,
            &words.top_silkscreen,
            top_silk_name,
            look.top_silkscreen,
        ),
        (
            false,
            n::Side::Bottom,
            &words.bottom_silkscreen,
            bottom_silk_name,
            look.bottom_silkscreen,
        ),
    ] {
        let found = match word {
            Some(word) => Some(stated(word, color.filter(|_| !name_only))),
            // A color without a word may be the reader's own default, which the file lacks.
            None => color.filter(|_| !look.default_colors).map(|c| n::Color {
                source: None,
                rgba: Some(channels(c)),
            }),
        };
        let colors = if mask {
            &mut out.appearance.solder_mask
        } else {
            &mut out.appearance.silkscreen
        };
        if let Some(found) = found {
            colors.insert(side, found);
        }
    }
    let mut lost = Vec::new();
    finishes(look, out, &mut lost);
    // A reader with its own default colors derives these from its view too.
    if !look.default_colors {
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
    }
    lost
}

/// Puts the name of each finish on its outer copper sheet, and the color of the two, when they
/// agree, into the look. Adds to `lost` what has no place.
fn finishes(look: &b::Appearance, out: &mut n::Board, lost: &mut Vec<String>) {
    let layers = &out.layers;
    let copper = |s: &n::Stratum| {
        s.layer
            .as_ref()
            .and_then(|id| layers.get(id))
            .is_some_and(|l| l.kind == n::LayerKind::Copper)
    };
    let ends = out.stackup.as_ref().map_or([None, None], |stack| {
        [
            stack.strata.iter().position(copper),
            stack.strata.iter().rposition(copper),
        ]
    });
    let [top_name, bottom_name] = &look.finish_names;
    let mut thick = false;
    for (name, finish, at) in [
        (top_name, &look.top_finish, ends[0]),
        (bottom_name, &look.bottom_finish, ends[1]),
    ] {
        thick |= finish.as_ref().is_some_and(|f| f.thickness.is_some());
        let Some(name) = name.as_ref().filter(|n| !n.is_empty()) else {
            continue;
        };
        let sheet = match (at, out.stackup.as_mut()) {
            (Some(i), Some(stack)) => stack.strata.get_mut(i),
            _ => None,
        };
        match sheet {
            Some(sheet) if sheet.finish.as_ref().is_none_or(|f| f == name) => {
                sheet.finish = Some(name.clone());
            }
            // "None" is the word for bare copper, which a file without a finish also shows.
            _ if name == "None" => {}
            _ => {
                let named = format!("the copper finish {name:?}");
                if !lost.contains(&named) {
                    lost.push(named);
                }
            }
        }
    }
    let color = |f: &Option<b::SurfaceFinish>| f.as_ref().and_then(|f| f.color);
    let (top, bottom) = (color(&look.top_finish), color(&look.bottom_finish));
    if top.is_some() && top == bottom {
        out.appearance.surface_finish = top.map(|c| n::Color {
            source: None,
            rgba: Some(channels(c)),
        });
    } else if top.is_some() || bottom.is_some() {
        lost.push("the two colors of the copper finish".to_string());
    }
    if thick {
        lost.push("the thickness of the copper finish".to_string());
    }
}

fn channels(c: b::Color) -> [f64; 4] {
    [
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
        c.opacity.unwrap_or(1.0).clamp(0.0, 1.0),
    ]
}

/// The numbers of a `#RRGGBB` or `#RRGGBBAA` word, which are the color it states.
fn hex(word: &str) -> Option<[f64; 4]> {
    let digits = word.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [1.0; 4];
    for (i, channel) in out.iter_mut().enumerate().take(digits.len() / 2) {
        let start = i.saturating_mul(2);
        let pair = digits.get(start..start.saturating_add(2))?;
        *channel = f64::from(u8::from_str_radix(pair, 16).ok()?) / 255.0;
    }
    Some(out)
}

fn stated(word: &str, color: Option<b::Color>) -> n::Color {
    n::Color {
        source: Some(word.to_string()),
        rgba: hex(word).or_else(|| color.map(channels)),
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
/// reader's thicknesses are its own defaults. The rows of the layer table say nothing about the
/// order, and the depths do.
fn unstated(board: &b::Board) -> Result<Vec<n::Stratum>, Refusal> {
    let mut placed: Vec<(f64, u8, usize)> = (board.layers.iter().enumerate())
        .filter_map(|(i, l)| {
            // At one depth, the layer of the top face comes first and that of the bottom last.
            let side = match l.side {
                Some(b::Side::Top) => 0,
                None => 1,
                Some(b::Side::Bottom) => 2,
            };
            Some((l.position?.depth, side, i))
        })
        .collect();
    placed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut strata: Vec<n::Stratum> = Vec::with_capacity(placed.len().saturating_add(1));
    for (_, _, i) in placed {
        strata.push(
            serde_json::from_value(
                json!({"id":format!("stratum-{i}"),"attributes":{},"layer":format!("layer-{i}")}),
            )
            .map_err(invalid)?,
        );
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn layer(side: Option<b::Side>, depth: f64) -> b::Layer {
        b::Layer {
            name: format!("at {depth}"),
            kind: b::LayerKind::Copper,
            side,
            position: Some(b::StackPosition {
                depth,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        }
    }

    /// The bottom row comes first in the table, then the top, then the two inner layers from the
    /// lower to the upper one.
    #[test]
    fn copper_without_a_stated_stack_is_in_the_order_of_its_depths() {
        let board = b::Board {
            layers: vec![
                layer(Some(b::Side::Bottom), 1.5),
                layer(Some(b::Side::Top), 0.0),
                layer(None, 1.0),
                layer(None, 0.5),
            ],
            ..b::Board::default()
        };
        let strata = unstated(&board).unwrap();
        let ids: Vec<Option<&str>> = strata.iter().map(|s| s.layer.as_deref()).collect();
        let wanted = ["layer-1", "layer-3", "layer-2", "layer-0"].map(Some);
        assert_eq!(ids, [&wanted[..], &[None]].concat());
        // The depths are the reader's own defaults, so no number of them is stated.
        assert!(strata
            .iter()
            .all(|s| s.thickness.is_none() && s.z_top.is_none() && s.z_bottom.is_none()));
    }

    /// Layers that a reader puts at one depth still have the top first and the bottom last.
    #[test]
    fn copper_at_one_depth_is_in_the_order_of_its_sides() {
        let board = b::Board {
            layers: vec![
                layer(Some(b::Side::Bottom), 0.0),
                layer(None, 0.0),
                layer(Some(b::Side::Top), 0.0),
            ],
            ..b::Board::default()
        };
        let strata = unstated(&board).unwrap();
        let ids: Vec<&str> = strata.iter().filter_map(|s| s.layer.as_deref()).collect();
        assert_eq!(ids, ["layer-2", "layer-1", "layer-0"]);
    }
}
