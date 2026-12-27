//! Build drawings directly while preserving the JSON conversion behavior.
use super::n;

/// A drawing of the document. We build it directly: a board has many of these, and going through
/// JSON copies every one twice. A number that is not finite stays as it is, so that the check of
/// the document finds it and only this drawing is left out.
pub(super) fn graphic_of(
    layer: usize,
    geometry: n::GraphicGeometry,
    width: Option<f64>,
) -> n::Graphic {
    n::Graphic {
        name: None,
        attributes: Default::default(),
        source_ref: None,
        locked: None,
        layer: format!("layer-{layer}"),
        geometry,
        stroke: width.map(|width| n::Stroke { width, style: None }),
        filled: Some(width.is_none()),
        owner: None,
    }
}

#[cfg(test)]
mod graphic_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{b, path, region};
    use serde_json::json;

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
            let built = graphic_of(3, geometry.clone(), width);
            assert_eq!(Some(built), through_json(&geometry, width));
        }
    }

    #[test]
    fn the_interval_of_a_curve_is_one_of_its_numbers() {
        let mut path = path(&square(), None);
        path.first_mut().unwrap().interval = Some([0.0, 0.5]);
        let trimmed = n::GraphicGeometry::Path { path };
        let built = graphic_of(3, trimmed.clone(), Some(0.15));
        assert_eq!(Some(built), through_json(&trimmed, Some(0.15)));
    }
}
