//! Adaptive quadratic sampling, adapted from Kurbo 0.11.3 by Raph Levien.
//! Copyright (c) 2018 Raph Levien. MIT license: LICENSE-kurbo.txt.
//! Source: https://github.com/linebender/kurbo (src/quadbez.rs).

use geo::Coord;

fn integral(x: f64) -> f64 {
    const D: f64 = 0.67;
    x / (1.0 - D + (D.powi(4) + 0.25 * x * x).sqrt().sqrt())
}
fn inverse(x: f64) -> f64 {
    const B: f64 = 0.39;
    x * (1.0 - B + (B * B + 0.25 * x * x).sqrt())
}

/// Parameter values of an adaptive polygon, or None for a degenerate parabola.
/// The caller retains its bounded uniform fallback for degenerate curves.
pub(super) fn samples(p0: Coord, p1: Coord, p2: Coord, tolerance: f64) -> Option<Vec<f64>> {
    let a = Coord {
        x: p1.x - p0.x,
        y: p1.y - p0.y,
    };
    let b = Coord {
        x: p2.x - p1.x,
        y: p2.y - p1.y,
    };
    let dd = Coord {
        x: a.x - b.x,
        y: a.y - b.y,
    };
    let cross = (p2.x - p0.x) * dd.y - (p2.y - p0.y) * dd.x;
    let x0 = (a.x * dd.x + a.y * dd.y) / cross;
    let x2 = (b.x * dd.x + b.y * dd.y) / cross;
    let scale = (cross / (dd.x.hypot(dd.y) * (x2 - x0))).abs();
    let (a0, a2) = (integral(x0), integral(x2));
    let sqrt_tol = tolerance.sqrt();
    let sqrt_scale = scale.sqrt();
    let da = (a2 - a0).abs();
    let val = if x0.signum() == x2.signum() {
        da * sqrt_scale
    } else {
        sqrt_tol * da / integral(sqrt_tol / sqrt_scale)
    };
    let n = (0.5 * val / sqrt_tol).ceil().max(1.0);
    let (u0, u2) = (inverse(a0), inverse(a2));
    if !n.is_finite() || n > 256.0 || !(u2 - u0).is_finite() || u2 == u0 {
        return None;
    }
    let n = n as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 1..n {
        let t = (inverse(a0 + (a2 - a0) * i as f64 / n as f64) - u0) / (u2 - u0);
        if !t.is_finite() || !(0.0..=1.0).contains(&t) {
            return None;
        }
        samples.push(t);
    }
    samples.push(1.0);
    Some(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degenerate_and_nonfinite_curves_request_the_bounded_fallback() {
        let point = Coord { x: 0.0, y: 0.0 };
        assert!(samples(point, point, point, 0.5).is_none());
        assert!(samples(
            point,
            Coord {
                x: f64::INFINITY,
                y: 1.0
            },
            point,
            0.5
        )
        .is_none());
    }

    #[test]
    fn a_nominal_hinted_curve_has_three_ordered_steps() {
        let values = samples(
            Coord {
                x: 111.703125,
                y: 70.40625,
            },
            Coord {
                x: 111.703125,
                y: 48.875,
            },
            Coord {
                x: 119.65625,
                y: 37.9375,
            },
            0.5,
        );
        assert!(values.is_some_and(|s| s.len() == 3
            && s.windows(2)
                .all(|w| { w.first().zip(w.get(1)).is_some_and(|(a, b)| a < b) })
            && s.last() == Some(&1.0)));
    }
}
