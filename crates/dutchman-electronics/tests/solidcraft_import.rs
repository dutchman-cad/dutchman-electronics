//! Optional, exhaustive CAD-host import check; see docs/solidcraft-import-check.md.
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]
#![allow(clippy::indexing_slicing)]

use serde_json::{json, Value};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const CC0: &str = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/";

fn walk(dir: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        // We never follow a fixture symlink outside the declared test directory.
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&entry.path(), paths)?;
        } else if kind.is_file() {
            paths.push(entry.path());
        }
    }
    Ok(())
}

fn declared(board: &Path, root: &Path) -> bool {
    let sidecar = board.with_extension("README.txt");
    if fs::read_to_string(sidecar).is_ok_and(|text| text.starts_with(CC0)) {
        return true;
    }
    let mut folder = board.parent();
    while let Some(dir) = folder {
        if fs::read_to_string(dir.join("README.txt")).is_ok_and(|text| text.starts_with(CC0)) {
            return true;
        }
        if dir == root {
            break;
        }
        folder = dir.parent();
    }
    false
}

fn fixtures(root: &Path) -> Result<Vec<PathBuf>> {
    let mut boards = Vec::new();
    for (folder, extension) in [
        ("altium-pcbdoc/tests/boards", "PcbDoc"),
        ("kicad-pcb/tests/boards", "kicad_pcb"),
        ("tscircuit-json/tests/boards", "circuit.json"),
        ("dutchman-electronics/tests/boards", "kicad_pcb"),
        ("dutchman-electronics/tests/fixtures", "circuit.json"),
    ] {
        let dir = root.join("crates").join(folder);
        let mut paths = Vec::new();
        walk(&dir, &mut paths)?;
        for path in paths {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if name.ends_with(&format!(".{extension}"))
                || (extension == "circuit.json" && name == "circuit.json")
            {
                if !declared(&path, &dir) {
                    return Err(format!("{}: no original CC0 declaration", path.display()).into());
                }
                boards.push(path);
            }
        }
    }
    boards.sort();
    if boards.is_empty() {
        return Err("no CC0 board fixtures found".into());
    }
    Ok(boards)
}

/// Partition the sorted inventory without changing its order or omitting a fixture.
fn batch(boards: Vec<PathBuf>, index: usize, count: usize) -> Result<Vec<PathBuf>> {
    if count == 0 || index >= count || count > boards.len() {
        return Err("batch requires 0 <= index < count <= fixture count".into());
    }
    Ok(boards
        .into_iter()
        .enumerate()
        .filter_map(|(i, board)| (i % count == index).then_some(board))
        .collect())
}

#[test]
fn batches_cover_inventory_once_and_reject_invalid_ranges() -> Result<()> {
    let boards: Vec<_> = (0..7).map(|i| PathBuf::from(i.to_string())).collect();
    let mut combined = Vec::new();
    for index in 0..3 {
        let selected = batch(boards.clone(), index, 3)?;
        assert!(!selected.is_empty());
        combined.extend(selected);
    }
    combined.sort();
    assert_eq!(combined, boards);
    for (index, count) in [(0, 0), (3, 3), (0, 8)] {
        assert!(batch(boards.clone(), index, count).is_err());
    }
    Ok(())
}

fn batch_setting(name: &str, default: usize) -> Result<usize> {
    match std::env::var(name) {
        Ok(value) => Ok(value.parse()?),
        Err(std::env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(error.into()),
    }
}

/// Keep command output on disk and bound each import, including a stuck kernel.
fn run(command: &mut Command, log: &Path) -> Result<bool> {
    let stdout = fs::File::create(log)?;
    let stderr = fs::File::create(log.with_extension("stderr"))?;
    let mut child = command
        .stdout(stdout)
        .stderr(stderr)
        .stdin(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if start.elapsed() > Duration::from_secs(120) {
            child.kill()?;
            child.wait()?;
            return Err("command exceeded 120 seconds".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn diagnostics(value: &Value, path: &str, out: &mut Vec<Value>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                let path = format!("{path}/{key}");
                let key = key.to_ascii_lowercase();
                if ["error", "warn", "refus", "drop", "reject"]
                    .iter()
                    .any(|s| key.contains(s))
                    && !matches!(value, Value::Null | Value::Bool(false))
                    && value != &json!(0)
                    && value != &json!([])
                    && value != &json!("")
                    && value != &json!({})
                {
                    out.push(json!({"path": path, "value": value}));
                } else {
                    diagnostics(value, &path, out);
                }
            }
        }
        Value::Array(values) => {
            for (i, value) in values.iter().enumerate() {
                diagnostics(value, &format!("{path}/{i}"), out);
            }
        }
        _ => {}
    }
}

fn summarize(report: &Value) -> Value {
    let mut issues = Vec::new();
    diagnostics(report, "", &mut issues);
    let bodies = report.get("bodies").and_then(Value::as_array);
    let mut details = Vec::new();
    for body in bodies.into_iter().flatten() {
        details.push(json!({
            "faces": body.get("faces"), "closed": body.get("closed"),
            "valid": body.get("valid"), "volume_mm3": body.get("volume_mm3")
        }));
    }
    let closed = !details.is_empty() && details.iter().all(|b| b["closed"] == true);
    let valid = if details.is_empty() || details.iter().any(|b| !b["valid"].is_boolean()) {
        Value::Null
    } else {
        json!(details.iter().all(|b| b["valid"] == true))
    };
    let faces: Option<u64> = details
        .iter()
        .try_fold(0_u64, |sum, b| sum.checked_add(b["faces"].as_u64()?));
    let imported = closed
        && faces.is_some_and(|f| f > 0)
        && issues.is_empty()
        && details
            .iter()
            .all(|b| b["volume_mm3"].as_f64().is_some_and(|v| v > 0.0));
    json!({
        "bodies": details.len(), "faces": faces, "closed": closed, "valid": valid,
        "body_details": details, "diagnostics": issues, "imported": imported,
        "clean": imported && valid == true
    })
}

#[test]
fn summary_requires_geometry_and_preserves_diagnostics() {
    let good = json!({"bodies": [{"faces": 6, "closed": true, "valid": true, "volume_mm3": 1.0}]});
    assert_eq!(summarize(&good)["clean"], true);
    let mut missing = good.clone();
    if let Some(body) = missing["bodies"][0].as_object_mut() {
        body.remove("valid");
    }
    assert_eq!(summarize(&missing)["valid"], Value::Null);
    assert_eq!(summarize(&missing)["clean"], false);
    for bad in [
        json!({}),
        json!({"bodies": []}),
        json!({"bodies": [{"closed": false}]}),
    ] {
        assert_eq!(summarize(&bad)["clean"], false);
    }
    for key in ["warnings", "refused_faces", "dropped_faces", "error"] {
        let mut bad = good.clone();
        bad[key] = json!(["lost face"]);
        assert_eq!(summarize(&bad)["clean"], false);
        assert_eq!(
            summarize(&bad)["diagnostics"][0]["value"],
            json!(["lost face"])
        );
    }
}

#[test]
fn fixture_inventory_includes_each_format_and_requires_cc0() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let boards = fixtures(&root)?;
    for suffix in ["PcbDoc", "kicad_pcb", "circuit.json"] {
        assert!(boards.iter().any(|p| p.to_string_lossy().ends_with(suffix)));
    }
    assert!(
        boards
            .iter()
            .any(|p| p.ends_with("param-project/param-board.PcbDoc"))
            || boards
                .iter()
                .any(|p| p.parent().is_some_and(|d| d.ends_with("param-project")))
    );
    assert!(!declared(&root.join("Cargo.toml"), &root));
    Ok(())
}

#[test]
fn every_cc0_package_step_imports() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let inventory = fixtures(&root)?;
    let fixture_count = inventory.len();
    let batch_index = batch_setting("SOLIDCRAFT_IMPORT_BATCH_INDEX", 0)?;
    let batch_count = batch_setting("SOLIDCRAFT_IMPORT_BATCH_COUNT", 1)?;
    let selected = batch(inventory, batch_index, batch_count)?;
    let selected_count = selected.len();
    let explicit = std::env::var_os("SOLIDCRAFT_CLI");
    let cli = explicit.clone().unwrap_or_else(|| "solidcraft-cli".into());
    let probe = Command::new(&cli).arg("--help").output();
    if explicit.is_none()
        && probe
            .as_ref()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        eprintln!(
            "SKIP: solidcraft-cli is unavailable; set SOLIDCRAFT_CLI to enable import checks"
        );
        return Ok(());
    }
    let help = probe?;
    if !help.status.success() {
        return Err("solidcraft-cli --help failed".into());
    }
    let output = std::env::var_os("SOLIDCRAFT_IMPORT_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(".lane/solidcraft-import"));
    fs::create_dir_all(&output)?;
    // A fresh directory prevents stale packages or reports from passing a new check.
    let output = output.join(format!(
        "run-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&output)?;
    fs::write(output.join("help.txt"), &help.stdout)?;
    let version = Command::new(&cli).arg("--version").output()?;
    fs::write(output.join("version.txt"), &version.stdout)?;
    fs::write(output.join("version.stderr"), &version.stderr)?;
    if !version.status.success() {
        return Err("solidcraft-cli --version failed".into());
    }
    let version = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    let metadata = json!({
        "cli_version": version, "batch_index": batch_index, "batch_count": batch_count,
        "inventory_fixtures": fixture_count, "selected_fixtures": selected_count,
        "selected_boards": selected.iter().map(|p| p.strip_prefix(&root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))).collect::<std::result::Result<Vec<_>, _>>()?
    });
    fs::write(
        output.join("batch.json"),
        serde_json::to_vec_pretty(&metadata)?,
    )?;
    let mut records = Vec::new();
    let mut failures = Vec::new();
    for board in selected {
        let relative = board
            .strip_prefix(&root)?
            .to_string_lossy()
            .replace('\\', "/");
        for bodies in ["standard", "file"] {
            for mask in ["conformal", "flat"] {
                let dir = output.join(&relative).join(format!("{bodies}-{mask}"));
                fs::create_dir_all(&dir)?;
                let packaged = run(
                    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
                        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
                        .env("DUTCHMAN_NO_DOWNLOADS", "1")
                        .args(["read"])
                        .arg(&board)
                        .arg("--out")
                        .arg(dir.join("package"))
                        .args([
                            "--bodies",
                            bodies,
                            "--mask",
                            mask,
                            "--copper",
                            "all",
                            "--accept-overlay",
                            "laminate",
                            "--no-downloads",
                            "--json",
                        ]),
                    &dir.join("package.stdout"),
                );
                if !matches!(packaged, Ok(true)) {
                    failures.push(format!(
                        "{relative}/{bodies}-{mask}: packaging failed: {packaged:?}"
                    ));
                    continue;
                }
                let mut files = Vec::new();
                walk(&dir.join("package"), &mut files)?;
                files.sort();
                let steps: Vec<_> = files
                    .into_iter()
                    .filter(|p| {
                        p.extension().is_some_and(|e| {
                            e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp")
                        })
                    })
                    .collect();
                if steps.is_empty() {
                    failures.push(format!("{relative}/{bodies}-{mask}: package has no STEP"));
                }
                for (i, step) in steps.iter().enumerate() {
                    let report_path = dir.join(format!("import-{i}.json"));
                    let log = dir.join(format!("import-{i}.stdout"));
                    let status = run(
                        Command::new(&cli)
                            .args(["eval", "--in"])
                            .arg(step)
                            .arg("--json-out")
                            .arg(&report_path),
                        &log,
                    );
                    let report = fs::read(&report_path)
                        .ok()
                        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
                    let mut record = summarize(report.as_ref().unwrap_or(&Value::Null));
                    let source = fs::read(step)?;
                    let source = String::from_utf8_lossy(&source);
                    // These are conservative entity counts, not a STEP topology validator.
                    let entities: Vec<_> = source
                        .split('=')
                        .skip(1)
                        .filter_map(|s| s.trim_start().split('(').next())
                        .map(str::trim)
                        .collect();
                    let source_bodies = entities
                        .iter()
                        .filter(|e| {
                            matches!(
                                **e,
                                "MANIFOLD_SOLID_BREP" | "FACETED_BREP" | "BREP_WITH_VOIDS"
                            )
                        })
                        .count();
                    let source_faces = entities
                        .iter()
                        .filter(|e| matches!(**e, "ADVANCED_FACE" | "FACE_SURFACE" | "FACE"))
                        .count();
                    record["source_brep_entities"] = json!(source_bodies);
                    record["source_face_entities"] = json!(source_faces);
                    let missing_geometry = record["bodies"].as_u64().unwrap_or(0)
                        < source_bodies as u64
                        || record["faces"].as_u64().unwrap_or(0) < source_faces as u64;
                    record["possible_geometry_loss"] = json!(missing_geometry);
                    let stderr = fs::read_to_string(log.with_extension("stderr"))?;
                    // Preserve all text diagnostics for review; JSON need not repeat importer warnings.
                    let stdout = fs::read_to_string(&log)?;
                    record["stdout"] = json!(stdout);
                    record["stderr"] = json!(stderr);
                    record["command_ok"] = json!(matches!(status, Ok(true)));
                    record["command_error"] = json!(status.err().map(|e| e.to_string()));
                    record["file"] = json!(step
                        .strip_prefix(&output)?
                        .to_string_lossy()
                        .replace('\\', "/"));
                    record["report"] = json!(report_path
                        .strip_prefix(&output)?
                        .to_string_lossy()
                        .replace('\\', "/"));
                    let text_warning = [&stdout, &stderr].iter().any(|s| {
                        let s = s.to_ascii_lowercase();
                        ["warn", "refus", "drop", "reject", "error"]
                            .iter()
                            .any(|w| s.contains(w))
                    });
                    if record["command_ok"] != true || text_warning || missing_geometry {
                        record["clean"] = json!(false);
                        record["imported"] = json!(false);
                    }
                    if record["clean"] != true {
                        failures.push(format!("{}: see {}", step.display(), report_path.display()));
                    }
                    records.push(record);
                    fs::write(
                        output.join("results.json"),
                        serde_json::to_vec_pretty(&json!({
                            "campaign": metadata, "files_checked": records.len(),
                            "clean": records.iter().filter(|r| r["clean"] == true).count(),
                            "files": records, "failures": failures
                        }))?,
                    )?;
                }
            }
        }
    }
    fs::write(
        output.join("results.json"),
        serde_json::to_vec_pretty(&json!({
            "campaign": metadata, "files_checked": records.len(),
            "clean": records.iter().filter(|r| r["clean"] == true).count(),
            "files": records, "failures": failures
        }))?,
    )?;
    fs::write(
        output.join("failures.json"),
        serde_json::to_vec_pretty(&failures)?,
    )?;
    assert!(
        failures.is_empty(),
        "{} cases require review; reports: {}",
        failures.len(),
        output.display()
    );
    Ok(())
}
