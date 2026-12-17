//! We inventory the CC0 export trees independently of the reader's supported kinds.
use std::collections::BTreeSet;
use std::path::Path;

const DOC: &str = include_str!("../../../docs/odbpp/format-notes.md");
const HEADING: &str = "\n## Export kind audit\n";

fn symbol_family(name: &str) -> &str {
    // Strip measured sizes, preserving unknown names so new families fail the audit.
    let end = name
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(name.len());
    &name[..end]
}

fn inventory(path: &Path, kinds: &mut BTreeSet<(String, String)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            inventory(&path, kinds)?;
            continue;
        }
        let file = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !matches!(file, "matrix" | "features" | "profile" | "attrlist") {
            continue;
        }
        for line in std::fs::read_to_string(&path)?.lines().map(str::trim) {
            let mut words = line.split_whitespace();
            let Some(tag) = words.next() else { continue };
            let kind = match file {
                "matrix" => line.strip_prefix("TYPE=").map(|v| ("matrix", v.trim())),
                "attrlist" => line.split_once('=').map(|(k, _)| ("attrlist", k.trim())),
                _ if tag.starts_with('$') => words.next().map(|n| ("symbol", symbol_family(n))),
                _ if tag.starts_with('@') => words.next().map(|n| ("attribute", n)),
                _ if tag.starts_with(['#', '&']) || tag == "F" || tag.starts_with("UNITS=") => {
                    None
                }
                _ => Some(("record", tag)),
            };
            if let Some((category, name)) = kind {
                kinds.insert((category.to_string(), name.to_string()));
            }
        }
    }
    Ok(())
}

#[test]
fn audit_rows_match_every_export_kind() -> Result<(), Box<dyn std::error::Error>> {
    let mut observed = BTreeSet::new();
    inventory(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards"),
        &mut observed,
    )?;
    assert!(!observed.is_empty());
    let (_, section) = DOC.split_once(HEADING).ok_or("missing audit heading")?;
    let mut documented = BTreeSet::new();
    for row in section
        .lines()
        .skip_while(|line| !line.starts_with("| `"))
        .take_while(|line| line.starts_with('|'))
    {
        let cells: Vec<_> = row.split('|').map(str::trim).collect();
        let category = cells.get(1).ok_or("missing category")?.trim_matches('`');
        let name = cells.get(2).ok_or("missing kind")?.trim_matches('`');
        let status = cells.get(3).ok_or("missing status")?;
        assert!(matches!(
            *status,
            "read" | "read in part" | "noted as dropped" | "skipped"
        ));
        assert!(!cells.get(4).ok_or("missing code path")?.is_empty());
        assert!(documented.insert((category.to_string(), name.to_string())));
    }
    assert_eq!(observed, documented, "export kinds and audit rows differ");
    Ok(())
}
