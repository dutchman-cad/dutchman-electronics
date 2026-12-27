//! How many detents and pulses one turn of an encoder has, when a value or a field of the part
//! says so in words: "24 detents", "12 pulses per turn", or a field `Detents` with `24` in it.

use board_model::Placement;

use super::super::controls::Evidence;
use super::super::{part_facts, Facts, Source};

/// More than any knob has; a larger number means something else.
const MOST: u32 = 100_000;

#[derive(Default)]
pub(super) struct Turns {
    pub detents: Evidence<u32>,
    pub pulses: Evidence<u32>,
}

#[derive(Clone, Copy)]
enum Unit {
    Detents,
    Pulses,
}

fn unit(word: &str) -> Option<Unit> {
    match word {
        "detent" | "detents" => Some(Unit::Detents),
        "pulse" | "pulses" | "ppr" => Some(Unit::Pulses),
        _ => None,
    }
}

fn is_turn(word: &str) -> bool {
    matches!(
        word,
        "turn" | "rev" | "revolution" | "rotation" | "round" | "360"
    )
}

/// A word or a number with what stands in front of it, up to the word before.
struct Token {
    text: String,
    gap: String,
    /// A letter touches it: the 11 of `EC11`.
    glued: bool,
}

impl Token {
    fn is_number(&self) -> bool {
        self.text.starts_with(|c: char| c.is_ascii_digit())
    }

    fn number(&self) -> Option<u32> {
        let number = self.text.parse().ok()?;
        (1..=MOST).contains(&number).then_some(number)
    }
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut gap = String::new();
    let mut open = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let digit = c.is_ascii_digit();
        let last = out.last().filter(|_| open);
        // "0.5" and "1,000" stay one number, which is no whole one.
        let inside = matches!(c, '.' | ',')
            && last.is_some_and(Token::is_number)
            && chars.peek().is_some_and(char::is_ascii_digit);
        if !c.is_alphanumeric() && !inside {
            open = false;
            gap.push(c);
            continue;
        }
        let same = inside || last.is_some_and(|t| t.is_number() == digit);
        if let Some(token) = out.last_mut().filter(|_| same) {
            token.text.extend(c.to_lowercase());
        } else {
            out.push(Token {
                text: c.to_lowercase().collect(),
                gap: std::mem::take(&mut gap),
                glued: open,
            });
            open = true;
        }
    }
    out
}

impl Turns {
    fn add(&mut self, unit: Unit, number: u32, source: Source) {
        match unit {
            Unit::Detents => self.detents.add(number, source),
            Unit::Pulses => self.pulses.add(number, source),
        }
    }

    fn scan(&mut self, text: &str, source: Source) {
        let tokens = tokens(text);
        for (i, token) in tokens.iter().enumerate() {
            let after = |n: usize| i.checked_add(n).and_then(|k| tokens.get(k));
            let before = |n: usize| i.checked_sub(n).and_then(|k| tokens.get(k));
            let (Some(number), Some(word)) = (token.number(), after(1)) else {
                continue;
            };
            let Some(unit) = unit(&word.text) else {
                continue;
            };
            // "12/24", "12-24", "12 or 24": which of them holds is not said.
            let alone = |t: Option<&Token>| t.is_some_and(|t| t.is_number() && !t.glued);
            let joined = before(1).is_some_and(|t| matches!(t.text.as_str(), "or" | "to" | "and"));
            let several = alone(before(1)) || (joined && alone(before(2)));
            let starts = token.gap.chars().next_back().is_none_or(|c| {
                c.is_whitespace() || matches!(c, '(' | '[' | ':' | '=' | ';' | ',')
            });
            let next = word.gap.chars().all(|c| c.is_whitespace() || c == '-');
            // "24 pulses per second" and "24 pulses/s" count something else.
            let per_turn = match after(2) {
                Some(t) if t.text == "per" => after(3).is_some_and(|t| is_turn(&t.text)),
                Some(t) if t.gap.contains('/') => is_turn(&t.text) || t.is_number(),
                _ => true,
            };
            if !several && !token.glued && starts && next && per_turn {
                self.add(unit, number, source);
            }
        }
    }

    fn field(&mut self, name: &str, value: &str, source: Source) {
        let words = tokens(name);
        let mut names = words
            .iter()
            .map(|t| t.text.as_str())
            .filter(|w| !is_turn(w) && !matches!(*w, "per" | "number" | "of" | "count"));
        let named = match (names.next(), names.next()) {
            (Some(word), None) => unit(word),
            _ => None,
        };
        let number = value.trim().parse().ok().filter(|n| (1..=MOST).contains(n));
        match named.zip(number) {
            Some((unit, number)) => self.add(unit, number, source),
            None => self.scan(value, source),
        }
    }

    /// The board's value and fields, then the schematic's.
    pub(super) fn read(part: &Placement, facts: &Facts, shared: bool) -> Self {
        let mut out = Self::default();
        out.scan(&part.comment, Source::Layout);
        for (name, value) in &part.properties {
            out.field(name, value, Source::Layout);
        }
        if shared {
            return out;
        }
        for (found, source) in part_facts(facts, &part.designator) {
            let Some(found) = found else { continue };
            if let Some(value) = &found.value {
                out.scan(value, source);
            }
            for (name, value) in &found.fields {
                out.field(name, value, source);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> (Option<u32>, Option<u32>) {
        let mut turns = Turns::default();
        turns.scan(text, Source::Layout);
        (
            turns.detents.known().map(|d| d.0),
            turns.pulses.known().map(|p| p.0),
        )
    }

    #[test]
    fn numbers_need_their_words() {
        assert_eq!(of("24 detents, 12 pulses per turn"), (Some(24), Some(12)));
        assert_eq!(of("EC11 20-detent"), (Some(20), None));
        assert_eq!(of("15PPR"), (None, Some(15)));
        assert_eq!(of("24 pulses/20 detents"), (None, Some(24)));
        for text in [
            "24",
            "EC11-24",
            "24P",
            "12/24 pulses",
            "12 or 24 pulses",
            "12-24 pulses",
            "0.5 pulses",
            "24 pulses per second",
            "24 pulses/s",
            "24 V. Pulses",
            "0 detents",
            "99999999999 detents",
        ] {
            assert_eq!(of(text), (None, None), "{text}");
        }
        assert_eq!(of("24 detents or 30 detents"), (None, None));
    }

    #[test]
    fn a_field_can_name_the_unit() {
        let mut turns = Turns::default();
        turns.field("Detents per turn", " 24 ", Source::Schematic);
        turns.field("Detent angle", "15", Source::Schematic);
        turns.field("PPR", "12", Source::Layout);
        assert_eq!(turns.detents.known(), Some((24, Source::Schematic)));
        assert_eq!(turns.pulses.known(), Some((12, Source::Layout)));
    }
}
