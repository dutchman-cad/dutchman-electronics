//! Keep the reader comparison synchronized with the individual support pages.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type Table = Vec<Vec<String>>;
type Result<T> = std::result::Result<T, String>;

const ITEMS: &str = "Outline,Cutouts,Thickness,Stack,Track,TrackArc,Via,Pad,PolygonPad,Region,Pours,Holes,Slots,Mask,Paste,Silkscreen,Courtyards,Components,Nets,Text,Dimensions";
const READERS: &[(&str, &str)] = &[
    ("Altium", "altium"),
    ("KiCad", "kicad"),
    ("Gerber", "gerber"),
    ("tscircuit", "tscircuit"),
    ("Eagle", "eagle"),
    ("IPC-2581", "ipc2581"),
    ("ODB++", "odbpp"),
    ("LibrePCB", "librepcb"),
    ("GenCAD", "gencad"),
    ("Fritzing", "fritzing"),
    ("DipTrace", "diptrace"),
];

fn table(document: &str) -> Result<Table> {
    let mut lines = document.lines();
    lines
        .find(|line| line.starts_with("| Neutral-model item |"))
        .ok_or("missing coverage table")?;
    let separator = lines.next().ok_or("missing separator")?;
    if !separator
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' '))
    {
        return Err("invalid separator".into());
    }
    Ok(lines
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect())
}

fn inventory(rows: &Table, width: usize) -> Result<BTreeMap<&str, &[String]>> {
    let mut result = BTreeMap::new();
    for row in rows {
        if row.len() != width {
            return Err(format!("expected {width} cells: {row:?}"));
        }
        let (item, cells) = row.split_first().ok_or("empty row")?;
        for cell in cells {
            if !matches!(cell.as_str(), "read" | "noted" | "not in the format") {
                return Err(format!("invalid status for {item}: {cell}"));
            }
        }
        if result.insert(item.as_str(), cells).is_some() {
            return Err(format!("duplicate item: {item}"));
        }
    }
    let expected: BTreeSet<_> = ITEMS.split(',').collect();
    if result.keys().copied().collect::<BTreeSet<_>>() != expected {
        return Err("coverage items differ from the required model inventory".into());
    }
    Ok(result)
}

fn compare(coverage: &str, pages: &[String]) -> Result<()> {
    let header = format!(
        "| Neutral-model item | {} |",
        READERS
            .iter()
            .map(|(name, file)| format!("[{name}]({file}.md)"))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    if coverage.lines().filter(|line| *line == header).count() != 1 {
        return Err("missing or changed reader columns".into());
    }
    if pages.len() != READERS.len() {
        return Err("missing reader page".into());
    }
    let rows = table(coverage)?;
    let summary = inventory(&rows, READERS.len() + 1)?;
    for (column, ((_, reader), page)) in READERS.iter().zip(pages).enumerate() {
        let source_rows = table(page)?;
        let source = inventory(&source_rows, 2)?;
        for (item, cells) in &summary {
            if cells.get(column) != source.get(item).and_then(|cells| cells.first()) {
                return Err(format!("{reader}: {item} disagrees with coverage.md"));
            }
        }
    }
    Ok(())
}

fn documents() -> (String, Vec<String>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/support");
    let coverage = std::fs::read_to_string(root.join("coverage.md")).expect("coverage page");
    let pages = READERS
        .iter()
        .map(|(_, file)| {
            std::fs::read_to_string(root.join(format!("{file}.md"))).expect("reader support page")
        })
        .collect();
    (coverage, pages)
}

#[test]
fn coverage_matches_reader_support_pages() {
    let (coverage, pages) = documents();
    compare(&coverage, &pages).expect("support pages and coverage must agree");
}

#[test]
fn coverage_guard_rejects_disagreement_and_incomplete_tables() {
    let (coverage, pages) = documents();
    let changed_summary = coverage.replacen("| read |", "| noted |", 1);
    assert!(compare(&changed_summary, &pages).is_err());
    let mut changed_pages = pages.clone();
    let page = changed_pages.first_mut().expect("first reader");
    *page = page.replacen("| Outline | read |", "| Outline | noted |", 1);
    assert!(compare(&coverage, &changed_pages).is_err());
    for broken in [
        coverage.replace("| Outline |", "| Unknown item |"),
        coverage.replace("| read |", "| unknown |"),
        coverage.replace("[Altium](altium.md)", "Altium"),
        format!("{coverage}| Outline{} |\n", " | read".repeat(READERS.len())),
    ] {
        assert!(compare(&broken, &pages).is_err());
    }
}
