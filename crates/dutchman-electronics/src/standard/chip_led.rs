//! Typical chip LED heights shared by the pad-first and named-family rules.

/// Typical height, rather than the height of a chip resistor. Wuerth Elektronik's WL-SMCW
/// catalog table (https://we-online.com/katalog/en/WL-SMCW) gives 0.7 mm for 0603 and 0805,
/// and 0.68 mm for 1206; VCC's LSM0805 series gives 0.8 mm. We use 0.7 mm for these sizes.
/// Other sizes keep the rule's previous height.
pub(super) fn height(size: &str, previous: f64) -> f64 {
    match size {
        "0603" | "0805" | "1206" => 0.7,
        _ => previous,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::super::{recognize, StdPad};

    #[test]
    fn pad_first_leds_have_their_own_height_and_other_chips_keep_theirs() {
        for (code, pitch, resistor, capacitor, led) in [
            ("0201", 0.66, 0.23, 0.3, 0.23),
            ("0402", 1.0, 0.35, 0.5, 0.35),
            ("0603", 1.6, 0.45, 0.8, 0.7),
            ("0805", 2.1, 0.5, 0.85, 0.7),
            ("1206", 3.2, 0.55, 0.85, 0.7),
        ] {
            for turned in [false, true] {
                let pads = [-pitch / 2.0, pitch / 2.0].map(|at| StdPad {
                    x: if turned { 0.0 } else { at },
                    y: if turned { at } else { 0.0 },
                    w: 0.3,
                    h: 0.3,
                    through: false,
                    drill: 0.0,
                });
                for (reference, name, height) in [
                    ("D1", format!("LED_{code}"), led),
                    ("R1", format!("R_{code}"), resistor),
                    ("C1", format!("C_{code}"), capacitor),
                    ("L1", format!("L_{code}"), resistor),
                ] {
                    let found = recognize(reference, &name, &pads).unwrap();
                    for solid in found.body.iter().chain(&found.leads) {
                        assert!((solid.to - height).abs() < 0.001, "{name}");
                        assert_eq!(solid.from, 0.0);
                    }
                }
            }
        }
    }
}
