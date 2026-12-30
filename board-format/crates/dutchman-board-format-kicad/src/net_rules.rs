//! Clearance and track width rules for one net or one net class, for the custom rules file
//! (`.kicad_dru`).
//!
//! What KiCad 10.0.9 showed, and `docs/neutral-format/kicad-writer.md` says: of the custom rules
//! that take an object, the last one in the file decides, and it replaces the board's minimum and
//! a net class's clearance, also with a smaller number. So the rules go from the lowest rank to
//! the highest, and a rule that asks for less than a rule for the whole board is left out.
use crate::sizes::{millimeters, steps};
use dutchman_board_core::{Budget, BudgetExceeded};
use dutchman_board_model::{Board, Constraint, Rule, Selector};
use std::collections::{BTreeMap, BTreeSet};

const OUTRANKED: &str =
    "A rule for the whole board ranks as high or higher, so this rule is left out";

/// The class KiCad gives every net.
const DEFAULT_CLASS: &str = "Default";

/// What becomes of a rule for one net or net class.
pub(crate) enum Planned {
    /// Its text in the custom rules file.
    Written(String),
    /// Why it is left out.
    Left(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Clearance,
    Width,
}

/// What the rules for the whole board state for one family.
#[derive(Default)]
struct Whole {
    /// The largest smallest value, in KiCad's steps.
    least: Option<f64>,
    /// The highest rank.
    rank: Option<i32>,
}

fn stated(constraint: &Constraint) -> Option<(Family, Option<f64>)> {
    match constraint {
        Constraint::Clearance { min } => Some((Family::Clearance, Some(*min))),
        Constraint::TrackWidth { min, .. } => Some((Family::Width, *min)),
        _ => None,
    }
}

/// Whether the name can stand between single quotes in a condition and name only itself. `*` and
/// `?` are wildcards in KiCad, and `${` starts a text variable.
fn quotable(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("${")
        && !name.contains(|c: char| matches!(c, '\'' | '"' | '\\' | '*' | '?') || c.is_control())
}

/// The constraint clause, or `None` when the rule states no value.
fn clause(constraint: &Constraint) -> Option<String> {
    let mm = |value: f64| millimeters(steps(value));
    match constraint {
        Constraint::Clearance { min } => Some(format!("clearance (min {}mm)", mm(*min))),
        Constraint::TrackWidth {
            min,
            preferred,
            max,
        } => {
            let values: String = [("min", min), ("opt", preferred), ("max", max)]
                .into_iter()
                .filter_map(|(key, value)| value.map(|v| format!(" ({key} {}mm)", mm(v))))
                .collect();
            (!values.is_empty()).then(|| format!("track_width{values}"))
        }
        _ => None,
    }
}

/// Every clearance and track width rule of `board` for exactly one net or net class, from the
/// highest rank to the lowest. `board` has the names that the written board has. The condition of
/// each rule repeats the name of its net or class, so the names count as output, once for each
/// rule and before they are copied.
pub(crate) fn plan<'a>(
    board: &'a Board,
    budget: &Budget,
) -> Result<Vec<(&'a str, Planned)>, BudgetExceeded> {
    let mut whole: BTreeMap<Family, Whole> = BTreeMap::new();
    let mut own: Vec<(&str, &Rule, Family, &Selector)> = Vec::new();
    for (id, rule) in &board.rules {
        let Some((family, min)) = stated(&rule.constraint) else {
            continue;
        };
        if rule.scope.iter().all(|s| matches!(s, Selector::All)) {
            let whole = whole.entry(family).or_default();
            if let Some(min) = min.map(steps) {
                whole.least = Some(whole.least.map_or(min, |least| least.max(min)));
            }
            whole.rank = whole.rank.max(rule.priority);
        } else if let [selector @ (Selector::Net { .. } | Selector::NetClass { .. })] =
            rule.scope.as_slice()
        {
            own.push((id, rule, family, selector));
        }
    }
    if own.is_empty() {
        return Ok(Vec::new());
    }
    // The highest rank first, and before all of them a rule whose rank is unknown.
    own.sort_by_key(|(_, rule, ..)| std::cmp::Reverse(rule.priority.map_or(i64::MAX, i64::from)));
    let mut class_nets: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    // KiCad compares net names without their case.
    let mut folded: BTreeMap<String, usize> = BTreeMap::new();
    for (id, net) in &board.nets {
        for class in &net.classes {
            class_nets.entry(class).or_default().push(id);
        }
        let count = folded.entry(net.net_name.to_lowercase()).or_default();
        *count = count.saturating_add(1);
    }
    // The nets of the rules that are left out, and the classes that hold one of them.
    let mut blocked: BTreeSet<(Family, &str)> = BTreeSet::new();
    let mut touched: BTreeSet<(Family, &str)> = BTreeSet::new();
    let mut added: BTreeSet<(Family, &Selector)> = BTreeSet::new();
    let mut planned = Vec::new();
    let mut repeated: u64 = 0;
    for (id, rule, family, selector) in own {
        let name = match selector {
            Selector::Net { id } => board.nets.get(id).map_or(0, |net| net.net_name.len()),
            Selector::NetClass { id } => (board.netclasses.get(id))
                .and_then(|class| class.name.as_deref())
                .map_or(id.len(), str::len),
            _ => 0,
        };
        repeated = repeated.saturating_add(name as u64);
        budget.check("max_output_bytes", budget.max_output_bytes, repeated)?;
        let condition = match selector {
            Selector::Net { id } => board
                .nets
                .get(id)
                .map(|net| net.net_name.as_str())
                .filter(|name| quotable(name))
                .filter(|name| folded.get(&name.to_lowercase()) == Some(&1))
                .map(|name| format!("A.NetName == '{name}'")),
            Selector::NetClass { id } => board
                .netclasses
                .get(id)
                .map(|class| class.name.as_deref().unwrap_or(id))
                .filter(|name| quotable(name) && *name != DEFAULT_CLASS)
                .map(|name| format!("A.hasNetclass('{name}')")),
            _ => None,
        };
        let single = match selector {
            Selector::Net { id } => Some([id.as_str()]),
            _ => None,
        };
        let nets: &[&str] = match (&single, selector) {
            (Some(one), _) => one,
            (None, Selector::NetClass { id }) => {
                class_nets.get(id.as_str()).map_or(&[][..], Vec::as_slice)
            }
            _ => &[],
        };
        let whole = whole.get(&family);
        let outranked_by_board = whole
            .and_then(|w| w.rank)
            .zip(rule.priority)
            .is_some_and(|(whole, own)| own <= whole);
        // A rule that is left out after a higher one for the same class still blocks those below.
        let touches_left = added.contains(&(family, selector))
            || match selector {
                Selector::Net { id } => blocked.contains(&(family, id.as_str())),
                Selector::NetClass { id } => touched.contains(&(family, id.as_str())),
                _ => false,
            };
        let least = whole.and_then(|w| w.least);
        let below = stated(&rule.constraint)
            .and_then(|(_, min)| min)
            .zip(least)
            .is_some_and(|(min, least)| steps(min) < least);
        let why = if rule.priority.is_none() {
            Some("The rule does not say how it ranks beside the others, so it is left out")
        } else if outranked_by_board {
            Some(OUTRANKED)
        } else if below {
            Some(
                "The rule asks for less than the rule for the whole board, and KiCad would then \
                 drop that minimum for its nets, so it is left out. Set it again in KiCad",
            )
        } else if touches_left {
            Some(
                "A rule that ranks above this one, for some of the same nets, is left out, so \
                 this rule is left out too",
            )
        } else if condition.is_none() {
            Some(
                "A custom rule in KiCad cannot name this net or net class alone, so the rule is \
                 left out. Rename it, and set the rule in KiCad",
            )
        } else {
            None
        };
        let outcome = match (why, condition, clause(&rule.constraint)) {
            (Some(why), ..) => {
                // A rule that the whole board's rule outranks takes nothing from those below.
                if !outranked_by_board && added.insert((family, selector)) {
                    for &net in nets {
                        // Each net is walked once for each family.
                        if blocked.insert((family, net)) {
                            let classes = board.nets.get(net).into_iter().flat_map(|n| &n.classes);
                            touched.extend(classes.map(|class| (family, class.as_str())));
                        }
                    }
                }
                Planned::Left(why)
            }
            (None, Some(condition), Some(clause)) => {
                let name = rule.name.as_deref().filter(|n| quotable(n)).unwrap_or(id);
                let name = if quotable(name) { name } else { "net rule" };
                Planned::Written(format!(
                    "(rule \"{name}\"\n (condition \"{condition}\")\n (constraint {clause}))\n"
                ))
            }
            _ => Planned::Left("The rule states no value, so it is left out"),
        };
        planned.push((id, outcome));
    }
    Ok(planned)
}

/// The distances of the clearance rules for one net or net class that hold in the source, and that
/// the custom rules file does not have.
pub(crate) fn lost_clearances(board: &Board, budget: &Budget) -> Result<Vec<f64>, BudgetExceeded> {
    Ok(plan(board, budget)?
        .into_iter()
        .filter(|(_, outcome)| matches!(outcome, Planned::Left(why) if *why != OUTRANKED))
        .filter_map(|(id, _)| match board.rules.get(id)?.constraint {
            Constraint::Clearance { min } => Some(min),
            _ => None,
        })
        .collect())
}

/// The rules of the custom rules file, in the order that makes the highest rank win.
pub(crate) fn text(board: &Board, budget: &Budget) -> Result<String, BudgetExceeded> {
    let planned = plan(board, budget)?;
    Ok(planned
        .into_iter()
        .rev()
        .filter_map(|(_, outcome)| match outcome {
            Planned::Written(text) => Some(text),
            Planned::Left(_) => None,
        })
        .collect())
}
