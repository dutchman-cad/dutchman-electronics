use crate::{Contour, Hole, MaskOpening, Point, ReadError, Segment, Side};

impl MaskOpening {
    /// Opens a round-ended stroke. The returned areas are united by the drawing code.
    /// Arc strokes use an annular sector and endpoint discs, including strokes wider
    /// than their diameter. Equal arc angles describe a whole ring.
    pub fn stroke(side: Side, segment: Segment, width: f64) -> Result<Vec<Self>, ReadError> {
        let invalid = || ReadError::Invalid("invalid mask opening stroke".into());
        let finite = |p: Point| p.x.is_finite() && p.y.is_finite();
        if !width.is_finite() || width <= 0.0 || width / 2.0 == 0.0 {
            return Err(invalid());
        }
        let opening = |contour, holes| Self {
            side,
            contour,
            holes,
        };
        let circle = |at, radius| {
            Hole::Round {
                diameter: 2.0 * radius,
            }
            .outline(at, 0.0)
        };
        let half = width / 2.0;
        match segment {
            Segment::Line { from, to } => {
                let dx = to.x - from.x;
                let dy = to.y - from.y;
                let length = dx.hypot(dy) + width;
                let center = Point {
                    x: from.x / 2.0 + to.x / 2.0,
                    y: from.y / 2.0 + to.y / 2.0,
                };
                if !finite(from)
                    || !finite(to)
                    || !length.is_finite()
                    || !(center.x.abs() + length).is_finite()
                    || !(center.y.abs() + length).is_finite()
                {
                    return Err(invalid());
                }
                Ok(vec![opening(
                    Hole::Slot {
                        width,
                        length,
                        rotation_deg: dy.atan2(dx).to_degrees(),
                    }
                    .outline(center, 0.0),
                    vec![],
                )])
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let outer = radius + half;
                if !finite(center)
                    || !radius.is_finite()
                    || radius < 0.0
                    || !start_deg.is_finite()
                    || !end_deg.is_finite()
                    || !(end_deg - start_deg).is_finite()
                    || !(2.0 * outer).is_finite()
                    || !(center.x.abs() + outer).is_finite()
                    || !(center.y.abs() + outer).is_finite()
                {
                    return Err(invalid());
                }
                let inner = radius - half;
                let arc = |r, start, end, cw| Segment::Arc {
                    center,
                    radius: r,
                    start_deg: start,
                    end_deg: end,
                    clockwise: cw,
                };
                let sweep = arc(radius, start_deg, end_deg, clockwise)
                    .sweep_deg()
                    .ok_or_else(invalid)?;
                if sweep.abs() == 360.0 {
                    let holes = if inner > 0.0 {
                        vec![circle(center, inner)]
                    } else {
                        vec![]
                    };
                    return Ok(vec![opening(circle(center, outer), holes)]);
                }
                let at = |r: f64, degrees: f64| {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    Point {
                        x: center.x + r * cos,
                        y: center.y + r * sin,
                    }
                };
                let inner = inner.max(0.0);
                let mut segments = vec![
                    arc(outer, start_deg, end_deg, clockwise),
                    Segment::Line {
                        from: at(outer, end_deg),
                        to: at(inner, end_deg),
                    },
                    Segment::Line {
                        from: at(inner, start_deg),
                        to: at(outer, start_deg),
                    },
                ];
                if inner > 0.0 {
                    segments.insert(2, arc(inner, end_deg, start_deg, !clockwise));
                }
                Ok(vec![
                    opening(Contour { segments }, vec![]),
                    opening(circle(at(radius, start_deg), half), vec![]),
                    opening(circle(at(radius, end_deg), half), vec![]),
                ])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_its_width_and_round_ends() {
        let openings = MaskOpening::stroke(
            Side::Bottom,
            Segment::Line {
                from: Point { x: 1.0, y: 2.0 },
                to: Point { x: 6.0, y: 2.0 },
            },
            0.5,
        )
        .unwrap();
        assert_eq!(openings.len(), 1);
        assert_eq!(openings[0].side, Side::Bottom);
        let arcs: Vec<_> = openings[0]
            .contour
            .segments
            .iter()
            .filter_map(|s| match s {
                Segment::Arc { center, radius, .. } => Some((*center, *radius)),
                _ => None,
            })
            .collect();
        assert_eq!(
            arcs,
            vec![
                (Point { x: 6.0, y: 2.0 }, 0.25),
                (Point { x: 1.0, y: 2.0 }, 0.25)
            ]
        );
    }

    #[test]
    fn arcs_keep_their_radius_caps_and_ring_hole() {
        for clockwise in [false, true] {
            for width in [0.5, 4.0, 5.0] {
                let arc = |end_deg| Segment::Arc {
                    center: Point { x: 5.0, y: 5.0 },
                    radius: 2.0,
                    start_deg: 350.0,
                    end_deg,
                    clockwise,
                };
                let parts = MaskOpening::stroke(Side::Top, arc(10.0), width).unwrap();
                assert_eq!(parts.len(), 3);
                assert!(
                    matches!(parts[0].contour.segments[0], Segment::Arc { radius, clockwise: cw, .. } if radius == 2.0 + width / 2.0 && cw == clockwise)
                );
                for cap in &parts[1..] {
                    assert!(cap.contour.segments.iter().all(
                        |s| matches!(s, Segment::Arc { radius, .. } if *radius == width / 2.0)
                    ));
                }
                let ring = MaskOpening::stroke(Side::Top, arc(350.0), width).unwrap();
                assert_eq!(ring.len(), 1);
                assert_eq!(ring[0].holes.len(), usize::from(width < 4.0));
            }
        }
    }

    #[test]
    fn invalid_strokes_are_errors() {
        let line = Segment::Line {
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 1.0, y: 0.0 },
        };
        for width in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(MaskOpening::stroke(Side::Top, line.clone(), width).is_err());
        }
        for radius in [-1.0, f64::NAN, f64::INFINITY] {
            let arc = Segment::Arc {
                center: Point { x: 0.0, y: 0.0 },
                radius,
                start_deg: 0.0,
                end_deg: 90.0,
                clockwise: false,
            };
            assert!(MaskOpening::stroke(Side::Top, arc, 0.5).is_err());
        }
        let overflow = Segment::Line {
            from: Point {
                x: -f64::MAX,
                y: 0.0,
            },
            to: Point {
                x: f64::MAX,
                y: 0.0,
            },
        };
        assert!(MaskOpening::stroke(Side::Top, overflow, 0.5).is_err());
    }
}
