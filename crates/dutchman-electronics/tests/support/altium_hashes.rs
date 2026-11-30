use dutchman_electronics::{overlay, package};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

fn boards(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            boards(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("PcbDoc"))
        {
            out.push(path);
        }
    }
    Ok(())
}

pub fn hashes() -> Result<BTreeMap<String, BTreeMap<String, String>>, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let mut paths = Vec::new();
    boards(&root, &mut paths)?;
    paths.sort();
    let mut result = BTreeMap::new();
    for path in paths {
        let relative = path
            .strip_prefix(&root)?
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let bytes = std::fs::read(&path)?;
        for (mode, selection) in [
            ("default", package::Selection::default()),
            (
                "laminate-all-conformal",
                package::Selection {
                    copper: overlay::Copper::All,
                    accept: package::Accept { laminate: true },
                    ..package::Selection::default()
                },
            ),
            (
                "laminate-all-flat",
                package::Selection {
                    copper: overlay::Copper::All,
                    accept: package::Accept { laminate: true },
                    mask: overlay::Mask::Flat,
                    ..package::Selection::default()
                },
            ),
        ] {
            let mut pkg = package::build_selected(&path, &bytes, &[], &[], &selection)
                .map_err(|e| format!("{relative}/{mode}: {e}"))?;
            pkg.files.push((
                package::MANIFEST_FILE.into(),
                serde_json::to_vec_pretty(&pkg.manifest)?,
            ));
            let files = pkg
                .files
                .into_iter()
                .map(|(name, bytes)| (name, format!("{:x}", Sha256::digest(&bytes))))
                .collect();
            result.insert(format!("{relative}/{mode}"), files);
        }
    }
    Ok(result)
}
