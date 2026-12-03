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
    let derivation: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/altium-loss-note-derivation.json"
    ))?;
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
            verify_note_derivation(&pkg.manifest, &format!("{relative}/{mode}"), &derivation)?;
            let manifest = serde_json::to_vec_pretty(&pkg.manifest)?;
            // ALTIUM_DUMP_DIR keeps each manifest so a platform difference can be read, not
            // only seen as a changed hash (CI uploads it when the identity test fails).
            if let Some(dir) = std::env::var_os("ALTIUM_DUMP_DIR") {
                let file =
                    Path::new(&dir).join(format!("{}-{mode}.json", relative.replace('/', "_")));
                std::fs::create_dir_all(&dir)?;
                std::fs::write(file, &manifest)?;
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

/// Removing exactly the declared added notes must reproduce the previous manifest byte for byte.
fn verify_note_derivation(
    manifest: &serde_json::Value,
    package: &str,
    derivation: &serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let proof = derivation
        .get("packages")
        .and_then(|p| p.get(package))
        .ok_or("missing package derivation")?;
    let note_set = proof
        .get("added_notes")
        .and_then(|a| a.get("note_set"))
        .and_then(serde_json::Value::as_str)
        .ok_or("missing note set name")?;
    let additions = derivation
        .get("note_sets")
        .and_then(|s| s.get(note_set))
        .and_then(serde_json::Value::as_array)
        .ok_or("missing note set")?;
    let mut original = manifest.clone();
    let notes = original
        .get_mut("notes")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or("missing notes")?;
    let mut indices = std::collections::BTreeSet::new();
    for addition in additions {
        let index = usize::try_from(
            addition
                .get("index")
                .and_then(serde_json::Value::as_u64)
                .ok_or("missing note index")?,
        )?;
        let note = notes.get(index).ok_or("added note index outside notes")?;
        assert_eq!(note.get("message"), addition.get("message"), "{package}");
        assert_eq!(note.get("severity"), addition.get("severity"), "{package}");
        assert!(indices.insert(index), "duplicate note index in {package}");
    }
    let mut index = 0usize;
    notes.retain(|_| {
        let keep = !indices.contains(&index);
        index = index.saturating_add(1);
        keep
    });
    let old = proof
        .get("old_manifest_sha256")
        .and_then(serde_json::Value::as_str)
        .ok_or("missing previous manifest hash")?;
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec_pretty(&original)?)
        ),
        old,
        "non-note manifest field or existing note changed in {package}"
    );
    Ok(())
}
