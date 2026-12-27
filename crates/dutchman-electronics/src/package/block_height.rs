//! Heights supplied by one plain block, in the part's frame on either board side.

use board_model::{ModelSource, Placement};
use geo::{Area, BoundingRect};
use serde_json::{json, Value};

use super::{body_footprint, upright_planes, MAX_BODIES_PER_PART};
use crate::standard::{chip_led, seen_from_above, Standard};

/// A small clearance is included in the height above the board, rather than added again.
const MAX_STANDOFF: f64 = 0.5;
/// A generous plausibility guard, not a manufacturer's package tolerance.
const MAX_HEIGHT_RATIO: f64 = 4.0;
/// Half of the last digit that the report shows, in millimeters.
const SAME_HEIGHT: f64 = 0.000_5;

pub(super) fn sized(p: &Placement, found: Standard) -> (Standard, Option<Value>) {
    // LEDs retain their separate rule, including several blocks for a base and lens.
    // Linked and embedded bodies are handled before standard bodies are chosen.
    if chip_led::is_one(&found.package)
        || p.models.is_empty()
        || p.models
            .iter()
            .take(MAX_BODIES_PER_PART)
            .any(|m| !matches!(m.source, ModelSource::Extruded { .. }))
    {
        return (found, None);
    }
    let result = height(p, &found).and_then(|height| {
        if height > MAX_HEIGHT_RATIO * found.height() {
            return Err(format!(
                "{height:.3} mm exceeds four times the standard package height"
            ));
        }
        found.with_height(height).map(|resized| (height, resized))
    });
    match result {
        // Heights that the report would show as the same change neither geometry nor notes: a file
        // in mils gives 0.49999 mm for 0.5 mm.
        Ok((height, _)) if (height - found.height()).abs() < SAME_HEIGHT => (found, None),
        Ok((height, resized)) => {
            let message = format!(
                "height {height:.3} mm, as the file's own body of this part gives it, in place \
                 of the standard {:.3} mm; any standoff up to {MAX_STANDOFF:.3} mm is included",
                found.height()
            );
            (
                resized,
                Some(json!({"severity": "Info", "message": message})),
            )
        }
        Err(why) => {
            let message = format!(
                "the height of the file's own body of this part was not used ({why}); \
                 the body keeps the standard {:.3} mm",
                found.height()
            );
            (
                found,
                Some(json!({"severity": "Degraded", "message": message})),
            )
        }
    }
}

fn height(p: &Placement, found: &Standard) -> Result<f64, String> {
    let [block] = p.models.as_slice() else {
        return Err("the file gives several bodies, rather than one plain block".into());
    };
    let (base, top) =
        upright_planes(block).ok_or("the block is not upright with a finite, positive height")?;
    if !(-1e-9..=MAX_STANDOFF + 1e-9).contains(&base) {
        return Err(format!(
            "the block's base at {base:.3} mm is not on the part's side within \
             {MAX_STANDOFF:.3} mm of the board"
        ));
    }
    if block.scale != [1.0; 3] {
        return Err("the block has a scale other than one".into());
    }
    let ModelSource::Extruded {
        outline,
        standoff,
        height,
    } = &block.source
    else {
        return Err("the body is not a plain block".into());
    };
    board_step::prism(outline, *standoff, *height, "block").map_err(|e| e.to_string())?;
    let polygon = body_footprint(block).ok_or("the block has no usable footprint")?;
    let around = polygon.bounding_rect().ok_or("the block has no bounds")?;
    let area = around.width() * around.height();
    if !area.is_finite() || area <= 0.0 || (polygon.unsigned_area() - area).abs() > area * 1e-6 {
        return Err("the outline is not one plain rectangle along the part's axes".into());
    }
    let (x0, y0, x1, y1) = seen_from_above(&found.body);
    let (low, high) = (around.min(), around.max());
    if !(low.x < x1 && high.x > x0 && low.y < y1 && high.y > y0) {
        return Err("the block does not lie over the part".into());
    }
    Ok(top)
}

#[cfg(test)]
#[path = "block_height_tests.rs"]
mod tests;

#[cfg(all(test, feature = "altium"))]
#[path = "block_height_altium_tests.rs"]
mod altium_tests;
