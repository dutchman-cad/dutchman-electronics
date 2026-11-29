//! A tscircuit source file (`.tsx`) into Circuit JSON, by running the tscircuit CLI:
//! `tsci export <file> -f circuit-json -o <tmp>`. The CLI is found on the PATH, or at the path
//! in `DUTCHMAN_TSCI`. Without it, a `.tsx` file cannot be read; a `.circuit.json` can.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest `tsci export` may run.
const TIME_LIMIT: Duration = Duration::from_secs(300);

/// A file in the temporary folder that is removed when dropped.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn temp(suffix: &str) -> TempFile {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or_default();
    TempFile(std::env::temp_dir().join(format!(
        "dutchman-electronics-{}-{nanos}{suffix}",
        std::process::id()
    )))
}

/// Compiles a `.tsx` board with the tscircuit CLI and returns its Circuit JSON.
pub fn compile(path: &Path) -> Result<Vec<u8>, String> {
    let tsci = std::env::var_os("DUTCHMAN_TSCI")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tsci"));
    compile_with(path, &tsci)
}

fn compile_with(path: &Path, tsci: &Path) -> Result<Vec<u8>, String> {
    let out = temp(".circuit.json");
    let log = temp(".log");
    let log_file = std::fs::File::create(&log.0).map_err(|e| format!("cannot write a log: {e}"))?;
    let mut child = Command::new(tsci)
        .arg("export")
        .arg(path)
        .args(["-f", "circuit-json", "-o"])
        .arg(&out.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log_file))
        .spawn()
        .map_err(|e| {
            format!(
                "cannot run the tscircuit CLI ({}): {e}. Install it (npm install -g @tscircuit/cli) \
                 or export a .circuit.json and read that",
                tsci.display()
            )
        })?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > TIME_LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "tsci export took longer than {} s and was stopped",
                    TIME_LIMIT.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("tsci export: {e}")),
        }
    };
    if !status.success() {
        let log_bytes = crate::package::read_file(&log.0).unwrap_or_default();
        let said = String::from_utf8_lossy(&log_bytes);
        let tail: String = said
            .lines()
            .rev()
            .take(5)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!("tsci export failed ({status}):\n{tail}"));
    }
    crate::package::read_file(&out.0)
}

/// Reuse a fresh tsci build result, otherwise compile once and seed an absent output.
pub fn load(path: &Path) -> Result<(Vec<u8>, serde_json::Value, Vec<serde_json::Value>), String> {
    load_with(path, compile)
}

fn load_with(
    path: &Path,
    compile: impl FnOnce(&Path) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, serde_json::Value, Vec<serde_json::Value>), String> {
    use serde_json::json;
    let root = crate::source_inputs::project_root(path)?;
    let entry = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    let relative = entry.strip_prefix(&root).map_err(|e| e.to_string())?;
    let stem = relative.with_extension("");
    let name = stem
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid entry name")?;
    let name = name
        .strip_suffix(".circuit")
        .or_else(|| name.strip_suffix(".board"))
        .unwrap_or(name);
    let dist = root
        .join("dist")
        .join(stem.with_file_name(name))
        .join("circuit.json");
    let inputs = crate::source_inputs::collect(path)?;
    let modified = std::fs::metadata(&dist).and_then(|m| m.modified()).ok();
    let fresh = modified.is_some_and(|time| {
        inputs.iter().all(|i| {
            i.get("path")
                .and_then(serde_json::Value::as_str)
                .and_then(|p| std::fs::metadata(root.join(p)).ok())
                .and_then(|m| m.modified().ok())
                .is_some_and(|m| m < time)
        })
    });
    let shown = crate::source_inputs::relative(&root, &dist);
    if fresh {
        return Ok((
            crate::package::read_file(&dist)?,
            json!({"kind": "tsci-build-output", "path": shown}),
            Vec::new(),
        ));
    }
    let bytes = compile(path)?;
    let write = || -> Result<(), String> {
        use std::io::Write;
        let parent = dist.parent().ok_or("output has no folder")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dist)
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())
    };
    let result = write();
    let notes = match &result {
        Ok(()) => Vec::new(),
        Err(e) => vec![
            json!({"severity": "Info", "message": format!("Circuit JSON was built, but {shown} was not written (existing files are preserved): {e}")}),
        ],
    };
    Ok((
        bytes,
        json!({"kind": "built", "path": shown, "written_to_dist": result.is_ok()}),
        notes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_missing_cli_gives_an_actionable_error() {
        let path = std::env::temp_dir()
            .join(format!("de-no-tsci-{}", std::process::id()))
            .join("missing-executable");
        let error = compile_with(Path::new("entry.tsx"), &path).unwrap_err();
        assert!(error.contains("cannot run the tscircuit CLI"));
        assert!(error.contains(".circuit.json"));
    }
    #[test]
    fn build_output_is_reused_or_preserved() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-tsci-dist-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub"))?;
        std::fs::write(root.join("package.json"), "{}")?;
        let entry = root.join("sub/b.circuit.tsx");
        std::fs::write(&entry, "export default 1")?;
        let dist = root.join("dist/sub/b/circuit.json");
        let (bytes, source, notes) = load_with(&entry, |_| Ok(b"first".to_vec()))?;
        assert_eq!(bytes, b"first");
        assert_eq!(source["written_to_dist"], true);
        assert!(notes.is_empty());
        assert_eq!(std::fs::read(&dist)?, b"first");
        // Set explicit times so the test does not depend on filesystem clock precision.
        let now = std::time::SystemTime::now();
        std::fs::File::options()
            .write(true)
            .open(&dist)?
            .set_times(std::fs::FileTimes::new().set_modified(now + Duration::from_secs(5)))?;
        let (_, source, _) = load_with(&entry, |_| Err("fake tsci must not run".into()))?;
        assert_eq!(source["kind"], "tsci-build-output");
        assert_eq!(source["path"], "dist/sub/b/circuit.json");
        std::fs::File::options()
            .write(true)
            .open(&entry)?
            .set_times(std::fs::FileTimes::new().set_modified(now + Duration::from_secs(10)))?;
        let (bytes, source, notes) = load_with(&entry, |_| Ok(b"second".to_vec()))?;
        assert_eq!(bytes, b"second");
        assert_eq!(source["written_to_dist"], false);
        assert_eq!(notes.len(), 1);
        assert_eq!(std::fs::read(&dist)?, b"first");
        assert!(load_with(&entry, |_| Err(
            "cannot run the tscircuit CLI: missing executable".into()
        ))
        .unwrap_err()
        .contains("cannot run the tscircuit CLI"));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
