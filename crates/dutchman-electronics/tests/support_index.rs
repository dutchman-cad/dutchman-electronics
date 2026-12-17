//! Keep the support index synchronized with file-kind inventories.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::{fs, path::Path};

const FORMATS: [&str; 7] = [
    "altium", "kicad", "gerber", "tscircuit", "eagle", "ipc2581", "odbpp",
];

fn cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

// Inventories use several headings and may put the status beside a code path.
// Feature summaries are deliberately excluded: they do not enumerate file kinds.
fn recount(document: &str) -> Option<[usize; 5]> {
    let mut inventory = false;
    let mut found = false;
    let mut counts = [0; 5];
    for line in document.lines() {
        if line.starts_with("## ") {
            let heading = line.to_ascii_lowercase();
            inventory = heading.contains("inventory")
                || heading.contains("audit")
                || heading.contains("element types")
                || heading.contains("unread kinds");
        }
        if !inventory || !line.starts_with('|') {
            continue;
        }
        let row = cells(line);
        if row
            .iter()
            .any(|cell| cell.contains("Status") || cell.contains("Reader code"))
            || row
                .iter()
                .all(|cell| cell.chars().all(|c| "-: ".contains(c)))
        {
            continue;
        }
        let status = row.iter().skip(1).find_map(|cell| {
            let label = cell.split(':').next().unwrap().trim();
            match label {
                "Read" => Some(1),
                "Read in part" => Some(2),
                "Noted" | "Noted as dropped" => Some(3),
                "Skipped" => Some(4),
                _ => None,
            }
        });
        let status = status.expect("inventory row needs a recognized status");
        found = true;
        counts[0] += 1;
        counts[status] += 1;
    }
    found.then_some(counts)
}

fn check_row(row: &[&str], counts: Option<[usize; 5]>) {
    assert_eq!(row.len(), 6, "index row must have six columns");
    if let Some(counts) = counts {
        let actual: Vec<usize> = row[1..]
            .iter()
            .map(|s| s.parse().expect("inventory needs numeric totals"))
            .collect();
        assert_eq!(actual, counts, "recount differs from support index");
    } else {
        assert_eq!(row[1], "Inventory not on main yet");
        assert!(row[2..].iter().all(|cell| cell.is_empty()));
    }
}

#[test]
fn support_index_matches_inventory_tables() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/support");
    let index = fs::read_to_string(root.join("README.md")).unwrap();
    let section = index.split("## File-kind inventory counts").nth(1).unwrap();
    let rows: Vec<_> = section
        .lines()
        .filter(|line| line.starts_with("| ["))
        .collect();
    assert_eq!(rows.len(), FORMATS.len());
    for format in FORMATS {
        let link = format!("]({format}.md)");
        let matching: Vec<_> = rows.iter().filter(|row| row.contains(&link)).collect();
        assert_eq!(matching.len(), 1, "missing or duplicate format {format}");
        let document = fs::read_to_string(root.join(format!("{format}.md"))).unwrap();
        check_row(&cells(matching[0]), recount(&document));
    }
}

#[test]
fn recount_groups_contexts_and_all_statuses() {
    let document = "| Feature | Status |\n| example | Read |\n\n## Token audit\n\n| Token | Status |\n|---|---|\n| a, b | Read |\n| c | Read in part |\n### Nested context\n| a | Noted |\n| d | Noted as dropped: code |\n| e | Skipped |\n## Other features\n| f | Read |";
    assert_eq!(recount(document), Some([5, 1, 1, 2, 1]));
    assert_eq!(recount("| Feature | Status |\n| a | Read |"), None);
}

#[test]
#[should_panic(expected = "recount differs")]
fn stale_index_counts_fail() {
    check_row(
        &["format", "2", "1", "0", "0", "0"],
        Some([1, 1, 0, 0, 0]),
    );
}

#[test]
#[should_panic(expected = "inventory needs numeric totals")]
fn pending_index_fails_when_inventory_arrives() {
    check_row(
        &["format", "Inventory not on main yet", "", "", "", ""],
        Some([1, 1, 0, 0, 0]),
    );
}
