//! Keep the field reference aligned with complete CLI packages and the optional-field contract.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn paths(value: &Value, prefix: &str, found: &mut BTreeSet<String>) {
    if !prefix.is_empty() {
        found.insert(prefix.to_owned());
    }
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                paths(child, &path, found);
            }
        }
        Value::Array(array) => {
            for child in array {
                paths(child, &format!("{prefix}[]"), found);
            }
        }
        _ => {}
    }
}

// Optional capabilities (model negotiation, installed libraries, variants, and build mode)
// need not occur in a saved board. The schema records those writer-supported paths.
fn schema_paths(schema: &Value, node: &Value, prefix: &str, found: &mut BTreeSet<String>) {
    if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
        schema_paths(
            schema,
            &schema["$defs"][reference.trim_start_matches("#/$defs/")],
            prefix,
            found,
        );
        return;
    }
    if !prefix.is_empty() {
        found.insert(prefix.to_owned());
    }
    if let Some(choices) = node.get("oneOf").and_then(Value::as_array) {
        for choice in choices {
            schema_paths(schema, choice, prefix, found);
        }
    }
    if let Some(properties) = node.get("properties").and_then(Value::as_object) {
        for (key, child) in properties {
            let path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            schema_paths(schema, child, &path, found);
        }
    }
    if let Some(items) = node.get("items") {
        schema_paths(schema, items, &format!("{prefix}[]"), found);
    }
}

fn files(dir: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            files(&path, found)?;
        } else {
            found.push(path);
        }
    }
    Ok(())
}

fn cc0(path: &Path, root: &Path) -> bool {
    let sibling = path.with_extension("README.txt");
    let mut candidates = vec![sibling];
    for parent in path.ancestors().skip(1).take_while(|p| p.starts_with(root)) {
        candidates.push(parent.join("README.txt"));
    }
    candidates.iter().any(|p| {
        std::fs::read_to_string(p).is_ok_and(|text| text.contains("Released under CC0 1.0"))
    })
}

#[test]
fn every_manifest_field_is_documented() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let document = std::fs::read_to_string(root.join("docs/manifest.md"))?;
    let documented: BTreeSet<String> = document
        .lines()
        .filter_map(|line| {
            line.strip_prefix("| `")
                .and_then(|s| s.split_once('`'))
                .map(|(p, _)| p.to_owned())
        })
        .collect();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../schemas/dutchman.parts-1.schema.json"
    ))?;
    let mut possible = BTreeSet::new();
    schema_paths(&schema, &schema, "", &mut possible);
    let mut observed = BTreeSet::new();
    let output = root
        .join(".lane/manifest-fields")
        .join(std::process::id().to_string());
    for (enabled, krate, extensions) in [
        (cfg!(feature = "altium"), "altium-pcbdoc", &["pcbdoc"][..]),
        (cfg!(feature = "kicad"), "kicad-pcb", &["kicad_pcb"][..]),
        (
            cfg!(feature = "gerber"),
            "gerber",
            &["gbrjob", "gbr", "gtl", "gbl"][..],
        ),
        (cfg!(feature = "tscircuit"), "tscircuit-json", &["json"][..]),
        (cfg!(feature = "eagle"), "eagle-brd", &["brd"][..]),
        (cfg!(feature = "ipc2581"), "ipc2581", &["xml"][..]),
        (cfg!(feature = "gencad"), "gencad", &["cad"][..]),
        (cfg!(feature = "odbpp"), "odbpp", &["matrix"][..]),
    ] {
        if !enabled {
            continue;
        }
        let boards = root.join("crates").join(krate).join("tests/boards");
        let mut inputs = Vec::new();
        files(&boards, &mut inputs)?;
        inputs.sort();
        let mut successes = 0;
        let mut gerber_folders = BTreeSet::new();
        for file in inputs {
            let is_job = krate == "odbpp" && file.ends_with("matrix/matrix");
            let extension = file
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !is_job && !extensions.contains(&extension.as_str()) {
                continue;
            }
            if krate == "gerber" {
                let folder = file.parent().ok_or("Gerber folder")?;
                let has_job = std::fs::read_dir(folder)?
                    .filter_map(std::result::Result::ok)
                    .any(|e| e.path().extension().is_some_and(|ext| ext == "gbrjob"));
                if (has_job && extension != "gbrjob")
                    || !gerber_folders.insert(folder.to_path_buf())
                {
                    continue;
                }
            }
            let input = if is_job {
                file.parent().and_then(Path::parent).ok_or("job root")?
            } else {
                &file
            };
            if !cc0(input, &boards) {
                continue;
            }
            let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
                .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
                .arg("read")
                .arg(input)
                .arg("--out")
                .arg(&output)
                .arg("--json")
                .output()?;
            let reply: Value = serde_json::from_slice(&out.stdout).map_err(|e| {
                format!(
                    "{}: {e}; {}",
                    input.display(),
                    String::from_utf8_lossy(&out.stderr)
                )
            })?;
            if !out.status.success() {
                // Hostile and incomplete fixtures intentionally cannot make a package.
                assert_eq!(reply["ok"], false, "{}: {reply}", input.display());
                assert!(reply.get("error").is_some(), "{}: {reply}", input.display());
                continue;
            }
            let manifest: Value =
                serde_json::from_slice(&std::fs::read(output.join("manifest.json"))?)?;
            assert_eq!(manifest, reply, "{}", input.display());
            paths(&manifest, "", &mut observed);
            successes += 1;
        }
        assert!(successes > 0, "no CC0 packages checked for {krate}");
    }
    let missing: Vec<_> = observed.difference(&documented).collect();
    assert!(
        missing.is_empty(),
        "undocumented manifest paths: {missing:?}"
    );
    possible.extend(observed);
    let invented: Vec<_> = documented.difference(&possible).collect();
    assert!(
        invented.is_empty(),
        "unsupported documented paths: {invented:?}"
    );
    Ok(())
}

#[test]
fn path_collection_retains_containers_and_nested_arrays() {
    let mut found = BTreeSet::new();
    paths(
        &serde_json::json!({"empty": [], "a": [[{"b": null}]]}),
        "",
        &mut found,
    );
    assert_eq!(
        found,
        ["a", "a[]", "a[][]", "a[][].b", "empty"]
            .map(str::to_owned)
            .into()
    );
}
