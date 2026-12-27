//! Conservative source boxes, before allocating any sampled outline or edge index.
use rstar::{Envelope, AABB};

use super::super::{Budget, CHORD_ERROR, MAX_COORDINATE, MAX_ITEMS};
use crate::{Contour, CopperItem, Point, Segment};

const INVALID: &str = "a coordinate is not finite or exceeds 10,000,000 mm";

struct Extent(Option<AABB<[f64; 2]>>);
impl Extent {
    fn point(&mut self, p: Point, reach: f64) -> Result<(), &'static str> {
        if ![p.x, p.y, reach].iter().all(|v| v.is_finite()) || reach < 0.0 {
            return Err(INVALID);
        }
        let bounds = AABB::from_corners([p.x - reach, p.y - reach], [p.x + reach, p.y + reach]);
        if bounds
            .lower()
            .iter()
            .chain(&bounds.upper())
            .any(|v| !v.is_finite())
        {
            return Err(INVALID);
        }
        match &mut self.0 {
            Some(whole) => whole.merge(&bounds),
            None => self.0 = Some(bounds),
        }
        Ok(())
    }
    fn contour(&mut self, c: &Contour, budget: &mut Budget) -> Result<(), &'static str> {
        budget.work(c.segments.len().max(1))?;
        for segment in &c.segments {
            match *segment {
                Segment::Line { from, to } => {
                    self.point(from, 0.0)?;
                    self.point(to, 0.0)?;
                }
                Segment::Arc { center, radius, .. } => self.point(center, radius)?,
            }
        }
        Ok(())
    }
    fn contours(&mut self, contours: &[Contour], budget: &mut Budget) -> Result<(), &'static str> {
        if contours.len() > MAX_ITEMS {
            return Err("more than 200,000 pad shapes");
        }
        for contour in contours {
            self.contour(contour, budget)?;
        }
        Ok(())
    }
}

/// Includes drills, all pad overrides, and the rounding allowed when merging holes.
/// Holes cannot enlarge region copper, so their points need no source box scan.
pub(super) fn bounds(
    item: &CopperItem,
    budget: &mut Budget,
) -> Result<AABB<[f64; 2]>, &'static str> {
    let mut extent = Extent(None);
    match item {
        CopperItem::Region { contour, .. } => extent.contour(contour, budget)?,
        CopperItem::Track {
            from, to, width, ..
        } => {
            extent.point(*from, width / 2.0)?;
            extent.point(*to, width / 2.0)?;
        }
        CopperItem::TrackArc {
            center,
            radius,
            width,
            ..
        } => {
            extent.point(*center, radius + width / 2.0)?;
        }
        CopperItem::Via {
            at,
            diameter,
            drill,
            ..
        } => extent.point(*at, diameter.max(*drill) / 2.0)?,
        CopperItem::Pad {
            at,
            size_x,
            size_y,
            bottom,
            inner,
            hole,
            ..
        } => {
            extent.point(*at, size_x.hypot(*size_y) / 2.0)?;
            if let Some((_, x, y)) = bottom {
                extent.point(*at, x.hypot(*y) / 2.0)?;
            }
            if let Some(hole) = hole {
                extent.point(*at, hole.bounding_diameter() / 2.0)?;
            }
            if inner.len() > 256 {
                return Err("more than 256 inner pad layers");
            }
            for (_, shapes) in inner {
                extent.contours(shapes, budget)?;
            }
        }
        CopperItem::PolygonPad {
            at,
            shapes,
            bottom,
            inner,
            hole,
            ..
        } => {
            extent.contours(shapes, budget)?;
            if let Some(shapes) = bottom {
                extent.contours(shapes, budget)?;
            }
            if inner.len() > 256 {
                return Err("more than 256 inner pad layers");
            }
            for (_, shapes) in inner {
                extent.contours(shapes, budget)?;
            }
            if let Some(hole) = hole {
                extent.point(*at, hole.bounding_diameter() / 2.0)?;
            }
        }
    }
    let bounds = extent.0.unwrap_or_else(world);
    let [x0, y0] = bounds.lower();
    let [x1, y1] = bounds.upper();
    // A conservative box also covers the maximum movement from hole merging.
    Ok(AABB::from_corners(
        [x0 - CHORD_ERROR, y0 - CHORD_ERROR],
        [x1 + CHORD_ERROR, y1 + CHORD_ERROR],
    ))
}

pub(super) fn world() -> AABB<[f64; 2]> {
    AABB::from_corners([-MAX_COORDINATE; 2], [MAX_COORDINATE; 2])
}
