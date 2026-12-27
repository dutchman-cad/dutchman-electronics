//! Net roles come from whole pin names, never net labels or package pin ordering.
use super::super::knobs::pads::Pads;
use super::super::{part_facts, Facts, Notes, Source};
use super::names::{Claim, Family};
use board_model::circuit::MAX_FACT_BYTES;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn role(family: Family, name: &str) -> Option<&'static str> {
    if name.len() > MAX_FACT_BYTES {
        return None;
    }
    let name = name
        .trim()
        .trim_start_matches("~{")
        .trim_end_matches('}')
        .to_ascii_uppercase();
    if family == Family::Display {
        return Some(match name.as_str() {
            "SCL" | "SCK" | "CLK" | "CLOCK" => "clock",
            "SDA" | "MOSI" | "DATA" | "DIN" => "data",
            "CS" | "SELECT" => "select",
            "RST" | "RESET" => "reset",
            "DC" | "D/C" => "dc",
            "A+" | "LED+" | "BL+" | "LEDA" | "BLA" => "backlight_plus",
            "K-" | "LED-" | "BL-" | "LEDK" | "BLK" => "backlight_minus",
            "LED_R+" | "BL_R+" => "backlight_red",
            "LED_G+" | "BL_G+" => "backlight_green",
            "LED_B+" | "BL_B+" => "backlight_blue",
            "T_SCL" | "T_CLK" => "touch_clock",
            "T_SDA" | "T_MOSI" => "touch_data",
            "T_CS" => "touch_select",
            "T_RST" => "touch_reset",
            "T_IRQ" | "T_INT" => "touch_interrupt",
            _ => return None,
        });
    }
    Some(match name.as_str() {
        "+" | "PLUS" | "M+" | "MOTOR+" => "plus",
        "-" | "MINUS" | "M-" | "MOTOR-" => "minus",
        "A+" => "a_plus",
        "A-" => "a_minus",
        "B+" => "b_plus",
        "B-" => "b_minus",
        "PWM" | "SIGNAL" => "signal",
        "VCC" | "VDD" | "POWER" => "power",
        "GND" | "GROUND" => "ground",
        _ => return None,
    })
}

#[derive(Default)]
pub(super) struct Roles<'a> {
    pub pads: BTreeMap<&'a str, (&'static str, Source)>,
    pub conflict: bool,
    pub bus: Claim<&'static str>,
}
impl<'a> Roles<'a> {
    pub fn read(
        family: Family,
        reference: &str,
        pads: &Pads<'a>,
        facts: &Facts,
        notes: &mut Notes,
    ) -> Self {
        let mut out = Self::default();
        for &number in pads.pins.keys() {
            let mut names = vec![(number, Source::Layout)];
            for (found, source) in part_facts(facts, reference) {
                names.extend(
                    found
                        .and_then(|f| f.pins.get(number))
                        .filter(|p| p.kind != "no_connect")
                        .map(|p| (p.name.as_str(), source)),
                );
            }
            for (name, source) in names {
                if let Some(role) = role(family, name) {
                    out.conflict |= out.pads.entry(number).or_insert((role, source)).0 != role;
                }
            }
        }
        if out.conflict {
            out.pads.clear();
            notes.add(
                "display or actuator pin names contradict each other",
                reference,
            );
            return out;
        }
        // Bus type needs both named pins. A clock name on its own says too little.
        for source in [Source::Layout, Source::Schematic] {
            let found = match source {
                Source::Layout => &facts.layout,
                _ => &facts.schematic,
            };
            let names: Vec<String> = pads
                .pins
                .keys()
                .flat_map(|n| {
                    let pin = found.parts.get(reference).and_then(|f| f.pins.get(*n));
                    std::iter::once(n.to_ascii_uppercase())
                        .chain(pin.map(|p| p.name.to_ascii_uppercase()))
                })
                .collect();
            let has = |w: &str| names.iter().any(|n| n == w);
            if has("SCL") && has("SDA") {
                out.bus.add("i2c", source);
            }
            if has("SCK") && has("MOSI") {
                out.bus.add("spi", source);
            }
        }
        out
    }
    pub fn only(&self, wanted: &str) -> Option<(&'a str, Source)> {
        let mut found = self
            .pads
            .iter()
            .filter(|(_, (r, _))| *r == wanted)
            .map(|(p, (_, s))| (*p, *s));
        let one = found.next()?;
        found.next().is_none().then_some(one)
    }
    pub fn net(&self, wanted: &str, pads: &Pads<'_>) -> Claim<String> {
        let mut out = Claim::default();
        let mut missing = false;
        for (number, (_, source)) in self.pads.iter().filter(|(_, (r, _))| *r == wanted) {
            if let Some(net) = pads.pins.get(number).and_then(|p| p.net) {
                out.add(net.to_string(), *source);
            } else {
                missing = true;
            }
        }
        if missing {
            out.first = None;
        }
        out
    }
    pub fn nets(
        &self,
        wanted: &[&str],
        pads: &Pads<'_>,
        reference: &str,
        notes: &mut Notes,
    ) -> (Value, Value) {
        let mut nets = Map::new();
        let mut from = Map::new();
        for &name in wanted {
            let claim = self.net(name, pads);
            if claim.conflict {
                notes.add(
                    "display or actuator role pins have different nets",
                    reference,
                );
            }
            nets.insert(
                name.strip_prefix("touch_").unwrap_or(name).into(),
                claim.value(),
            );
            from.insert(
                name.strip_prefix("touch_").unwrap_or(name).into(),
                claim.source(),
            );
        }
        (json!(nets), json!(from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_roles_require_whole_names() {
        for (name, wanted) in [
            ("SCL", Some("clock")),
            ("MOSI", Some("data")),
            ("LED+", Some("backlight_plus")),
            ("CSENSE", None),
            ("RESETTING", None),
            ("1", None),
            ("SDA_extra", None),
        ] {
            assert_eq!(role(Family::Display, name), wanted);
        }
        assert_eq!(role(Family::Motor, "A+"), Some("a_plus"));
    }
}
