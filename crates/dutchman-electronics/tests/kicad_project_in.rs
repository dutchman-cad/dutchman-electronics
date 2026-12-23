//! `convert` takes the net classes and board minimums of a KiCad board from the project file beside
//! it. The numbers are those of `k10-project-rules.README.txt`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};

const BOARD: &str = "k10-project-rules.kicad_pcb";
const PROJECT: &str = "k10-project-rules.kicad_pro";

/// A folder for one test with a copy of the board, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str, project: Option<&[u8]>) -> Self {
        let dir = std::env::temp_dir().join(format!("de-project-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(ours(BOARD), dir.join(BOARD)).unwrap();
        if let Some(bytes) = project {
            std::fs::write(dir.join(PROJECT), bytes).unwrap();
        }
        Self(dir)
    }

    fn convert(&self, to: &str, out: &str, extra: &[&str]) -> Output {
        let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            .env("DUTCHMAN_NO_DOWNLOADS", "1")
            .arg("convert")
            .arg(self.0.join(BOARD))
            .args(["--to", to, "--notes", "--out"])
            .arg(self.0.join(out))
            .args(extra)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
        done
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&std::fs::read(self.0.join(name)).unwrap()).unwrap()
    }

    /// The messages of every note of a conversion to `out`.
    fn notes(&self, out: &str) -> Vec<String> {
        let report = self.json(&format!("{out}.notes.json"));
        let notes = report["notes"].as_array().unwrap();
        notes
            .iter()
            .map(|n| n["message"].as_str().unwrap().to_string())
            .collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn ours(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards")
        .join(name)
}

fn source() -> Vec<u8> {
    std::fs::read(ours(PROJECT)).unwrap()
}

/// The classes, their nets, and the minimums of a project file we wrote for this board.
fn assert_the_source_rules(written: &Value) {
    let classes = written["net_settings"]["classes"].as_array().unwrap();
    assert_eq!(classes.len(), 3);
    // clearance, track, via, via drill, pair width, pair gap, priority
    for (name, numbers, priority) in [
        ("Default", [0.15, 0.13, 0.45, 0.2, 0.14, 0.16], None),
        ("Fast", [0.1, 0.12, 0.5, 0.25, 0.12, 0.17], Some(0)),
        ("Power", [0.3, 0.5, 0.8, 0.4, 0.18, 0.19], Some(1)),
    ] {
        let class = classes.iter().find(|c| c["name"] == name).unwrap();
        let keys = [
            "clearance",
            "track_width",
            "via_diameter",
            "via_drill",
            "diff_pair_width",
            "diff_pair_gap",
        ];
        for (key, expected) in keys.into_iter().zip(numbers) {
            let value = class[key].as_f64().unwrap();
            assert!((value - expected).abs() <= 0.001, "{name} {key}: {value}");
        }
        assert_eq!(class.get("priority").and_then(Value::as_i64), priority);
    }
    assert_eq!(
        written["net_settings"]["netclass_assignments"],
        json!({
            "+3V3": ["Power"], "MIX": ["Fast", "Power"], "USB_N": ["Fast"], "USB_P": ["Fast"]
        })
    );
    let rules = &written["board"]["design_settings"]["rules"];
    for (key, expected) in [
        ("min_clearance", 0.09),
        ("min_track_width", 0.1),
        ("min_via_diameter", 0.4),
        ("min_through_hole_diameter", 0.2),
        ("min_via_annular_width", 0.05),
        ("min_hole_to_hole", 0.21),
        ("min_hole_clearance", 0.22),
        ("min_copper_edge_clearance", 0.23),
    ] {
        let value = rules[key].as_f64().unwrap();
        assert!((value - expected).abs() <= 0.001, "{key}: {value}");
    }
}

#[test]
fn the_new_kicad_board_keeps_the_classes_and_minimums_of_the_project_beside_it() {
    let scratch = Scratch::new("beside", Some(&source()));
    scratch.convert("kicad", "new.kicad_pcb", &[]);
    let written = scratch.json("new.kicad_pro");
    assert_the_source_rules(&written);
    let severities = &written["board"]["design_settings"]["rule_severities"];
    assert_eq!(severities["clearance"], "error");
    assert_eq!(severities["hole_to_hole"], "warning");
}

/// A check the designer switched off stays off, and excluded violations are named as lost.
#[test]
fn severities_stay_and_excluded_violations_are_noted() {
    let mut project: Value = serde_json::from_slice(&source()).unwrap();
    let settings = project["board"]["design_settings"].as_object_mut().unwrap();
    settings.insert(
        "rule_severities".into(),
        json!({ "hole_clearance": "ignore" }),
    );
    settings.insert("drc_exclusions".into(), json!([["excluded", ""]]));
    let scratch = Scratch::new("severity", Some(&serde_json::to_vec(&project).unwrap()));
    scratch.convert("kicad", "new.kicad_pcb", &[]);
    let written = scratch.json("new.kicad_pro");
    assert_eq!(
        written["board"]["design_settings"]["rule_severities"],
        json!({ "hole_clearance": "ignore" })
    );
    let notes = scratch.notes("new.kicad_pcb");
    assert!(
        notes.iter().any(|m| m.contains("excluded violations")),
        "{notes:?}"
    );
}

#[test]
fn the_neutral_document_gets_the_classes_the_rules_and_the_minimums() {
    let scratch = Scratch::new("neutral", Some(&source()));
    scratch.convert("neutral", "new.json", &[]);
    let document = scratch.json("new.json");
    let board = &document["boards"]["board"];
    let names: Vec<&str> = board["netclasses"]
        .as_object()
        .unwrap()
        .values()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Default", "Fast", "Power"]);
    let rule = &board["rules"]["kicad-min-clearance"]["constraint"];
    assert_eq!(rule["type"], "clearance");
    assert!((rule["min"].as_f64().unwrap() - 0.09).abs() <= 0.001);
    let saved = &document["extensions"]["kicad.design_rules"]["value"]["minimums"];
    assert!((saved["min_copper_edge_clearance"].as_f64().unwrap() - 0.23).abs() <= 0.001);
}

#[test]
fn a_project_named_with_the_option_is_taken_like_the_one_beside_the_board() {
    let scratch = Scratch::new("given", None);
    let project = ours(PROJECT);
    scratch.convert(
        "kicad",
        "new.kicad_pcb",
        &["--project", project.to_str().unwrap()],
    );
    assert_the_source_rules(&scratch.json("new.kicad_pro"));
}

#[test]
fn a_missing_or_broken_project_never_stops_the_conversion() {
    let without = Scratch::new("missing", None);
    without.convert("kicad", "new.kicad_pcb", &[]);
    let notes = without.notes("new.kicad_pcb");
    assert!(
        notes
            .iter()
            .any(|m| m.starts_with("There is no KiCad project file")),
        "{notes:?}"
    );

    let broken = Scratch::new("broken", Some(b"(not json"));
    broken.convert("kicad", "new.kicad_pcb", &[]);
    let notes = broken.notes("new.kicad_pcb");
    let skipped = |m: &String| m.contains("was not used: not a KiCad project file");
    assert!(notes.iter().any(skipped), "{notes:?}");
}

#[test]
fn a_project_named_with_the_option_that_cannot_be_used_stops_the_command() {
    let scratch = Scratch::new("named", None);
    let broken = scratch.0.join("broken.kicad_pro");
    std::fs::write(&broken, b"(not json").unwrap();
    let missing = scratch.0.join("missing.kicad_pro");
    let board = scratch.0.join(BOARD);
    let out = scratch.0.join("new.kicad_pcb");
    let package = scratch.0.join("package");
    for (project, why) in [
        (&broken, "not a KiCad project file"),
        (&missing, "cannot read"),
    ] {
        let convert = [
            OsStr::new("convert"),
            board.as_os_str(),
            OsStr::new("--to"),
            OsStr::new("kicad"),
            OsStr::new("--out"),
            out.as_os_str(),
        ];
        let read = [
            OsStr::new("read"),
            board.as_os_str(),
            OsStr::new("--out"),
            package.as_os_str(),
            OsStr::new("--json"),
        ];
        for words in [&convert[..], &read[..]] {
            let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
                .env("DUTCHMAN_NO_DOWNLOADS", "1")
                .args(words)
                .arg("--project")
                .arg(project)
                .output()
                .unwrap();
            assert_eq!(done.status.code(), Some(1), "{words:?}");
            let said = [done.stdout, done.stderr].concat();
            let said = String::from_utf8_lossy(&said);
            assert!(said.contains(why), "{said}");
        }
        assert!(!out.exists());
    }
}

/// KiCad 10.0.9 applied this rule to a board of the same name, and nothing of the version line.
const RULE: &str = "(version 1)\n(rule \"wide\"\n  (constraint clearance (min 0.5mm)))\n";

#[test]
fn custom_rules_beside_the_board_are_noted_with_the_file_to_copy() {
    for (tag, rules, noted) in [("rule", RULE, true), ("version", "(version 1)\n", false)] {
        let scratch = Scratch::new(tag, Some(&source()));
        std::fs::write(scratch.0.join("k10-project-rules.kicad_dru"), rules).unwrap();
        scratch.convert("kicad", "new.kicad_pcb", &[]);
        let notes = scratch.notes("new.kicad_pcb");
        let said = |m: &String| {
            m.contains("custom design rules") && m.contains("copy k10-project-rules.kicad_dru")
        };
        assert_eq!(notes.iter().any(said), noted, "{tag}: {notes:?}");
    }
}

#[test]
fn the_new_project_keeps_that_fillets_may_leave_a_zone() {
    let dir = std::env::temp_dir().join(format!("de-project-fillets-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let scratch = Scratch(dir);
    for ending in ["kicad_pcb", "kicad_pro"] {
        let name = format!("k10-external-fillets.{ending}");
        std::fs::copy(ours(&name), scratch.0.join(&name)).unwrap();
    }
    let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .arg("convert")
        .arg(scratch.0.join("k10-external-fillets.kicad_pcb"))
        .args(["--to", "kicad", "--out"])
        .arg(scratch.0.join("out.kicad_pcb"))
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let project = scratch.json("out.kicad_pro");
    let settings = &project["board"]["design_settings"];
    assert_eq!(settings["zones_allow_external_fillets"], json!(true));
}
