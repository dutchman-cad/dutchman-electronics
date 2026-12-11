//! Pour links use source_net names and source_trace.connected_source_net_ids.
//! Field evidence: our feature-sweep and traces-vias Circuit JSON fixtures.
use super::*;

pub(super) struct PourNets<'a> {
    names: BTreeMap<&'a str, &'a str>,
    traces: BTreeMap<&'a str, Option<&'a str>>,
}

impl<'a> PourNets<'a> {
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
        let traces = elements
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
                Some((id, name))
            })
            .collect();
        Self { names, traces }
    }

    pub(super) fn resolve(&self, e: &Value, notes: &mut Vec<Note>) -> Option<String> {
        let direct = text(e, "source_net_id").and_then(|id| self.names.get(id).copied());
        let traced =
            text(e, "source_trace_id").and_then(|id| self.traces.get(id).copied().flatten());
        let name = direct.or(traced);
        if ["source_net_id", "source_trace_id"]
            .iter()
            .any(|key| e.get(*key).is_some_and(|v| !v.is_null()))
            && name.is_none()
        {
            notes.push(Note {
                severity: Severity::Dropped,
                message: "A copper pour's net link could not be resolved to one named source net; its net was left unset.".into(),
            });
        }
        name.map(str::to_owned)
    }
}
