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
            let manifest = serde_json::to_vec_pretty(&pkg.manifest)?;
            // We retain the flat manifest for existing artifact consumers, and the complete
            // package under fixture/mode for field-level hash derivations.
            if let Some(dir) = std::env::var_os("ALTIUM_DUMP_DIR") {
                let file =
                    Path::new(&dir).join(format!("{}-{mode}.json", relative.replace('/', "_")));
                std::fs::create_dir_all(&dir)?;
                std::fs::write(file, &manifest)?;
                let dump = Path::new(&dir).join(&relative).join(mode);
                dump_package(&dump, &pkg.files, &manifest)?;
            }
            pkg.files.push((package::MANIFEST_FILE.into(), manifest));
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

fn dump_package(
    dir: &Path,
    files: &[(String, Vec<u8>)],
    manifest: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(package::MANIFEST_FILE), manifest)?;
    for (name, bytes) in files {
        let file = dir.join(name);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, bytes)?;
    }
    Ok(())
}

#[test]
fn dump_keeps_manifest_and_nested_model_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("altium-dump-test-{}", std::process::id()));
    let files = vec![("models/body.step".to_owned(), b"STEP bytes".to_vec())];
    dump_package(&root, &files, b"{}")?;
    assert_eq!(std::fs::read(root.join("manifest.json"))?, b"{}");
    assert_eq!(std::fs::read(root.join("models/body.step"))?, b"STEP bytes");
    std::fs::remove_dir_all(root)?;
    Ok(())
}
