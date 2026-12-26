//! Tells a STEP file that holds one plain block from any other, such as a header with its pins.

use std::collections::BTreeMap;

use super::{step_args, step_items, step_ref, step_xyz, MAX_POINTS};

/// Whether the file places parts of an assembly. [`super::step_box`] does not follow those
/// placements, so its heights prove nothing then.
pub(crate) fn is_assembly(step: &[u8]) -> bool {
    let has = |word: &[u8]| step.windows(word.len()).any(|w| w == word);
    has(b"NEXT_ASSEMBLY_USAGE_OCCURRENCE") || has(b"MAPPED_ITEM")
}

/// Whether the file holds one solid whose corners are all corners of the box around it. No pin
/// can stick out of such a body without widening its box.
pub(crate) fn is_plain_block(step: &[u8]) -> bool {
    corners(step).is_some_and(|points| {
        let bound = |pick: fn(f64, f64) -> f64, start: f64| {
            points.iter().fold([start; 3], |[a, b, c], [x, y, z]| {
                [pick(a, *x), pick(b, *y), pick(c, *z)]
            })
        };
        let (lo, hi) = (
            bound(f64::min, f64::INFINITY),
            bound(f64::max, f64::NEG_INFINITY),
        );
        points.len() == 8
            && points.iter().all(|point| {
                let ends = lo.iter().zip(&hi);
                point
                    .iter()
                    .zip(ends)
                    .all(|(v, (l, h))| (v - l).abs() < 1e-4 || (v - h).abs() < 1e-4)
            })
    })
}

/// The vertices of the file's only solid, when all its edges are straight.
fn corners(step: &[u8]) -> Option<Vec<[f64; 3]>> {
    let text = String::from_utf8_lossy(step);
    let mut entities = BTreeMap::new();
    for statement in step_items(&text, b';')? {
        if let Some((id, entity)) = statement.split_once('=') {
            if let Some(id) = step_ref(id) {
                entities.insert(id, entity.trim());
            }
        }
    }
    let entity = |reference: &str| entities.get(&step_ref(reference)?).copied();
    let (mut solids, mut points) = (0usize, Vec::new());
    for e in entities.values() {
        if e.starts_with("MANIFOLD_SOLID_BREP") || e.starts_with("BREP_WITH_VOIDS") {
            solids = solids.saturating_add(1);
        } else if e.starts_with("VERTEX_POINT") {
            let args = step_args(e, "VERTEX_POINT")?;
            points.push(step_xyz(entity(args.get(1)?)?, "CARTESIAN_POINT")?);
        } else if e.starts_with("EDGE_CURVE") {
            let args = step_args(e, "EDGE_CURVE")?;
            if !entity(args.get(3)?)?.starts_with("LINE") {
                return None;
            }
        }
        if points.len() > MAX_POINTS {
            return None;
        }
    }
    (solids == 1).then_some(points)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use crate::board_data::block_for_tests as block;

    #[test]
    fn a_block_with_a_pin_is_not_plain() {
        let plastic = block([-1.27, 1.27], 0.0, 2.54);
        let pin = block([-0.3, 0.3], 2.54, 8.5);
        let step = |solids: &[board_step::Solid]| {
            board_step::solids(solids, "a", "A")
                .unwrap()
                .text
                .into_bytes()
        };
        assert!(is_plain_block(&step(std::slice::from_ref(&plastic))));
        assert!(!is_plain_block(&step(&[plastic, pin])));
        assert!(!is_plain_block(b"ISO-10303-21;"));
        assert!(is_assembly(b"#1=NEXT_ASSEMBLY_USAGE_OCCURRENCE('a')"));
    }
}
