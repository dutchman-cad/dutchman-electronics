//! Which design rules for one net or one net class become neutral rules.
//!
//! In the source the highest ranked rule that takes an object decides alone. A rule for one net or
//! class is carried only when a neutral rule with its rank gives the same answer: it ranks above
//! every rule of its kind for every object, and no rule of its kind above it, for one of the same
//! nets, is left behind. A rule with a scope that is not understood, or with a class that the board
//! does not tell, may take any net, so it keeps out every rule of its kind that ranks below it.
use board_model as b;
use dutchman_board_model as n;
use std::collections::{BTreeMap, BTreeSet};

/// The most kinds of rule we carry for single nets and classes; a source has one for clearances
/// and one for widths. It bounds the work: the nets of a class are walked once for each kind.
const MAX_KINDS: usize = 4;

/// The rules of a board that are for one net or class, by their index.
#[derive(Default)]
pub(crate) struct Targeted {
    /// The rules that become neutral rules, and what each is for.
    pub(crate) carried: BTreeMap<usize, n::Selector>,
    /// The rules with values we read that a rule ranked above keeps out.
    pub(crate) outranked: BTreeSet<usize>,
}

/// Whether the values are of a kind that a rule for one net or class can carry.
fn readable(rule: &b::DesignRule) -> bool {
    matches!(
        rule.constraint,
        Some(b::RuleConstraint::Clearance { .. } | b::RuleConstraint::TrackWidth { .. })
    )
}

/// `out` holds the nets of the board's copper.
pub(crate) fn targeted(board: &b::Board, out: &n::Board) -> Targeted {
    let mut found = Targeted::default();
    let on = || {
        board
            .design_rules
            .iter()
            .enumerate()
            .filter(|r| r.1.enabled)
    };
    let kinds: BTreeSet<&str> = on()
        .filter(|(_, rule)| rule.target.is_some() && readable(rule))
        .map(|(_, rule)| rule.kind.as_str())
        .take(MAX_KINDS)
        .collect();
    if kinds.is_empty() {
        return found;
    }
    // The highest rank of a rule for every object, by kind; `None` when one has no known rank.
    let mut whole: BTreeMap<&str, Option<i32>> = BTreeMap::new();
    for (_, rule) in on().filter(|(_, rule)| rule.board_wide) {
        let rank = whole.entry(rule.kind.as_str()).or_insert(rule.priority);
        *rank = rank.zip(rule.priority).map(|(a, b)| a.max(b));
    }
    // A name that two classes share names neither.
    let mut classes: BTreeMap<&str, Option<usize>> = BTreeMap::new();
    let mut members: BTreeSet<&str> = BTreeSet::new();
    for (i, class) in board.net_classes.iter().enumerate() {
        classes
            .entry(class.name.as_str())
            .and_modify(|at| *at = None)
            .or_insert(Some(i));
        members.extend(class.nets.iter().map(String::as_str));
    }
    let mut order: Vec<(usize, &b::DesignRule)> = on()
        .filter(|(_, rule)| kinds.contains(rule.kind.as_str()))
        .collect();
    // The highest rank first, and before all of them a rule whose rank is unknown.
    order.sort_by_key(|(_, rule)| std::cmp::Reverse(rule.priority.map_or(i64::MAX, i64::from)));
    let mut seen: BTreeSet<(&str, &b::RuleTarget)> = BTreeSet::new();
    let mut blocked: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    // The kinds with a higher ranked rule whose objects we do not know.
    let mut unknown: BTreeSet<&str> = BTreeSet::new();
    for (i, rule) in order {
        let kind = rule.kind.as_str();
        let Some(target) = &rule.target else {
            // One that a rule for every object ranks above takes nothing from those below it,
            // and they are below that rule too.
            if !rule.board_wide {
                unknown.insert(kind);
            }
            continue;
        };
        let (selector, nets): (n::Selector, Vec<&str>) = match target {
            b::RuleTarget::Net(name) => {
                let id = format!("net-{name}");
                if !out.nets.contains_key(&id) && !members.contains(name.as_str()) {
                    continue;
                }
                if !seen.insert((kind, target)) {
                    if readable(rule) {
                        found.outranked.insert(i);
                    }
                    continue;
                }
                (n::Selector::Net { id }, vec![name.as_str()])
            }
            b::RuleTarget::NetClass(name) => {
                let Some(&Some(at)) = classes.get(name.as_str()) else {
                    unknown.insert(kind);
                    continue;
                };
                // Also keeps the nets of a class from being walked twice.
                if !seen.insert((kind, target)) {
                    if readable(rule) {
                        found.outranked.insert(i);
                    }
                    continue;
                }
                let nets = board.net_classes.get(at).into_iter().flat_map(|c| &c.nets);
                (
                    n::Selector::NetClass {
                        id: format!("netclass-{at}"),
                    },
                    nets.map(String::as_str).collect(),
                )
            }
        };
        let below = whole.get(kind).is_some_and(|&whole| {
            whole
                .zip(rule.priority)
                .is_none_or(|(whole, own)| own <= whole)
        });
        let blocked = blocked.entry(kind).or_default();
        let kept_out = below
            || rule.priority.is_none()
            || unknown.contains(kind)
            || nets.iter().any(|n| blocked.contains(n));
        if readable(rule) && !kept_out {
            found.carried.insert(i, selector);
            continue;
        }
        if readable(rule) {
            found.outranked.insert(i);
        }
        // A rule that a rule for every object ranks above takes nothing from the rules below it.
        if !below {
            blocked.extend(nets);
        }
    }
    found
}
