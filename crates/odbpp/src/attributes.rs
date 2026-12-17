//! Count feature attributes not interpreted by the geometry readers.
//! Names and lists come only from our paired CC0 exports.
use super::*;

pub(super) fn read(job: &Job, tree: &dyn Tree, step: &str) -> Result<Vec<Note>, ReadError> {
    let mut notes = Vec::new();
    for layer in &job.matrix.layers {
        for file in ["features", "components"] {
            let Some(path) = layer_path(step, &layer.name, file) else {
                continue;
            };
            let Some(bytes) = tree.file(&path, MAX_FEATURE_BYTES)? else {
                continue;
            };
            let lines = text_lines(&bytes, MAX_FEATURE_BYTES, "feature attributes")?;
            let mut names = BTreeMap::new();
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for line in &lines {
                if let Some(table) = line.strip_prefix('@') {
                    let mut words = table.split_whitespace();
                    if let (Some(id), Some(name)) = (words.next(), words.next()) {
                        if names.len() >= 4096 {
                            return Err(bad("too many feature attribute names"));
                        }
                        names.insert(id, name);
                    }
                }
            }
            for line in &lines {
                if line.starts_with('#') {
                    continue;
                }
                let Some((record, list)) = line.split_once(';') else {
                    continue;
                };
                for item in list.split(',').filter(|s| !s.trim().is_empty()) {
                    let id = item.split('=').next().unwrap_or_default().trim();
                    let name = names.get(id).copied().unwrap_or("<unknown>");
                    let parsed = file == "features"
                        && (matches!(
                            layer.kind.as_str(),
                            "SIGNAL" | "SOLDER_MASK" | "SOLDER_PASTE" | "SILK_SCREEN"
                        )
                            || protection::recognized(layer));
                    let consumed = parsed
                        && ((matches!(name, ".pad_usage" | ".smd")
                            && record.starts_with("P "))
                            || (name == ".string" && layer.kind == "SILK_SCREEN"));
                    if !consumed {
                        let count = counts.entry(name.to_string()).or_default();
                        *count = count.saturating_add(1);
                    }
                }
            }
            for (name, count) in counts {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "ODB++: {count} occurrence(s) of feature attribute {name} on {} ({file}) are not read",
                        layer.name
                    ),
                });
            }
        }
    }
    Ok(notes)
}
