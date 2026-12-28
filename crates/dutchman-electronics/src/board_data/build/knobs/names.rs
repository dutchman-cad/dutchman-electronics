//! What a part's own names say it is: an encoder, a switch, a relay, or something we hear.
//!
//! We compare whole words. A library's name says nothing about one part, since a library holds
//! other parts too.

use board_model::Placement;

use super::super::controls::{self, Evidence};
use super::super::{part_facts, Facts, Source};
use crate::board_data::connectors::connector_name;
use crate::board_data::detect::letters;
use crate::standard::names_led;

/// Reference letters of parts that only carry the name of a control: a relay's diode, a
/// speaker's connector, a chip that reads an encoder.
const OTHER_PARTS: [&str; 26] = [
    "R", "RN", "RP", "C", "L", "FB", "J", "P", "CN", "CON", "CONN", "X", "TP", "F", "FID", "MH",
    "H", "JP", "SJ", "D", "LED", "Q", "T", "U", "IC", "Y",
];

/// Words that make a part something for a control and not the control itself.
const NOT_THE_PART: [&str; 23] = [
    "amp",
    "amplifier",
    "analog",
    "analogue",
    "card",
    "connector",
    "conn",
    "controller",
    "converter",
    "decoder",
    "driver",
    "header",
    "holder",
    "ic",
    "interface",
    "jack",
    "multiplexer",
    "mux",
    "regulator",
    "socket",
    "terminal",
    "testpad",
    "testpoint",
];

/// Words of a chip that measures a turn.
const ENCODER_CHIP: [&str; 4] = ["chip", "hall", "magnetic", "sensor"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    Encoder,
    Switch,
    Relay,
    Buzzer,
}

#[derive(Default)]
pub(super) struct Description {
    pub family: Evidence<Family>,
    /// `slide`, `toggle`, `dip`, or `rotary`.
    pub kind: Evidence<&'static str>,
    /// `active`, `passive`, or `speaker`.
    pub sound: Evidence<&'static str>,
    /// Whether the names say single pole, single throw, or say something else.
    pub single: Evidence<bool>,
    /// A middle position that joins nothing.
    pub center_off: bool,
    /// An encoder's name also speaks of a switch or a button.
    pub button: bool,
    encoder: bool,
    other: bool,
}

fn is_number(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit())
}

/// "spst", "SPSTx04": how many poles and throws. `Some(true)` is one of each.
fn poles(word: &str) -> Option<bool> {
    let word = word.strip_suffix('x').unwrap_or(word);
    match word {
        "spst" => Some(true),
        "spdt" | "dpst" | "dpdt" => Some(false),
        _ => None,
    }
}

/// The lower-case words of a name. We split at anything but letters and digits, between letters
/// and digits, and where a new capitalized word starts, as in `RotaryEncoder` and `DIPSwitch`.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = chunk.to_ascii_lowercase();
        let stem = lower.trim_end_matches(|c: char| c.is_ascii_digit());
        let joined = match stem {
            "rotaryencoder" => Some(["rotary", "encoder"]),
            "rotaryswitch" => Some(["rotary", "switch"]),
            "slideswitch" => Some(["slide", "switch"]),
            "toggleswitch" => Some(["toggle", "switch"]),
            "dipswitch" => Some(["dip", "switch"]),
            _ => None,
        };
        if let Some(pair) = joined {
            out.extend(pair.map(str::to_string));
            continue;
        }
        let mut word = String::new();
        let mut last: Option<char> = None;
        let mut rest = chunk.chars();
        while let Some(c) = rest.next() {
            let mut after = rest.clone();
            let lower_follows =
                (0..2).all(|_| after.next().is_some_and(|n| n.is_ascii_lowercase()));
            let starts = last.is_some_and(|l| {
                l.is_ascii_digit() != c.is_ascii_digit()
                    || (c.is_ascii_uppercase()
                        && (l.is_ascii_lowercase() || (l.is_ascii_uppercase() && lower_follows)))
            });
            if starts {
                out.push(std::mem::take(&mut word));
            }
            word.push(c.to_ascii_lowercase());
            last = Some(c);
        }
        if !word.is_empty() {
            out.push(word);
        }
    }
    out
}

const SWITCH: [&str; 2] = ["switch", "sw"];
/// The `ftype` that a Circuit JSON file gives a switch.
pub(super) const SWITCH_KIND: &str = "simple_switch";
const PRESS: [&str; 5] = ["switch", "sw", "push", "button", "pushbutton"];

/// The words of a name without its sizes, counts, and poles, which may stand between two words
/// that belong together.
struct Clean<'a>(Vec<&'a str>);

impl<'a> Clean<'a> {
    fn new(raw: &'a [String]) -> Self {
        let skipped = |w: &str| {
            is_number(w)
                || poles(w).is_some()
                || matches!(w, "p" | "sp" | "dp" | "t" | "x" | "way" | "ways")
        };
        Self(
            raw.iter()
                .map(String::as_str)
                .filter(|w| !skipped(w))
                .collect(),
        )
    }

    /// Whether one of `first` stands right before one of `second`.
    fn pair(&self, first: &[&str], second: &[&str]) -> bool {
        self.0
            .windows(2)
            .any(|two| matches!(two, [a, b] if first.contains(a) && second.contains(b)))
    }

    /// Whether the word stands beside "switch".
    fn switch(&self, word: &str) -> bool {
        self.pair(&[word], &SWITCH) || self.pair(&SWITCH, &[word])
    }

    fn is_encoder(&self) -> bool {
        self.pair(&["rotary"], &["encoder"])
            || self.pair(&["encoder"], &["rotary"])
            || self
                .0
                .windows(3)
                .any(|three| matches!(three, ["encoder", "with", press] if PRESS.contains(press)))
    }
}

impl Description {
    fn scan(&mut self, text: &str, source: Source) {
        let raw = words(text);
        let has = |wanted: &[&str]| raw.iter().any(|w| wanted.contains(&w.as_str()));
        self.other |= connector_name(text) || has(&NOT_THE_PART);
        for word in &raw {
            if let Some(single) = poles(word) {
                self.single.add(single, source);
            }
        }
        // "1P2T", "SP3T"
        self.other_throws(&raw, source);
        let clean = Clean::new(&raw);
        if clean.is_encoder() {
            self.family.add(Family::Encoder, source);
            self.encoder = true;
            self.other |= has(&ENCODER_CHIP);
            self.button |= has(&PRESS);
        } else {
            self.scan_switch(&raw, &clean, source);
        }
        if has(&["relay"]) {
            self.family.add(Family::Relay, source);
        }
        if has(&["buzzer", "beeper", "sounder"]) {
            self.family.add(Family::Buzzer, source);
        }
        if has(&["speaker", "loudspeaker"]) {
            self.family.add(Family::Buzzer, source);
            self.sound.add("speaker", source);
            return;
        }
        let mut before = "";
        for (i, word) in raw.iter().enumerate() {
            let after = raw.get(i.saturating_add(1)).map(String::as_str);
            let denied = matches!(before, "not" | "non" | "no");
            match word.as_str() {
                // "active low" speaks of a level.
                "active" if !denied && !matches!(after, Some("low" | "high")) => {
                    self.sound.add("active", source);
                }
                "passive" if !denied => self.sound.add("passive", source),
                _ => {}
            }
            before = word;
        }
    }

    fn other_throws(&mut self, raw: &[String], source: Source) {
        for (i, word) in raw.iter().enumerate() {
            let at = |n: usize| {
                i.checked_add(n)
                    .and_then(|k| raw.get(k))
                    .map(String::as_str)
            };
            if matches!(word.as_str(), "p" | "sp" | "dp")
                && at(1).is_some_and(|n| is_number(n) && n != "1")
                && at(2) == Some("t")
            {
                self.single.add(false, source);
            }
        }
    }

    fn scan_switch(&mut self, raw: &[String], clean: &Clean<'_>, source: Source) {
        let has = |word: &str| raw.iter().any(|w| w == word);
        // "Switch DIP-8" can be a chip that switches, in a package with eight pins.
        let package = raw
            .windows(2)
            .any(|two| matches!(two, [a, b] if a == "dip" && is_number(b)));
        let named_dip = clean.pair(&["dip"], &SWITCH)
            || clean.pair(&["sw"], &["dip"])
            || (!package && clean.pair(&["switch"], &["dip"]));
        let mut kinds = Vec::new();
        if named_dip {
            // Most DIP switches are slid, so "slide" adds nothing.
            kinds.push("dip");
            if ["rotary", "coded", "hex", "bcd"].iter().any(|w| has(w)) {
                kinds.push("rotary");
            }
        } else {
            kinds.extend(["slide", "rotary"].into_iter().filter(|k| clean.switch(k)));
            kinds.extend(has("toggle").then_some("toggle"));
        }
        for kind in kinds {
            self.family.add(Family::Switch, source);
            self.kind.add(kind, source);
        }
        self.center_off |= raw.windows(2).any(
            |two| matches!(two, [a, b] if matches!(a.as_str(), "center" | "centre") && b == "off"),
        ) || raw
            .windows(3)
            .any(|three| matches!(three, [a, b, c] if a == "on" && b == "off" && c == "on"));
    }

    fn read(part: &Placement, facts: &Facts, shared: bool) -> Self {
        let mut d = Self::default();
        d.scan(&part.designator, Source::Layout);
        d.scan(&part.footprint, Source::Layout);
        if part.source_kind == SWITCH_KIND {
            d.family.add(Family::Switch, Source::Layout);
        }
        let found = part_facts(facts, &part.designator);
        let known = || {
            found
                .iter()
                .filter(|_| !shared)
                .filter_map(|(part, source)| part.map(|p| (p, *source)))
        };
        for (found, source) in known() {
            // The first name is the library's.
            for name in found.names.iter().skip(1).chain(&found.symbols) {
                d.scan(name, source);
            }
        }
        // An LED whose value is "RELAY" shows that a relay is on.
        let label = d.family.first.is_none() && names_led(&part.footprint);
        if !label {
            d.scan(&part.comment, Source::Layout);
            for (found, source) in known() {
                if let Some(value) = &found.value {
                    d.scan(value, source);
                }
            }
        }
        d
    }
}

/// What we list the part as, or `None` when it is something else or a button, a jumper, or a test
/// point. An encoder with a push button is an encoder.
pub(super) fn describe(part: &Placement, facts: &Facts, shared: bool) -> Option<Description> {
    if OTHER_PARTS.contains(&letters(&part.designator).as_str()) {
        return None;
    }
    let d = Description::read(part, facts, shared);
    if d.other || d.family.first.is_none() {
        return None;
    }
    (d.encoder || !controls::claims(part, facts, shared)).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Description {
        let mut d = Description::default();
        d.scan(text, Source::Layout);
        d
    }

    fn family(text: &str) -> Option<Family> {
        let d = of(text);
        d.family.known().map(|f| f.0).filter(|_| !d.other)
    }

    #[test]
    fn whole_words_name_a_part() {
        for (text, wanted, kind) in [
            ("RotaryEncoder_Vertical", Family::Encoder, None),
            ("Rotary encoder with switch", Family::Encoder, None),
            ("Encoder with push button", Family::Encoder, None),
            ("SW_Slide_SPDT", Family::Switch, Some("slide")),
            ("SW_SP3T_Slide", Family::Switch, Some("slide")),
            ("SW_DIP_SPSTx04_Slide", Family::Switch, Some("dip")),
            ("DIPSwitch", Family::Switch, Some("dip")),
            ("dipswitch4", Family::Switch, Some("dip")),
            ("DIP-8 switch", Family::Switch, Some("dip")),
            ("Toggle", Family::Switch, Some("toggle")),
            ("Rotary_Switch_1P12T", Family::Switch, Some("rotary")),
            ("RELAY1", Family::Relay, None),
            ("MagneticBuzzer", Family::Buzzer, None),
            ("Sounder", Family::Buzzer, None),
        ] {
            assert_eq!(family(text), Some(wanted), "{text}");
            assert_eq!(of(text).kind.known().map(|k| k.0), kind, "{text}");
        }
    }

    #[test]
    fn near_misses_name_nothing() {
        for text in [
            "SW1",
            "RL3",
            "ENCODER",
            "ENCODER_SW",
            "DIP-8_W7.62mm",
            "Switch DIP-8",
            "Switch regulator",
            "Analog switch, slide",
            "Relay_Connector",
            "SpeakerConnector",
            "Relay driver",
            "Speaker amplifier",
            "Magnetic rotary encoder",
            "Relays_and_more",
            "Slideshow switch",
        ] {
            assert_eq!(family(text), None, "{text}");
        }
    }

    #[test]
    fn poles_and_sounds() {
        assert_eq!(of("SW_SPST").single.known().map(|s| s.0), Some(true));
        assert_eq!(of("SW_DPDT").single.known().map(|s| s.0), Some(false));
        assert_eq!(of("SW_1P2T").single.known().map(|s| s.0), Some(false));
        assert_eq!(
            of("Active buzzer").sound.known().map(|s| s.0),
            Some("active")
        );
        assert!(of("Buzzer, active low").sound.first.is_none());
        assert!(of("Rotary DIP switch").kind.conflict);
        assert!(of("Toggle switch ON-OFF-ON").center_off);
    }
}
