//! Whether a part is an LED, and what its names and values say of it. Nothing here is guessed:
//! each answer comes from a word that a file writes.

use std::collections::BTreeSet;

use super::{LedColor, Lens};

/// The words of a part that could say what it is, and which file each comes from.
#[derive(Debug, Default)]
pub(super) struct Words<'a> {
    /// Footprint, library, symbol, and device names.
    pub names: Vec<&'a str>,
    /// Value texts.
    pub values: Vec<&'a str>,
    /// The values of fields whose name says color.
    pub colors: Vec<&'a str>,
}

/// The letters that a reference starts with, in upper case.
pub(super) fn letters(reference: &str) -> String {
    reference
        .trim()
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// The words of a text in lower case: split at anything that is not a letter or a digit, and
/// between a letter and a digit.
pub(super) fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        let boundary = !c.is_ascii_alphanumeric()
            || word
                .chars()
                .next_back()
                .is_some_and(|last| last.is_ascii_digit() != c.is_ascii_digit());
        if boundary && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        if c.is_ascii_alphanumeric() {
            word.push(c.to_ascii_lowercase());
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// A color word, spelled out or in the usual three letters.
pub(super) fn color_word(word: &str) -> Option<LedColor> {
    Some(match word {
        "red" => LedColor::Red,
        "orange" | "org" | "orn" => LedColor::Orange,
        "amber" | "amb" => LedColor::Amber,
        "yellow" | "yel" | "ylw" => LedColor::Yellow,
        "green" | "grn" => LedColor::Green,
        "blue" | "blu" => LedColor::Blue,
        "purple" => LedColor::Purple,
        "pink" => LedColor::Pink,
        "white" | "wht" => LedColor::White,
        _ => return None,
    })
}

/// The colors that one text names.
fn colors_of(text: &str) -> BTreeSet<LedColor> {
    let mut out = BTreeSet::new();
    for word in words(text) {
        // "LEDRED" and "REDLED" are written too.
        let word = word.strip_prefix("led").unwrap_or(&word);
        let word = word.strip_suffix("led").unwrap_or(word);
        if word == "rgb" || word == "rgbw" {
            out.extend([LedColor::Red, LedColor::Green, LedColor::Blue]);
            if word == "rgbw" {
                out.insert(LedColor::White);
            }
        }
        out.extend(color_word(word));
    }
    out
}

/// What the colors of a part's texts add up to.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Colors {
    /// No text names a color.
    None,
    /// Every text that names colors names these.
    Named(BTreeSet<LedColor>),
    /// Two texts name different colors.
    Disagree,
}

pub(super) fn colors(words: &Words<'_>) -> Colors {
    let mut found: Option<BTreeSet<LedColor>> = None;
    let texts = words.names.iter().chain(&words.values).chain(&words.colors);
    for text in texts {
        let here = colors_of(text);
        if here.is_empty() {
            continue;
        }
        match &found {
            Some(before) if *before != here => return Colors::Disagree,
            Some(_) => {}
            None => found = Some(here),
        }
    }
    found.map_or(Colors::None, Colors::Named)
}

fn is_led_word(word: &str) -> bool {
    word.starts_with("led")
        || ["chipled", "smdled", "smtled", "rgbled", "smartled"]
            .iter()
            .any(|w| word.contains(w))
}

/// Whether the letters "led" of a footprint's name are only the end of another word, as in
/// "filled" or "sealed". The body code looks for them anywhere in a name, so its answer does not
/// count then.
pub(super) fn only_inside_other_words(footprint: &str) -> bool {
    const OTHER: [&str; 6] = [
        "filled",
        "unfilled",
        "sealed",
        "unsealed",
        "controlled",
        "pulled",
    ];
    let mut with = words(footprint)
        .into_iter()
        .filter(|w| w.contains("led"))
        .peekable();
    with.peek().is_some() && with.all(|w| OTHER.contains(&w.as_str()))
}

fn has_led_word(texts: &[&str]) -> bool {
    texts
        .iter()
        .any(|t| words(t).iter().any(|w| is_led_word(w)))
}

/// The protocol of an addressable LED that a name or a value names.
pub(super) fn protocol(words: &Words<'_>) -> Option<&'static str> {
    let mut texts = words.names.iter().chain(&words.values);
    texts.find_map(|text| {
        let compact: String = text
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        ["ws2812", "sk6812"]
            .into_iter()
            .find(|p| compact.contains(p))
    })
}

/// Reference letters of parts that are not LEDs, even when a name says LED: a resistor for an
/// LED, a connector to one.
const NOT_LEDS: [&str; 22] = [
    "R", "RN", "RP", "C", "L", "FB", "J", "P", "CN", "CON", "X", "SW", "S", "TP", "F", "K", "Q",
    "T", "JP", "SJ", "FID", "MH",
];

/// The most pads an LED has here; a display of many segments is something else.
const MAX_LED_PADS: usize = 8;

/// Whether a part is an LED. `drawn_as_led` is the answer of the code that draws bodies, when it
/// took the part's footprint and pads for an LED package; `pads` is the number of different pad
/// numbers.
pub(super) fn is_led(reference: &str, words: &Words<'_>, drawn_as_led: bool, pads: usize) -> bool {
    let letters = letters(reference);
    let mut every = words.names.iter().chain(&words.values);
    let controls = every.any(|t| {
        self::words(t)
            .iter()
            .any(|w| w.starts_with("driver") || w == "controller" || w == "oled" || w == "lcd")
    });
    if !(2..=MAX_LED_PADS).contains(&pads) || controls || NOT_LEDS.contains(&letters.as_str()) {
        return false;
    }
    if protocol(words).is_some() {
        return true;
    }
    if letters == "U" || letters == "IC" {
        return false;
    }
    let numbered = reference
        .trim()
        .chars()
        .nth(letters.len())
        .is_some_and(|c| c.is_ascii_digit());
    if drawn_as_led || (letters == "LED" && numbered) {
        return true;
    }
    if has_led_word(&words.names) || has_led_word(&words.values) {
        return true;
    }
    // A diode whose whole value is a color.
    letters == "D"
        && words.values.iter().any(|v| {
            let v = self::words(v);
            !v.is_empty() && v.iter().all(|w| color_word(w).is_some())
        })
}

pub(super) fn lens(words: &Words<'_>) -> Lens {
    let (mut clear, mut diffused) = (false, false);
    for text in words.names.iter().chain(&words.values) {
        for word in self::words(text) {
            clear |= word == "clear" || word == "waterclear";
            diffused |= word == "diffused" || word == "diffuse";
        }
    }
    match (clear, diffused) {
        (true, false) => Lens::Clear,
        (false, true) => Lens::Diffused,
        _ => Lens::Unknown,
    }
}

/// Chip sizes and LED packages that footprint names state.
const SIZES: [&str; 14] = [
    "0201", "0402", "0603", "0805", "1204", "1206", "1210", "1608", "2012", "2835", "3014", "3528",
    "5050", "5730",
];

/// The package's name: the size or lamp diameter that the drawn body or the footprint states,
/// else the footprint's name.
pub(super) fn package(footprint: &str, drawn: Option<&str>) -> String {
    let drawn: Vec<&str> = drawn.unwrap_or_default().split(' ').collect();
    match drawn.as_slice() {
        [size, "chip", ..] => return (*size).to_string(),
        [diameter, "mm", "LED"] => return format!("{diameter}mm"),
        _ => {}
    }
    let found = words(footprint);
    if let Some(size) = found.iter().find(|w| SIZES.contains(&w.as_str())) {
        return size.clone();
    }
    let name = words(footprint).join("-");
    if name.is_empty() {
        "led".to_string()
    } else {
        name.chars().take(48).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of<'a>(name: &'a str, value: &'a str) -> Words<'a> {
        Words {
            names: vec![name],
            values: vec![value],
            colors: Vec::new(),
        }
    }

    #[test]
    fn a_plain_diode_reference_is_not_enough() {
        assert!(!is_led("D1", &of("D_0603", "1N4148"), false, 2));
        assert!(is_led("D1", &of("D_0603", "LED"), false, 2));
        assert!(is_led("D1", &of("D_0603", "GREEN"), false, 2));
        assert!(is_led("PWR", &of("CHIPLED_0805", ""), false, 2));
        assert!(!is_led("R1", &of("R_0603", "LED"), false, 2));
        assert!(!is_led("U1", &of("SOIC-8", "LED driver"), false, 8));
        assert!(!is_led("D1", &of("FILLED_SEALED", "BAT54"), false, 2));
        assert!(only_inside_other_words("D_0603_Filled"));
        assert!(!only_inside_other_words("LED_0603_Filled"));
        assert!(!only_inside_other_words("D_0603"));
        assert!(is_led("U3", &of("WS2812B", ""), false, 4));
    }

    #[test]
    fn colors_come_from_words_only() {
        let red = Colors::Named(BTreeSet::from([LedColor::Red]));
        assert_eq!(colors(&of("LED_0603", "LEDRED")), red);
        assert_eq!(colors(&of("LED_0603", "RED0603")), red);
        assert_eq!(colors(&of("LED_0603", "D7")), Colors::None);
        assert_eq!(colors(&of("LED_RED", "GRN")), Colors::Disagree);
        assert_eq!(colors(&of("LED_0603", "Bluetooth")), Colors::None);
    }
}
