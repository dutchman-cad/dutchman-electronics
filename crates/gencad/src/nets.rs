//! `$SIGNALS`: the net of each pin of a part.
use crate::text::{Line, Tally};
use board_model::{Board, CopperItem, ReadError, Severity};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// What the file says of one pin.
struct Node {
    /// `None` when it names the pin under two nets.
    net: Option<Rc<str>>,
    /// Whether a pad of a part has the net.
    used: bool,
}

/// The section, while it is read and then while the parts take their nets from it.
#[derive(Default)]
pub(crate) struct Nets {
    signals: BTreeSet<Rc<str>>,
    /// The net that `NODE` lines belong to.
    signal: Option<Rc<str>>,
    /// By the name of the part, then by that of the pin.
    nodes: BTreeMap<String, BTreeMap<String, Node>>,
    /// Whether a pin came under two nets, or two parts have the name of one.
    conflict: bool,
}

impl Nets {
    pub(crate) fn record(&mut self, line: &Line, tally: &mut Tally) -> Result<(), ReadError> {
        match line.keyword() {
            "SIGNAL" => {
                let name: Rc<str> = line.word(0)?.into();
                self.signals.insert(name.clone());
                self.signal = Some(name);
            }
            // `NODE part pin`. Every pin of the part with that name is on the net
            // (`k10-copper-nets`).
            "NODE" => {
                let (part, pin) = (line.word(0)?, line.word(1)?);
                let Some(net) = &self.signal else {
                    tally.unread("NODE", "SIGNALS");
                    return Ok(());
                };
                let pins = self.nodes.entry(part.to_string()).or_default();
                let node = pins.entry(pin.to_string()).or_insert_with(|| Node {
                    net: Some(net.clone()),
                    used: false,
                });
                if node.net.as_ref().is_some_and(|first| first != net) {
                    // Parts with one name, or pads with one number and two nets.
                    node.net = None;
                    self.conflict = true;
                    tally.add(
                        Severity::Warning,
                        "pin(s) named under two nets: the file does not say which pad has which, \
                         so their net is omitted",
                        1,
                    );
                }
            }
            other => tally.unread(other, "SIGNALS"),
        }
        Ok(())
    }

    /// Whether the section names a part.
    pub(crate) fn names_part(&self, part: &str) -> bool {
        self.nodes.contains_key(part)
    }

    /// Two parts have one name, so a pin's net may be that of the other part's pin.
    pub(crate) fn doubt(&mut self) {
        self.conflict = true;
    }

    /// The net of a pin.
    pub(crate) fn of(&mut self, part: &str, pin: &str) -> Option<Rc<str>> {
        let node = self.nodes.get_mut(part)?.get_mut(pin)?;
        node.used = true;
        node.net.clone()
    }

    /// Counts what no copper has. Gives whether the file says of each pin which net it is on.
    pub(crate) fn finish(self, board: &Board, tally: &mut Tally) -> bool {
        let unused = self
            .nodes
            .values()
            .flat_map(BTreeMap::values)
            .filter(|node| !node.used)
            .count();
        tally.add(
            Severity::Dropped,
            "pin(s) of nets that no pad of a part has omitted",
            unused,
        );
        let on_copper: BTreeSet<&str> = board.copper.iter().filter_map(CopperItem::net).collect();
        let bare = self
            .signals
            .iter()
            .filter(|name| !on_copper.contains(&***name))
            .count();
        tally.add(
            Severity::Info,
            "net(s) with no copper in the file omitted",
            bare,
        );
        !self.conflict
    }
}
