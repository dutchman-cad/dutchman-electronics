//! Typical chip LED heights shared by the pad-first and named-family rules.

/// A typical height for a plain chip LED of this size, for a board file that gives none. A chip
/// LED is higher than a resistor of the same size. The makers state, for parts without a dome:
///
/// - 0603: 0.6 mm, Vishay TLMS1100 (datasheet rev. 3.7, 2026-07-23, page 1); 0.7 mm, Wuerth
///   Elektronik WL-SMCW "0603 Advance" (<https://we-online.com/katalog/en/WL-SMCW>, read
///   2026-12-26); 0.75 mm, Kingbright APT1608SURCK (datasheet V.22A, 2023-04-08, page 1).
/// - 0805: 0.7 mm, Wuerth WL-SMCW; 0.75 mm, Kingbright APT2012SURCK (V.21A, 2025-03-17, page 1);
///   0.8 mm, ROHM SML-H12V8T (product page, "2.0x1.25 (t=0.8)", read 2026-12-26).
/// - 1206: 0.68 mm, Wuerth WL-SMCW; 0.75 mm, Kingbright APT3216SURCK (V.14A, 2021-03-25, page 1).
///
/// LEDs with a dome or an inner lens are higher, from about 0.95 mm; a footprint does not tell
/// them apart. Other sizes keep the rule's previous height.
pub(super) fn height(size: &str, previous: f64) -> f64 {
    match size {
        "0603" | "1206" => 0.7,
        "0805" => 0.75,
        _ => previous,
    }
}

/// Whether a recognized package is a chip LED, by either rule.
pub(crate) fn is_one(package: &str) -> bool {
    package.ends_with(" chip LED")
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
            ("0805", 2.1, 0.5, 0.85, 0.75),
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
