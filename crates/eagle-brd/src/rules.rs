//! The design rules and net classes we carry. Evidence:
//! `docs/eagle/format-notes.md#design-rules-and-net-classes`.
use crate::copper::rule_length;
use board_model::*;
use std::collections::{BTreeMap, BTreeSet};

/// The copper clearance parameters, with the two kinds of object each is named for.
const CLEARANCES: [(&str, [&str; 2]); 9] = [
    ("mdWireWire", ["Wire", "Wire"]),
    ("mdWirePad", ["Wire", "Pad"]),
    ("mdWireVia", ["Wire", "Via"]),
    ("mdPadPad", ["Pad", "Pad"]),
    ("mdPadVia", ["Pad", "Via"]),
    ("mdViaVia", ["Via", "Via"]),
    ("mdSmdPad", ["Smd", "Pad"]),
    ("mdSmdVia", ["Smd", "Via"]),
    ("mdSmdSmd", ["Smd", "Smd"]),
];
const EDGE: &str = "mdCopperDimension";
/// Two saved lengths this close, in mm, are one value.
const SAME: f64 = 1e-6;

/// A saved length above zero, in mm. A parameter that is there with any other value goes into
/// `unused`.
fn positive(
    saved: &BTreeMap<String, String>,
    key: &str,
    unused: &mut BTreeSet<String>,
) -> Option<(f64, String)> {
    let raw = saved.get(key)?;
    match rule_length(raw) {
        Ok(mm) if mm > 0.0 => Some((mm, raw.clone())),
        _ => {
            unused.insert(key.to_string());
            None
        }
    }
}

fn clearance(name: &str, scopes: &[&str], min: f64) -> DesignRule {
    DesignRule {
        name: name.to_string(),
        kind: "Clearance".to_string(),
        scopes: scopes.iter().map(|s| s.to_string()).collect(),
        enabled: true,
        least_clearance: Some(LeastClearance::Stated(min)),
        ..DesignRule::default()
    }
}

/// The clearance rules and the distance from copper to the board's edge. When all nine
/// clearances are one value, that is one rule for the whole board. When they differ or some are
/// missing or zero, each is a rule for its two kinds of object only.
pub(super) fn design_rules(
    saved: &BTreeMap<String, String>,
    unused: &mut BTreeSet<String>,
) -> Vec<DesignRule> {
    let found: Vec<_> = CLEARANCES
        .iter()
        .filter_map(|&(key, scopes)| {
            positive(saved, key, unused).map(|(mm, raw)| (key, scopes, mm, raw))
        })
        .collect();
    let same = found.first().map(|first| first.2).filter(|&first| {
        found.len() == CLEARANCES.len() && found.iter().all(|f| (f.2 - first).abs() <= SAME)
    });
    let mut rules = Vec::new();
    if let Some(min) = same {
        let mut rule = clearance("Clearance", &["All"], min);
        rule.board_wide = true;
        rule.constraint = Some(RuleConstraint::Clearance { min });
        rule.fields = found
            .into_iter()
            .map(|(key, _, _, raw)| (key.to_string(), raw))
            .collect();
        rules.push(rule);
    } else {
        for (key, scopes, mm, raw) in found {
            let mut rule = clearance(key, &scopes, mm);
            rule.fields.insert(key.to_string(), raw);
            rules.push(rule);
        }
    }
    if let Some((min, raw)) = positive(saved, EDGE, unused) {
        rules.push(DesignRule {
            name: EDGE.to_string(),
            kind: "EdgeClearance".to_string(),
            scopes: vec!["Copper".to_string(), "Dimension".to_string()],
            board_wide: true,
            enabled: true,
            constraint: Some(RuleConstraint::EdgeClearance { min }),
            fields: [(EDGE.to_string(), raw)].into_iter().collect(),
            ..DesignRule::default()
        });
    }
    rules
}

/// Adds `half` the width of the widest outline line to the distance from copper to the board's
/// edge: Eagle's distance starts at the line's edge, and the model's outline is its middle. The
/// saved value stays in the rule's fields.
pub(super) fn widen_edge_clearance(rules: &mut [DesignRule], half: f64) {
    for rule in rules.iter_mut().filter(|r| r.name == EDGE) {
        if let Some(RuleConstraint::EdgeClearance { min }) = &mut rule.constraint {
            *min += half;
        }
    }
}

/// One `<class>` of the board.
pub(super) struct Class {
    pub number: String,
    pub name: String,
    /// Whether it saves a width, a drill, or a clearance other than zero.
    pub values: bool,
}

/// Whether a saved class value is there and is not zero.
pub(super) fn states(value: Option<&String>) -> bool {
    value.is_some_and(|v| {
        let zero = |n: f64| n.abs() <= SAME;
        !v.parse::<f64>().is_ok_and(zero) && !rule_length(v).is_ok_and(zero)
    })
}

/// Fills the net classes from the classes and from the class number of each signal that has one.
/// Class 0 holds every net that was given no other class, so it is not a class of the designer.
pub(super) fn net_classes(
    classes: Vec<Class>,
    signals: Vec<(String, String)>,
    out: &mut ReadOutcome,
) {
    let mut members = BTreeMap::<String, BTreeSet<String>>::new();
    for (number, signal) in signals {
        if number != "0" {
            members.entry(number).or_default().insert(signal);
        }
    }
    let valued: Vec<String> = classes
        .iter()
        .filter(|c| c.values)
        .map(|c| c.name.clone())
        .collect();
    if !valued.is_empty() {
        crate::note(
            &mut out.notes,
            Severity::Dropped,
            format!(
                "Net class width, drill, and clearance values omitted for {}",
                english_list(&valued, Conjunction::And)
            ),
        );
    }
    let mut defined = BTreeSet::new();
    for class in classes {
        if class.number == "0" || !defined.insert(class.number.clone()) {
            continue;
        }
        out.board.net_classes.push(NetClass {
            name: class.name,
            nets: members.remove(&class.number).unwrap_or_default(),
        });
    }
    let lost = members
        .values()
        .fold(0usize, |sum, nets| sum.saturating_add(nets.len()));
    if lost > 0 {
        crate::note(
            &mut out.notes,
            Severity::Dropped,
            format!(
                "Net class omitted for signals that name a class the file does not define: {lost}"
            ),
        );
    }
}
