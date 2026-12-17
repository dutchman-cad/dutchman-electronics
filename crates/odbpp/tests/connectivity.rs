//! The copper connectivity check on every one of our CC0 exports. We drew these boards, so a short
//! between two nets would mean that the reader placed copper wrongly.
use board_model::{connectivity::check, ReadError};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::{Path, PathBuf};

/// An export folder as a job tree.
struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

/// Net names with a count, in name order.
type Counts = &'static [(&'static str, usize)];

/// Each export's islands per net, then its areas of pour copper joined to nothing, per net. The
/// numbers come from the export's own `features` and `eda/data` files. More than one island on a
/// net is copper that the test board leaves unconnected.
const EXPORTS: [(&str, Counts, Counts); 12] = [
    ("k10-empty-outline", &[], &[]),
    ("k10-four-layer-stackup", &[], &[]),
    ("k10-model-placements", &[], &[]),
    ("k10-one-bottom-resistor", &[], &[]),
    ("k10-one-resistor", &[], &[]),
    ("k10-one-thru-hole-pads", &[], &[]),
    // GND: a bottom track and a via apart from it. SIG: a top track and an arc apart from it.
    ("k10-one-track-arc-via", &[("GND", 2), ("SIG", 2)], &[]),
    // SIG: one through via. GND: the top pour, which clears that via.
    ("k10-one-zone", &[("SIG", 1)], &[("GND", 1)]),
    ("k10-outline-shapes", &[], &[]),
    ("k10-silkscreen", &[], &[]),
    // Seven separate vias, all on SIG.
    // GND planes on all four layers; every via is on GND, so its barrel joins them all.
    ("k10-via-fill", &[("GND", 1)], &[]),
    ("k10-via-tenting-spans", &[("SIG", 7)], &[]),
];

fn counts(found: &std::collections::BTreeMap<String, usize>) -> Vec<(&str, usize)> {
    found.iter().map(|(net, n)| (net.as_str(), *n)).collect()
}

#[test]
fn no_export_has_a_short() -> Result<(), Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut folders = 0;
    for entry in std::fs::read_dir(&boards)? {
        folders += usize::from(entry?.path().is_dir());
    }
    assert_eq!(folders, EXPORTS.len(), "an export has no pinned counts");
    for (name, nets, isolated) in EXPORTS {
        let root = boards.join(name);
        let job = read_job(
            &std::fs::read(root.join(INFO_PATH))?,
            &std::fs::read(root.join(MATRIX_PATH))?,
        )?;
        let (result, notes) = check(&job.read(&Folder(root))?.board);
        assert!(result.complete, "{name}: {notes:?}");
        assert!(result.shorts.is_empty(), "{name}: {notes:?}");
        assert_eq!(counts(&result.nets), nets, "{name}");
        assert_eq!(counts(&result.isolated), isolated, "{name}");
    }
    Ok(())
}
