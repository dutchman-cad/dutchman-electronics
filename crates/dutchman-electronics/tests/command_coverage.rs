//! Every command on every board format, with the exit codes and messages of its mistakes.
//! Boards are the CC0 test boards of the reader crates; Eagle boards come from
//! `DUTCHMAN_EAGLE_BOARDS` (see fixtures/eagle/fetch.sh) and their tests skip when it is unset.

#![allow(clippy::indexing_slicing)]
// Samples are pushed one by one because each sits behind its own format feature.
#![allow(clippy::vec_init_then_push)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn command(args: &[&str]) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()?)
}

fn json(args: &[&str]) -> Result<(bool, serde_json::Value)> {
    let out = command(args)?;
    Ok((out.status.success(), serde_json::from_slice(&out.stdout)?))
}

fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)
}

fn shown(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| "path is not text".into())
}

/// A folder for one test, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("de-coverage-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn file(&self, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        let path = self.0.join(name);
        std::fs::write(&path, bytes)?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// One test board: the id `detect` and `layers` give it, the format `read` records, its file.
struct Sample {
    detect_id: &'static str,
    read_format: &'static str,
    path: PathBuf,
}

/// The Eagle boards folder, when `DUTCHMAN_EAGLE_BOARDS` names one holding `name`.
#[cfg(feature = "eagle")]
fn eagle_board(name: &str) -> Option<PathBuf> {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping Eagle: DUTCHMAN_EAGLE_BOARDS unset");
        return None;
    };
    let path = Path::new(&dir).join(name);
    if !path.is_file() {
        eprintln!("Skipping missing {}", path.display());
        return None;
    }
    Some(path)
}

/// One board of every format this build reads (Eagle only when its boards are at hand).
fn samples() -> Vec<Sample> {
    #[allow(unused_mut)]
    let mut samples = Vec::new();
    #[cfg(feature = "altium")]
    samples.push(Sample {
        detect_id: "altium_pcbdoc",
        read_format: "altium_pcbdoc",
        path: fixture("altium-pcbdoc/tests/boards/one-resistor.PcbDoc"),
    });
    #[cfg(feature = "kicad")]
    samples.push(Sample {
        detect_id: "kicad_pcb",
        read_format: "kicad_pcb",
        path: fixture("kicad-pcb/tests/boards/k10-one-resistor.kicad_pcb"),
    });
    #[cfg(feature = "tscircuit")]
    samples.push(Sample {
        detect_id: "tscircuit_circuit_json",
        read_format: "tscircuit_circuit_json",
        path: fixture("tscircuit-json/tests/boards/components.circuit.json"),
    });
    #[cfg(feature = "gerber")]
    samples.push(Sample {
        detect_id: "gerber_x2",
        read_format: "gerber_x2",
        path: fixture("gerber/tests/boards/kicad-all-features/k10-all-features-job.gbrjob"),
    });
    #[cfg(feature = "eagle")]
    if let Some(path) = eagle_board("OpenLog.brd") {
        samples.push(Sample {
            detect_id: "eagle_brd",
            read_format: "eagle_brd",
            path,
        });
    }
    samples
}

/// The ids of the board formats this build reads, in the order `formats()` gives them.
fn built_ids() -> Vec<&'static str> {
    [
        ("altium_pcbdoc", cfg!(feature = "altium")),
        ("kicad_pcb", cfg!(feature = "kicad")),
        ("tscircuit_circuit_json", cfg!(feature = "tscircuit")),
        ("gerber_x2", cfg!(feature = "gerber")),
        ("eagle_brd", cfg!(feature = "eagle")),
        ("ipc2581", cfg!(feature = "ipc2581")),
        ("odbpp", cfg!(feature = "odbpp")),
        ("easyeda_std", cfg!(feature = "easyeda")),
        ("librepcb", cfg!(feature = "librepcb")),
        ("gencad", cfg!(feature = "gencad")),
        ("fritzing", cfg!(feature = "fritzing")),
        ("altium_prjpcb", cfg!(feature = "altium")),
    ]
    .into_iter()
    .filter_map(|(id, built)| built.then_some(id))
    .collect()
}

// ---- info and formats ------------------------------------------------------------------

#[test]
fn info_json_lists_every_format() -> Result<()> {
    let (ok, v) = json(&["info", "--json"])?;
    assert!(ok, "{v}");
    let ids: Vec<&str> = v["formats"]
        .as_array()
        .ok_or("no formats")?
        .iter()
        .filter_map(|f| f["id"].as_str())
        .collect();
    assert_eq!(ids, built_ids());
    for format in v["formats"].as_array().ok_or("no formats")? {
        let extensions = format["extensions"].as_array().ok_or("no extensions")?;
        // An ODB++ job and a LibrePCB project are a folder or ZIP, so they name no file extension.
        if format["id"] == "odbpp" || format["id"] == "librepcb" {
            assert!(extensions.is_empty(), "{format}");
            assert_eq!(format["extension"], "", "{format}");
        } else {
            assert!(!extensions.is_empty(), "{format}");
            assert_eq!(format["extension"], extensions[0], "{format}");
        }
        assert!(format["name"].as_str().is_some_and(|n| !n.is_empty()));
        for extension in extensions {
            assert!(v["extensions"]
                .as_array()
                .ok_or("no extensions")?
                .contains(extension));
        }
    }
    Ok(())
}

#[test]
fn info_for_people_names_every_format() -> Result<()> {
    let (_, v) = json(&["info", "--json"])?;
    let out = command(&["info"])?;
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout)?;
    let first = text.lines().next().unwrap_or_default();
    assert_eq!(
        first,
        format!(
            "Dutchman Electronics {} (module interface 1)",
            env!("CARGO_PKG_VERSION")
        )
    );
    for format in v["formats"].as_array().ok_or("no formats")? {
        let name = format["name"].as_str().ok_or("no name")?;
        assert!(text.contains(name), "{name} missing from\n{text}");
    }
    Ok(())
}

#[test]
fn formats_lists_every_format_with_its_extensions() -> Result<()> {
    let (_, v) = json(&["info", "--json"])?;
    let out = command(&["formats"])?;
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout)?;
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.len(), built_ids().len(), "{text}");
    for (row, format) in rows
        .iter()
        .zip(v["formats"].as_array().ok_or("no formats")?)
    {
        let extensions: Vec<&str> = format["extensions"]
            .as_array()
            .ok_or("no extensions")?
            .iter()
            .filter_map(|e| e.as_str())
            .collect();
        assert_eq!(
            row.as_slice(),
            [
                format["id"].as_str().ok_or("no id")?,
                extensions.join(",").as_str(),
                format["name"].as_str().ok_or("no name")?,
            ],
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn info_formats_and_version_refuse_extra_words() -> Result<()> {
    for args in [
        &["info", "--frob"][..],
        &["info", "--json", "extra"],
        &["formats", "extra"],
        &["--version", "extra"],
        &[],
        &["frob"],
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8(out.stderr)?.starts_with("usage: dutchman-electronics info"),
            "{args:?}"
        );
    }
    Ok(())
}

// ---- detect ----------------------------------------------------------------------------

#[test]
fn detect_json_names_each_format_by_its_contents() -> Result<()> {
    for sample in samples() {
        let path = shown(&sample.path)?;
        for args in [["detect", path, "--json"], ["detect", "--json", path]] {
            let (ok, v) = json(&args)?;
            assert!(ok, "{path}: {v}");
            assert_eq!(v["schema"], "dutchman.module-detect/1");
            assert_eq!(v["ok"], true);
            assert_eq!(v["format"], sample.detect_id, "{path}: {v}");
            assert_ne!(v["detection"], "no", "{path}: {v}");
        }
    }
    Ok(())
}

#[test]
fn detect_for_people_prints_the_answer_and_the_format() -> Result<()> {
    for sample in samples() {
        let out = command(&["detect", shown(&sample.path)?])?;
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout)?;
        let line = text.lines().next().unwrap_or_default();
        assert!(
            line == format!("yes ({})", sample.detect_id)
                || line == format!("maybe_by_name ({})", sample.detect_id),
            "{text}"
        );
    }
    let scratch = Scratch::new("detect-text")?;
    let text_file = scratch.file("notes.txt", b"plain text")?;
    let out = command(&["detect", shown(&text_file)?])?;
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout)?, "no (none)\n");
    Ok(())
}

#[test]
fn detect_a_project_file() -> Result<()> {
    #[cfg(feature = "altium")]
    {
        let project = fixture("altium-pcbdoc/tests/boards/all-features.PrjPcb");
        let (ok, v) = json(&["detect", shown(&project)?, "--json"])?;
        assert!(ok, "{v}");
        assert_eq!(v["format"], "altium_prjpcb");
        assert_eq!(v["detection"], "yes");
    }
    Ok(())
}

#[test]
fn detect_says_no_to_files_that_are_not_boards() -> Result<()> {
    let scratch = Scratch::new("detect-wrong")?;
    let wrong = [
        scratch.file("empty.txt", b"")?,
        scratch.file("notes.txt", b"plain text")?,
        scratch.file("data.json", b"{\"a\": 1}")?,
        scratch.file("image.png", b"\x89PNG\r\n\x1a\n")?,
    ];
    for path in &wrong {
        let (ok, v) = json(&["detect", shown(path)?, "--json"])?;
        assert!(ok, "{v}");
        assert_eq!(v["detection"], "no", "{path:?}: {v}");
        assert_eq!(v["format"], serde_json::Value::Null);
    }
    Ok(())
}

/// A file with a board's extension and no board in it is only a maybe, by its name.
#[test]
fn detect_by_name_alone_is_a_maybe() -> Result<()> {
    let scratch = Scratch::new("detect-name")?;
    for (name, id, built) in [
        ("fake.PcbDoc", "altium_pcbdoc", cfg!(feature = "altium")),
        ("fake.kicad_pcb", "kicad_pcb", cfg!(feature = "kicad")),
        ("fake.gbrjob", "gerber_x2", cfg!(feature = "gerber")),
        ("fake.PrjPcb", "altium_prjpcb", cfg!(feature = "altium")),
    ] {
        if !built {
            continue;
        }
        let path = scratch.file(name, b"this is not a board")?;
        let (ok, v) = json(&["detect", shown(&path)?, "--json"])?;
        assert!(ok, "{v}");
        assert_eq!(v["detection"], "maybe_by_name", "{name}: {v}");
        assert_eq!(v["format"], id, "{name}: {v}");
    }
    Ok(())
}

/// The contents decide over the name: a KiCad board saved as `.PcbDoc` is still KiCad's.
#[cfg(feature = "kicad")]
#[test]
fn detect_trusts_the_contents_over_the_name() -> Result<()> {
    let scratch = Scratch::new("detect-renamed")?;
    let bytes = std::fs::read(fixture("kicad-pcb/tests/boards/k10-one-resistor.kicad_pcb"))?;
    let renamed = scratch.file("renamed.PcbDoc", &bytes)?;
    let (ok, v) = json(&["detect", shown(&renamed)?, "--json"])?;
    assert!(ok, "{v}");
    assert_eq!(v["format"], "kicad_pcb");
    assert_eq!(v["detection"], "yes");
    Ok(())
}

#[cfg(feature = "eagle")]
#[test]
fn detect_an_eagle_board_whatever_its_name() -> Result<()> {
    let Some(board) = eagle_board("OpenLog.brd") else {
        return Ok(());
    };
    let scratch = Scratch::new("detect-eagle")?;
    let renamed = scratch.file("board.txt", &std::fs::read(board)?)?;
    let (ok, v) = json(&["detect", shown(&renamed)?, "--json"])?;
    assert!(ok, "{v}");
    assert_eq!(v["format"], "eagle_brd");
    assert_eq!(v["detection"], "yes");
    let (ok, v) = json(&[
        "detect",
        shown(&scratch.file("fake.brd", b"not xml")?)?,
        "--json",
    ])?;
    assert!(ok, "{v}");
    assert_ne!(v["detection"], "yes", "{v}");
    Ok(())
}

#[test]
fn detect_cannot_read_a_missing_file_or_a_folder() -> Result<()> {
    let scratch = Scratch::new("detect-unreadable")?;
    let missing = scratch.0.join("missing.PcbDoc");
    for path in [shown(&missing)?, shown(&scratch.0)?] {
        let (ok, v) = json(&["detect", path, "--json"])?;
        assert!(!ok, "{v}");
        assert_eq!(v["schema"], "dutchman.module-detect/1");
        assert_eq!(v["ok"], false);
        let error = v["error"].as_str().unwrap_or_default();
        assert!(error.starts_with(&format!("cannot read {path}")), "{v}");
        let out = command(&["detect", path])?;
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr)?.starts_with(&format!("cannot read {path}")));
    }
    Ok(())
}

#[test]
fn detect_usage_mistakes_exit_with_2() -> Result<()> {
    for args in [
        &["detect"][..],
        &["detect", "--json"],
        &["detect", "a", "b"],
        &["detect", "a", "--json", "--json"],
        &["detect", "a", "--frob"],
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    Ok(())
}

// ---- read ------------------------------------------------------------------------------

/// Reads `path` into a fresh folder with `--json`, and hands the manifest, the folder's own
/// copy of it and the folder to `check`.
fn read_json_into(
    tag: &str,
    path: &Path,
    extra: &[&str],
    check: impl FnOnce(&serde_json::Value, &Path) -> Result<()>,
) -> Result<()> {
    let scratch = Scratch::new(tag)?;
    let out = scratch.0.join("out");
    let mut args = vec!["read", shown(path)?, "--out", shown(&out)?, "--json"];
    args.extend_from_slice(extra);
    let (ok, v) = json(&args)?;
    assert!(ok, "{}: {v}", path.display());
    let on_disk: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("manifest.json"))?)?;
    assert_eq!(on_disk, v, "{}", path.display());
    check(&v, &out)
}

fn check_package(v: &serde_json::Value, out: &Path, format: &str) -> Result<()> {
    assert_eq!(v["schema"], "dutchman.parts/1");
    assert_eq!(v["source"]["format"], format, "{v}");
    assert!(!v["parts"].as_array().ok_or("no parts")?.is_empty());
    let models = v["models"].as_array().ok_or("no models")?;
    assert!(!models.is_empty());
    for model in models {
        let file = model["file"].as_str().ok_or("no model file")?;
        assert!(out.join(file).is_file(), "{file} not written");
    }
    // Notes are what the reader had to say: each has a severity and a message.
    if let Some(notes) = v.get("notes") {
        for note in notes.as_array().ok_or("notes is not a list")? {
            assert!(note["severity"].is_string(), "{note}");
            assert!(
                note["message"].as_str().is_some_and(|m| !m.is_empty()),
                "{note}"
            );
        }
    }
    Ok(())
}

#[test]
fn read_json_writes_the_package_and_its_notes_for_each_format() -> Result<()> {
    for sample in samples() {
        read_json_into("read-json", &sample.path, &[], |v, out| {
            check_package(v, out, sample.read_format)
        })?;
    }
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn read_json_opens_an_altium_project_through_its_board() -> Result<()> {
    let project = fixture("altium-pcbdoc/tests/boards/all-features.PrjPcb");
    read_json_into("read-project", &project, &[], |v, out| {
        check_package(v, out, "altium_pcbdoc")?;
        // The parameters the project supplies are noted.
        assert!(v["notes"].as_array().is_some_and(|n| !n.is_empty()), "{v}");
        Ok(())
    })
}

#[test]
fn read_for_people_says_how_many_files_it_wrote() -> Result<()> {
    for sample in samples() {
        let scratch = Scratch::new("read-text")?;
        let out = scratch.0.join("out");
        let result = command(&["read", shown(&sample.path)?, "--out", shown(&out)?])?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let text = String::from_utf8(result.stdout)?;
        let first = text.lines().next().unwrap_or_default();
        assert!(
            first.starts_with("wrote ")
                && first.ends_with(&format!(" file(s) into {}", out.display())),
            "{text}"
        );
        assert!(out.join("manifest.json").is_file());
    }
    Ok(())
}

#[test]
fn read_options_that_apply_to_every_format_are_accepted() -> Result<()> {
    for sample in samples() {
        for extra in [
            &["--copper", "all"][..],
            &["--bodies", "none"],
            &["--bodies", "file"],
            &["--mask", "flat"],
            &["--no-downloads"],
            &["--param", "Name=Value"],
            &["--accept-overlay", "laminate"],
        ] {
            read_json_into("read-options", &sample.path, extra, |v, out| {
                check_package(v, out, sample.read_format)
            })?;
        }
    }
    Ok(())
}

#[test]
fn read_json_reports_files_it_cannot_read() -> Result<()> {
    let scratch = Scratch::new("read-unreadable")?;
    let out = scratch.0.join("out");
    let missing = scratch.0.join("missing.kicad_pcb");
    for path in [shown(&missing)?, shown(&scratch.0)?] {
        let (ok, v) = json(&["read", path, "--out", shown(&out)?, "--json"])?;
        assert!(!ok, "{v}");
        assert_eq!(v["schema"], "dutchman.parts/1");
        assert_eq!(v["ok"], false);
        let error = v["error"].as_str().unwrap_or_default();
        assert!(error.starts_with(&format!("cannot read {path}")), "{v}");
        assert!(!out.exists());
        let text = command(&["read", path, "--out", shown(&out)?])?;
        assert_eq!(text.status.code(), Some(1));
        assert!(text.stdout.is_empty());
        assert!(String::from_utf8(text.stderr)?.starts_with(&format!("cannot read {path}")));
        assert!(!out.exists());
    }
    Ok(())
}

#[test]
fn read_refuses_files_that_are_not_boards_and_boards_that_are_broken() -> Result<()> {
    let scratch = Scratch::new("read-broken")?;
    let out = scratch.0.join("out");
    let (ok, v) = json(&[
        "read",
        shown(&scratch.file("notes.txt", b"plain text")?)?,
        "--out",
        shown(&out)?,
        "--json",
    ])?;
    assert!(!ok);
    assert_eq!(v["error"], "not a board file this module reads");
    let mut broken = Vec::new();
    for (name, built) in [
        ("broken.PcbDoc", cfg!(feature = "altium")),
        ("broken.kicad_pcb", cfg!(feature = "kicad")),
        ("broken.circuit.json", cfg!(feature = "tscircuit")),
        ("broken.gbrjob", cfg!(feature = "gerber")),
        ("broken.PrjPcb", cfg!(feature = "altium")),
        ("broken.brd", cfg!(feature = "eagle")),
    ] {
        if built {
            let folder = scratch.0.join(name.replace('.', "-"));
            std::fs::create_dir_all(&folder)?;
            let path = folder.join(name);
            std::fs::write(&path, b"this is not a board")?;
            broken.push(path);
        }
    }
    for path in broken {
        let (ok, v) = json(&["read", shown(&path)?, "--out", shown(&out)?, "--json"])?;
        assert!(!ok, "{path:?}: {v}");
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()), "{v}");
        assert!(!out.exists(), "{path:?}");
        let text = command(&["read", shown(&path)?, "--out", shown(&out)?])?;
        assert_eq!(text.status.code(), Some(1), "{path:?}");
        assert!(!String::from_utf8(text.stderr)?.is_empty());
        assert!(!out.exists(), "{path:?}");
    }
    Ok(())
}

#[test]
fn read_refuses_options_that_do_not_fit_the_input() -> Result<()> {
    let scratch = Scratch::new("read-misfit")?;
    let out = scratch.0.join("out");
    for sample in samples() {
        let path = shown(&sample.path)?;
        // `--board` is for projects and tscircuit panels, `--entry` for ZIPs.
        if sample.read_format != "tscircuit_circuit_json" {
            let (ok, v) = json(&[
                "read",
                path,
                "--out",
                shown(&out)?,
                "--board",
                "b",
                "--json",
            ])?;
            assert!(!ok, "{v}");
            assert!(
                v["error"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("is neither"),
                "{path}: {v}"
            );
        }
        let (ok, v) = json(&[
            "read",
            path,
            "--out",
            shown(&out)?,
            "--entry",
            "x",
            "--json",
        ])?;
        assert!(!ok, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap_or_default()
                .contains("is not a ZIP"),
            "{path}: {v}"
        );
        assert!(!out.exists(), "{path}");
    }
    Ok(())
}

#[test]
fn read_usage_mistakes_exit_with_2_and_say_what_is_wrong() -> Result<()> {
    for (args, message) in [
        (&["read"][..], "read needs a file"),
        (&["read", "a.PcbDoc"], "read needs --out <dir>"),
        (&["read", "--out", "o"], "read needs a file"),
        (&["read", "a.PcbDoc", "--out"], "--out needs a folder"),
        (
            &["read", "a.PcbDoc", "--out", "o", "b.PcbDoc"],
            "unexpected b.PcbDoc",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--frob"],
            "unknown option --frob",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--board"],
            "--board needs a name",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--variant"],
            "--variant needs a name",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--project"],
            "--project needs a file",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--models"],
            "--models needs a folder",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--entry"],
            "--entry needs a file name",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--copper", "some"],
            "--copper needs outer or all",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--copper"],
            "--copper needs outer or all",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--mask", "matte"],
            "--mask needs conformal or flat",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--bodies", "some"],
            "--bodies needs file, standard, or none",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--tscircuit-mode", "x"],
            "--tscircuit-mode needs follow-build or build",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--param", "NoValue"],
            "--param NoValue: expected NAME=VALUE",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--param", "=v"],
            "--param =v: expected NAME=VALUE",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--layer"],
            "--layer needs layer=role",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--accept-overlay"],
            "--accept-overlay needs a kind",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--accept-model"],
            "--accept-model needs a format",
        ),
        (
            &["read", "a.PcbDoc", "--out", "o", "--layer-map"],
            "--layer-map needs a file",
        ),
        (
            &[
                "read",
                "a.PcbDoc",
                "--out",
                "o",
                "--layer-map",
                "/no/such/layer-map.txt",
            ],
            "layer map /no/such/layer-map.txt:",
        ),
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(out.stderr)?;
        assert!(stderr.starts_with(message), "{args:?}: {stderr}");
        assert!(stderr.contains("usage: dutchman-electronics"), "{args:?}");
    }
    // Even with `--json`, a usage mistake is told on stderr and prints no JSON.
    let out = command(&["read", "a.PcbDoc", "--json"])?;
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    Ok(())
}

// ---- layers ----------------------------------------------------------------------------

#[test]
fn layers_json_names_the_format_and_lists_layers_for_each() -> Result<()> {
    for sample in samples() {
        let (ok, v) = json(&["layers", shown(&sample.path)?, "--json"])?;
        assert!(ok, "{}: {v}", sample.path.display());
        assert_eq!(v["schema"], "dutchman.module-layers/1");
        assert_eq!(v["ok"], true);
        assert_eq!(v["format"], sample.detect_id);
        let layers = v["layers"].as_array().ok_or("no layers")?;
        assert!(!layers.is_empty());
        for layer in layers {
            assert!(
                layer["name"].as_str().is_some_and(|n| !n.is_empty()),
                "{layer}"
            );
            assert!(layer["drawn_as"].is_string(), "{layer}");
            for count in ["lines", "arcs", "areas", "texts", "pads", "bodies", "vias"] {
                assert!(layer["counts"][count].is_u64(), "{layer}");
            }
        }
    }
    Ok(())
}

#[test]
fn layers_for_people_is_a_header_and_one_line_per_layer() -> Result<()> {
    for sample in samples() {
        let path = shown(&sample.path)?;
        let out = command(&["layers", path])?;
        assert!(out.status.success(), "{path}");
        let text = String::from_utf8(out.stdout)?;
        assert!(text.starts_with("LAYER"), "{text}");
        let (_, v) = json(&["layers", path, "--json"])?;
        let listed = v["layers"].as_array().ok_or("no layers")?;
        assert_eq!(text.lines().count(), listed.len() + 1, "{path}\n{text}");
        for layer in listed {
            let name = layer["name"].as_str().ok_or("no name")?;
            assert!(text.contains(name), "{name} missing from {path}\n{text}");
        }
    }
    Ok(())
}

#[test]
fn layers_cannot_list_a_file_that_is_missing_unreadable_or_not_a_board() -> Result<()> {
    let scratch = Scratch::new("layers-errors")?;
    let missing = scratch.0.join("missing.kicad_pcb");
    let text = scratch.file("notes.txt", b"plain text")?;
    for (path, message) in [
        (shown(&missing)?, "cannot read "),
        (shown(&scratch.0)?, "cannot read "),
        (shown(&text)?, "not a board file this module reads"),
    ] {
        let (ok, v) = json(&["layers", path, "--json"])?;
        assert!(!ok, "{v}");
        assert_eq!(v["schema"], "dutchman.module-layers/1");
        assert_eq!(v["ok"], false);
        assert!(
            v["error"].as_str().unwrap_or_default().starts_with(message),
            "{v}"
        );
        let out = command(&["layers", path])?;
        assert_eq!(out.status.code(), Some(1), "{path}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr)?.contains(message), "{path}");
    }
    Ok(())
}

#[test]
fn layers_refuses_a_board_choice_for_a_file_that_holds_one_board() -> Result<()> {
    for sample in samples() {
        if sample.read_format == "tscircuit_circuit_json" {
            continue;
        }
        let (ok, v) = json(&["layers", shown(&sample.path)?, "--board", "b", "--json"])?;
        assert!(!ok, "{v}");
        assert_eq!(v["ok"], false);
        assert!(
            v["error"]
                .as_str()
                .unwrap_or_default()
                .contains("is neither"),
            "{v}"
        );
    }
    Ok(())
}

#[test]
fn layers_usage_mistakes_exit_with_2_and_say_what_is_wrong() -> Result<()> {
    for (args, message) in [
        (&["layers"][..], "layers needs a file"),
        (&["layers", "a", "b"], "unexpected b"),
        (&["layers", "a", "--frob"], "unknown option --frob"),
        (&["layers", "a", "--board"], "--board needs a name"),
        (&["layers", "--json"], "layers needs a file"),
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(out.stderr)?;
        assert!(stderr.starts_with(message), "{args:?}: {stderr}");
    }
    Ok(())
}

// ---- convert ---------------------------------------------------------------------------

/// Every format goes to every target, and only the file asked for is written, with a KiCad
/// project beside a KiCad board whose rules or variables need one. A board of fab
/// outputs or Circuit JSON may hold geometry the neutral document does not take yet: that is
/// refused with the reason, and nothing is written.
#[test]
fn convert_takes_each_format_to_each_target() -> Result<()> {
    for sample in samples() {
        for (target, name) in [
            ("kicad", "board.kicad_pcb"),
            ("tscircuit", "board.circuit.json"),
            ("neutral", "board.json"),
        ] {
            let scratch = Scratch::new("convert")?;
            let file = scratch.0.join(name);
            let path = shown(&sample.path)?;
            let out = command(&["convert", path, "--to", target, "--out", shown(&file)?])?;
            let stderr = String::from_utf8(out.stderr)?;
            let must = matches!(sample.read_format, "altium_pcbdoc" | "kicad_pcb");
            if !out.status.success() && !must {
                assert_eq!(out.status.code(), Some(1), "{path} to {target}: {stderr}");
                assert!(stderr.contains("cannot convert "), "{stderr}");
                assert!(out.stdout.is_empty(), "{path} to {target}");
                assert_eq!(std::fs::read_dir(&scratch.0)?.count(), 0);
                continue;
            }
            assert!(out.status.success(), "{path} to {target}: {stderr}");
            let project = scratch.0.join("board.kicad_pro");
            let with_project = target == "kicad" && project.exists();
            // Every Altium board has rules for the whole board.
            if target == "kicad" && sample.read_format == "altium_pcbdoc" {
                assert!(with_project, "{path}");
            }
            let mut said = format!("wrote {}\n", file.display());
            // We write board data beside the output when the sample has LEDs.
            let data = scratch.0.join("board.board-data.json");
            let with_data = matches!(sample.read_format, "eagle_brd" | "tscircuit_circuit_json");
            assert_eq!(data.is_file(), with_data, "{path} to {target}");
            if with_data {
                said.push_str(&format!("wrote {}\n", data.display()));
            }
            // The Altium board's extruded body comes as a model file that we make.
            let folder = scratch.0.join("3dmodels");
            let with_models = folder.is_dir();
            assert_eq!(
                with_models,
                target != "neutral" && sample.read_format == "altium_pcbdoc",
                "{path} to {target}"
            );
            if with_models {
                for model in std::fs::read_dir(&folder)? {
                    said.push_str(&format!("wrote {}\n", model?.path().display()));
                }
            }
            if with_project {
                said.push_str(&format!("wrote {}\n", project.display()));
            }
            assert_eq!(String::from_utf8(out.stdout)?, said);
            assert!(!std::fs::read(&file)?.is_empty(), "{path} to {target}");
            assert!(!stderr.is_empty(), "{path} to {target}");
            assert_eq!(
                std::fs::read_dir(&scratch.0)?.count(),
                1 + usize::from(with_project) + usize::from(with_models) + usize::from(with_data)
            );
        }
    }
    Ok(())
}

#[test]
fn convert_help_explains_the_command_on_stdout() -> Result<()> {
    for args in [&["convert", "--help"][..], &["convert", "a", "--help"]] {
        let out = command(args)?;
        assert!(out.status.success(), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
        let text = String::from_utf8(out.stdout)?;
        for word in [
            "--to",
            "--out",
            "--notes",
            "--strict",
            "--force",
            "--board",
            "--project",
            "--entry",
            "example:",
            "exit codes:",
        ] {
            assert!(text.contains(word), "{word} missing from\n{text}");
        }
    }
    Ok(())
}

#[test]
fn convert_cannot_convert_a_file_that_is_missing_unreadable_or_not_a_board() -> Result<()> {
    let scratch = Scratch::new("convert-errors")?;
    let missing = scratch.0.join("missing.kicad_pcb");
    let text = scratch.file("notes.txt", b"plain text")?;
    let file = scratch.0.join("out.json");
    for (path, message) in [
        (shown(&missing)?, "cannot read "),
        (shown(&scratch.0)?, "cannot read "),
        (shown(&text)?, "not a board file this module reads"),
    ] {
        let out = command(&["convert", path, "--to", "neutral", "--out", shown(&file)?])?;
        assert_eq!(out.status.code(), Some(1), "{path}");
        assert!(out.stdout.is_empty());
        let stderr = String::from_utf8(out.stderr)?;
        assert!(stderr.contains(message), "{stderr}");
        assert_eq!(stderr.matches(path).count(), 1, "{stderr}");
        assert!(!file.exists());
    }
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn a_damaged_board_is_named_once_and_json_keeps_the_plain_message() -> Result<()> {
    let scratch = Scratch::new("damaged")?;
    let board = scratch.file("damaged.kicad_pcb", b"(kicad_pcb (version")?;
    let board = shown(&board)?;
    let out_dir = scratch.0.join("out");
    let out_file = scratch.0.join("out.json");
    for args in [
        vec!["read", board, "--out", shown(&out_dir)?],
        vec!["layers", board],
        vec![
            "convert",
            board,
            "--to",
            "neutral",
            "--out",
            shown(&out_file)?,
        ],
    ] {
        let out = command(&args)?;
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let stderr = String::from_utf8(out.stderr)?;
        assert!(
            stderr.starts_with(&format!("{board}: not a readable board file: ")),
            "{stderr}"
        );
        assert_eq!(stderr.matches(board).count(), 1, "{stderr}");
    }
    let (ok, reply) = json(&["layers", board, "--json"])?;
    assert!(!ok);
    assert!(
        reply["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("not a readable board file: ")),
        "{reply}"
    );
    Ok(())
}

#[test]
fn convert_usage_mistakes_exit_with_2_and_say_what_is_wrong() -> Result<()> {
    for (args, message) in [
        (&["convert"][..], "convert needs a file"),
        (
            &["convert", "a", "--out", "o"],
            "convert needs --to kicad, tscircuit, or neutral",
        ),
        (
            &["convert", "a", "--to", "kicad"],
            "convert needs --out FILE",
        ),
        (
            &["convert", "a", "--to"],
            "--to needs kicad, tscircuit, or neutral",
        ),
        (
            &["convert", "a", "--to", "pdf"],
            "cannot convert to \"pdf\": --to needs kicad, tscircuit, or neutral",
        ),
        (&["convert", "a", "--out"], "--out needs a file"),
        (&["convert", "a", "b"], "unexpected b"),
        (&["convert", "a", "--frob"], "unknown option --frob"),
        (&["convert", "a", "--board"], "--board needs a name"),
        (&["convert", "a", "--project"], "--project needs a file"),
        (&["convert", "a", "--entry"], "--entry needs a file name"),
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(out.stderr)?;
        assert!(stderr.starts_with(message), "{args:?}: {stderr}");
        assert!(
            stderr.contains("usage: dutchman-electronics convert"),
            "{args:?}"
        );
    }
    Ok(())
}

// ---- streams and privacy-check (Altium) ------------------------------------------------

#[cfg(feature = "altium")]
#[test]
fn streams_and_privacy_check_take_an_altium_board_and_refuse_the_rest() -> Result<()> {
    let board = fixture("altium-pcbdoc/tests/boards/one-resistor.PcbDoc");
    let out = command(&["streams", shown(&board)?])?;
    assert!(out.status.success());
    assert!(!out.stdout.is_empty());
    let out = command(&["privacy-check", shown(&board)?])?;
    assert!(matches!(out.status.code(), Some(0 | 1)));
    assert!(!out.stdout.is_empty());
    let scratch = Scratch::new("streams-errors")?;
    let missing = scratch.0.join("missing.PcbDoc");
    for args in [
        vec!["streams", shown(&missing)?],
        vec!["privacy-check", shown(&missing)?],
    ] {
        let out = command(&args)?;
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(!out.stderr.is_empty(), "{args:?}");
    }
    for args in [
        &["streams"][..],
        &["streams", "a", "b"],
        &["privacy-check"],
        &["privacy-check", "a", "--frob"],
        &["privacy-check", "a", "--watch"],
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    Ok(())
}
