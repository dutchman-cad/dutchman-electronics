//! Keep the documented stream inventory tied to our original CC0 fixtures.

use std::collections::BTreeSet;
use std::path::Path;

const SUPPORT: &str = include_str!("../../../docs/support/altium.md");

fn documented_families(support: &str) -> BTreeSet<String> {
    support
        .split_once("\n## Record-kind and field-loss audit\n")
        .into_iter()
        .flat_map(|(_, audit)| audit.lines())
        .filter(|line| line.starts_with("| "))
        .filter_map(|line| line.split('|').nth(1))
        .filter(|cell| {
            !matches!(
                cell.trim(),
                "Record kind or stream family" | "Stream family"
            )
        })
        .flat_map(|cell| cell.split(';'))
        .map(|name| name.split_once(" (").map_or(name, |(family, _)| family))
        .map(|name| name.trim().to_string())
        .collect()
}

fn check_boards(
    directory: &Path,
    families: &mut BTreeSet<String>,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut checked = 0;
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            checked += check_boards(&path, families)?;
        } else if path.extension().is_some_and(|ext| ext == "PcbDoc") {
            let bytes = std::fs::read(&path)?;
            for stream in altium_pcbdoc::list_streams(&bytes)? {
                if let Some(family) = stream.path.trim_start_matches('/').split('/').next() {
                    families.insert(family.to_string());
                }
            }
            checked += 1;
        }
    }
    Ok(checked)
}

fn fixture_families() -> Result<BTreeSet<String>, Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut families = BTreeSet::new();
    assert!(check_boards(&boards, &mut families)? > 0);
    Ok(families)
}

#[test]
fn support_inventory_names_exactly_the_fixture_stream_families(
) -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(fixture_families()?, documented_families(SUPPORT));
    Ok(())
}

#[test]
fn inventory_rejects_a_missing_row_even_when_prose_names_the_family(
) -> Result<(), Box<dyn std::error::Error>> {
    let support = SUPPORT
        .lines()
        .filter(|line| !line.starts_with("| Board6 |"))
        .collect::<Vec<_>>()
        .join("\n");
    let support = format!("{support}\nBoard6 is mentioned only in prose.\n");
    assert_ne!(fixture_families()?, documented_families(&support));
    Ok(())
}

#[test]
fn inventory_rejects_a_row_with_no_fixture() -> Result<(), Box<dyn std::error::Error>> {
    let support = format!("{SUPPORT}\n| AbsentFixtureFamily | Unread | None | None |\n");
    assert_ne!(fixture_families()?, documented_families(&support));
    Ok(())
}

#[test]
fn inventory_reads_only_first_column_and_splits_grouped_families() {
    let support = "\n## Record-kind and field-loss audit\n\n\
        | Record kind or stream family | Status |\n\
        |---|---|\n\
        | Tracks6 (0x04); Arcs6 (0x01) | Board6 |\n\
        | Stream family | Status |\n\
        | ModelsNoEmbed | Models |\n";
    assert_eq!(
        documented_families(support),
        ["Arcs6", "ModelsNoEmbed", "Tracks6"]
            .into_iter()
            .map(str::to_string)
            .collect()
    );
}
