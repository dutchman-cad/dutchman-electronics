//! Tool-measured KiCad STEP stroke preparation; see the controlled CC0 probes.
use super::{finite, polygon, Coord, Geometry, Point, Polygon};
use std::f64::consts::PI;

const ERROR: f64 = 0.005;
const CLEANUP: f64 = 0.003;

fn sides(radius: f64) -> usize {
    let angle = if radius > ERROR {
        2.0 * (1.0 - ERROR / radius).acos()
    } else {
        PI / 2.0
    };
    ((2.0 * PI / angle / 8.0).ceil() * 8.0).clamp(8.0, 4096.0) as usize
}

/// Remove a vertex only when its distance from the replacement segment permits it.
/// Keep the first vertex: the measured cleanup is ordered, not rotation invariant.
fn cleanup(points: &mut Vec<Coord>) {
    let mut index = 1;
    while index < points.len() && points.len() > 3 {
        let Some((&a, &p, &b)) = points
            .get(index - 1)
            .zip(points.get(index))
            .zip(points.get(index + 1).or_else(|| points.first()))
            .map(|((a, p), b)| (a, p, b))
        else {
            break;
        };
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length2 = dx * dx + dy * dy;
        let t = if length2 > 0.0 {
            ((p.x - a.x) * dx + (p.y - a.y) * dy) / length2
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        if (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy) < CLEANUP {
            points.remove(index);
        } else {
            index += 1;
        }
    }
}

/// The controlled pad probe exports a half-step, inscribed drill polygon.
pub(super) fn drill(center: Point, radius: f64) -> Option<Polygon> {
    if !finite(center) || !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let count = sides(radius);
    polygon(
        (0..count)
            .map(|i| {
                let angle = (i as f64 + 0.5) * 2.0 * PI / count as f64;
                Coord {
                    x: center.x + radius * angle.cos(),
                    y: center.y + radius * angle.sin(),
                }
            })
            .collect(),
    )
}

/// KiCad's stroke polygon before any cleanup: both tangent points of each side, and the
/// round caps sampled half a step from them (`sides()` per circle). A zero-length stroke
/// is its own full circle, sampled the same way.
fn raw_points(a: Point, b: Point, width: f64) -> Option<Vec<Coord>> {
    if !(width.is_finite() && width > 0.0 && finite(a) && finite(b)) {
        return None;
    }
    let radius = width / 2.0;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let count = sides(radius);
    let step = 2.0 * PI / count as f64;
    if dx.hypot(dy) < 1e-9 {
        return Some(
            (0..count)
                .map(|k| {
                    let angle = (k as f64 + 0.5) * step;
                    Coord {
                        x: a.x + radius * angle.cos(),
                        y: a.y + radius * angle.sin(),
                    }
                })
                .collect(),
        );
    }
    let heading = dy.atan2(dx);
    let mut points = Vec::new();
    for (center, start) in [(b, heading + PI / 2.0), (a, heading - PI / 2.0)] {
        for k in 0..count / 2 {
            let angle = start - (k as f64 + 0.5) * step;
            points.push(Coord {
                x: center.x + radius * angle.cos(),
                y: center.y + radius * angle.sin(),
            });
        }
        let angle = start - PI;
        points.push(Coord {
            x: center.x + radius * angle.cos(),
            y: center.y + radius * angle.sin(),
        });
        let other = if center == b { a } else { b };
        points.push(Coord {
            x: other.x + radius * angle.cos(),
            y: other.y + radius * angle.sin(),
        });
    }
    Some(points)
}

/// The raw stroke polygon, for strokes that KiCad unites before its STEP writer simplifies
/// the united outline (see `step_outline`).
pub(super) fn raw_stroke(a: Point, b: Point, width: f64) -> Option<Polygon> {
    polygon(raw_points(a, b, width)?)
}

pub(super) fn stroke(geometry: &Geometry, a: Point, b: Point, width: f64) -> Option<Polygon> {
    if !(width.is_finite() && width > 0.0 && finite(a) && finite(b)) {
        return None;
    }
    let radius = width / 2.0;
    if (b.x - a.x).hypot(b.y - a.y) < 1e-9 {
        return geometry.circle(a, radius);
    }
    let mut points = raw_points(a, b, width)?;
    cleanup(&mut points);
    // STEP recovers circles through surviving cap vertices. Follow those circles
    // finely, but retain the straight chords between the two caps.
    let mut ring = Vec::new();
    for i in 0..points.len() {
        let Some((&p, &q)) = points
            .get(i)
            .zip(points.get(i + 1).or_else(|| points.first()))
        else {
            continue;
        };
        ring.push(p);
        for center in [a, b] {
            let on_circle =
                |v: Coord| ((v.x - center.x).hypot(v.y - center.y) - radius).abs() < 1e-8;
            if on_circle(p) && on_circle(q) {
                let start = (p.y - center.y).atan2(p.x - center.x);
                let sweep = ((q.y - center.y).atan2(q.x - center.x) - start).rem_euclid(2.0 * PI)
                    - 2.0 * PI;
                if sweep.abs() < PI {
                    geometry.arc_points(
                        center,
                        radius,
                        start.to_degrees(),
                        sweep.to_degrees(),
                        &mut ring,
                    );
                }
                break;
            }
        }
    }
    polygon(ring)
}

pub(super) fn arc_stroke(
    geometry: &Geometry,
    center: Point,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    width: f64,
) -> Vec<Polygon> {
    if !(finite(center)
        && radius.is_finite()
        && width.is_finite()
        && radius > width / 2.0
        && width > 0.0)
    {
        return geometry.arc_stroke(center, radius, start_deg, end_deg, width);
    }
    let sweep = super::sweep(start_deg, end_deg);
    let (outer, inner) = (radius + width / 2.0, radius - width / 2.0);
    let half_step = PI / sides(inner) as f64;
    let expanded = inner / half_step.cos();
    if sweep >= 360.0 {
        let (Some(o), Some(i)) = (
            geometry.circle(center, outer),
            geometry.circle(center, expanded),
        ) else {
            return Vec::new();
        };
        let mut hole = i.exterior().clone();
        hole.0.reverse();
        return vec![Polygon::new(o.exterior().clone(), vec![hole])];
    }
    if sweep.to_radians() <= 2.0 * half_step {
        return geometry.arc_stroke(center, radius, start_deg, end_deg, width);
    }
    let end = start_deg + sweep;
    let mut ring = Vec::new();
    geometry.arc_points(center, outer, start_deg, sweep, &mut ring);
    let cap_radius = width / 2.0;
    let cap_count =
        ((PI / (1.0 - (ERROR / cap_radius).min(1.0)).acos() / 4.0).ceil() * 4.0).clamp(4.0, 4096.0);
    let cap_step = 360.0 / cap_count;
    // Each exported cap retains the chord adjacent to the outside of the band.
    let end_at = super::turned(center, radius, 0.0, end);
    geometry.arc_points(
        end_at,
        cap_radius,
        end + cap_step,
        180.0 - cap_step,
        &mut ring,
    );
    geometry.arc_points(center, inner, end, 0.0, &mut ring);
    geometry.arc_points(
        center,
        expanded,
        end - half_step.to_degrees(),
        -sweep + 2.0 * half_step.to_degrees(),
        &mut ring,
    );
    geometry.arc_points(center, inner, start_deg, 0.0, &mut ring);
    let start_at = super::turned(center, radius, 0.0, start_deg);
    geometry.arc_points(
        start_at,
        cap_radius,
        start_deg + 180.0,
        180.0 - cap_step,
        &mut ring,
    );
    polygon(ring).into_iter().collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use geo::{Area, BoundingRect};

    #[test]
    fn measured_line_sides_and_areas() {
        let geometry = Geometry {
            chord: 0.00001,
            min_sides: super::super::MIN_CIRCLE_SIDES,
            pad_sides: super::super::MIN_CIRCLE_SIDES,
        };
        for (width, area, height) in [(0.15, 0.760318063, 0.15), (0.2, 1.011929765, 0.196158)] {
            let p = stroke(
                &geometry,
                Point {
                    x: 110.0,
                    y: -110.0,
                },
                Point {
                    x: 115.0,
                    y: -110.0,
                },
                width,
            )
            .unwrap();
            assert!(
                (p.unsigned_area() - area).abs() < 0.0003,
                "width {width}: {}",
                p.unsigned_area()
            );
            assert!((p.bounding_rect().unwrap().height() - height).abs() < 0.000001);
        }
    }

    #[test]
    fn measured_arc_and_circle_ink() {
        let geometry = Geometry {
            chord: 0.00001,
            min_sides: super::super::MIN_CIRCLE_SIDES,
            pad_sides: super::super::MIN_CIRCLE_SIDES,
        };
        for (width, expected) in [(0.15, 1.160149479), (0.2, 1.567041529)] {
            let ink = arc_stroke(
                &geometry,
                Point {
                    x: 110.0,
                    y: -110.0,
                },
                5.0,
                0.0,
                90.0,
                width,
            );
            let area: f64 = ink.iter().map(Area::unsigned_area).sum();
            assert!((area - expected).abs() < 0.001, "width {width}: {area}");
        }
        let ring = arc_stroke(
            &geometry,
            Point {
                x: 110.0,
                y: -110.0,
            },
            1.0,
            0.0,
            360.0,
            0.2,
        );
        let hole = ring.first().unwrap().interiors().first().unwrap();
        let radius = hole
            .0
            .first()
            .map(|p| (p.x - 110.0).hypot(p.y + 110.0))
            .unwrap();
        assert!((radius - 0.904355).abs() < 0.000001);
    }

    #[test]
    fn quarter_arc_keeps_band_and_cap_annotations() {
        // silkscreen.README.txt: radius 3, width 0.2, center (120, -108).
        // Outer radius = 3 + 0.2/2; cap radius = 0.2/2. The inner
        // polygon follows the existing half-step expansion of 3 - 0.2/2.
        let scope = super::super::arcs::Scope::new();
        let geometry = Geometry {
            chord: 0.00001,
            min_sides: super::super::MIN_CIRCLE_SIDES,
            pad_sides: super::super::MIN_CIRCLE_SIDES,
        };
        let ink = arc_stroke(
            &geometry,
            Point {
                x: 120.0,
                y: -108.0,
            },
            3.0,
            0.0,
            90.0,
            0.2,
        );
        let (sources, over) = scope.finish();
        assert!(!over);
        let areas = super::super::areas_with_arcs(&geo::MultiPolygon(ink), Some(&sources));
        let arcs = areas[0]["outer_arcs"].as_array().unwrap();
        assert_eq!(arcs.len(), 4);
        let expected = [
            ([120.0, -108.0], 3.1),
            ([120.0, -108.0], 2.9 / (PI / sides(2.9) as f64).cos()),
            ([123.0, -108.0], 0.1),
            ([120.0, -105.0], 0.1),
        ];
        for (center, radius) in expected {
            assert!(
                arcs.iter().any(|a| {
                    (a["center"][0].as_f64().unwrap() - center[0]).abs() < 1e-6
                        && (a["center"][1].as_f64().unwrap() - center[1]).abs() < 1e-6
                        && (a["radius"].as_f64().unwrap() - radius).abs() < 1e-6
                }),
                "missing circle {center:?}, radius {radius}"
            );
        }
    }

    #[test]
    fn invalid_strokes_produce_no_polygon() {
        let geometry = Geometry {
            chord: 0.0005,
            min_sides: super::super::MIN_CIRCLE_SIDES,
            pad_sides: super::super::MIN_CIRCLE_SIDES,
        };
        let a = Point { x: 0.0, y: 0.0 };
        for width in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(stroke(&geometry, a, a, width).is_none());
        }
    }

    #[test]
    fn chord_counts_change_with_radius() {
        assert_eq!(sides(0.05), 8);
        assert_eq!(sides(0.075), 16);
        assert_eq!(sides(0.1), 16);
        assert_eq!(sides(0.25), 16);
        assert_eq!(sides(0.3), 24);
    }
}
