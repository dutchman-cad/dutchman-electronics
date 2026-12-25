//! Nets from the connections that the sketch states (docs/fritzing/plan.md, "Nets").

use std::collections::{BTreeMap, BTreeSet};

/// A pin or wire end: the `modelIndex` of its instance, and its `connectorId`.
pub(crate) type Terminal<'t> = (&'t str, &'t str);

/// Which terminals are joined.
#[derive(Debug, Default)]
pub(crate) struct Joined<'t> {
    ids: BTreeMap<Terminal<'t>, usize>,
    parents: Vec<usize>,
}

impl<'t> Joined<'t> {
    fn id(&mut self, terminal: Terminal<'t>) -> usize {
        let next = self.parents.len();
        let id = *self.ids.entry(terminal).or_insert(next);
        if id == next {
            self.parents.push(next);
        }
        id
    }

    /// The terminal that stands for all those joined with this one. Paths get shorter on the way.
    fn root(&mut self, mut id: usize) -> usize {
        while let Some(parent) = self.parents.get(id).copied().filter(|p| *p != id) {
            let above = self.parents.get(parent).copied().unwrap_or(parent);
            if let Some(slot) = self.parents.get_mut(id) {
                *slot = above;
            }
            id = above;
        }
        id
    }

    pub fn join(&mut self, a: Terminal<'t>, b: Terminal<'t>) {
        let (a, b) = (self.id(a), self.id(b));
        let (a, b) = (self.root(a), self.root(b));
        // The lower number wins, so that the result doesn't hang on the order of the joins.
        if let Some(slot) = self.parents.get_mut(a.max(b)) {
            *slot = a.min(b);
        }
    }

    /// The group of each terminal.
    pub fn groups(mut self) -> BTreeMap<Terminal<'t>, usize> {
        let ids = std::mem::take(&mut self.ids);
        ids.into_iter()
            .map(|(terminal, id)| (terminal, self.root(id)))
            .collect()
    }
}

/// What is known about one group of joined terminals.
#[derive(Debug, Default)]
pub(crate) struct Group {
    /// The words of the net labels on it.
    pub labels: BTreeSet<String>,
    /// The voltages of the power and ground symbols on it.
    pub voltages: BTreeSet<String>,
    /// A trace runs on the board.
    pub has_trace: bool,
    /// The pins on the board, as part and pin.
    pub pins: usize,
    pub first_pin: Option<(String, String)>,
}

impl Group {
    pub fn add_pin(&mut self, part: &str, pin: &str) {
        self.pins = self.pins.saturating_add(1);
        let is_first = self
            .first_pin
            .as_ref()
            .is_none_or(|(p, n)| (part, pin) < (p.as_str(), n.as_str()));
        if is_first {
            self.first_pin = Some((part.to_owned(), pin.to_owned()));
        }
    }

    /// A single pin is a net too when the sketch names it.
    fn is_net(&self) -> bool {
        let is_named = !(self.labels.is_empty() && self.voltages.is_empty());
        self.has_trace || self.pins >= 2 || (self.pins == 1 && is_named)
    }
}

/// The names of the nets, and how many of them share a label with another one.
pub(crate) fn names(groups: &BTreeMap<usize, Group>) -> (BTreeMap<usize, String>, usize) {
    let mut taken = BTreeSet::new();
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    let mut shared = 0_usize;
    for (id, group) in groups.iter().filter(|(_, group)| group.is_net()) {
        let stated = group.labels.first().cloned().or_else(|| {
            let volts = group.voltages.first()?;
            Some(format!("{volts}V"))
        });
        let is_stated = stated.is_some();
        let base = stated.unwrap_or_else(|| match &group.first_pin {
            Some((part, pin)) => format!("Net-({part}-{pin})"),
            None => "Net".to_owned(),
        });
        let mut name = base.clone();
        let count = uses.entry(base.clone()).or_default();
        while taken.contains(&name) {
            *count = count.saturating_add(1);
            name = format!("{base}_{}", count.saturating_add(1));
        }
        if is_stated && name != base {
            shared = shared.saturating_add(1);
        }
        taken.insert(name.clone());
        out.insert(*id, name);
    }
    (out, shared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joined_terminals_share_a_group() {
        let mut joined = Joined::default();
        joined.join(("5", "a"), ("6", "a"));
        joined.join(("7", "a"), ("8", "a"));
        joined.join(("6", "a"), ("8", "a"));
        joined.join(("9", "a"), ("9", "b"));
        let groups = joined.groups();
        let of = |index: &str, pin: &str| groups.get(&(index, pin)).copied();
        assert_eq!(of("5", "a"), of("7", "a"));
        assert_ne!(of("5", "a"), of("9", "b"));
        assert_eq!(of("1", "a"), None);
    }

    #[test]
    fn nets_get_names_that_differ() {
        let labeled = || Group {
            labels: BTreeSet::from(["SDA".to_owned()]),
            has_trace: true,
            ..Group::default()
        };
        let mut pins = Group::default();
        pins.add_pin("R2", "1");
        let lonely = Group::default();
        let mut two = Group::default();
        two.add_pin("R2", "1");
        two.add_pin("R1", "2");
        let power = Group {
            voltages: BTreeSet::from(["5".to_owned()]),
            has_trace: true,
            ..Group::default()
        };
        let mut one = Group {
            labels: BTreeSet::from(["RST".to_owned()]),
            ..Group::default()
        };
        one.add_pin("U1", "4");
        let groups = [labeled(), labeled(), pins, lonely, two, power, one];
        let (names, shared) = names(&groups.into_iter().enumerate().collect());
        let all: Vec<_> = names.values().map(String::as_str).collect();
        assert_eq!(all, ["SDA", "SDA_2", "Net-(R1-2)", "5V", "RST"]);
        assert_eq!(shared, 1);
    }
}
