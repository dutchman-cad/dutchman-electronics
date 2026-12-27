//! Moving pieces in the component frame. Dimensions and travels are rounded typical values.
use super::{Extra, Standard, StdPad};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub kind: &'static str,
    pub axis: [f64; 3],
    pub through: [f64; 3],
    /// Millimeters for press/slide, degrees for turn; None means unknown travel.
    pub travel: Option<f64>,
    pub typical: bool,
}

impl Motion {
    pub fn new(kind: &'static str, axis: [f64; 3], through: [f64; 3], travel: Option<f64>) -> Self {
        Self {
            kind,
            axis,
            through,
            travel,
            typical: true,
        }
    }
}

/// The old top button already has a separate key. Keep its solids and give it a stable name.
/// The right-angle envelope has no key, so add a typical cap opposite its bracket pins.
pub(crate) fn buttons(mut found: Standard, pads: &[StdPad]) -> Standard {
    if found.package.ends_with("mm push button") {
        for extra in &mut found.extras {
            if extra.name == "key" {
                let b = super::seen_from_above(&extra.solids);
                let z = extra.solids.first().map_or(0.0, |s| s.from);
                extra.name = "cap";
                extra.motion = Some(Motion::new(
                    "press",
                    [0., 0., -1.],
                    [(b.0 + b.2) / 2., (b.1 + b.3) / 2., z],
                    Some(0.25),
                ));
            }
        }
    } else if found.package == "right-angle 6 x 6 mm tactile switch" {
        let signal: Vec<_> = pads
            .iter()
            .filter(|p| (0.7..=1.15).contains(&p.drill))
            .collect();
        let bracket: Vec<_> = pads
            .iter()
            .filter(|p| (1.2..=1.6).contains(&p.drill))
            .collect();
        if let (Some(a), Some(b), Some(tab)) = (signal.first(), signal.last(), bracket.first()) {
            let (x, y) = ((a.x + b.x) / 2., (a.y + b.y) / 2.);
            let along_x = (a.x - b.x).abs() > (a.y - b.y).abs();
            let offset = if along_x { tab.y - y } else { tab.x - x };
            let sign = offset.signum();
            let (axis, cap) = if along_x {
                (
                    [0., sign, 0.],
                    super::boxed(
                        (x - 1.2, x + 1.2),
                        (y - sign * 1.3, y - sign * 0.5),
                        (2.4, 4.8),
                    ),
                )
            } else {
                (
                    [sign, 0., 0.],
                    super::boxed(
                        (x - sign * 1.3, x - sign * 0.5),
                        (y - 1.2, y + 1.2),
                        (2.4, 4.8),
                    ),
                )
            };
            found.extras.push(Extra {
                name: "cap",
                solids: vec![cap],
                look: super::MOLD,
                motion: Some(Motion::new("press", axis, [x, y, 3.6], Some(0.25))),
            });
            found.notes = vec!["We use a typical right-angle housing and cap opposite the bracket pins; the file does not establish the actuator side or travel.".into()];
        }
    }
    found
}
