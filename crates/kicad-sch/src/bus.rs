//! The nets a bus label stands for.
//!
//! The published pages do not describe bus names. Every rule here is what KiCad 10.0.9's netlist
//! showed for labels of our own: a bus with a **global** label makes each member global, so a
//! local label of a member's name loses the `/` in front exactly when it is a member. The forms
//! we tried are in the tests below and in docs/support/kicad-schematic.md.

use std::collections::{BTreeMap, BTreeSet};

/// The most nets one label may stand for.
pub const MAX_MEMBERS: usize = 1024;
/// How many bus aliases may name one another in a row.
const MAX_ALIASES: usize = 8;

/// What a bus label lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Bus {
    /// `D[0..3]`: the net names, lowest number first.
    Vector(Vec<String>),
    /// `USB{DP DM}`: the net names, as listed.
    Group(Vec<Member>),
}

/// One net of a group.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Its name inside the group: `DP`.
    pub bare: String,
    /// The net's name: `USB.DP`, or `DP` in a group without a name.
    pub net: String,
}

impl Bus {
    /// The net names in order.
    pub fn nets(&self) -> Vec<&str> {
        match self {
            Bus::Vector(names) => names.iter().map(String::as_str).collect(),
            Bus::Group(members) => members.iter().map(|m| m.net.as_str()).collect(),
        }
    }
}

/// Reads a label's text (with each `/` already written as `{slash}`) as a bus. `None` when it is
/// an ordinary name.
pub fn parse(text: &str, aliases: &BTreeMap<String, Vec<String>>) -> Option<Bus> {
    if let Some(names) = vector(text) {
        return Some(Bus::Vector(names));
    }
    let (prefix, body) = group(text)?;
    let mut bare = Vec::new();
    for word in words(body)? {
        add_member(word, aliases, 0, &mut bare);
    }
    if bare.is_empty() {
        return None;
    }
    let members = bare
        .into_iter()
        .map(|bare| Member {
            net: if prefix.is_empty() {
                bare.clone()
            } else {
                format!("{prefix}.{bare}")
            },
            bare,
        })
        .collect();
    Some(Bus::Group(members))
}

/// Takes the names of aliases that stand for nothing out of the other aliases. Without them,
/// each alias opened by [`add_member`] gives at least one name, so [`MAX_MEMBERS`] ends the work.
pub fn drop_hollow(aliases: &mut BTreeMap<String, Vec<String>>) {
    // An alias can turn hollow when its last member goes; deeper chains end at `MAX_ALIASES`.
    for _ in 0..MAX_ALIASES {
        let hollow: BTreeSet<String> = aliases
            .iter()
            .filter(|(_, members)| members.is_empty())
            .map(|(name, _)| name.clone())
            .collect();
        for members in aliases.values_mut() {
            members.retain(|m| vector(m).is_some() || !hollow.contains(m));
        }
    }
}

/// One word of a group: a vector, an alias (which may list vectors), or a name.
fn add_member(
    word: &str,
    aliases: &BTreeMap<String, Vec<String>>,
    depth: usize,
    out: &mut Vec<String>,
) {
    if out.len() >= MAX_MEMBERS {
        return;
    }
    if let Some(names) = vector(word) {
        let room = MAX_MEMBERS.saturating_sub(out.len());
        out.extend(names.into_iter().take(room));
        return;
    }
    match aliases.get(word) {
        Some(members) if depth < MAX_ALIASES => {
            for member in members {
                if out.len() >= MAX_MEMBERS {
                    return;
                }
                add_member(member, aliases, depth.saturating_add(1), out);
            }
        }
        _ => out.push(word.to_string()),
    }
}

/// True for the characters that start formatted text before a `{`: `~{overbar}`, `_{low}`, and
/// `^{high}`.
fn is_marker(c: char) -> bool {
    matches!(c, '~' | '_' | '^')
}

/// `PREFIX[FIRST..LAST]SUFFIX`, where the prefix has no space or bracket, a brace only as part of
/// formatted text, and the suffix is made of `P`, `N`, `+`, and `-`.
fn vector(text: &str) -> Option<Vec<String>> {
    let (prefix, rest) = text.split_once('[')?;
    let (range, suffix) = rest.split_once(']')?;
    let mut open = 0usize;
    let mut before = None;
    for c in prefix.chars() {
        match c {
            '{' if before.is_some_and(is_marker) => open = open.saturating_add(1),
            '{' => return None,
            '}' => open = open.checked_sub(1)?,
            c if c.is_whitespace() || c == ']' => return None,
            _ => {}
        }
        before = Some(c);
    }
    for c in suffix.chars() {
        match c {
            '}' => open = open.checked_sub(1)?,
            'P' | 'N' | '+' | '-' => {}
            _ => return None,
        }
    }
    if open != 0 {
        return None;
    }
    let (first, last) = range.split_once("..")?;
    let number = |digits: &str| -> Option<u32> {
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse().ok())?
    };
    let (first, last) = (number(first)?, number(last)?);
    let (low, high) = (first.min(last), first.max(last));
    Some(
        (low..=high)
            .take(MAX_MEMBERS)
            .map(|n| format!("{prefix}{n}{suffix}"))
            .collect(),
    )
}

/// `PREFIX{WORDS}`: the prefix and the words. What follows the closing brace does not count.
fn group(text: &str) -> Option<(&str, &str)> {
    let mut before = None;
    let mut formatted = 0usize;
    let mut start = None;
    for (i, c) in text.char_indices() {
        match c {
            '{' if formatted > 0 || before.is_some_and(is_marker) => {
                formatted = formatted.saturating_add(1);
            }
            '{' => {
                start = Some(i);
                break;
            }
            '}' => formatted = formatted.checked_sub(1)?,
            c if c.is_whitespace() || c == '[' || c == ']' => return None,
            _ => {}
        }
        before = Some(c);
    }
    let start = start?;
    let prefix = text.get(..start)?;
    let after = text.get(start.saturating_add(1)..)?;
    // `{slash}` stands for a slash, and `${NAME}` for a text variable nobody knew.
    if after.starts_with("slash}") || prefix.ends_with('$') {
        return None;
    }
    let mut open = 1usize;
    for (i, c) in after.char_indices() {
        match c {
            '{' => open = open.saturating_add(1),
            '}' => {
                open = open.saturating_sub(1);
                if open == 0 {
                    return Some((prefix, after.get(..i)?));
                }
            }
            _ => {}
        }
    }
    None
}

/// The words of a group, which spaces or commas part. `None` for a group inside a group, which
/// KiCad 10.0.9 does not take for a bus.
fn words(body: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    for word in body.split(|c: char| c.is_whitespace() || c == ',') {
        if word.is_empty() {
            continue;
        }
        let mut before = None;
        let mut rest = word;
        while let Some(c) = rest.chars().next() {
            if c == '{' && !before.is_some_and(is_marker) && !rest.starts_with("{slash}") {
                return None;
            }
            before = Some(c);
            rest = rest.get(c.len_utf8()..)?;
        }
        words.push(word);
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nets(text: &str) -> Vec<String> {
        parse(text, &BTreeMap::new())
            .map(|bus| bus.nets().into_iter().map(String::from).collect())
            .unwrap_or_default()
    }

    #[test]
    fn vectors_as_kicad_lists_them() {
        assert_eq!(nets("D[0..3]"), ["D0", "D1", "D2", "D3"]);
        assert_eq!(nets("D[3..0]"), ["D0", "D1", "D2", "D3"]);
        assert_eq!(nets("D[00..01]"), ["D0", "D1"]);
        assert_eq!(nets("D[0..1]P"), ["D0P", "D1P"]);
        assert_eq!(nets("D[0..1]PN"), ["D0PN", "D1PN"]);
        assert_eq!(nets("D[0..1]+"), ["D0+", "D1+"]);
        assert_eq!(nets("+[0..1]"), ["+0", "+1"]);
        assert_eq!(nets("[0..1]"), ["0", "1"]);
        assert_eq!(nets("A.B[0..1]"), ["A.B0", "A.B1"]);
        assert_eq!(nets("A_[0..1]"), ["A_0", "A_1"]);
        assert_eq!(nets("~{D[0..1]}"), ["~{D0}", "~{D1}"]);
        assert_eq!(nets("^{D[0..1]}"), ["^{D0}", "^{D1}"]);
        assert_eq!(nets("~{D}[0..1]"), ["~{D}0", "~{D}1"]);
    }

    #[test]
    fn groups_as_kicad_lists_them() {
        assert_eq!(nets("{A B}"), ["A", "B"]);
        assert_eq!(nets("{ A  B }"), ["A", "B"]);
        assert_eq!(nets("{A,B}"), ["A", "B"]);
        assert_eq!(nets("USB{DP DM}"), ["USB.DP", "USB.DM"]);
        assert_eq!(nets("P{D[0..1]}"), ["P.D0", "P.D1"]);
        assert_eq!(nets("A{D[0..1]P}"), ["A.D0P", "A.D1P"]);
        assert_eq!(nets("U{A{slash}X B}"), ["U.A{slash}X", "U.B"]);
        assert_eq!(nets("{~{A} B}"), ["~{A}", "B"]);
        assert_eq!(nets("A.{X Y}"), ["A..X", "A..Y"]);
        assert_eq!(nets("{X Y}A"), ["X", "Y"]);
    }

    #[test]
    fn ordinary_names_stay_names() {
        for text in [
            "D0",
            "D[2]",
            "D[0..]",
            "D[-1..1]",
            "D[0...1]",
            "D [0..1]",
            "D[ 0..1 ]",
            "D[0..1] x",
            "D[0..1]A",
            "D[0..1]_N",
            "D[0..1]*",
            "D[0..1]~",
            "D[0..1][0..1]",
            "D(0..1)",
            "D<0..1>",
            "~{D[0..1]",
            "A{slash}[0..1]",
            "A{slash}B",
            "X~{Y}",
            "A_{B C}",
            "{}",
            "{A B",
            "A {X Y}",
            "A[0]{X Y}",
            "A[0..1]{B}",
            "A{B{C D}}",
            "{E[0..1] F{G}}",
            "${D[0..1]}",
            "${NOPE}",
            "",
        ] {
            assert_eq!(parse(text, &BTreeMap::new()), None, "{text}");
        }
    }

    #[test]
    fn aliases_stand_for_their_members() {
        let aliases = BTreeMap::from([
            ("CTRL".to_string(), vec!["RD".to_string(), "A[0..1]".into()]),
            ("LOOP".to_string(), vec!["LOOP".to_string(), "LOOP".into()]),
        ]);
        let listed = |text| parse(text, &aliases).map(|b| b.nets().join(" "));
        assert_eq!(listed("{CTRL X}").as_deref(), Some("RD A0 A1 X"));
        assert_eq!(listed("M{CTRL}").as_deref(), Some("M.RD M.A0 M.A1"));
        assert_eq!(listed("CTRL"), None);
        // An alias of itself ends at the limits.
        assert!(parse("{LOOP}", &aliases).is_some_and(|b| b.nets().len() <= MAX_MEMBERS));
    }

    #[test]
    fn aliases_of_nothing_end() {
        // Eight layers of 1000 entries each, with nothing at the end.
        let mut aliases: BTreeMap<String, Vec<String>> = (0..8)
            .map(|i| (format!("A{i}"), vec![format!("A{}", i + 1); 1000]))
            .collect();
        aliases.insert("A8".into(), Vec::new());
        aliases.insert("REAL".into(), vec!["A8".into(), "X".into()]);
        drop_hollow(&mut aliases);
        assert_eq!(parse("{A0}", &aliases), None);
        let real = parse("{REAL}", &aliases).map(|b| b.nets().join(" "));
        assert_eq!(real.as_deref(), Some("X"));
    }

    #[test]
    fn a_huge_range_is_cut() {
        assert_eq!(nets("D[0..4000000000]").len(), MAX_MEMBERS);
    }
}
