//! What a pad does, from names that are words. A pad's number counts as a name too, since an Eagle
//! package can call its pads `NO` and `COM`. Numbers alone prove nothing.

use std::collections::BTreeMap;

use board_model::circuit::MAX_FACT_BYTES;

use super::super::{part_facts, Facts, Source};
use super::names::Family;
use super::pads::Pads;

/// A pole's number, when the names count poles: `COM2` has 2.
pub(super) type Pole = Option<u16>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Role {
    A,
    B,
    Common(Pole),
    Open(Pole),
    Closed(Pole),
    /// An end of an encoder's push button, 1 or 2.
    Button(u8),
    /// An end of a coil: 1 or 2, or 0 when both have the same name. `None` for any other coil.
    Coil(Option<u8>),
    Plus,
    Minus,
    /// A mounting tab.
    Tab,
}

fn contact(name: &str) -> Option<Role> {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = name.strip_prefix(base)?;
    let pole = if digits.is_empty() {
        None
    } else {
        Some(digits.parse().ok()?)
    };
    match base {
        "C" | "COM" | "COMMON" => Some(Role::Common(pole)),
        "NO" => Some(Role::Open(pole)),
        "NC" => Some(Role::Closed(pole)),
        _ => None,
    }
}

fn role(family: Family, name: &str) -> Option<Role> {
    if name.len() > MAX_FACT_BYTES {
        return None;
    }
    let name: String = name
        .chars()
        .filter(|c| !matches!(c, '~' | '{' | '}' | '.' | '_') && !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if matches!(base, "MP" | "MOUNT" | "SHIELD") {
        return Some(Role::Tab);
    }
    match family {
        Family::Encoder => match name.as_str() {
            "A" => Some(Role::A),
            "B" => Some(Role::B),
            "C" | "COM" | "COMMON" => Some(Role::Common(None)),
            "S1" | "SW1" => Some(Role::Button(1)),
            "S2" | "SW2" => Some(Role::Button(2)),
            _ => None,
        },
        Family::Switch => contact(&name),
        Family::Relay => match name.strip_prefix("COIL") {
            Some(end) => Some(Role::Coil(match end {
                "" => Some(0),
                "1" | "+" | "P" | "A" => Some(1),
                "2" | "-" | "N" | "B" => Some(2),
                _ => None,
            })),
            None => contact(&name),
        },
        Family::Buzzer => match name.as_str() {
            "+" | "P" | "PLUS" | "POS" | "POSITIVE" => Some(Role::Plus),
            "-" | "N" | "MINUS" | "NEG" | "NEGATIVE" => Some(Role::Minus),
            _ => None,
        },
    }
}

/// The two files that together prove an answer: the schematic when it was needed.
pub(super) fn both(a: Source, b: Source) -> Source {
    if [a, b].contains(&Source::Schematic) {
        Source::Schematic
    } else {
        a
    }
}

/// The pads whose names give a role.
#[derive(Default)]
pub(super) struct Roles<'a> {
    by_pad: BTreeMap<&'a str, (Role, Source)>,
    /// Two names of one pad contradict each other, so no pad has a role.
    pub conflict: bool,
}

impl<'a> Roles<'a> {
    pub(super) fn read(family: Family, reference: &str, pads: &Pads<'a>, facts: &Facts) -> Self {
        let mut out = Self::default();
        for &number in pads.pins.keys() {
            let mut names = vec![(number, Source::Layout)];
            for (found, source) in part_facts(facts, reference) {
                // On a pin with no connection, `NC` says just that.
                let pin = found.and_then(|f| f.pins.get(number));
                names.extend(
                    pin.filter(|p| p.kind != "no_connect")
                        .map(|p| (p.name.as_str(), source)),
                );
            }
            for (name, source) in names {
                let Some(role) = role(family, name) else {
                    continue;
                };
                let known = out.by_pad.entry(number).or_insert((role, source));
                out.conflict |= known.0 != role;
            }
        }
        if out.conflict {
            out.by_pad.clear();
        }
        out
    }

    pub(super) fn get(&self, number: &str) -> Option<(Role, Source)> {
        self.by_pad.get(number).copied()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&'a str, Role, Source)> + '_ {
        self.by_pad
            .iter()
            .map(|(n, (role, source))| (*n, *role, *source))
    }

    /// Each pad with this role.
    pub(super) fn all(&self, role: Role) -> impl Iterator<Item = (&'a str, Source)> + '_ {
        self.iter()
            .filter(move |(_, r, _)| *r == role)
            .map(|(n, _, source)| (n, source))
    }

    /// The one pad with this role.
    pub(super) fn only(&self, role: Role) -> Option<(&'a str, Source)> {
        let mut found = self.all(role);
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }
}

/// One pole's pads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Contact<'a> {
    pub common: Option<&'a str>,
    pub open: Option<&'a str>,
    pub closed: Option<&'a str>,
}

/// The poles that the names give, each with at least two of its pads, and the file that names
/// them. The flag says that pads with a contact's name are left out.
pub(super) fn contacts<'a>(roles: &Roles<'a>) -> (Vec<Contact<'a>>, Option<Source>, bool) {
    let mut poles = BTreeMap::new();
    for (_, role, _) in roles.iter() {
        if let Role::Common(pole) | Role::Open(pole) | Role::Closed(pole) = role {
            poles.insert(pole, ());
        }
    }
    let mut out = Vec::new();
    let mut from: Option<Source> = None;
    let mut missing = false;
    for pole in poles.into_keys() {
        let parts = [Role::Common(pole), Role::Open(pole), Role::Closed(pole)];
        missing |= parts.iter().any(|r| roles.all(*r).count() > 1);
        let found = parts.map(|role| roles.only(role));
        if found.iter().flatten().count() < 2 {
            missing = true;
            continue;
        }
        for (_, source) in found.iter().flatten() {
            from = Some(from.map_or(*source, |f| both(f, *source)));
        }
        let [common, open, closed] = found.map(|pad| pad.map(|(number, _)| number));
        out.push(Contact {
            common,
            open,
            closed,
        });
    }
    (out, from, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_name_a_role() {
        let relay = |name| role(Family::Relay, name);
        assert_eq!(relay("COM"), Some(Role::Common(None)));
        assert_eq!(relay("N.O._2"), Some(Role::Open(Some(2))));
        assert_eq!(relay("NC1"), Some(Role::Closed(Some(1))));
        assert_eq!(relay("Coil+"), Some(Role::Coil(Some(1))));
        assert_eq!(relay("COIL1+"), Some(Role::Coil(None)));
        for name in ["1", "14", "A1", "NOT", "NO99999999", ""] {
            assert_eq!(relay(name), None, "{name}");
        }
        assert_eq!(role(Family::Encoder, "C"), Some(Role::Common(None)));
        assert_eq!(role(Family::Encoder, "SW2"), Some(Role::Button(2)));
        assert_eq!(role(Family::Encoder, "D"), None);
        assert_eq!(role(Family::Buzzer, "-"), Some(Role::Minus));
        assert_eq!(role(Family::Buzzer, "2"), None);
        assert_eq!(role(Family::Switch, "MP1"), Some(Role::Tab));
    }
}
