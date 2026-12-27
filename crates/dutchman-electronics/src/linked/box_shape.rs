//! Whether a STEP file holds one plain box and nothing else.

use super::{step_args, step_items, step_ref, step_xyz};
use std::collections::BTreeMap;

/// Points this close (in the file's unit) are one point.
const SAME: f64 = 1e-6;

/// One solid of six faces and twelve straight edges, whose eight corners are those of a box that
/// is parallel to the file's axes. Anything we are not sure of is no box.
pub(crate) fn step_is_box(step: &[u8]) -> bool {
    corners(step).is_some()
}

fn corners(step: &[u8]) -> Option<()> {
    let text = String::from_utf8_lossy(step);
    // A curved edge, or a shape that the file places somewhere else.
    if [
        "CIRCLE",
        "ELLIPSE",
        "B_SPLINE",
        "HYPERBOLA",
        "PARABOLA",
        "MAPPED_ITEM",
        "ITEM_DEFINED_TRANSFORMATION",
        "NEXT_ASSEMBLY_USAGE_OCCURRENCE",
        "BREP_WITH_VOIDS",
    ]
    .iter()
    .any(|word| text.contains(word))
    {
        return None;
    }
    let mut entities = BTreeMap::new();
    for statement in step_items(&text, b';')? {
        if let Some((id, entity)) = statement.split_once('=') {
            if let Some(id) = step_ref(id) {
                entities.insert(id, entity.trim());
            }
        }
    }
    let count = |kind: &str| {
        entities
            .values()
            .filter(|e| {
                e.strip_prefix(kind)
                    .is_some_and(|r| r.trim_start().starts_with('('))
            })
            .count()
    };
    if (
        count("MANIFOLD_SOLID_BREP"),
        count("ADVANCED_FACE"),
        count("EDGE_CURVE"),
        count("VERTEX_POINT"),
    ) != (1, 6, 12, 8)
    {
        return None;
    }
    let mut points = Vec::new();
    for entity in entities.values().filter(|e| e.starts_with("VERTEX_POINT")) {
        let args = step_args(entity, "VERTEX_POINT")?;
        let point = entities.get(&step_ref(args.get(1)?)?)?;
        points.push(step_xyz(point, "CARTESIAN_POINT")?);
    }
    let mut found = std::collections::BTreeSet::new();
    for point in &points {
        let mut corner = [false; 3];
        for (axis, high) in corner.iter_mut().enumerate() {
            let value = |p: &[f64; 3]| p.get(axis).copied();
            let here = value(point)?;
            let all = || points.iter().filter_map(value);
            let lo = all().fold(f64::INFINITY, f64::min);
            let hi = all().fold(f64::NEG_INFINITY, f64::max);
            *high = here > hi - SAME;
            if hi - lo <= SAME || !(*high || here < lo + SAME) {
                return None;
            }
        }
        found.insert(corner);
    }
    (found.len() == 8).then_some(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::step_is_box;
    use board_model::{Contour, Point, Segment};
    use board_step::{Axis, Solid};

    fn prism(corners: &[(f64, f64)]) -> Vec<u8> {
        let point = |i: usize| {
            let (x, y) = corners[i % corners.len()];
            Point { x, y }
        };
        let solid = Solid {
            outline: Contour {
                segments: (0..corners.len())
                    .map(|i| Segment::Line {
                        from: point(i),
                        to: point(i + 1),
                    })
                    .collect(),
            },
            openings: Vec::new(),
            axis: Axis::Z,
            from: 0.0,
            to: 1.0,
        };
        let step = board_step::solids(&[solid], "part", "Part").unwrap();
        step.text.into_bytes()
    }

    #[test]
    fn only_a_box_parallel_to_the_axes_is_a_box() {
        assert!(step_is_box(&prism(&[
            (0., 0.),
            (4., 0.),
            (4., 3.),
            (0., 3.)
        ])));
        assert!(!step_is_box(&prism(&[
            (0., 0.),
            (4., 0.),
            (5., 3.),
            (1., 3.)
        ])));
        assert!(!step_is_box(&prism(&[(0., 0.), (4., 0.), (4., 3.)])));
        assert!(!step_is_box(b"ISO-10303-21;"));
    }
}
