#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Externally supplied CAM files are never downloaded by tests.
use gerber::{read_set, SetFile};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[test]
fn pinned_eagle_cam_sets() {
    let Ok(root) = std::env::var("DUTCHMAN_EAGLE_GERBERS") else {
        eprintln!("Skipping Eagle CAM references: DUTCHMAN_EAGLE_GERBERS unset");
        return;
    };
    let mut sets: BTreeMap<String, Vec<SetFile>> = BTreeMap::new();
    for line in include_str!("../../../fixtures/eagle/gerbers.tsv")
        .lines()
        .skip(1)
    {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 8, "invalid reference manifest row");
        if row[6] != "usable" {
            eprintln!("Unmeasured {}: {} ({})", row[0], row[6], row[7]);
            continue;
        }
        assert!(!row[3].is_empty(), "usable reference must name a file");
        let relative = std::path::Path::new(row[3]);
        assert!(relative
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_))));
        let bytes = std::fs::read(std::path::Path::new(&root).join(row[0]).join(relative)).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            row[4],
            "{}",
            row[3]
        );
        sets.entry(row[0].to_string()).or_default().push(SetFile {
            name: row[3].to_string(),
            bytes,
        });
    }
    assert!(
        !sets.is_empty(),
        "no usable pinned CAM sets: measurement remains blocked"
    );
    for (name, files) in sets {
        let result = read_set(&files[0].name, &files).unwrap();
        for note in result.notes {
            let message = note.message.to_lowercase();
            assert!(
                !message.contains("unknown") && !message.contains("unsupported"),
                "{name}: {}",
                note.message
            );
        }
    }
}
