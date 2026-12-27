//! Claims made by a part's own words, with no catalog or size-based guesses.
use board_model::circuit::{MAX_FACT_BYTES, MAX_FACT_FIELDS};
use board_model::Placement;
use serde_json::{json, Value};

use super::super::{part_facts, Facts, Notes, Source};
use crate::board_data::connectors::connector_name;
use crate::board_data::detect::letters;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Display,
    Motor,
    Haptic,
}

pub(super) struct Claim<T> {
    pub first: Option<(T, Source)>,
    pub conflict: bool,
}
impl<T> Default for Claim<T> {
    fn default() -> Self {
        Self {
            first: None,
            conflict: false,
        }
    }
}
impl<T: Clone + PartialEq> Claim<T> {
    pub fn add(&mut self, value: T, source: Source) {
        self.conflict |= self.first.get_or_insert((value.clone(), source)).0 != value;
    }
    pub fn known(&self) -> Option<(&T, Source)> {
        self.first
            .as_ref()
            .filter(|_| !self.conflict)
            .map(|(v, s)| (v, *s))
    }
}
pub(super) trait Json {
    fn json(&self) -> Value;
}
impl Json for &'static str {
    fn json(&self) -> Value {
        json!(self)
    }
}
impl Json for String {
    fn json(&self) -> Value {
        json!(self)
    }
}
impl Json for u32 {
    fn json(&self) -> Value {
        json!(self)
    }
}
impl Json for [u32; 2] {
    fn json(&self) -> Value {
        json!(self)
    }
}
impl<T: Clone + PartialEq + Json> Claim<T> {
    pub fn value(&self) -> Value {
        self.known().map_or(Value::Null, |(v, _)| v.json())
    }
    pub fn source(&self) -> Value {
        json!(self.known().map(|(_, s)| s.name()))
    }
}

#[derive(Default)]
pub(super) struct Description {
    pub family: Claim<Family>,
    pub kind: Claim<&'static str>,
    pub tech: Claim<&'static str>,
    pub pixels: Claim<[u32; 2]>,
    pub character: Claim<[u32; 2]>,
    pub digits: Claim<u32>,
    pub controller: Claim<String>,
    pub bus: Claim<&'static str>,
    pub touched: bool,
    pub touch: Claim<&'static str>,
    pub touch_controller: Claim<String>,
    other: bool,
    pub limited: bool,
    ambiguous_size: bool,
}

pub(super) fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}
fn count(word: &str) -> Option<u32> {
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    word.parse().ok().filter(|v| (1..=100_000).contains(v))
}
fn size(word: &str) -> Option<[u32; 2]> {
    let (w, h) = word.split_once('x')?;
    Some([count(w)?, count(h)?])
}
/// Whether a footprint's name says nothing but rows and pins, such as `1X22` or `2X05/90`: a pin
/// header that something plugs into, whatever its value names.
fn pin_header(footprint: &str) -> bool {
    let name = footprint.rsplit(':').next().unwrap_or(footprint);
    let lower = name.trim().to_ascii_lowercase();
    let mut parts = words(&lower).into_iter();
    let rows_and_pins = parts
        .next()
        .and_then(size)
        .is_some_and(|[rows, pins]| rows <= 4 && pins <= 100);
    rows_and_pins && !parts.any(|w| ["display", "screen", "lcd", "oled", "tft"].contains(&w))
}
impl Description {
    fn scan(&mut self, text: &str, from: Source) {
        if text.len() > MAX_FACT_BYTES {
            self.limited = true;
            return;
        }
        let lower = text.to_ascii_lowercase();
        let raw = words(&lower);
        let has = |w: &str| raw.contains(&w);
        self.other |= connector_name(text)
            || [
                "connector",
                "header",
                "socket",
                "plug",
                "driver",
                "controller",
                "chip",
                "ic",
                "interface",
                "adapter",
            ]
            .iter()
            .any(|w| has(w));
        let display = ["display", "screen", "lcd", "oled", "tft", "epaper"]
            .iter()
            .any(|w| has(w))
            || (has("paper") && has("e"));
        let haptic = ["haptic", "haptics", "vibration", "vibrator", "erm", "lra"]
            .iter()
            .any(|w| has(w));
        if display
            || self
                .family
                .known()
                .is_some_and(|(f, _)| *f == Family::Display)
        {
            if display {
                self.family.add(Family::Display, from);
            }
            for (word, kind) in [
                ("graphic", "graphic"),
                ("graphics", "graphic"),
                ("character", "character"),
                ("segment", "segment"),
                ("oled", "graphic"),
                ("tft", "graphic"),
                ("epaper", "graphic"),
            ] {
                if has(word) {
                    self.kind.add(kind, from);
                }
            }
            // TFT describes the LCD technology more precisely when both words occur together.
            for tech in ["lcd", "oled", "tft", "epaper"] {
                if has(tech) && !(tech == "lcd" && has("tft")) {
                    self.tech.add(tech, from);
                }
            }
            if has("e") && has("paper") {
                self.tech.add("epaper", from);
                self.kind.add("graphic", from);
            }
            for word in lower.split(|c: char| {
                c.is_whitespace()
                    || matches!(c, '_' | ':' | '=' | ',' | ';' | '(' | ')' | '[' | ']')
            }) {
                if let Some(pair) = size(word).filter(|_| display) {
                    if has("character") {
                        self.character.add(pair, from);
                    } else if ["graphic", "graphics", "oled", "tft", "epaper", "pixels"]
                        .iter()
                        .any(|w| has(w))
                    {
                        self.pixels.add(pair, from);
                        self.kind.add("graphic", from);
                    } else {
                        self.ambiguous_size = true;
                    }
                } else if display
                    && size(word).is_none()
                    && word.split_once('x').is_some_and(|(w, h)| {
                        w.starts_with(|c: char| c.is_ascii_digit())
                            && h.starts_with(|c: char| c.is_ascii_digit())
                    })
                {
                    self.limited = true;
                }
            }
            for pair in raw.windows(2) {
                if let [n, "digits" | "digit"] = pair {
                    if let Some(n) = count(n) {
                        self.digits.add(n, from);
                    }
                }
            }
            // A stated controller identifier proves no dimensions or pin assignments.
            for token in words(text) {
                if token.eq_ignore_ascii_case("SSD1306") {
                    self.controller.add(token.to_string(), from);
                }
            }
        }
        if haptic {
            self.family.add(Family::Haptic, from);
            for kind in ["erm", "lra"] {
                if has(kind) {
                    self.kind.add(kind, from);
                }
            }
        } else if ["motor", "stepper", "servo"].iter().any(|w| has(w)) {
            self.family.add(Family::Motor, from);
            for kind in ["stepper", "dc", "servo"] {
                if has(kind) {
                    self.kind.add(kind, from);
                }
            }
        }
        if has("dc")
            && self
                .family
                .known()
                .is_some_and(|(family, _)| *family == Family::Motor)
        {
            self.kind.add("dc", from);
        }
        for bus in ["spi", "i2c", "parallel"] {
            if has(bus) {
                self.bus.add(bus, from);
            }
        }
        for kind in ["capacitive", "resistive"] {
            if has(kind) {
                self.touch.add(kind, from);
            }
        }
        self.touched |= has("touch") || has("touchscreen");
    }
    fn field(&mut self, key: &str, value: &str, from: Source) {
        if key.len() > MAX_FACT_BYTES || value.len() > MAX_FACT_BYTES {
            self.limited = true;
            return;
        }
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        // A field explicitly names a controller; the word does not make the module a chip.
        if key == "controller" && !value.is_empty() {
            self.controller.add(value.into(), from);
        } else if key == "touch controller" && !value.is_empty() {
            self.touch_controller.add(value.into(), from);
            self.touched = true;
        } else if key == "digits" {
            if let Some(n) = count(value) {
                self.digits.add(n, from);
            }
        } else {
            self.scan(value, from);
        }
    }
    pub fn read(part: &Placement, facts: &Facts, shared: bool) -> Option<Self> {
        if [
            "J", "P", "CN", "CON", "CONN", "X", "U", "IC", "R", "C", "D", "LED", "Q", "T", "L",
            "FB", "TP",
        ]
        .contains(&letters(&part.designator).as_str())
        {
            return None;
        }
        let mut out = Self::default();
        // A reference alone proves nothing: a part named `LCD` or `X-STEPPER` is mostly the plug
        // for one. It can only say that the part is something else, such as `LCD-CONN`.
        let mut reference = Self::default();
        reference.scan(
            part.designator
                .trim_end_matches(|c: char| c.is_ascii_digit()),
            Source::Layout,
        );
        out.other = reference.other;
        out.limited = reference.limited;
        out.scan(&part.footprint, Source::Layout);
        out.other |= pin_header(&part.footprint);
        out.scan(&part.comment, Source::Layout);
        out.limited |= part.properties.len() > MAX_FACT_FIELDS;
        for (key, value) in part.properties.iter().take(MAX_FACT_FIELDS) {
            out.field(key, value, Source::Layout);
        }
        if !shared {
            for (found, source) in part_facts(facts, &part.designator) {
                let Some(found) = found else { continue };
                for name in found
                    .names
                    .iter()
                    .skip(1)
                    .chain(&found.symbols)
                    .take(MAX_FACT_FIELDS)
                {
                    out.scan(name, source);
                }
                if let Some(value) = &found.value {
                    out.scan(value, source);
                }
                out.limited |= found.fields.len() > MAX_FACT_FIELDS;
                for (key, value) in found.fields.iter().take(MAX_FACT_FIELDS) {
                    out.field(key, value, source);
                }
            }
        }
        (!out.other && out.family.first.is_some()).then_some(out)
    }
    pub fn note(&self, reference: &str, notes: &mut Notes) {
        if self.ambiguous_size {
            notes.add("display dimensions have no proven unit", reference);
        }
        if self.limited {
            notes.add(
                "display or actuator text beyond the size or count limit is left out",
                reference,
            );
        }
        if self.family.conflict
            || self.kind.conflict
            || self.tech.conflict
            || self.pixels.conflict
            || self.character.conflict
            || self.digits.conflict
            || self.controller.conflict
            || self.bus.conflict
            || self.touch.conflict
            || self.touch_controller.conflict
        {
            notes.add(
                "display or actuator claims contradict each other, so those fields are unknown",
                reference,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scan(text: &str) -> Description {
        let mut d = Description::default();
        d.scan(text, Source::Layout);
        d
    }
    #[test]
    fn size_and_kind_need_whole_display_words() {
        for text in [
            "128x64",
            "20x4",
            "motorized",
            "undisplayed",
            "LCDish",
            "stepperish",
        ] {
            assert!(scan(text).family.first.is_none(), "{text}");
        }
        for text in [
            "display connector",
            "motor driver",
            "display controller",
            "vibration driver",
        ] {
            assert!(scan(text).other, "{text}");
        }
        let d = scan("OLED 128x64 SSD1306 I2C");
        assert_eq!(d.pixels.known().map(|(v, _)| *v), Some([128, 64]));
        assert_eq!(d.controller.value(), "SSD1306");
        assert!(scan("OLED 0x64").pixels.first.is_none());
        assert!(scan("OLED 100001x64").pixels.first.is_none());
    }
    #[test]
    fn a_footprint_of_rows_and_pins_is_a_header() {
        for name in ["1X22", "2X05/90", "Pins:2x20", "1x04_P2.54mm"] {
            assert!(pin_header(name), "{name}");
        }
        for name in ["TEXT_LCD", "2X16_LCD", "128X64", "MODULE_1X22", "X4", ""] {
            assert!(!pin_header(name), "{name}");
        }
    }
    #[test]
    fn fields_keep_controller_spelling_and_conflicts() {
        let mut d = scan("LCD display");
        d.field("Controller", "MixedCase42", Source::Schematic);
        assert_eq!(d.controller.value(), "MixedCase42");
        assert_eq!(d.controller.source(), "schematic");
        d.field("Controller", "Different43", Source::Layout);
        assert!(d.controller.value().is_null());
        d.scan(
            &"x".repeat(MAX_FACT_BYTES.saturating_add(1)),
            Source::Layout,
        );
        assert!(d.limited);
    }
}
