//! A tscircuit source file (`.tsx`) into Circuit JSON, by running the tscircuit CLI:
//! `tsci export <file> -f circuit-json -o <tmp>`. The CLI is found on the PATH (on Windows also
//! as npm's `tsci.cmd`), or at the path in `DUTCHMAN_TSCI`. Follow-build mode reads saved Circuit JSON without the CLI.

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
    let tsci = if cfg!(windows) {
        std::env::var_os("PATH")
            .and_then(|paths| on_path(&tsci, std::env::split_paths(&paths), WINDOWS_LAUNCHERS))
            .unwrap_or(tsci)
    } else {
        tsci
    };
    compile_with(path, &tsci)
}

/// What npm installs a command line tool as on Windows: an `.exe` launcher from some
/// installers, `.cmd` and `.ps1` scripts from npm itself. Windows starts a bare name only as an
/// `.exe`, so the `.cmd` is looked up on the PATH here.
const WINDOWS_LAUNCHERS: &[&str] = &["exe", "cmd", "bat"];

/// The first `<dir>/<name>.<extension>` that exists, trying each folder of `dirs` in order and
/// each extension in order. `None` when `name` already has a folder or an extension, or when
/// nothing is found.
fn on_path(
    name: &Path,
    dirs: impl IntoIterator<Item = PathBuf>,
    extensions: &[&str],
) -> Option<PathBuf> {
    if name.extension().is_some() || name.components().count() != 1 {
        return None;
    }
    dirs.into_iter().find_map(|dir| {
        extensions
            .iter()
            .map(|extension| dir.join(name).with_extension(extension))
            .find(|candidate| candidate.is_file())
    })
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

/// Select exactly one source for this board; never writes into the project.
pub(crate) fn source(
    path: &Path,
    mode: Option<crate::package::TscircuitMode>,
) -> Result<(serde_json::Value, Option<PathBuf>), String> {
    use crate::package::TscircuitMode;
    use serde_json::json;
    let root = crate::source_inputs::project_root(path)?;
    let entry = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    if crate::extension_of(path).as_deref() == Some("circuit.json") {
        return Ok((
            json!({"mode": "circuit-json", "path": crate::source_inputs::relative(&root, &entry)}),
            Some(entry),
        ));
    }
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
    let mode = mode.unwrap_or(if dist.is_file() {
        TscircuitMode::FollowBuild
    } else {
        TscircuitMode::Build
    });
    match mode {
        TscircuitMode::FollowBuild => {
            if !dist.is_file() {
                return Err(format!(
                    "expected Circuit JSON at {}; run `tsci build` to create it",
                    plain_display(&dist)
                ));
            }
            Ok((
                json!({"mode": "follow-build", "path": crate::source_inputs::relative(&root, &dist)}),
                Some(dist),
            ))
        }
        TscircuitMode::Build => Ok((json!({"mode": "build"}), None)),
    }
}

/// Follow saved build output or export to a temporary file, never both.
pub fn load(
    path: &Path,
    mode: Option<crate::package::TscircuitMode>,
) -> Result<(Vec<u8>, serde_json::Value, Vec<serde_json::Value>), String> {
    load_with(path, mode, compile)
}

fn load_with(
    path: &Path,
    mode: Option<crate::package::TscircuitMode>,
    compile: impl FnOnce(&Path) -> Result<Vec<u8>, String>,
) -> Result<(Vec<u8>, serde_json::Value, Vec<serde_json::Value>), String> {
    let (source, saved) = source(path, mode)?;
    let bytes = match saved {
        Some(saved) => crate::package::read_file(&saved)?,
        None => compile(path)?,
    };
    Ok((bytes, source, Vec::new()))
}

/// A path as people type it: Windows canonical paths drop their `\\?\` verbatim prefix.
fn plain_display(path: &Path) -> String {
    let text = path.display().to_string();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else if let Some(local) = text.strip_prefix(r"\\?\") {
        local.to_string()
    } else {
        text
    }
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
    fn a_cmd_launcher_on_the_path_is_found() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-tsci-path-{}", std::process::id()));
        let (first, second) = (root.join("first"), root.join("second"));
        std::fs::create_dir_all(&first)?;
        std::fs::create_dir_all(&second)?;
        std::fs::write(second.join("tsci.cmd"), "")?;
        std::fs::write(second.join("tsci.ps1"), "")?;
        let dirs = || vec![first.clone(), second.clone()];
        let tsci = Path::new("tsci");
        assert_eq!(
            on_path(tsci, dirs(), WINDOWS_LAUNCHERS),
            Some(second.join("tsci.cmd"))
        );
        // An .exe wins over a .cmd, and an earlier folder over a later one.
        std::fs::write(first.join("tsci.exe"), "")?;
        assert_eq!(
            on_path(tsci, dirs(), WINDOWS_LAUNCHERS),
            Some(first.join("tsci.exe"))
        );
        // A name with a folder or an extension is used as given.
        assert_eq!(
            on_path(Path::new("tsci.cmd"), dirs(), WINDOWS_LAUNCHERS),
            None
        );
        assert_eq!(
            on_path(&first.join("tsci"), dirs(), WINDOWS_LAUNCHERS),
            None
        );
        assert_eq!(on_path(Path::new("other"), dirs(), WINDOWS_LAUNCHERS), None);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    /// npm's Windows launcher is a `.cmd` script; Windows runs it with our arguments.
    #[cfg(windows)]
    #[test]
    fn a_cmd_launcher_runs_with_the_export_arguments() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("de-tsci-cmd-{}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        let launcher = root.join("tsci.cmd");
        // Arguments: export <entry> -f circuit-json -o <out>.
        let script = concat!(
            "@echo off\r\n",
            "if \"%1\"==\"export\" echo [\"%~nx2\"]> \"%~6\"\r\n"
        );
        std::fs::write(&launcher, script)?;
        let bytes = compile_with(Path::new("board.tsx"), &launcher)?;
        assert_eq!(String::from_utf8(bytes)?.trim(), r#"["board.tsx"]"#);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn windows_verbatim_prefixes_are_not_shown() {
        assert_eq!(plain_display(Path::new(r"\\?\C:\p\x.json")), r"C:\p\x.json");
        assert_eq!(plain_display(Path::new(r"\\?\UNC\srv\s\x")), r"\\srv\s\x");
        assert_eq!(plain_display(Path::new("/a/b")), "/a/b");
    }
    #[test]
    fn modes_choose_one_source_and_never_write_dist() -> Result<(), Box<dyn std::error::Error>> {
        use crate::package::TscircuitMode::{Build, FollowBuild};
        let root = std::env::temp_dir().join(format!("de-tsci-modes-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub"))?;
        std::fs::write(root.join("package.json"), "{}")?;
        for name in ["b.circuit.tsx", "b.board.tsx", "b.tsx"] {
            let entry = root.join("sub").join(name);
            // Follow mode must not inspect unresolved source imports.
            std::fs::write(&entry, "import './missing'")?;
            let dist = root.join("dist").join("sub").join("b").join("circuit.json");
            let dist_tail = Path::new("dist").join("sub").join("b").join("circuit.json");
            let error =
                load_with(&entry, Some(FollowBuild), |_| panic!("must not compile")).unwrap_err();
            // The entry is canonicalized (a different temp prefix on macOS, a verbatim
            // prefix on Windows), so check the project-relative tail and the plain form.
            assert!(error.contains(&format!("{}; run", dist_tail.display())));
            assert!(!error.contains(r"\\?\"));
            assert!(error.contains("run `tsci build`"));
            for mode in [None, Some(Build)] {
                let (bytes, source, _) = load_with(&entry, mode, |_| Ok(b"exported".to_vec()))?;
                assert_eq!(bytes, b"exported");
                assert_eq!(source, serde_json::json!({"mode": "build"}));
                assert!(!root.join("dist").exists());
            }
            std::fs::create_dir_all(dist.parent().ok_or("no parent")?)?;
            std::fs::write(&dist, b"saved")?;
            for mode in [None, Some(FollowBuild)] {
                let (bytes, source, _) = load_with(&entry, mode, |_| panic!("must not compile"))?;
                assert_eq!(bytes, b"saved");
                assert_eq!(
                    source,
                    serde_json::json!({"mode": "follow-build", "path": "dist/sub/b/circuit.json"})
                );
            }
            let selection = crate::package::Selection {
                tscircuit_mode: Some(FollowBuild),
                ..Default::default()
            };
            assert_eq!(
                crate::package::read_input_selected(&entry, &selection)?,
                b"saved"
            );
            let (bytes, _, _) = load_with(&entry, Some(Build), |_| Ok(b"exported".to_vec()))?;
            assert_eq!(bytes, b"exported");
            assert_eq!(std::fs::read(&dist)?, b"saved");
            std::fs::remove_dir_all(root.join("dist"))?;
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
