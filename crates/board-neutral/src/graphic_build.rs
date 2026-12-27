//! Build drawings directly while preserving the JSON conversion behavior.
use super::{invalid, n};
use dutchman_board_core::Refusal;
use serde_json::json;

/// A drawing of the document. We build it directly: a board has many of these, and going through
/// JSON copies every one twice. A number that is not finite still goes that way, so that it is
/// refused with the same words.
pub(super) fn graphic_of(
    layer: usize,
    geometry: n::GraphicGeometry,
    width: Option<f64>,
) -> Result<n::Graphic, Refusal> {
    let layer = format!("layer-{layer}");
    if width.is_some_and(|w| !w.is_finite()) || !finite(&geometry) {
        return serde_json::from_value(json!({"attributes":{},"layer":layer,"geometry":geometry,"stroke":width.map(|w| json!({"width":w})),"filled":width.is_none()}))
            .map_err(invalid);
    }
    Ok(n::Graphic {
        name: None,
        attributes: Default::default(),
        source_ref: None,
        locked: None,
        layer,
        geometry,
        stroke: width.map(|width| n::Stroke { width, style: None }),
        filled: Some(width.is_none()),
        owner: None,
    })
}
/// Whether every number of the lines and arcs of a drawing is finite. Other curves answer `false`.
fn finite(geometry: &n::GraphicGeometry) -> bool {
    let point = |p: n::Point| p.x.is_finite() && p.y.is_finite();
    let curve = |u: &n::CurveUse| {
        let trimmed = u.interval.iter().flatten().all(|t| t.is_finite());
        trimmed
            && match u.curve {
                n::Curve::Line { start, end } => point(start) && point(end),
                n::Curve::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep,
                } => point(center) && [radius, start_angle, sweep].iter().all(|v| v.is_finite()),
                _ => false,
            }
    };
    match geometry {
        n::GraphicGeometry::Path { path } => path.iter().all(curve),
        n::GraphicGeometry::Area { region } => {
            region.outer.iter().all(curve) && region.holes.iter().flatten().all(curve)
        }
    }
}
#[cfg(test)]
mod graphic_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{b, path, region};

    fn through_json(geometry: &n::GraphicGeometry, width: Option<f64>) -> Option<n::Graphic> {
        serde_json::from_value(json!({"attributes":{},"layer":"layer-3","geometry":geometry,"stroke":width.map(|w| json!({"width":w})),"filled":width.is_none()})).ok()
    }

    fn square() -> b::Contour {
        let at = |x, y| b::Point { x, y };
        let corners = [at(0.0, 0.0), at(2.0, 0.0), at(2.0, 1.5), at(0.0, 1.5)];
        b::Contour {
            segments: (0..4)
                .filter_map(|i| {
                    Some(b::Segment::Line {
                        from: *corners.get(i)?,
                        to: *corners.get((i + 1) % 4)?,
                    })
                })
                .collect(),
        }
    }

    #[test]
    fn a_drawing_built_directly_is_the_one_json_gives() {
        let line = n::GraphicGeometry::Path {
            path: path(&square(), None),
        };
        let area = n::GraphicGeometry::Area {
            region: region(&square(), &[square()]),
        };
        for (geometry, width) in [(line, Some(0.15)), (area, None)] {
            let built = graphic_of(3, geometry.clone(), width).unwrap();
            assert_eq!(Some(built), through_json(&geometry, width));
        }
    }

    #[test]
    fn a_drawing_with_a_number_that_is_not_finite_is_refused() {
        let line = n::GraphicGeometry::Path {
            path: path(&square(), None),
        };
        assert!(graphic_of(3, line, Some(f64::NAN)).is_err());
    }

    #[test]
    fn the_interval_of_a_curve_is_one_of_its_numbers() {
        let trimmed = |end: f64| {
            let mut path = path(&square(), None);
            path.first_mut().unwrap().interval = Some([0.0, end]);
            n::GraphicGeometry::Path { path }
        };
        let built = graphic_of(3, trimmed(0.5), Some(0.15)).unwrap();
        assert_eq!(Some(built), through_json(&trimmed(0.5), Some(0.15)));
        assert!(graphic_of(3, trimmed(f64::NAN), Some(0.15)).is_err());
    }
}
