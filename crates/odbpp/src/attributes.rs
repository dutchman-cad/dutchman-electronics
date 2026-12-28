//! Count feature attributes not interpreted by the geometry readers.
//! Names and lists come only from our paired CC0 exports.
use super::*;

/// The most attributes of one file that get a note each; one more note counts the others.
const SHOWN_NAMES: usize = 64;
/// The most attributes of all files of a job that get a note each. A job may list 4,096 layers.
const SHOWN_IN_JOB: usize = 2000;
/// The most characters of an attribute's or a layer's name in a note.
const SHOWN_CHARS: usize = 200;

fn shown(name: &str) -> String {
    name.chars().take(SHOWN_CHARS).collect()
}

/// `drawn` holds the matrix rows of the documentation layers that are read, the outline among them.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    drawn: &BTreeSet<u32>,
) -> Result<Vec<Note>, ReadError> {
    let mut notes = Vec::new();
    let mut named = 0usize;
    for layer in &job.matrix.layers {
        for file in ["features", "components"] {
            let Some(path) = layer_path(step, &layer.name, file) else {
                continue;
            };
            let Some(bytes) = tree.file(&path, MAX_FEATURE_BYTES)? else {
                continue;
            };
            let Ok(lines) = text_lines(&bytes, MAX_FEATURE_BYTES, "feature attributes") else {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "ODB++: the feature attributes on {} ({file}) cannot be counted and are omitted",
                        shown(&layer.name)
                    ),
                });
                continue;
            };
            let mut names = BTreeMap::new();
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for line in lines.clone() {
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
            for line in lines {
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
                        ) || protection::recognized(layer));
                    let drawing = documents::is_drawing(layer) && drawn.contains(&layer.row);
                    let consumed = (parsed || drawing)
                        && ((matches!(name, ".pad_usage" | ".smd") && record.starts_with("P "))
                            || (name == ".string" && (drawing || layer.kind == "SILK_SCREEN")));
                    let consumed = consumed
                        || (name == ".drill" && layer.kind == "DRILL" && record.starts_with("P "))
                        || (name == ".no_pop"
                            && file == "components"
                            && record.starts_with("CMP "));
                    if !consumed {
                        let count = counts.entry(name).or_default();
                        *count = count.saturating_add(1);
                    }
                }
            }
            let layer_name = shown(&layer.name);
            let (mut others, mut other_count) = (0usize, 0usize);
            for (i, (name, count)) in counts.into_iter().enumerate() {
                if i >= SHOWN_NAMES || named >= SHOWN_IN_JOB {
                    others = others.saturating_add(1);
                    other_count = other_count.saturating_add(count);
                    continue;
                }
                named = named.saturating_add(1);
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "ODB++: {count} occurrence(s) of feature attribute {} on {layer_name} ({file}) are not read",
                        shown(name)
                    ),
                });
            }
            if others > 0 {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!(
                        "ODB++: {other_count} occurrence(s) of {others} other feature attribute(s) on {layer_name} ({file}) are not read"
                    ),
                });
            }
        }
    }
    Ok(notes)
}
