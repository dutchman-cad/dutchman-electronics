//! When a body of its family takes the place of a part's extruded body in the file.
//!
//! A family's body is a typical one, and the file's block is often all that says how high a part
//! really is. So the file's body stays when it says more than one plain block does: several
//! pieces, or an outline that is no rectangle (a model file is never looked at here). One plain
//! rectangle gives way only to a body that agrees with it in size and place, and only when it
//! stands on the board. A body that cannot be built says nothing, so the family's stands in.
//!
//! The older standard bodies, for chips, gull-wing packages, and the like, replace any extruded
//! body of a part that they recognize and do not come here for that choice. Their heights are
//! selected in `block_height`. A chip LED keeps the separate rule here, including a lens on a base.
use board_model::{ModelRef, ModelSource, Placement};
use geo::{Area, BoundingRect};
use serde_json::{json, Value};

use super::{body_footprint, upright_planes, MAX_BODIES_PER_PART};
use crate::standard::{chip_led, seen_from_above, Standard};

/// How far the middle of a family's body may lie from that of the block it replaces, along x and
/// along y, and how far above the board that block may start, in mm.
const APART: f64 = 0.5;

/// A family's body that takes the file's place.
pub(super) struct Chosen {
    /// The body, at the height it is written with.
    pub found: Standard,
    /// What the note on the body says about its size.
    pub note: Value,
    /// No body of the file could be built.
    pub stands_in: bool,
}

/// The family body that takes the place of the part's extruded bodies, or `None` when the file's
/// stay.
pub(super) fn choose(p: &Placement, family: Standard) -> Option<Chosen> {
    if let Some(why) = unbuildable(p) {
        let top = p
            .models
            .first()
            .and_then(upright_planes)
            .map(|(_, top)| top);
        let (found, height) = match top.map(|top| (top, family.with_height(top))) {
            Some((top, Ok(found))) => (found, format!("the file's {top:.3} mm")),
            _ => {
                let own = format!("its own {:.3} mm", family.height());
                (family, own)
            }
        };
        let message = format!(
            "the file's body of this part could not be built ({why}), so a body of its package \
             stands in: the size follows the pads, and the height is {height}"
        );
        return Some(Chosen {
            found,
            note: json!({"severity": "Degraded", "message": message}),
            stands_in: true,
        });
    }
    let [block] = p.models.as_slice() else {
        return None;
    };
    let around = rectangle(block)?;
    let (length, width) = (around.width(), around.height());
    let (base, top) = upright_planes(block)?;
    // A block that floats says where the part is, and the family's body stands on the board.
    if base > APART + 1e-9 {
        return None;
    }
    let solids = family.extras.iter().flat_map(|e| &e.solids);
    let solids: Vec<_> = family.body.iter().chain(solids).cloned().collect();
    let (x0, y0, x1, y1) = seen_from_above(&solids);
    let agrees = |own: f64, block: f64| (own - block).abs() <= (0.25 * block).max(0.5);
    if !(agrees(x1 - x0, length) && agrees(y1 - y0, width)) {
        return None;
    }
    let middle = around.center();
    let near = |own: f64, block: f64| (own - block).abs() <= APART + 1e-9;
    if !(near((x0 + x1) / 2.0, middle.x) && near((y0 + y1) / 2.0, middle.y)) {
        return None;
    }
    let (found, height) = match family.with_height(top) {
        Ok(found) => (found, "the height is the block's".to_string()),
        // A body that cannot be resized has to be about as high as the block already.
        Err(_) if (family.height() - top).abs() <= (0.1 * top).max(0.2) => {
            let height = format!("the height stays {:.3} mm", family.height());
            (family, height)
        }
        Err(_) => return None,
    };
    let message = format!(
        "the file's plain block of {length:.3} x {width:.3} x {top:.3} mm was replaced by a body \
         of its package: the size follows the pads, and {height}"
    );
    Some(Chosen {
        found,
        note: json!({"severity": "Info", "message": message}),
        stands_in: false,
    })
}

/// A chip LED at the height of the file's own body, with the note that says so, or `None` when the
/// part is none or the file's bodies do not say how high it is. A body counts when it is upright
/// and lies over the LED, and one of them has to stand on the board; the highest top is the LED's,
/// as for a lens on a base.
pub(super) fn led(p: &Placement, found: &Standard) -> Option<(Standard, Value)> {
    if !chip_led::is_one(&found.package) {
        return None;
    }
    let solids: Vec<_> = found.body.iter().chain(&found.leads).cloned().collect();
    let (x0, y0, x1, y1) = seen_from_above(&solids);
    let over = |model: &ModelRef| {
        let around = body_footprint(model)?.bounding_rect()?;
        let (low, high) = (around.min(), around.max());
        (low.x < x1 && high.x > x0 && low.y < y1 && high.y > y0).then(|| upright_planes(model))?
    };
    let planes: Vec<_> = p
        .models
        .iter()
        .take(MAX_BODIES_PER_PART)
        .filter_map(over)
        .collect();
    if !planes.iter().any(|(base, _)| *base <= APART + 1e-9) {
        return None;
    }
    let top = planes.iter().map(|(_, top)| *top).fold(0.0, f64::max);
    let sized = found.with_height(top).ok()?;
    let message = format!(
        "height {top:.3} mm, as the file's own body of this part gives it, in place of the \
         typical {:.3} mm",
        found.height()
    );
    Some((sized, json!({"severity": "Info", "message": message})))
}

/// Why none of the part's extruded bodies can be built, or `None` when one can.
fn unbuildable(p: &Placement) -> Option<String> {
    let mut why = None;
    for model in p.models.iter().take(MAX_BODIES_PER_PART) {
        let ModelSource::Extruded {
            outline,
            standoff,
            height,
        } = &model.source
        else {
            return None;
        };
        match board_step::prism(outline, *standoff, *height, "block") {
            Ok(_) => return None,
            Err(e) => why.get_or_insert_with(|| e.to_string()),
        };
    }
    why
}

/// The box around an upright body whose outline, placed on the part, is a rectangle along the
/// part's axes: such an outline fills the box around it.
fn rectangle(model: &ModelRef) -> Option<geo::Rect<f64>> {
    let polygon = body_footprint(model)?;
    let around = polygon.bounding_rect()?;
    let (x, y) = (around.width(), around.height());
    let full = x * y;
    (full > 0.0 && polygon.unsigned_area() >= full * (1.0 - 1e-6)).then_some(around)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use crate::standard::{Extra, Look};
    use board_model::{Contour, Point, Segment, Side};
    use board_step::{Axis, Solid};

    fn drawn(corners: &[(f64, f64)]) -> Contour {
        let next = corners.iter().cycle().skip(1);
        let line = |(a, b): (&(f64, f64), &(f64, f64))| Segment::Line {
            from: Point { x: a.0, y: a.1 },
            to: Point { x: b.0, y: b.1 },
        };
        Contour {
            segments: corners.iter().zip(next).map(line).collect(),
        }
    }

    fn rect(x: f64, y: f64) -> Vec<(f64, f64)> {
        vec![(-x, -y), (x, -y), (x, y), (-x, y)]
    }

    fn block(corners: &[(f64, f64)], height: f64) -> ModelRef {
        ModelRef {
            scale: [1.0; 3],
            opacity: None,
            name: String::new(),
            source: ModelSource::Extruded {
                outline: drawn(corners),
                standoff: 0.0,
                height,
            },
            offset: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
        }
    }

    fn part(models: Vec<ModelRef>) -> Placement {
        Placement {
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            designator: "D1".into(),
            footprint: "sma".into(),
            at: Point { x: 0.0, y: 0.0 },
            rotation_deg: 0.0,
            side: Side::Top,
            models,
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    /// A body of 4 x 2 mm that is 2 mm high, in one piece or with a second one on it.
    fn family(pieces: usize) -> Standard {
        let solid = |from, to| Solid {
            outline: drawn(&rect(2.0, 1.0)),
            openings: Vec::new(),
            axis: Axis::Z,
            from,
            to,
        };
        let look = Look {
            color: "#000000",
            roughness: 0.5,
        };
        let extras = (1..pieces).map(|_| Extra {
            motion: None,
            name: "lid",
            solids: vec![solid(1.5, 2.0)],
            look,
        });
        Standard {
            package: "test".into(),
            body: vec![solid(0.1, 2.0)],
            body_look: look,
            leads: Vec::new(),
            leads_look: look,
            extras: extras.collect(),
            notes: Vec::new(),
        }
    }

    fn chosen(models: Vec<ModelRef>, pieces: usize) -> Option<(f64, bool, String)> {
        let chosen = choose(&part(models), family(pieces))?;
        let message = chosen.note["message"].as_str().unwrap().to_string();
        Some((chosen.found.height(), chosen.stands_in, message))
    }

    /// A chip LED of 1.6 x 0.8 mm at the typical 0.7 mm, or a resistor of the same shape.
    fn chip(package: &str) -> Standard {
        let mut chip = family(1);
        chip.package = package.into();
        chip.body = vec![Solid {
            outline: drawn(&rect(0.8, 0.4)),
            openings: Vec::new(),
            axis: Axis::Z,
            from: 0.0,
            to: 0.7,
        }];
        chip
    }

    #[test]
    fn a_chip_led_takes_the_height_of_the_files_body() {
        let led_of = |models: Vec<ModelRef>, package: &str| led(&part(models), &chip(package));
        let flat = |height| block(&rect(0.8, 0.4), height);
        // Lower and higher than the typical height.
        for height in [0.4, 0.6, 1.1] {
            let (found, note) = led_of(vec![flat(height)], "0603 chip LED").unwrap();
            assert!((found.height() - height).abs() < 1e-9);
            let message = note["message"].as_str().unwrap();
            assert!(message.contains(&format!("{height:.3} mm")), "{message}");
            assert!(message.contains("0.700 mm"), "{message}");
        }
        // A lens on a base: the top of the lens.
        let mut lens = block(&rect(0.3, 0.3), 0.5);
        lens.offset[2] = 0.6;
        let (found, _) = led_of(vec![flat(0.6), lens.clone()], "0603 chip LED").unwrap();
        assert!((found.height() - 1.1).abs() < 1e-9);
        // A body beside the LED, one that floats, or none at all says nothing about its height.
        let mut beside = flat(2.0);
        beside.offset[0] = 3.0;
        assert!(led_of(vec![beside], "0603 chip LED").is_none());
        assert!(led_of(vec![lens], "0603 chip LED").is_none());
        assert!(led_of(Vec::new(), "0603 chip LED").is_none());
        // Other chips keep their own rule.
        assert!(led_of(vec![flat(0.6)], "0603 chip resistor").is_none());
    }

    #[test]
    fn a_plain_block_gives_way_to_a_body_that_agrees_with_it() {
        for pieces in [1, 2] {
            let (height, stands_in, message) =
                chosen(vec![block(&rect(2.2, 1.2), 2.1)], pieces).unwrap();
            assert!(!stands_in);
            // One piece takes the block's height; several stay as they are.
            let want = if pieces == 1 { 2.1 } else { 2.0 };
            assert!((height - want).abs() < 1e-9, "{height}");
            assert!(message.contains("plain block") && message.contains("follows the pads"));
        }
        // 0.5 mm, or 25 % of a long side, is still agreement, and more is not.
        assert!(chosen(vec![block(&rect(2.6, 1.25), 2.0)], 1).is_some());
        assert!(chosen(vec![block(&rect(2.8, 1.0), 2.0)], 1).is_none());
        assert!(chosen(vec![block(&rect(2.0, 1.4), 2.0)], 1).is_none());
        // Turned by a quarter, it is not the same block.
        assert!(chosen(vec![block(&rect(1.0, 2.0), 2.0)], 1).is_none());
    }

    #[test]
    fn another_height_is_taken_by_one_piece_and_keeps_the_block_for_several() {
        let (height, ..) = chosen(vec![block(&rect(2.0, 1.0), 4.0)], 1).unwrap();
        assert!((height - 4.0).abs() < 1e-9, "{height}");
        assert!(chosen(vec![block(&rect(2.0, 1.0), 4.0)], 2).is_none());
    }

    #[test]
    fn a_block_elsewhere_or_above_the_board_stays() {
        let at = |offset: [f64; 3]| {
            let mut model = block(&rect(2.2, 1.2), 2.1);
            model.offset = offset;
            chosen(vec![model], 1)
        };
        for offset in [[3.0, 0.0, 0.0], [0.0, -3.0, 0.0], [0.0, 0.0, 5.0]] {
            assert!(at(offset).is_none(), "{offset:?}");
        }
        // Half a millimeter is still the same place.
        assert!(at([0.5, -0.5, 0.0]).is_some());
        assert!(at([0.0, 0.0, 0.5]).is_some());
    }

    #[test]
    fn a_body_that_says_more_than_a_plain_block_stays() {
        let l_shaped = [
            (-2.0, -1.0),
            (2.0, -1.0),
            (2.0, 0.0),
            (0.0, 0.0),
            (0.0, 1.0),
            (-2.0, 1.0),
        ];
        assert!(chosen(vec![block(&l_shaped, 2.0)], 1).is_none());
        let plain = block(&rect(2.0, 1.0), 2.0);
        assert!(chosen(vec![plain.clone(), plain], 1).is_none());
    }

    #[test]
    fn a_block_that_cannot_be_built_gets_the_familys_body() {
        let crossed = [(-2.0, -1.0), (2.0, 1.0), (2.0, -1.0), (-2.0, 1.0)];
        for pieces in [1, 2] {
            let (height, stands_in, message) = chosen(vec![block(&crossed, 3.0)], pieces).unwrap();
            assert!(stands_in);
            let want = if pieces == 1 { 3.0 } else { 2.0 };
            assert!((height - want).abs() < 1e-9, "{height}");
            assert!(message.contains("could not be built"), "{message}");
            assert!(message.contains("crosses itself"), "{message}");
        }
    }
}
