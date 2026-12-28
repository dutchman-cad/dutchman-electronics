//! Where the light comes from: the center of the top of the body that the package draws for the
//! part, in the part's own frame.

use board_model::{EmbeddedModel, ModelRef, ModelSource, Placement, Point, Segment, Side};
use board_step::{Axis, Solid};

use crate::model_format::AcceptModels;
use crate::package::Bodies;
use crate::standard::{Recognizer, Standard};

/// The body of one part, as far as we know it.
pub(super) struct Body {
    /// The center of its top, or why we do not know it.
    pub top: Result<(f64, f64, f64), &'static str>,
    /// The unlit color and opacity.
    pub off: Option<(String, f64)>,
}

/// The box around the upright solids of a standard body: the center of its body's pieces, and
/// the height of the highest piece of all.
fn standard_top(found: &Standard) -> Option<(f64, f64, f64)> {
    let upright = |s: &&Solid| s.axis == Axis::Z;
    if !found.body.iter().all(|s| s.axis == Axis::Z) {
        return None;
    }
    let (mut x, mut y) = (
        (f64::INFINITY, f64::NEG_INFINITY),
        (f64::INFINITY, f64::NEG_INFINITY),
    );
    let mut take = |p: Point, r: f64| {
        x = (x.0.min(p.x - r), x.1.max(p.x + r));
        y = (y.0.min(p.y - r), y.1.max(p.y + r));
    };
    for segment in found.body.iter().flat_map(|s| &s.outline.segments) {
        match segment {
            Segment::Line { from, to } => {
                take(*from, 0.0);
                take(*to, 0.0);
            }
            Segment::Arc { center, radius, .. } => take(*center, *radius),
        }
    }
    let extras = found.extras.iter().flat_map(|e| &e.solids);
    let z = found
        .body
        .iter()
        .chain(extras)
        .filter(upright)
        .map(|s| s.from.max(s.to))
        .fold(f64::NEG_INFINITY, f64::max);
    let top = ((x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0, z);
    [top.0, top.1, top.2]
        .iter()
        .all(|v| v.is_finite())
        .then_some(top)
}

/// A point turned about X, then Y, then Z, by whole quarter turns.
pub(super) fn turned(mut p: [f64; 3], degrees: [f64; 3]) -> Option<[f64; 3]> {
    for (axis, angle) in degrees.into_iter().enumerate() {
        let quarters = angle / 90.0;
        if !quarters.is_finite() || (quarters - quarters.round()).abs() > 1e-6 {
            return None;
        }
        for _ in 0..(quarters.round().rem_euclid(4.0) as u8) {
            let [x, y, z] = p;
            p = match axis {
                0 => [x, -z, y],
                1 => [z, y, -x],
                _ => [-y, x, z],
            };
        }
    }
    Some(p)
}

/// The top of a model file's box, or of an extruded body, placed on its part.
fn model_top(model: &ModelRef, embedded: &[EmbeddedModel]) -> Option<(f64, f64, f64)> {
    let [ox, oy, oz] = model.offset;
    match &model.source {
        ModelSource::Extruded {
            outline, height, ..
        } => {
            let [rx, ry, rz] = model.rotation_deg;
            if rx != 0.0 || ry != 0.0 {
                return None;
            }
            let points = outline.segments.iter().flat_map(|s| match s {
                Segment::Line { from, to } => vec![*from, *to],
                Segment::Arc { center, radius, .. } => vec![
                    Point {
                        x: center.x - radius,
                        y: center.y - radius,
                    },
                    Point {
                        x: center.x + radius,
                        y: center.y + radius,
                    },
                ],
            });
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in points {
                lo = [lo[0].min(p.x), lo[1].min(p.y)];
                hi = [hi[0].max(p.x), hi[1].max(p.y)];
            }
            let (x, y) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
            let (s, c) = rz.to_radians().sin_cos();
            Some((x * c - y * s + ox, x * s + y * c + oy, height + oz))
        }
        ModelSource::Sphere { center, z, radius } => {
            let p = turned([center.x, center.y, *z], model.rotation_deg)?;
            Some((p[0] + ox, p[1] + oy, p[2] + radius + oz))
        }
        ModelSource::Embedded { id } => {
            let file = embedded.iter().find(|e| &e.id == id)?;
            if !crate::linked::is_step(&file.step) {
                return None;
            }
            let (lo, hi) = crate::linked::step_box(&file.step)?;
            let [sx, sy, sz] = model.scale;
            let corner =
                |p: [f64; 3]| turned([p[0] * sx, p[1] * sy, p[2] * sz], model.rotation_deg);
            let (a, b) = (corner(lo)?, corner(hi)?);
            Some((
                (a[0] + b[0]) / 2.0 + ox,
                (a[1] + b[1]) / 2.0 + oy,
                a[2].max(b[2]) + oz,
            ))
        }
        ModelSource::External { .. } => None,
    }
}

/// What a package draws for a part.
pub(super) enum Drawn<'a> {
    Standard(Box<Standard>),
    /// A box over the footprint, of an assumed height.
    Assumed,
    /// The part's own models.
    Models(Vec<&'a ModelRef>),
}

/// What we say of [`Drawn::Assumed`].
pub(super) const ASSUMED: &str = "its body is a box over the footprint, of an assumed height";

/// The body that a package draws for a part, chosen as the package writer chooses it, or why
/// there is none.
pub(super) fn drawn<'a>(
    part: &'a Placement,
    embedded: &[EmbeddedModel],
    recognizer: &Recognizer<'_>,
    (bodies, accepted): (Bodies, AcceptModels),
) -> Result<Drawn<'a>, &'static str> {
    if bodies == Bodies::None {
        return Err("the design has no bodies (--bodies none)");
    }
    if part.models_hidden && part.models.is_empty() {
        return Err("the file hides its body");
    }
    let usable = |m: &ModelRef| match &m.source {
        ModelSource::External { .. } => false,
        ModelSource::Embedded { id } => embedded.iter().any(|e| {
            &e.id == id
                && (crate::linked::is_step(&e.step) || accepted.format(&e.name, &e.step).is_some())
        }),
        _ => true,
    };
    let no_file = !part.models.iter().any(usable);
    let extruded = !part.models.is_empty()
        && part
            .models
            .iter()
            .all(|m| matches!(m.source, ModelSource::Extruded { .. }));
    if no_file || (extruded && bodies == Bodies::Standard) {
        if let Some((found, _, _)) = crate::package::standard_body(recognizer, part, extruded) {
            return Ok(Drawn::Standard(Box::new(found)));
        }
        if no_file {
            // The package writer draws a box only for `--bodies standard`, and none for a part
            // without a model that gets no body at all.
            let boxed = bodies == Bodies::Standard
                && !(part.models.is_empty() && recognizer.bare(part).is_some())
                && recognizer.footprint_box(part).is_some();
            return if boxed {
                Ok(Drawn::Assumed)
            } else {
                Err("it has no body")
            };
        }
    }
    Ok(Drawn::Models(
        part.models.iter().filter(|m| usable(m)).collect(),
    ))
}

/// The top and the look of the body that a package draws for a part.
pub(super) fn body(
    part: &Placement,
    embedded: &[EmbeddedModel],
    recognizer: &Recognizer<'_>,
    how: (Bodies, AcceptModels),
) -> Body {
    let models = match drawn(part, embedded, recognizer, how) {
        Err(why) => {
            return Body {
                top: Err(why),
                off: None,
            }
        }
        Ok(Drawn::Standard(found)) => {
            return Body {
                top: standard_top(&found).ok_or("the height of its standard body is not known"),
                off: Some((found.body_look.color.to_string(), 1.0)),
            }
        }
        Ok(Drawn::Assumed) => {
            return Body {
                top: Err(ASSUMED),
                off: Some(("#26262a".to_string(), 1.0)),
            }
        }
        Ok(Drawn::Models(models)) => models,
    };
    let off = part.models.first().and_then(|m| {
        let color = m.color.as_ref()?;
        Some((crate::colors::hex(color), m.opacity.unwrap_or(1.0)))
    });
    let tops: Option<Vec<_>> = models.iter().map(|m| model_top(m, embedded)).collect();
    let top = tops
        .and_then(|tops| tops.into_iter().max_by(|a, b| a.2.total_cmp(&b.2)))
        .ok_or("the height of its 3D model cannot be measured");
    Body { top, off }
}

/// A point of the part's frame on the board, as [`Placement`] describes that frame.
pub(super) fn on_board(part: &Placement, (x, y, z): (f64, f64, f64), planes: [f64; 2]) -> [f64; 3] {
    let [top, bottom] = planes;
    let (y, z) = match part.side {
        Side::Top => (y, top + z),
        Side::Bottom => (-y, bottom - z),
    };
    let (s, c) = part.rotation_deg.to_radians().sin_cos();
    [part.at.x + x * c - y * s, part.at.y + x * s + y * c, z]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use board_model::{Board, Contour, CopperItem, Hole, PadShape};

    fn hole(x: f64) -> CopperItem {
        CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 0,
            at: Point { x, y: 0.0 },
            shape: PadShape::Round,
            size_x: 1.8,
            size_y: 1.8,
            rotation_deg: 0.0,
            hole: Some(Hole::Round { diameter: 0.9 }),
            plated: true,
            owner: Some("D1".into()),
            tented: [None, None],
            mask_expansion: [None, None],
        }
    }

    fn lamp(corners: [(f64, f64); 4], height: f64) -> Placement {
        let point = |(x, y): (f64, f64)| Point { x, y };
        let segments = (0..4).map(|i| Segment::Line {
            from: point(corners[i]),
            to: point(corners[(i + 1) % 4]),
        });
        Placement {
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            designator: "D1".into(),
            footprint: "led_d5.0mm".into(),
            at: Point { x: 0.0, y: 0.0 },
            rotation_deg: 0.0,
            side: Side::Top,
            models: vec![ModelRef {
                scale: [1.0; 3],
                opacity: None,
                name: String::new(),
                source: ModelSource::Extruded {
                    outline: Contour {
                        segments: segments.collect(),
                    },
                    standoff: 0.0,
                    height,
                },
                offset: [0.0; 3],
                rotation_deg: [0.0; 3],
                color: None,
            }],
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    fn top_of(part: &Placement) -> (f64, f64, f64) {
        let board = Board {
            components: vec![part.clone()],
            copper: vec![hole(-1.27), hole(1.27)],
            ..Board::default()
        };
        let recognizer = Recognizer::new(&board);
        let how = (Bodies::Standard, AcceptModels::default());
        body(part, &[], &recognizer, how).top.unwrap()
    }

    /// The lens sits on the body that is written: a family's, when it stands in for a block that
    /// cannot be built or takes the place of one that agrees with it.
    #[test]
    fn the_top_follows_a_family_body_over_a_block() {
        let crossed = lamp([(-2.9, -2.9), (2.9, 2.9), (2.9, -2.9), (-2.9, 2.9)], 2.4);
        assert!((top_of(&crossed).2 - 8.6).abs() < 1e-6);
        let agreeing = lamp([(-2.9, -2.9), (2.9, -2.9), (2.9, 2.9), (-2.9, 2.9)], 8.0);
        assert!((top_of(&agreeing).2 - 8.6).abs() < 1e-6);
    }
}
