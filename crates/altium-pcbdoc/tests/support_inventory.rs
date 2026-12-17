//! Keep the documented stream inventory tied to our original CC0 fixtures.

use std::path::Path;

const SUPPORT: &str = include_str!("../../../docs/support/altium.md");

fn check_boards(directory: &Path) -> Result<usize, Box<dyn std::error::Error>> {
    let mut checked = 0;
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            checked += check_boards(&path)?;
        } else if path.extension().is_some_and(|ext| ext == "PcbDoc") {
            let bytes = std::fs::read(&path)?;
            for stream in altium_pcbdoc::list_streams(&bytes)? {
                let family = stream.path.trim_start_matches('/').split('/').next();
                if let Some(family) = family {
                    assert!(
                        SUPPORT.contains(family),
                        "{}: undocumented stream family {family}",
                        path.display()
                    );
                }
            }
            checked += 1;
        }
    }
    Ok(checked)
}

#[test]
fn support_inventory_names_every_fixture_stream_family() -> Result<(), Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    assert!(check_boards(&boards)? > 0);
    Ok(())
}
