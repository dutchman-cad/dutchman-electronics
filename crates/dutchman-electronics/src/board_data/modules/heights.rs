//! How high a socket stands and how far a plug's plastic reaches, from a 3D body that the board
//! file itself holds. A body from another place, or one that leaves any doubt, proves nothing.

use board_model::{EmbeddedModel, ModelRef, ModelSource, Placement, Side};

use super::super::lens::turned;
use crate::linked::plain_block::{is_assembly, is_plain_block};

/// How far a plug's plastic may lie off the face it stands on, in mm.
const NEAR: f64 = 0.5;
/// How far a body may reach into the board, in mm: parts stand on copper and mask.
const INTO: f64 = 0.1;

/// The lowest and highest point of the part's only body, in the part's frame (Z away from the
/// board). With `plain`, only a block without pins counts.
fn extent(part: &Placement, embedded: &[EmbeddedModel], plain: bool) -> Option<(f64, f64)> {
    let [model] = part.models.as_slice() else {
        return None;
    };
    if !matches!(crate::linked::model_source(model), "embedded" | "board") {
        return None;
    }
    let (low, high) = own_extent(model, embedded, plain)?;
    let lift = model.offset[2];
    let (low, high) = (low + lift, high + lift);
    (low.is_finite() && high.is_finite() && low < high).then_some((low, high))
}

fn own_extent(model: &ModelRef, embedded: &[EmbeddedModel], plain: bool) -> Option<(f64, f64)> {
    match &model.source {
        ModelSource::Extruded {
            standoff, height, ..
        } => {
            let [rx, ry, _] = model.rotation_deg;
            (rx == 0.0 && ry == 0.0).then_some((*standoff, *height))
        }
        ModelSource::Embedded { id } => {
            let mut files = embedded.iter().filter(|e| &e.id == id);
            let step = &files.next()?.step;
            if files.next().is_some()
                || !crate::linked::is_step(step)
                || is_assembly(step)
                || (plain && !is_plain_block(step))
            {
                return None;
            }
            let (low, high) = crate::linked::step_box(step)?;
            let corner = |[x, y, z]: [f64; 3]| {
                let [sx, sy, sz] = model.scale;
                turned([x * sx, y * sy, z * sz], model.rotation_deg)
            };
            let ([_, _, a], [_, _, b]) = (corner(low)?, corner(high)?);
            Some((a.min(b), a.max(b)))
        }
        ModelSource::Sphere { .. } | ModelSource::External { .. } => None,
    }
}

/// The height in the design of the upper face of a socket whose holes are on `side`.
/// `planes` are the heights that top and bottom parts stand on.
pub(super) fn seat(
    part: &Placement,
    embedded: &[EmbeddedModel],
    side: Side,
    planes: [f64; 2],
) -> Option<f64> {
    if part.side != side {
        return None;
    }
    let (_, high) = extent(part, embedded, false).filter(|(_, high)| *high > 0.0)?;
    let [top, bottom] = planes;
    Some(match side {
        Side::Top => top + high,
        Side::Bottom => bottom - high,
    })
}

/// How far a plug's plastic stands off the face `side` of the module, whose board solid runs from
/// zero to `board_top`.
pub(super) fn shoulder(
    part: &Placement,
    embedded: &[EmbeddedModel],
    side: Side,
    (planes, board_top): ([f64; 2], f64),
) -> Option<f64> {
    let (low, high) = extent(part, embedded, true)?;
    let [top, bottom] = planes;
    let (low, high) = match part.side {
        Side::Top => (top + low, top + high),
        Side::Bottom => (bottom - high, bottom - low),
    };
    // From the face outward.
    let (near, far) = match side {
        Side::Top => (low - board_top, high - board_top),
        Side::Bottom => (-high, -low),
    };
    ((-INTO..=NEAR).contains(&near) && far > 0.0).then_some(far)
}

/// The one height that all parts of a socket or plug prove, to a hundredth of a millimeter.
pub(super) fn agreed(heights: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut found: Option<f64> = None;
    for height in heights {
        let height = height?;
        if (*found.get_or_insert(height) - height).abs() > 0.01 {
            return None;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::super::block_for_tests as block;
    use super::*;

    const PLANES: [f64; 2] = [1.6, 0.0];

    fn part(side: Side, id: &str, offset: f64) -> Placement {
        Placement {
            designator: "J1".into(),
            footprint: "row".into(),
            comment: String::new(),
            at: Default::default(),
            rotation_deg: 0.0,
            side,
            models: vec![ModelRef {
                scale: [1.0; 3],
                name: "row.step".into(),
                source: ModelSource::Embedded { id: id.into() },
                offset: [0.0, 0.0, offset],
                rotation_deg: [0.0; 3],
                color: None,
                opacity: None,
            }],
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    fn files() -> Vec<EmbeddedModel> {
        let step = |id: &str, solids: &[board_step::Solid]| EmbeddedModel {
            id: id.into(),
            name: "row.step".into(),
            step: board_step::solids(solids, "a", "A")
                .unwrap()
                .text
                .into_bytes(),
        };
        let wide = [-1.27, 1.27];
        vec![
            step("socket", &[block(wide, 0.0, 8.5)]),
            step("linked:user:socket", &[block(wide, 0.0, 8.5)]),
            step("plastic", &[block(wide, 0.0, 2.54)]),
            step(
                "pins",
                &[block(wide, 0.0, 2.54), block([-0.3, 0.3], 2.54, 8.5)],
            ),
        ]
    }

    fn near(found: Option<f64>, wanted: f64) {
        assert!((found.unwrap() - wanted).abs() < 1e-6, "{found:?}");
    }

    #[test]
    fn a_sockets_body_gives_its_upper_face_on_either_side() {
        let files = files();
        let top = part(Side::Top, "socket", 0.0);
        near(seat(&top, &files, Side::Top, PLANES), 10.1);
        assert_eq!(seat(&top, &files, Side::Bottom, PLANES), None);
        let bottom = part(Side::Bottom, "socket", 0.0);
        near(seat(&bottom, &files, Side::Bottom, PLANES), -8.5);
        let mut two = top.clone();
        two.models.push(top.models[0].clone());
        assert_eq!(seat(&two, &files, Side::Top, PLANES), None);
        // A model of the user's own is not in the board file.
        let user = part(Side::Top, "linked:user:socket", 0.0);
        assert_eq!(seat(&user, &files, Side::Top, PLANES), None);
    }

    #[test]
    fn a_plain_block_gives_the_shoulder_and_a_header_with_pins_does_not() {
        let files = files();
        let on = |part: &Placement, side| shoulder(part, &files, side, (PLANES, 1.6));
        near(on(&part(Side::Top, "plastic", 0.0), Side::Top), 2.54);
        near(on(&part(Side::Bottom, "plastic", 0.0), Side::Bottom), 2.54);
        // A part on top whose plastic hangs below the board.
        near(on(&part(Side::Top, "plastic", -4.14), Side::Bottom), 2.54);
        // The plastic is on the other face, or far away.
        assert_eq!(on(&part(Side::Top, "plastic", 0.0), Side::Bottom), None);
        assert_eq!(on(&part(Side::Top, "plastic", 1.0), Side::Top), None);
        assert_eq!(on(&part(Side::Top, "pins", 0.0), Side::Top), None);
    }

    #[test]
    fn heights_that_differ_or_are_missing_prove_nothing() {
        near(agreed([Some(8.5), Some(8.505)].into_iter()), 8.5);
        assert_eq!(agreed([Some(8.5), Some(8.6)].into_iter()), None);
        assert_eq!(agreed([Some(8.5), None].into_iter()), None);
        assert_eq!(agreed(std::iter::empty()), None);
    }
}
