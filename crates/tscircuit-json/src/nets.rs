//! Copper links use source nets, source traces, and PCB ports.
//! Field evidence: our feature-sweep and traces-vias Circuit JSON fixtures.
use super::*;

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
}

impl<'a> CopperNets<'a> {
    pub(super) fn new(elements: &'a [Value]) -> Self {
        let names: BTreeMap<_, _> = elements
            .iter()
            .filter(|e| text(e, "type") == Some("source_net"))
            .filter_map(|e| {
                Some((
                    text(e, "source_net_id")?,
                    text(e, "name").filter(|name| !name.is_empty())?,
                ))
            })
            .collect();
        let traces: BTreeMap<_, _> = elements
            .iter()
            .filter(|e| text(e, "type") == Some("source_trace"))
            .filter_map(|e| {
                let id = text(e, "source_trace_id")?;
                let name = e
                    .get("connected_source_net_ids")
                    .and_then(Value::as_array)
                    .and_then(|ids| {
                        let mut resolved = ids
                            .iter()
                            .map(|id| id.as_str().and_then(|id| names.get(id).copied()));
                        let first = resolved.next()??;
                        resolved.all(|name| name == Some(first)).then_some(first)
                    });
                // Unnamed electrical connections have a saved display name in our exports.
                let name = name.or_else(|| {
                    e.get("connected_source_net_ids")
                        .and_then(Value::as_array)
                        .filter(|ids| ids.is_empty())
                        .and_then(|_| text(e, "display_name"))
                        .filter(|name| !name.is_empty())
                });
                Some((id, name))
            })
            .collect();
        let mut source_ports: BTreeMap<&str, Option<&str>> = BTreeMap::new();
        for e in elements
            .iter()
            .filter(|e| text(e, "type") == Some("source_trace"))
        {
            let name = text(e, "source_trace_id").and_then(|id| traces.get(id).copied().flatten());
            if let Some(ids) = e.get("connected_source_port_ids").and_then(Value::as_array) {
                for id in ids.iter().filter_map(Value::as_str) {
                    source_ports
                        .entry(id)
                        .and_modify(|old| {
                            if *old != name {
                                *old = None;
                            }
                        })
                        .or_insert(name);
                }
            }
        }
        let ports = elements
            .iter()
            .filter(|e| text(e, "type") == Some("pcb_port"))
            .filter_map(|e| {
                Some((
                    text(e, "pcb_port_id")?,
                    source_ports
                        .get(text(e, "source_port_id")?)
                        .copied()
                        .flatten(),
                ))
            })
            .collect();
        let pcb_traces = elements
            .iter()
            .filter(|e| text(e, "type") == Some("pcb_trace"))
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
        if ["source_net_id", "source_trace_id"]
            .iter()
            .any(|key| e.get(*key).is_some_and(|v| !v.is_null()))
            && name.is_none()
        {
            notes.push(Note {
                severity: Severity::Dropped,
                message: "A copper item's net link could not be resolved to one named source net; its net was left unset.".into(),
            });
        }
        name.map(str::to_owned)
    }
}
