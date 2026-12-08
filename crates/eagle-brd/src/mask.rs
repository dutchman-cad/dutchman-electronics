//! Stop rules observed in the pinned public boards, not a CAM rule evaluator.
use super::*;
use copper::Attrs;
pub(super) struct Rules {
    limit: Option<f64>,
}
impl Rules {
    pub(super) fn new(a: &Attrs, out: &mut ReadOutcome) -> Self {
        let length = |k: &str| a.get(k).and_then(|v| copper::rule_length(v).ok());
        let frame = a.get("mvStopFrame").and_then(|v| num(v).ok());
        let lo = length("mlMinStopFrame");
        let hi = length("mlMaxStopFrame");
        match (frame, lo, hi) {
            (Some(r), Some(lo), Some(hi)) if r >= 0.0 && lo >= 0.0 && hi == lo && hi <= 10.0 => {
                out.board.solder_mask_expansion = Some(lo);
                note(&mut out.notes, Severity::Info, "1 stop-frame rule assumption: equal saved minimum and maximum decide the expansion; the multiplier's reference dimension is unmeasured");
            }
            _ => note(&mut out.notes, Severity::Dropped, "1 unavailable or unmeasured stop-frame rule: missing, negative, oversized or unequal bounds; no expansion invented"),
        }
        let limit = length("mlViaStopLimit").filter(|v| *v >= 0.0 && *v <= 100_000.0);
        if limit.is_none() {
            note(
                &mut out.notes,
                Severity::Dropped,
                "1 missing or invalid via-stop limit; via tenting unknown",
            );
        }
        Self { limit }
    }
    pub(super) fn via(&self, drill: f64) -> Option<bool> {
        self.limit.map(|limit| drill <= limit)
    }
}

// Keep one saved shape as one opening, including its stroked polygon boundary.
// Circular boundaries are tessellated only when several pieces need a Boolean union.
pub(super) fn unite(parts: Vec<MaskOpening>) -> Result<Vec<MaskOpening>, ReadError> {
    use geo::{LineString, Polygon};
    if parts.len() <= 1 {
        return Ok(parts);
    }
    let side = parts
        .first()
        .map(|p| p.side)
        .ok_or_else(|| invalid("mask side"))?;
    let mut work = 0usize;
    let mut ring = |c: Contour| -> Result<LineString, ReadError> {
        let mut points = Vec::new();
        for segment in c.segments {
            match segment {
                Segment::Line { from, .. } => points.push((from.x, from.y)),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let sweep = segment.sweep_deg().ok_or_else(|| invalid("mask sweep"))?;
                    // Sagitta at most 0.001 mm; cap work before conversion to an integer.
                    let step = if radius <= 0.001 {
                        90.0
                    } else {
                        (2.0 * (1.0 - 0.001 / radius).acos())
                            .to_degrees()
                            .max(0.001)
                    };
                    let count = (sweep.abs() / step).ceil().max(1.0);
                    if count > 200_000.0 {
                        return Err(invalid("mask tessellation limit"));
                    }
                    let count = count as u32;
                    for i in 0..count {
                        let a = (start_deg + sweep * f64::from(i) / f64::from(count)).to_radians();
                        points.push((center.x + radius * a.cos(), center.y + radius * a.sin()));
                    }
                }
            }
            work = work.saturating_add(points.len());
            if work > 400_000 {
                return Err(invalid("mask union limit"));
            }
        }
        if let Some(first) = points.first().copied() {
            points.push(first);
        }
        Ok(LineString::from(points))
    };
    let mut polygons = Vec::new();
    for part in parts {
        let outer = ring(part.contour)?;
        let holes = part
            .holes
            .into_iter()
            .map(&mut ring)
            .collect::<Result<Vec<_>, _>>()?;
        polygons.push(Polygon::new(outer, holes));
    }
    let merged = geo::unary_union(&polygons);
    let contour = |r: &LineString| Contour {
        segments: r
            .0
            .windows(2)
            .filter_map(|p| p.first().zip(p.get(1)))
            .map(|(a, b)| Segment::Line {
                from: Point { x: a.x, y: a.y },
                to: Point { x: b.x, y: b.y },
            })
            .collect(),
    };
    Ok(merged
        .0
        .into_iter()
        .map(|p| MaskOpening {
            side,
            contour: contour(p.exterior()),
            holes: p.interiors().iter().map(contour).collect(),
        })
        .collect())
}
