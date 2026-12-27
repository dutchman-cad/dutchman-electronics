//! The flat top of a chip's own body, when that body is one simple box.

use board_model::{Contour, EmbeddedModel, ModelRef, ModelSource, Placement, Point, Segment};
use board_step::Axis;

use crate::board_data::lens::{self, Drawn};
use crate::model_format::AcceptModels;
use crate::package::Bodies;
use crate::standard::{Recognizer, Standard};

/// Corners this close (mm) are one corner.
const SAME: f64 = 1e-6;
const NOT_A_BOX: &str = "its body is not one simple box";

/// The upper face of a body, in the part's own frame.
#[derive(Debug, PartialEq)]
pub(super) struct Lid {
    pub center: (f64, f64, f64),
    pub size: [f64; 2],
}

fn between([x0, y0]: [f64; 2], [x1, y1]: [f64; 2], z: f64) -> Option<Lid> {
    let lid = Lid {
        center: (x0.midpoint(x1), y0.midpoint(y1), z),
        size: [x1 - x0, y1 - y0],
    };
    let good = [x0, y0, x1, y1, z].iter().all(|v| v.is_finite());
    (good && lid.size.iter().all(|s| *s > SAME)).then_some(lid)
}

/// The rectangle that four straight edges, parallel to the axes once `place` has moved them,
/// close around.
fn rectangle(outline: &Contour, place: impl Fn(Point) -> [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
    let mut edges = Vec::new();
    for segment in &outline.segments {
        let Segment::Line { from, to } = segment else {
            return None;
        };
        edges.push((place(*from), place(*to)));
    }
    let near = |a: f64, b: f64| (a - b).abs() <= SAME;
    let [(a, b), (b1, c), (c1, d), (d1, a1)] = edges.as_slice() else {
        return None;
    };
    let same = |p: &[f64; 2], q: &[f64; 2]| p.iter().zip(q).all(|(a, b)| near(*a, *b));
    if !(same(b, b1) && same(c, c1) && same(d, d1) && same(a, a1)) {
        return None;
    }
    let ([ax, ay], [bx, by], [cx, cy], [dx, dy]) = (*a, *b, *c, *d);
    let flat_first = near(ay, by) && near(bx, cx) && near(cy, dy) && near(dx, ax);
    let steep_first = near(ax, bx) && near(by, cy) && near(cx, dx) && near(dy, ay);
    (flat_first || steep_first).then_some(([ax.min(cx), ay.min(cy)], [ax.max(cx), ay.max(cy)]))
}

fn standard(found: &Standard) -> Option<Lid> {
    let [solid] = found.body.as_slice() else {
        return None;
    };
    if solid.axis != Axis::Z || !solid.openings.is_empty() || !found.extras.is_empty() {
        return None;
    }
    let (lo, hi) = rectangle(&solid.outline, |p| [p.x, p.y])?;
    between(lo, hi, solid.from.max(solid.to))
}

fn model(model: &ModelRef, embedded: &[EmbeddedModel]) -> Option<Lid> {
    let [ox, oy, oz] = model.offset;
    match &model.source {
        ModelSource::Extruded {
            outline, height, ..
        } => {
            let [rx, ry, rz] = model.rotation_deg;
            if rx != 0.0 || ry != 0.0 {
                return None;
            }
            let (s, c) = rz.to_radians().sin_cos();
            let (lo, hi) = rectangle(outline, |p| {
                [p.x * c - p.y * s + ox, p.x * s + p.y * c + oy]
            })?;
            between(lo, hi, height + oz)
        }
        ModelSource::Embedded { id } => {
            let file = embedded.iter().find(|e| &e.id == id)?;
            if !crate::linked::is_step(&file.step) || !crate::linked::step_is_box(&file.step) {
                return None;
            }
            let (lo, hi) = crate::linked::step_box(&file.step)?;
            let [sx, sy, sz] = model.scale;
            let corner =
                |[x, y, z]: [f64; 3]| lens::turned([x * sx, y * sy, z * sz], model.rotation_deg);
            let ([ax, ay, az], [bx, by, bz]) = (corner(lo)?, corner(hi)?);
            between(
                [ax.min(bx) + ox, ay.min(by) + oy],
                [ax.max(bx) + ox, ay.max(by) + oy],
                az.max(bz) + oz,
            )
        }
        ModelSource::Sphere { .. } | ModelSource::External { .. } => None,
    }
}

/// The upper face of the body that the package draws for a part, or why it is not known.
pub(super) fn lid(
    part: &Placement,
    embedded: &[EmbeddedModel],
    recognizer: &Recognizer<'_>,
    how: (Bodies, AcceptModels),
) -> Result<Lid, &'static str> {
    let found = match lens::drawn(part, embedded, recognizer, how)? {
        Drawn::Assumed => return Err(lens::ASSUMED),
        Drawn::Standard(found) => standard(&found),
        Drawn::Models(models) => match models.as_slice() {
            [one] => model(one, embedded),
            _ => None,
        },
    };
    found.ok_or(NOT_A_BOX)
}

#[cfg(all(test, feature = "altium"))]
#[path = "height_tests.rs"]
mod height_tests;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    fn block(corners: &[(f64, f64)], turn: f64) -> ModelRef {
        let point = |i: usize| {
            let (x, y) = corners[i % corners.len()];
            Point { x, y }
        };
        ModelRef {
            scale: [1.0; 3],
            opacity: None,
            name: String::new(),
            source: ModelSource::Extruded {
                outline: Contour {
                    segments: (0..corners.len())
                        .map(|i| Segment::Line {
                            from: point(i),
                            to: point(i + 1),
                        })
                        .collect(),
                },
                standoff: 0.1,
                height: 1.2,
            },
            offset: [1.0, 2.0, 0.5],
            rotation_deg: [0.0, 0.0, turn],
            color: None,
        }
    }

    #[test]
    fn a_block_has_a_lid_only_when_it_is_a_box_along_the_part() {
        let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)];
        let lid = model(&block(&corners, 90.0), &[]).unwrap();
        assert!((lid.size[0] - 2.0).abs() < 1e-9 && (lid.size[1] - 4.0).abs() < 1e-9);
        let (x, y, z) = lid.center;
        assert!((x - 0.0).abs() < 1e-9 && (y - 4.0).abs() < 1e-9 && (z - 1.7).abs() < 1e-9);
        assert_eq!(model(&block(&corners, 30.0), &[]), None);
        let mut tilted = block(&corners, 0.0);
        tilted.rotation_deg[0] = 90.0;
        assert_eq!(model(&tilted, &[]), None);
        // A bow tie has the corners of a box, and a triangle does not.
        let crossed = [(0.0, 0.0), (4.0, 2.0), (4.0, 0.0), (0.0, 2.0)];
        assert_eq!(model(&block(&crossed, 0.0), &[]), None);
        assert_eq!(model(&block(&corners[..3], 0.0), &[]), None);
    }
}
