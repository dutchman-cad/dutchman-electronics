//! Keep the dimension reference's named regression tests resolvable.
#![allow(clippy::unwrap_used)]

use std::path::Path;

fn has_test(source: &str, name: &str) -> bool {
    let mut annotated = false;
    for line in source.lines().map(str::trim) {
        if line == "#[test]" {
            annotated = true;
        } else if line.starts_with("#[") || line.is_empty() || line.starts_with("//") {
            continue;
        } else {
            if annotated && line.starts_with(&format!("fn {name}(")) {
                return true;
            }
            annotated = false;
        }
    }
    false
}

fn check_references(document: &str, docs: &Path) -> Result<usize, String> {
    let mut checked = 0;
    for row in document.lines().filter(|line| line.starts_with("| ")) {
        let cell = row.split('|').rev().nth(1).unwrap().trim();
        if cell == "Test function" || cell.starts_with("None:") {
            continue;
        }
        let (name, target) = cell
            .strip_prefix("[`")
            .and_then(|s| s.strip_suffix(')'))
            .and_then(|s| s.split_once("`]("))
            .ok_or_else(|| format!("invalid test reference: {cell}"))?;
        let source = std::fs::read_to_string(docs.join(target))
            .map_err(|error| format!("{target}: {error}"))?;
        if !has_test(&source, name) {
            return Err(format!("{target} has no test function {name}"));
        }
        checked += 1;
    }
    Ok(checked)
}

#[test]
fn dimension_rows_name_existing_tests() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let document = std::fs::read_to_string(docs.join("dimensions.md")).unwrap();
    assert_eq!(check_references(&document, &docs).unwrap(), 5);
    let broken = document.replacen(
        "tables_keep_cell_text_and_dimensions_and_images_are_info",
        "dimension_test_that_does_not_exist",
        1,
    );
    assert!(check_references(&broken, &docs).is_err());
}

#[test]
fn ordinary_functions_and_comments_are_not_tests() {
    assert!(!has_test("fn helper() {}", "helper"));
    assert!(!has_test("// fn missing() {}", "missing"));
    assert!(has_test("#[test]\nfn regression() {}", "regression"));
    assert!(!has_test("#[test]\nfn longer_name() {}", "longer"));
}
