//! Copper links use source nets, source traces, and PCB ports.
//! Field evidence: our feature-sweep and traces-vias Circuit JSON fixtures.
use super::*;
use std::collections::BTreeSet;

/// The pin each pad element stands for, through its PCB port.
/// Field evidence: our components Circuit JSON fixture.
pub(super) struct PinNames<'a> {
    /// The source port of each PCB port.
    ports: BTreeMap<&'a str, &'a Value>,
}

impl<'a> PinNames<'a> {
    pub(super) fn new(elements: &'a [Value]) -> Self {
        let sources: BTreeMap<&str, &Value> = elements
            .iter()
            .filter(|e| text(e, "type") == Some("source_port"))
            .filter_map(|e| Some((text(e, "source_port_id")?, e)))
            .collect();
        let ports = elements
            .iter()
            .filter(|e| text(e, "type") == Some("pcb_port"))
            .filter_map(|e| {
                let source = sources.get(text(e, "source_port_id")?)?;
                Some((text(e, "pcb_port_id")?, *source))
            })
            .collect();
        Self { ports }
    }

    /// A pad's number: its port's `pin_number`; else its own port hints, a number before a word
    /// (`["unnamed_platedhole1", "1"]` is pin 1); else its port's name. The one hint `""` states
    /// that the pad has no number, whatever its port is named.
    pub(super) fn of(&self, pad: &Value) -> Option<String> {
        let port = text(pad, "pcb_port_id").and_then(|id| self.ports.get(id).copied());
        if let Some(n) = port
            .and_then(|p| p.get("pin_number"))
            .and_then(Value::as_u64)
        {
            return Some(n.to_string());
        }
        let hints: Vec<&str> = pad
            .get("port_hints")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if hints == [""] {
            return Some(String::new());
        }
        let numeric = |h: &&str| !h.is_empty() && h.bytes().all(|b| b.is_ascii_digit());
        hints
            .iter()
            .copied()
            .find(numeric)
            .or_else(|| hints.iter().copied().find(|h| !h.is_empty()))
            .or_else(|| port.and_then(|p| text(p, "name")).filter(|n| !n.is_empty()))
            .map(str::to_string)
    }
}

pub(super) struct CopperNets<'a> {
    names: BTreeMap<&'a str, &'a str>,
    ports: BTreeMap<&'a str, Option<&'a str>>,
    pcb_traces: BTreeMap<&'a str, Option<&'a str>>,
    traces: BTreeMap<&'a str, Option<&'a str>>,
    /// The PCB ports whose links give no one name.
    unresolved: BTreeSet<&'a str>,
}

/// Which items the source traces join into one net.
#[derive(Default)]
struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len().saturating_sub(1)
    }

    /// The group of an item. The parents form a tree, and each step halves the path.
    fn find(&mut self, mut item: usize) -> usize {
        while let Some(parent) = self.parent.get(item).copied().filter(|p| *p != item) {
            let next = self.parent.get(parent).copied().unwrap_or(parent);
            if let Some(slot) = self.parent.get_mut(item) {
                *slot = next;
            }
            item = next;
        }
        item
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if let Some(slot) = self.parent.get_mut(a) {
            *slot = b;
        }
    }
}

/// What one group of joined traces is called.
#[derive(Default)]
struct Group<'a> {
    /// The names of its source nets.
    nets: BTreeSet<&'a str>,
    /// Its names without a source net, best first: a display name, a name, then a trace ID.
    own: Option<(u8, &'a str)>,
    /// One of its traces names a source net that the file does not have.
    broken: bool,
}

impl<'a> Group<'a> {
    fn name(&self) -> Option<&'a str> {
        if self.broken || self.nets.len() > 1 {
            return None;
        }
        self.nets
            .first()
            .copied()
            .or(self.own.map(|(_, name)| name))
    }
}

fn strings<'a>(e: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    e.get(key).and_then(Value::as_array).into_iter().flatten()
}

impl<'a> CopperNets<'a> {
    pub(super) fn new(elements: &'a [Value]) -> Self {
        let of = |kind: &'static str| {
            elements
                .iter()
                .filter(move |e| text(e, "type") == Some(kind))
        };
        let names: BTreeMap<_, _> = of("source_net")
            .filter_map(|e| {
                Some((
                    text(e, "source_net_id")?,
                    text(e, "name").filter(|name| !name.is_empty())?,
                ))
            })
            .collect();
        // Traces that share a port or a net are one piece of copper.
        let mut groups = Groups::default();
        let mut port_items = BTreeMap::<&str, usize>::new();
        let mut net_items = BTreeMap::<&str, usize>::new();
        let mut trace_items = Vec::new();
        for e in of("source_trace") {
            let item = groups.add();
            for id in strings(e, "connected_source_port_ids").filter_map(Value::as_str) {
                let port = *port_items.entry(id).or_insert_with(|| groups.add());
                groups.join(item, port);
            }
            for id in strings(e, "connected_source_net_ids").filter_map(Value::as_str) {
                if names.contains_key(id) {
                    let net = *net_items.entry(id).or_insert_with(|| groups.add());
                    groups.join(item, net);
                }
            }
            trace_items.push((item, e));
        }
        let mut found = BTreeMap::<usize, Group>::new();
        for (item, e) in &trace_items {
            let group = found.entry(groups.find(*item)).or_default();
            let ids: Vec<&Value> = strings(e, "connected_source_net_ids").collect();
            for id in &ids {
                match id.as_str().and_then(|id| names.get(id).copied()) {
                    Some(name) => {
                        group.nets.insert(name);
                    }
                    None => group.broken = true,
                }
            }
            // A connection without a source net still joins its pads: it keeps a name of
            // its own.
            if ids.is_empty() {
                let own = [("display_name", 0), ("name", 1), ("source_trace_id", 2)]
                    .into_iter()
                    // A trace of one port joins nothing, so its ID is no net's name.
                    .filter(|(_, rank)| {
                        *rank < 2 || strings(e, "connected_source_port_ids").count() > 1
                    })
                    .find_map(|(key, rank)| {
                        Some((rank, text(e, key).filter(|name| !name.is_empty())?))
                    });
                group.own = match (group.own, own) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
        }
        // A trace that ties two nets leaves their group without one name. The traces that name one
        // of them keep it, and so does a port whose traces agree.
        let mut traces = BTreeMap::new();
        let mut stated = BTreeMap::<&str, Option<&str>>::new();
        for (item, e) in &trace_items {
            let name = found
                .get(&groups.find(*item))
                .and_then(Group::name)
                .or_else(|| {
                    let mut ids = strings(e, "connected_source_net_ids")
                        .map(|id| id.as_str().and_then(|id| names.get(id).copied()));
                    let first = ids.next()??;
                    ids.all(|name| name == Some(first)).then_some(first)
                });
            for id in strings(e, "connected_source_port_ids").filter_map(Value::as_str) {
                stated
                    .entry(id)
                    .and_modify(|old| {
                        if *old != name {
                            *old = None;
                        }
                    })
                    .or_insert(name);
            }
            if let Some(id) = text(e, "source_trace_id") {
                traces.insert(id, name);
            }
        }
        let mut ports = BTreeMap::new();
        let mut unresolved = BTreeSet::new();
        for e in of("pcb_port") {
            let (Some(id), Some(source)) = (text(e, "pcb_port_id"), text(e, "source_port_id"))
            else {
                continue;
            };
            let link = stated.get(source).copied();
            let name = link.flatten();
            if link.is_some() && name.is_none() {
                unresolved.insert(id);
            }
            ports.insert(id, name);
        }
        let pcb_traces = of("pcb_trace")
            .filter_map(|e| {
                Some((
                    text(e, "pcb_trace_id")?,
                    text(e, "source_trace_id").and_then(|id| traces.get(id).copied().flatten()),
                ))
            })
            .collect();
        Self {
            names,
            traces,
            ports,
            pcb_traces,
            unresolved,
        }
    }

    pub(super) fn resolve(&self, e: &Value, notes: &mut Vec<Note>) -> Option<String> {
        let direct = text(e, "source_net_id").and_then(|id| self.names.get(id).copied());
        let traced =
            text(e, "source_trace_id").and_then(|id| self.traces.get(id).copied().flatten());
        let port = text(e, "pcb_port_id").and_then(|id| self.ports.get(id).copied().flatten());
        let via_trace =
            text(e, "pcb_trace_id").and_then(|id| self.pcb_traces.get(id).copied().flatten());
        let via_ports = e
            .get("pcb_port_ids")
            .and_then(Value::as_array)
            .and_then(|ids| {
                let mut names = ids.iter().map(|id| {
                    id.as_str()
                        .and_then(|id| self.ports.get(id).copied().flatten())
                });
                let first = names.next()??;
                names.all(|name| name == Some(first)).then_some(first)
            });
        let name = direct.or(traced).or(port).or(via_trace).or(via_ports);
        let linked = ["source_net_id", "source_trace_id"]
            .iter()
            .any(|key| e.get(*key).is_some_and(|v| !v.is_null()))
            || text(e, "pcb_port_id").is_some_and(|id| self.unresolved.contains(id));
        if linked && name.is_none() {
            notes.push(Note {
                severity: Severity::Dropped,
                message: "A copper item's net link could not be resolved to one named source net; its net was left unset.".into(),
            });
        }
        name.map(str::to_owned)
    }
}
