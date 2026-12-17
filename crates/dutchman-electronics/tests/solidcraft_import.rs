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
                if [
                    "error",
                    "warn",
                    "refus",
                    "drop",
                    "reject",
                    "notes",
                    "open_bodies_skipped",
                ]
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

// STEP's geometric hemisphere boundary is its equator. SolidCraft can add UV seams
// without changing that boundary, volume, or shell; retain the warning in diagnostics.
fn accepted_sphere_seam(issue: &Value) -> bool {
    issue["path"]
        .as_str()
        .is_some_and(|p| p.starts_with("/timeline/") && p.ends_with("/warning"))
        && issue["value"].as_str().is_some_and(|s| {
            s.starts_with("solid '")
                && s.ends_with("': 2 seam edges added to faces that wind around their surface")
        })
}

fn summarize(report: &Value) -> Value {
    let mut issues = Vec::new();
    diagnostics(report, "", &mut issues);
    let bodies = report.get("bodies").and_then(Value::as_array);
    let mut details = Vec::new();
    for body in bodies.into_iter().flatten() {
        details.push(json!({
            "faces": body.get("faces"), "closed": body.get("closed"),
            "valid": body.get("valid"), "volume_mm3": body.get("volume_mm3"),
            "kernel": body.get("kernel"), "notes": body.get("notes")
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
    let kernel_faces: Option<u64> = details.iter().try_fold(0_u64, |sum, b| {
        sum.checked_add(b["kernel"]["faces"].as_u64()?)
    });
    let imported = closed
        && kernel_faces.is_some_and(|f| f > 0)
        && details.iter().all(|b| {
            b["kernel"]["shells"].as_u64().is_some_and(|s| s > 0)
                && b["kernel"]["faces"].as_u64().is_some_and(|f| f > 0)
                && b["faces"].as_u64().is_some_and(|f| f > 0)
                && b["valid"] != false
        })
        && faces.is_some_and(|f| f > 0)
        && issues.iter().all(accepted_sphere_seam)
        && details
            .iter()
            .all(|b| b["volume_mm3"].as_f64().is_some_and(|v| v > 0.0));
    json!({
        "bodies": details.len(), "faces": faces, "kernel_faces": kernel_faces,
        "closed": closed, "valid": valid,
        "body_details": details, "diagnostics": issues, "imported": imported,
        "clean": imported
    })
}

/// Apply the same checks to fresh imports and saved reports.
fn classify(
    report: &Value,
    source_bodies: u64,
    source_faces: u64,
    command_ok: bool,
    stdout: &str,
    stderr: &str,
) -> Value {
    let mut record = summarize(report);
    let missing_geometry = record["bodies"].as_u64().unwrap_or(0) < source_bodies
        || record["kernel_faces"].as_u64().unwrap_or(0) < source_faces;
    record["source_brep_entities"] = json!(source_bodies);
    record["source_face_entities"] = json!(source_faces);
    record["possible_geometry_loss"] = json!(missing_geometry);
    record["command_ok"] = json!(command_ok);
    record["stdout"] = json!(stdout);
    record["stderr"] = json!(stderr);
    let text_warning = [stdout, stderr].iter().any(|s| {
        let s = s.to_ascii_lowercase();
        ["warn", "refus", "drop", "reject", "error"]
            .iter()
            .any(|w| s.contains(w))
    });
    if !command_ok || text_warning || missing_geometry {
        record["clean"] = json!(false);
        record["imported"] = json!(false);
    }
    record
}

fn report_excerpt(name: &str) -> Result<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/solidcraft-reports")
        .join(format!("{name}.json"));
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

#[test]
fn summary_accepts_0541_without_valid_and_uses_kernel_faces() -> Result<()> {
    let good = report_excerpt("closed-board")?;
    let summary = classify(&good, 1, 144, true, "", "");
    assert_eq!(summary["valid"], Value::Null);
    assert_eq!(summary["faces"], 82);
    assert_eq!(summary["kernel_faces"], 144);
    assert_eq!(summary["clean"], true);
    assert_eq!(summary["possible_geometry_loss"], false);
    for (bodies, faces) in [(2, 144), (1, 145)] {
        assert_eq!(
            classify(&good, bodies, faces, true, "", "")["possible_geometry_loss"],
            true
        );
    }
    for (ok, out, err) in [
        (false, "", ""),
        (true, "warning: repair", ""),
        (true, "", "error: import"),
    ] {
        assert_eq!(classify(&good, 1, 144, ok, out, err)["clean"], false);
    }
    Ok(())
}

#[test]
fn summary_accepts_only_the_exact_sphere_seam_warning() -> Result<()> {
    let report = report_excerpt("sphere-seams")?;
    let summary = classify(&report, 1, 2, true, "", "");
    assert_eq!(summary["clean"], true);
    assert!(!summary["diagnostics"]
        .as_array()
        .ok_or("diagnostics missing")?
        .is_empty());
    let mut bad = report.clone();
    bad["timeline"][0]["warning"] = json!("solid 'sphere': needs repair");
    assert_eq!(summarize(&bad)["clean"], false);
    Ok(())
}

#[test]
fn summary_preserves_real_warnings_and_rejects_missing_geometry() -> Result<()> {
    for name in ["touching-loops", "edge-gaps"] {
        let summary = summarize(&report_excerpt(name)?);
        assert_eq!(summary["clean"], false);
        assert!(!summary["diagnostics"]
            .as_array()
            .ok_or("diagnostics missing")?
            .is_empty());
    }
    let good = report_excerpt("closed-board")?;
    for (path, value) in [
        ("/bodies/0/closed", json!(false)),
        ("/bodies/0/valid", json!(false)),
        ("/bodies/0/kernel/shells", json!(0)),
        ("/bodies/0/kernel/faces", Value::Null),
        ("/bodies/0/volume_mm3", json!(0)),
        ("/bodies/0/notes", json!(["repair needed"])),
        ("/total/open_bodies_skipped", json!(1)),
        ("/timeline/0/error", json!("import failed")),
        ("/bodies", json!([])),
    ] {
        let mut bad = good.clone();
        // `valid` is absent in the real report, so insert it explicitly.
        if path == "/bodies/0/valid" {
            bad["bodies"][0]["valid"] = value;
        } else {
            *bad.pointer_mut(path).ok_or("missing report field")? = value;
        }
        assert_eq!(summarize(&bad)["clean"], false, "{path}");
    }
    assert_eq!(summarize(&Value::Null)["clean"], false);
    Ok(())
}

#[test]
fn reduced_repros_have_complete_references_and_expected_faces() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/solidcraft-reports");
    for (name, faces) in [
        ("body-sphere", 2),
        ("k10-holes-point-touch", 14),
        ("rounded-corners", 10),
    ] {
        let text = fs::read_to_string(root.join(format!("{name}.step")))?;
        let entities: std::collections::BTreeMap<_, _> = text
            .lines()
            .filter_map(|line| line.strip_prefix('#')?.split_once('='))
            .map(|(id, value)| Ok((id.parse::<u64>()?, value)))
            .collect::<Result<_>>()?;
        assert_eq!(
            entities
                .values()
                .filter(|v| v.starts_with("ADVANCED_FACE("))
                .count(),
            faces
        );
        assert_eq!(
            entities
                .values()
                .filter(|v| v.starts_with("CLOSED_SHELL("))
                .count(),
            1
        );
        for entity in entities.values() {
            for reference in entity.split('#').skip(1) {
                let id: u64 = reference
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()?;
                assert!(entities.contains_key(&id), "{name}: missing #{id}");
            }
        }
    }
    let sphere = report_excerpt("sphere-seams")?;
    let volume = sphere["bodies"][0]["volume_mm3"]
        .as_f64()
        .ok_or("missing volume")?;
    assert!((volume - 4.0 * std::f64::consts::PI * 0.499999_f64.powi(3) / 3.0).abs() < 0.001);
    let slots = report_excerpt("touching-loops")?;
    let volume = slots["bodies"][0]["volume_mm3"]
        .as_f64()
        .ok_or("missing volume")?;
    assert!((volume - (1500.0 - 4.0 - std::f64::consts::PI / 2.0) * 1.51).abs() < 0.001);
    Ok(())
}

/// Offline only: never launches the package writer or the CAD host.
#[test]
#[ignore = "set SOLIDCRAFT_RECLASSIFY_ROOT to the saved campaign directory"]
fn reclassify_saved_reports() -> Result<()> {
    let root =
        PathBuf::from(std::env::var_os("SOLIDCRAFT_RECLASSIFY_ROOT").ok_or("missing report root")?);
    let mut paths = Vec::new();
    walk(&root, &mut paths)?;
    paths.sort();
    let mut batches = Vec::new();
    for path in paths
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "results.json"))
    {
        let old: Value = serde_json::from_slice(&fs::read(&path)?)?;
        let base = path.parent().ok_or("missing report parent")?;
        let mut records = Vec::new();
        for file in old["files"].as_array().ok_or("missing files")? {
            let report: Value = serde_json::from_slice(&fs::read(
                base.join(file["report"].as_str().ok_or("missing report path")?),
            )?)?;
            let mut record = classify(
                &report,
                file["source_brep_entities"]
                    .as_u64()
                    .ok_or("missing source bodies")?,
                file["source_face_entities"]
                    .as_u64()
                    .ok_or("missing source faces")?,
                file["command_ok"] == true,
                file["stdout"].as_str().unwrap_or_default(),
                file["stderr"].as_str().unwrap_or_default(),
            );
            record["file"] = file["file"].clone();
            record["report"] = file["report"].clone();
            records.push(record);
        }
        batches.push(
            json!({"campaign": old["campaign"], "files_checked": records.len(),
            "clean": records.iter().filter(|r| r["clean"] == true).count(), "files": records}),
        );
    }
    if batches.is_empty() {
        return Err("no saved results".into());
    }
    fs::write(
        root.join("reclassified.json"),
        serde_json::to_vec_pretty(&batches)?,
    )?;
    Ok(())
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
                    let stderr = fs::read_to_string(log.with_extension("stderr"))?;
                    let stdout = fs::read_to_string(&log)?;
                    let mut record = classify(
                        report.as_ref().unwrap_or(&Value::Null),
                        source_bodies as u64,
                        source_faces as u64,
                        matches!(status, Ok(true)),
                        &stdout,
                        &stderr,
                    );
                    record["command_error"] = json!(status.err().map(|e| e.to_string()));
                    record["file"] = json!(step
                        .strip_prefix(&output)?
                        .to_string_lossy()
                        .replace('\\', "/"));
                    record["report"] = json!(report_path
                        .strip_prefix(&output)?
                        .to_string_lossy()
                        .replace('\\', "/"));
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
