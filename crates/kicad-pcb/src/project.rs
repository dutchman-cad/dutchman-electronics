//! The design rules KiCad keeps beside a board, in the project file (`.kicad_pro`, JSON): the net
//! classes with their nets, the board minimums, and the check severities.
//!
//! Every behavior here was seen in KiCad 10.0.9 run as a program, on project files of our own: our
//! test board `k10-project-rules` (its README.txt has the table) and throwaway projects. A net is
//! in a class when `netclass_assignments` names it, when a pattern of `netclass_patterns` matches
//! its whole name, or, in a project whose net settings are version 2, when the class lists it in
//! `nets`. A pattern counts both as a wildcard (`*` and `?`) and as a regular expression.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

/// The most net classes and patterns we take from one project.
const MAX_CLASSES: usize = 1024;
const MAX_PATTERNS: usize = 10_000;

/// The longest pattern we match, in bytes.
const MAX_PATTERN: usize = 512;

/// The most matching steps for all patterns against all nets together.
const MAX_MATCH_WORK: u64 = 400_000_000;

/// The most nets that patterns put in classes, counted for each class: one pattern can put every
/// net of the board in a class, and each entry is a copy of the net's name.
const MAX_MATCHED_NETS: u64 = 1_000_000;

/// The class KiCad puts every net in, beneath any other.
const DEFAULT_CLASS: &str = "Default";

/// The priority KiCad 10.0.9 gives a class that states none.
const UNSTATED_PRIORITY: i32 = -1;

/// One net class. A value the project does not state is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectClass {
    pub name: String,
    pub clearance: Option<f64>,
    pub track_width: Option<f64>,
    pub via_diameter: Option<f64>,
    pub via_drill: Option<f64>,
    pub diff_pair_width: Option<f64>,
    pub diff_pair_gap: Option<f64>,
    /// Of two classes of one net, the one with the lower number wins each value it states, and
    /// with equal numbers the one whose name sorts first. `None` for `Default`, which comes last.
    pub priority: Option<i32>,
    /// The names of the board's nets in this class.
    pub nets: BTreeSet<String>,
}

/// What a project file says about the design rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectRules {
    pub classes: Vec<ProjectClass>,
    /// `board.design_settings.rules`: the minimums, by KiCad's own key, in millimeters (or a
    /// count, for `min_resolved_spokes`).
    pub minimums: BTreeMap<String, Value>,
    /// `board.design_settings.rule_severities`: what each of KiCad's checks reports, `error`,
    /// `warning`, or `ignore`, by KiCad's own name of the check.
    pub severities: BTreeMap<String, String>,
    /// `board.design_settings.zones_allow_external_fillets`: a zone's fillets may add copper
    /// outside its outline, at the corners that point inward (`k10-external-fillets`).
    pub external_fillets: bool,
    /// The project excludes single violations, which we do not read.
    pub exclusions: bool,
    /// What we could not take, one sentence each.
    pub problems: Vec<String>,
}

/// Reads the design rules of a KiCad project file. `nets` are the names of the board's nets.
pub fn project_rules(bytes: &[u8], nets: &BTreeSet<&str>) -> Result<ProjectRules, String> {
    board_model::input_limits::check_json(bytes)
        .map_err(|e| format!("not a KiCad project file: {e}"))?;
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("not a KiCad project file: {e}"))?;
    let root = value
        .as_object()
        .ok_or("not a KiCad project file: not a JSON object")?;
    let mut rules = ProjectRules::default();
    let settings = root
        .get("board")
        .and_then(|board| board.get("design_settings"));
    if let Some(stated) = table(settings, "rules", &mut rules.problems) {
        for (key, value) in stated {
            let minimum = key.starts_with("min_") || key == "solder_mask_to_copper_clearance";
            if !minimum {
                continue;
            }
            if value.is_number() {
                rules.minimums.insert(key.clone(), value.clone());
            } else {
                rules.problems.push(format!(
                    "The board minimum {key:?} is not a number, so it is left out"
                ));
            }
        }
    }
    if let Some(stated) = table(settings, "rule_severities", &mut rules.problems) {
        let mut unread: u64 = 0;
        for (check, severity) in stated {
            match severity.as_str() {
                Some(severity) => {
                    rules.severities.insert(check.clone(), severity.to_string());
                }
                None => unread = unread.saturating_add(1),
            }
        }
        if unread > 0 {
            rules.problems.push(format!(
                "{unread} check severity setting(s) are not words, so they are left out"
            ));
        }
    }
    rules.external_fillets = settings
        .and_then(|settings| settings.get("zones_allow_external_fillets"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    rules.exclusions = settings
        .and_then(|settings| settings.get("drc_exclusions"))
        .and_then(Value::as_array)
        .is_some_and(|excluded| !excluded.is_empty());
    // KiCad 10.0.9 saves this list and this switch, empty and off, in a project without them.
    let classes = root.get("component_class_settings");
    let assigned = classes
        .and_then(|classes| classes.get("assignments"))
        .and_then(Value::as_array)
        .is_some_and(|rules| !rules.is_empty());
    let by_sheet = classes
        .and_then(|classes| classes.get("sheet_component_classes"))
        .and_then(|sheets| sheets.get("enabled"))
        .and_then(Value::as_bool)
        == Some(true);
    if assigned || by_sheet {
        rules.problems.push(
            "The project's rules that put parts into component classes are omitted: we do not \
             read them. Set them again in your design program"
                .to_string(),
        );
    }
    if let Some(settings) = table(Some(&value), "net_settings", &mut rules.problems) {
        net_settings(settings, nets, &mut rules);
    }
    Ok(rules)
}

/// The table that `parent` holds at `key`. KiCad writes `null` for a table it has nothing in;
/// anything else that is not a table is named.
fn table<'a>(
    parent: Option<&'a Value>,
    key: &str,
    problems: &mut Vec<String>,
) -> Option<&'a Map<String, Value>> {
    let value = parent.and_then(|parent| parent.get(key))?;
    let table = value.as_object();
    if table.is_none() && !value.is_null() {
        problems.push(format!(
            "The project's {key} is not a table of settings, so it is left out"
        ));
    }
    table
}

/// The list at `key`, with the same care as [`table`].
fn list<'a>(
    settings: &'a Map<String, Value>,
    key: &str,
    problems: &mut Vec<String>,
) -> Option<&'a Vec<Value>> {
    let value = settings.get(key)?;
    let list = value.as_array();
    if list.is_none() && !value.is_null() {
        problems.push(format!(
            "The project's {key} is not a list, so it is left out"
        ));
    }
    list
}

/// The settings of a net class that we have no place for.
const UNKEPT: [&str; 3] = ["microvia_diameter", "microvia_drill", "diff_pair_via_gap"];

/// A length of a class: a number that is zero or more.
fn length(
    class: &Map<String, Value>,
    key: &str,
    name: &str,
    problems: &mut Vec<String>,
) -> Option<f64> {
    let value = class.get(key)?;
    let length = value.as_f64().filter(|v| v.is_finite() && *v >= 0.0);
    if length.is_none() {
        problems.push(format!(
            "The {key} of the net class {name:?} is not a length, so it is left out"
        ));
    }
    length
}

fn net_settings(settings: &Map<String, Value>, nets: &BTreeSet<&str>, rules: &mut ProjectRules) {
    let version = settings
        .get("meta")
        .and_then(|meta| meta.get("version"))
        .and_then(Value::as_i64);
    let stated = list(settings, "classes", &mut rules.problems).map_or(&[][..], Vec::as_slice);
    let mut unkept: u64 = 0;
    // The names of the classes past the most we read.
    let mut cut: BTreeSet<&str> = BTreeSet::new();
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for (position, class) in stated.iter().enumerate() {
        if rules.classes.len() >= MAX_CLASSES {
            rules.problems.push(format!(
                "The project has more than {MAX_CLASSES} net classes; the rest are left out"
            ));
            cut.extend(
                stated
                    .iter()
                    .skip(position)
                    .filter_map(|class| class.get("name").and_then(Value::as_str)),
            );
            break;
        }
        let Some((class, name)) = class.as_object().and_then(|class| {
            let name = class.get("name").and_then(Value::as_str)?;
            (!name.is_empty()).then_some((class, name))
        }) else {
            rules
                .problems
                .push("A net class without a name is left out".to_string());
            continue;
        };
        if index.contains_key(name) {
            rules.problems.push(format!(
                "A second net class named {name:?} is left out, and so are its values"
            ));
            continue;
        }
        // Net settings before version 4 have no priorities of their own: KiCad takes the order
        // of the classes in the file.
        let priority = (name != DEFAULT_CLASS).then(|| match version {
            Some(version) if version < 4 => i32::try_from(position).unwrap_or(i32::MAX),
            _ => class
                .get("priority")
                .and_then(Value::as_i64)
                .and_then(|p| i32::try_from(p).ok())
                .unwrap_or(UNSTATED_PRIORITY),
        });
        if UNKEPT.iter().any(|key| class.contains_key(*key)) {
            unkept = unkept.saturating_add(1);
        }
        let problems = &mut rules.problems;
        let mut value = |key| length(class, key, name, problems);
        let mut read = ProjectClass {
            name: name.to_string(),
            clearance: value("clearance"),
            track_width: value("track_width"),
            via_diameter: value("via_diameter"),
            via_drill: value("via_drill"),
            diff_pair_width: value("diff_pair_width"),
            diff_pair_gap: value("diff_pair_gap"),
            priority,
            nets: BTreeSet::new(),
        };
        if version == Some(2) {
            let listed = class.get("nets").and_then(Value::as_array);
            read.nets.extend(
                listed
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|net| nets.contains(net))
                    .map(str::to_string),
            );
        }
        index.insert(name, rules.classes.len());
        rules.classes.push(read);
    }

    if unkept > 0 {
        rules.problems.push(format!(
            "The microvia sizes and differential pair via gap of {unkept} net class(es) are left \
             out"
        ));
    }

    // The classes that nets are put in and the project has no settings for, with those nets.
    let mut unknown: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let stated = settings.get("netclass_assignments");
    let assigned = stated.and_then(Value::as_object);
    if assigned.is_none() && stated.is_some_and(|v| !v.is_null()) {
        rules.problems.push(
            "The project's netclass_assignments is not a table of nets and classes, so it is \
             left out: no net is put in a class by name"
                .to_string(),
        );
    }
    for (net, classes) in assigned.into_iter().flatten() {
        if !nets.contains(net.as_str()) {
            continue;
        }
        // A list of names, or one name.
        let listed = classes.as_array().map(Vec::as_slice);
        let names = listed.unwrap_or(std::slice::from_ref(classes));
        if names
            .iter()
            .any(|name| !name.is_string() && !name.is_null())
        {
            rules.problems.push(format!(
                "A class that the net {net:?} is put in is not named by text, so it is left out"
            ));
        }
        for name in names.iter().filter_map(Value::as_str) {
            match index.get(name).and_then(|i| rules.classes.get_mut(*i)) {
                Some(class) => {
                    class.nets.insert(net.clone());
                }
                None => {
                    unknown.entry(name).or_default().insert(net);
                }
            }
        }
    }

    let patterns = list(settings, "netclass_patterns", &mut rules.problems);
    // `None` once the steps are used up.
    let mut work = Some(MAX_MATCH_WORK);
    let mut matched = MAX_MATCHED_NETS;
    let mut unevaluated: u64 = 0;
    // The classes with a pattern we did not match against every net as written, and whether some
    // assignment or pattern was not read at all, of whichever class.
    let mut unsure: BTreeSet<&str> = BTreeSet::new();
    let mut unread = assigned.is_none() && stated.is_some_and(|v| !v.is_null());
    for (i, entry) in patterns.into_iter().flatten().enumerate() {
        if i >= MAX_PATTERNS {
            rules.problems.push(format!(
                "The project has more than {MAX_PATTERNS} net class patterns; the rest are left out"
            ));
            unread = true;
            break;
        }
        if work.is_none() {
            unread = true;
            break;
        }
        let text = |key: &str| entry.get(key).and_then(Value::as_str);
        let (Some(pattern), Some(name)) = (text("pattern"), text("netclass")) else {
            rules
                .problems
                .push("A net class pattern without a pattern or a class is left out".to_string());
            continue;
        };
        let class = index.get(name).copied();
        if class.is_none() {
            unknown.entry(name).or_default();
        }
        if pattern.len() > MAX_PATTERN {
            rules.problems.push(format!(
                "A net class pattern longer than {MAX_PATTERN} bytes is left out"
            ));
            unsure.insert(name);
            continue;
        }
        let matcher = Pattern::new(pattern);
        if matcher.unevaluated {
            unevaluated = unevaluated.saturating_add(1);
            unsure.insert(name);
        }
        for net in nets {
            work = work.and_then(|left| left.checked_sub(matcher.cost(net)));
            if work.is_none() {
                break;
            }
            if matcher.matches(net) {
                let Some(left) = matched.checked_sub(1) else {
                    work = None;
                    break;
                };
                matched = left;
                match class.and_then(|i| rules.classes.get_mut(i)) {
                    Some(class) => {
                        class.nets.insert((*net).to_string());
                    }
                    None => {
                        unknown.entry(name).or_default().insert(net);
                    }
                }
            }
        }
        if work.is_none() {
            unsure.insert(name);
        }
    }
    if work.is_none() {
        rules.problems.push(
            "The net class patterns take too long to match or put too many nets in classes: what is \
             past that is omitted, and some nets may be missing from their classes"
                .to_string(),
        );
    }
    if unevaluated > 0 {
        rules.problems.push(format!(
            "{unevaluated} net class pattern(s) use regular-expression forms we do not evaluate; \
             we matched them only as wildcards"
        ));
    }
    for (name, members) in unknown {
        let count = members.len();
        rules.problems.push(if cut.contains(name) {
            format!(
                "The settings of the net class {name:?} are past the {MAX_CLASSES} net classes we \
                 read, so they are omitted, with the {count} net assignment(s) to it that we read: \
                 those nets have the values of their other net classes, or of Default"
            )
        } else if count == 0 && (unread || unsure.contains(name)) {
            format!(
                "The project names the net class {name:?}, which it holds no settings for. We \
                 matched no net to it, but did not read or evaluate everything that could put one \
                 there, so its name and any such assignment are omitted"
            )
        } else if count == 0 {
            format!(
                "The project names the net class {name:?}, which it holds no settings for. No net \
                 of this board is in it, so only the name is omitted"
            )
        } else {
            format!(
                "The project puts {count} net(s) in the net class {name:?} but holds no settings \
                 for that class, so it states no clearance or width there. The assignments are \
                 omitted: the nets have the values of their other net classes, or of Default"
            )
        });
    }
}

/// Whether a custom rules file (`.kicad_dru`) holds a rule, and not only its version line. A line
/// that starts with `#` is a comment: KiCad 10.0.9 applied no rule written in such lines.
pub fn has_custom_rules(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .any(|line| {
            line.split("(rule").skip(1).any(|after| {
                after.is_empty() || after.starts_with(|c: char| c.is_whitespace() || c == '"')
            })
        })
}

/// One character a regular expression asks for.
#[derive(Debug)]
enum Atom {
    Any,
    One(char),
    Digit,
    Set {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

impl Atom {
    fn takes(&self, c: char) -> bool {
        match self {
            Atom::Any => true,
            Atom::One(own) => *own == c,
            Atom::Digit => c.is_ascii_digit(),
            Atom::Set { negated, ranges } => {
                ranges.iter().any(|(from, to)| (*from..=*to).contains(&c)) != *negated
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repeat {
    Once,
    Optional,
    Star,
    Plus,
}

/// A net class pattern.
struct Pattern<'a> {
    text: &'a str,
    /// The regular expression, when it is one of the forms we evaluate.
    regex: Option<Vec<(Atom, Repeat)>>,
    /// It is a regular expression of a form we do not evaluate.
    unevaluated: bool,
}

impl<'a> Pattern<'a> {
    fn new(text: &'a str) -> Self {
        let regex = parse_regex(text);
        // Parentheses alone are common in KiCad's own net names, so they are not counted.
        let unevaluated = regex.is_none()
            && (["|", "(?", ")*", ")+", ")?", "[:"]
                .iter()
                .any(|form| text.contains(form))
                || text.split('\\').skip(1).any(|after| {
                    after.starts_with(|c: char| c.is_ascii_alphanumeric() && c != 'd')
                }));
        Pattern {
            text,
            regex,
            unevaluated,
        }
    }

    /// The most steps matching `name` can take.
    fn cost(&self, name: &str) -> u64 {
        let pattern = self.text.len().saturating_add(1) as u64;
        pattern.saturating_mul(name.len().saturating_add(1) as u64)
    }

    /// Whether the pattern matches the whole of `name`, with case.
    fn matches(&self, name: &str) -> bool {
        wildcard(self.text, name) || self.regex.as_deref().is_some_and(|r| run(r, name))
    }
}

/// `*` is any run of characters and `?` any one.
fn wildcard(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0_usize, 0_usize);
    // Where the last `*` is, and how much of the name it has taken.
    let mut star: Option<(usize, usize)> = None;
    while let Some(&c) = name.get(n) {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p = p.saturating_add(1);
            }
            Some(&own) if own == '?' || own == c => {
                p = p.saturating_add(1);
                n = n.saturating_add(1);
            }
            _ => {
                let Some((at, taken)) = star else {
                    return false;
                };
                p = at.saturating_add(1);
                n = taken.saturating_add(1);
                star = Some((at, n));
            }
        }
    }
    pattern.iter().skip(p).all(|c| *c == '*')
}

/// The forms we evaluate: characters, `.`, `[...]`, `\d`, an escaped mark, `*`, `+`, and `?`, with
/// `^` first and `$` last. `None` for anything else, also for what is no regular expression.
fn parse_regex(text: &str) -> Option<Vec<(Atom, Repeat)>> {
    let text = text.strip_prefix('^').unwrap_or(text);
    let mut chars = text.chars().peekable();
    let mut atoms: Vec<(Atom, Repeat)> = Vec::new();
    while let Some(c) = chars.next() {
        let atom = match c {
            '*' | '+' | '?' => {
                let last = atoms.last_mut().filter(|(_, r)| *r == Repeat::Once)?;
                last.1 = match c {
                    '*' => Repeat::Star,
                    '+' => Repeat::Plus,
                    _ => Repeat::Optional,
                };
                continue;
            }
            '.' => Atom::Any,
            '$' if chars.peek().is_none() => break,
            '^' | '$' | '|' | '(' | ')' | '{' | '}' => return None,
            '\\' => match chars.next()? {
                'd' => Atom::Digit,
                mark if mark.is_ascii_punctuation() => Atom::One(mark),
                _ => return None,
            },
            '[' => {
                let negated = chars.next_if_eq(&'^').is_some();
                let mut ranges = Vec::new();
                loop {
                    let from = chars.next()?;
                    match from {
                        ']' if !ranges.is_empty() => break,
                        '[' | '\\' => return None,
                        _ => {}
                    }
                    let mut to = from;
                    if chars.next_if_eq(&'-').is_some() {
                        match chars.next()? {
                            // A `-` last in the set stands for itself.
                            ']' => {
                                ranges.extend([(from, from), ('-', '-')]);
                                break;
                            }
                            end => to = end,
                        }
                    }
                    ranges.push((from, to));
                }
                Atom::Set { negated, ranges }
            }
            other => Atom::One(other),
        };
        atoms.push((atom, Repeat::Once));
    }
    Some(atoms)
}

/// Marks state `at`, and every state reached from it without taking a character. Returns how many
/// were not marked before. A marked state has all that follows from it marked too, so we stop there:
/// one character marks each state once, however many optional parts follow each other.
fn reach(states: &mut [bool], regex: &[(Atom, Repeat)], at: usize) -> usize {
    let mut at = at;
    let mut marked = 0_usize;
    while let Some(state) = states.get_mut(at) {
        if *state {
            break;
        }
        *state = true;
        marked = marked.saturating_add(1);
        match regex.get(at) {
            Some((_, Repeat::Optional | Repeat::Star)) => at = at.saturating_add(1),
            _ => break,
        }
    }
    marked
}

/// Follows every way through the expression at once, so no pattern takes more than its length
/// times the name's.
fn run(regex: &[(Atom, Repeat)], name: &str) -> bool {
    let mut states = vec![false; regex.len().saturating_add(1)];
    reach(&mut states, regex, 0);
    for c in name.chars() {
        let mut next = vec![false; states.len()];
        for (i, ((atom, repeat), on)) in regex.iter().zip(&states).enumerate() {
            if !*on || !atom.takes(c) {
                continue;
            }
            if matches!(repeat, Repeat::Star | Repeat::Plus) {
                reach(&mut next, regex, i);
            }
            reach(&mut next, regex, i.saturating_add(1));
        }
        states = next;
    }
    states.last().copied().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What KiCad 10.0.9 matched, as tried on a board of our own.
    #[test]
    fn a_pattern_is_a_wildcard_and_a_regular_expression() {
        for (pattern, name) in [
            ("A*", "ABC"),
            ("A?", "AB"),
            ("A+", "A+"),
            ("A+", "AAA"),
            ("D[0]", "D[0]"),
            ("D[0]", "D0"),
            (".*Z", "QZ"),
            ("^B.$", "B7"),
            ("B\\d", "B7"),
            ("dot.net", "dotXnet"),
            ("dot\\.net", "dot.net"),
            ("us.?_n", "usb_n"),
            ("*/X", "/SUB/X"),
            ("*3V8", "/r/+3V8"),
            ("Net-(U1-Pad1)", "Net-(U1-Pad1)"),
        ] {
            assert!(Pattern::new(pattern).matches(name), "{pattern} {name}");
        }
        for (pattern, name) in [
            ("A?", "ABC"),
            ("USB_*", "usb_n"),
            ("*/X", "X"),
            ("A[^1]", "A1"),
            ("A{3}", "AAA"),
        ] {
            assert!(!Pattern::new(pattern).matches(name), "{pattern} {name}");
        }
        assert!(Pattern::new("(OLD|STR)").unevaluated);
        assert!(!Pattern::new("Net-(U1-*)").unevaluated);
        assert!(!Pattern::new("*/+3V8").unevaluated);
    }

    #[test]
    fn a_chain_of_optional_parts_marks_each_state_once() {
        let regex = parse_regex(&"a*".repeat(50)).unwrap_or_default();
        let mut states = vec![false; 51];
        assert_eq!(reach(&mut states, &regex, 10), 41);
        assert_eq!(reach(&mut states, &regex, 10), 0);
        assert_eq!(reach(&mut states, &regex, 0), 10);
        assert!(run(&regex, &"a".repeat(80)));
        assert!(!run(&regex, "aab"));
    }

    #[test]
    fn a_rules_file_with_only_a_version_or_comments_holds_no_rule() {
        assert!(has_custom_rules(
            b"(version 1)\n(rule \"wide\"\n  (constraint clearance (min 0.5mm)))\n"
        ));
        assert!(has_custom_rules(b"(version 1)\r\n(rule\r\n\"wide\")"));
        assert!(!has_custom_rules(b"(version 1)\n"));
        assert!(!has_custom_rules(b"(version 1)\n# (rule \"wide\")\n"));
        assert!(!has_custom_rules(b""));
    }

    #[test]
    fn a_broken_project_is_refused_and_odd_values_are_named() {
        let nets = BTreeSet::from(["A"]);
        assert!(project_rules(b"(not json", &nets).is_err());
        assert!(project_rules(b"[]", &nets).is_err());
        let project = br#"{"net_settings":{"classes":[
            {"name":"W","clearance":-1,"track_width":"x"},{"name":"W"},{},7],
            "netclass_patterns":[{"pattern":"A","netclass":"Gone"},{"netclass":"W"}]}}"#;
        let rules = project_rules(project, &nets).unwrap_or_default();
        assert_eq!(rules.classes.len(), 1);
        assert_eq!(rules.classes.first().and_then(|c| c.clearance), None);
        assert_eq!(rules.problems.len(), 7, "{:?}", rules.problems);
    }

    #[test]
    fn rules_that_assign_component_classes_get_a_note() {
        let notes = |settings: &str| {
            let project = format!("{{\"component_class_settings\":{settings}}}");
            project_rules(project.as_bytes(), &BTreeSet::new())
                .map(|rules| rules.problems)
                .unwrap_or_default()
        };
        // As KiCad 10.0.9 saves a project without such rules.
        let empty = r#"{"assignments":[],"sheet_component_classes":{"enabled":false}}"#;
        assert!(notes(empty).is_empty());
        for set in [
            r#"{"assignments":[{}]}"#,
            r#"{"sheet_component_classes":{"enabled":true}}"#,
        ] {
            let found = notes(set);
            assert_eq!(found.len(), 1, "{set}");
            assert!(found[0].contains("omitted"), "{found:?}");
        }
    }
}
