//! The `dutchman-board` command: decode, dump, check, and schema, their reports, and their exit
//! codes. A refusal never leaves a partial output file behind.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use dutchman_board_format_neutral::{pretty_bytes, schema, sha256_hex};
use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dutchman-board"))
}

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

/// A scratch folder that is removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("dutchman-board-cli-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    bin().args(args).output().unwrap()
}

fn run_path(args: &[&str], paths: &[&Path]) -> Output {
    let mut command = bin();
    command.args(args);
    for p in paths {
        command.arg(p);
    }
    command.output().unwrap()
}

fn report(out: &Output) -> Value {
    let text = std::str::from_utf8(&out.stdout).unwrap();
    assert!(text.ends_with('\n'), "the report ends with a newline");
    assert_eq!(
        text.lines().count(),
        1,
        "exactly one report object, nothing else: {text}"
    );
    serde_json::from_str(text).unwrap()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap()
}

const SEMANTICALLY_INVALID: &str = r#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p"},
  "boards":{"b":{"routes":{"r":{"layer":"missing","path":[{"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":1,"y":0}}}],
  "width":{"type":"fixed","width":0.2}}}}}}"#;

#[test]
fn decode_writes_the_canonical_form_and_reports_it() {
    let scratch = Scratch::new("decode");
    let out_path = scratch.path("board.name.json");
    let input = example("valid/two-layer-board.json");
    let result = run_path(&["decode", "--json", "--out"], &[&out_path, &input]);
    assert_eq!(
        code(&result),
        0,
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty(), "no progress noise in json mode");
    let r = report(&result);
    assert_eq!(r["report_version"], "1");
    assert_eq!(r["command"], "decode");
    assert_eq!(r["status"], "ok");
    assert_eq!(r["source"], "name.pcb 1.0");
    assert!(r["refusal"].is_null());
    assert_eq!(
        r["notes"].as_array().unwrap().len(),
        1,
        "the document's own note is carried"
    );
    assert_eq!(
        r["loss_counts"]["info"], 2,
        "the carried note says it happened twice"
    );
    let written = std::fs::read(&out_path).unwrap();
    let artifact = &r["artifacts"][0];
    assert_eq!(artifact["path"], &*out_path.to_string_lossy());
    assert_eq!(artifact["bytes"], written.len());
    assert_eq!(artifact["sha256"], sha256_hex(&written).as_str());
    assert!(
        !written.contains(&b'\n'),
        "canonical bytes have no insignificant whitespace"
    );
    // Only the output exists: no staging file is left behind.
    assert_eq!(scratch.entries(), ["board.name.json"]);
}

#[test]
fn decoding_the_output_again_gives_the_same_bytes() {
    let scratch = Scratch::new("fixed-point");
    let first = scratch.path("first.json");
    let second = scratch.path("second.json");
    let input = example("valid/curves.json");
    assert_eq!(code(&run_path(&["decode", "--out"], &[&first, &input])), 0);
    assert_eq!(code(&run_path(&["decode", "--out"], &[&second, &first])), 0);
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );
}

#[test]
fn dump_prints_the_canonical_bytes_to_standard_output() {
    let scratch = Scratch::new("dump");
    let input = example("valid/outline-arcs.json");
    let printed = run_path(&["dump"], &[&input]);
    assert_eq!(code(&printed), 0);
    let file = scratch.path("dumped.json");
    assert_eq!(code(&run_path(&["dump", "--out"], &[&file, &input])), 0);
    assert_eq!(printed.stdout, std::fs::read(&file).unwrap());
    let explicit = run_path(&["dump", "--out", "-"], &[&input]);
    assert_eq!(explicit.stdout, printed.stdout);
    // The human summary goes to standard error, not into the artifact.
    assert!(String::from_utf8_lossy(&printed.stderr).contains("dump: ok"));
}

#[test]
fn an_artifact_on_standard_output_and_json_conflict() {
    let input = example("valid/minimal.json");
    let out = run_path(&["dump", "--json"], &[&input]);
    assert_eq!(code(&out), 2);
    let r = report(&out);
    assert_eq!(r["status"], "refused");
    assert_eq!(r["refusal"]["kind"], "usage");
    let out = run_path(&["dump", "--json", "--out", "-"], &[&input]);
    assert_eq!(code(&out), 2);
    let out = run(&["schema", "--json"]);
    assert_eq!(code(&out), 2);
    assert_eq!(report(&out)["refusal"]["kind"], "usage");
}

#[test]
fn check_passes_a_valid_document_and_lists_its_notes() {
    let input = example("valid/two-layer-board.json");
    let out = run_path(&["check", "--json"], &[&input]);
    assert_eq!(code(&out), 0);
    let r = report(&out);
    assert_eq!(r["command"], "check");
    assert_eq!(r["status"], "ok");
    assert_eq!(r["findings"].as_array().unwrap().len(), 0);
    let codes: Vec<&str> = r["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["code"].as_str().unwrap())
        .collect();
    for want in [
        "zone.fill_stale",
        "layer.unmapped",
        "legacy.unclassified",
        "source.opaque_retained",
    ] {
        assert!(codes.contains(&want), "{want} missing from {codes:?}");
    }
    assert!(r["loss_counts"]["degraded"].as_u64().unwrap() >= 3);
    assert!(out.stderr.is_empty());
}

#[test]
fn check_refuses_an_invalid_document_with_its_findings() {
    let scratch = Scratch::new("invalid");
    let input = scratch.write("bad.json", SEMANTICALLY_INVALID.as_bytes());
    let out = run_path(&["check", "--json"], &[&input]);
    assert_eq!(code(&out), 1);
    let r = report(&out);
    assert_eq!(r["status"], "refused");
    assert_eq!(r["refusal"]["code"], "check.invalid");
    assert_eq!(r["refusal"]["kind"], "invalid");
    let findings = r["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|f| f["code"] == "ref.missing" && f["path"] == "/boards/b/routes/r/layer"),
        "{findings:?}"
    );
    // Without --json the findings are listed for people, on standard error.
    let human = run_path(&["check"], &[&input]);
    assert_eq!(code(&human), 1);
    assert!(human.stdout.is_empty());
    let text = String::from_utf8_lossy(&human.stderr);
    assert!(
        text.contains("ref.missing") && text.contains("/boards/b/routes/r/layer"),
        "{text}"
    );
}

#[test]
fn decode_does_not_imply_semantic_validity_but_dump_and_decode_still_write() {
    let scratch = Scratch::new("decode-invalid");
    let input = scratch.write("bad.json", SEMANTICALLY_INVALID.as_bytes());
    let out_path = scratch.path("out.json");
    let out = run_path(&["decode", "--out"], &[&out_path, &input]);
    assert_eq!(code(&out), 0);
    assert!(out_path.exists());
}

#[test]
fn strict_mode_refuses_degraded_or_dropped_notes_before_publishing() {
    let scratch = Scratch::new("strict");
    let busy = example("valid/two-layer-board.json");
    let out = run_path(&["check", "--strict", "--json"], &[&busy]);
    assert_eq!(code(&out), 3);
    let r = report(&out);
    assert_eq!(r["refusal"]["code"], "strict.loss");
    assert_eq!(r["refusal"]["kind"], "unsupported");

    let quiet = example("valid/minimal.json");
    assert_eq!(code(&run_path(&["check", "--strict"], &[&quiet])), 0);

    let out_path = scratch.path("never.json");
    let lossy = scratch.write(
        "lossy.json",
        br#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p"},
             "notes":[{"code":"target.feature_dropped","severity":"Dropped","stage":"decode","count":1,"message":"m","disposition":"dropped"}]}"#,
    );
    let out = run_path(&["decode", "--strict", "--out"], &[&out_path, &lossy]);
    assert_eq!(code(&out), 3);
    assert!(!out_path.exists(), "a strict refusal publishes nothing");
}

#[test]
fn a_refusal_leaves_no_partial_output() {
    let scratch = Scratch::new("refusal");
    let out_path = scratch.path("out.json");
    let cases: [(&str, &[u8], i32); 4] = [
        (
            "duplicate.json",
            br#"{"format":"name.pcb","format":"name.pcb"}"#,
            1,
        ),
        ("truncated.json", br#"{"format":"name.pcb","format_ver"#, 1),
        (
            "version.json",
            br#"{"format":"name.pcb","format_version":"9.0","project":{"id":"p"}}"#,
            3,
        ),
        (
            "shape.json",
            br#"{"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"extra":1}"#,
            1,
        ),
    ];
    for (name, bytes, want) in cases {
        let input = scratch.write(name, bytes);
        let out = run_path(&["decode", "--json", "--out"], &[&out_path, &input]);
        assert_eq!(code(&out), want, "{name}");
        assert_eq!(report(&out)["status"], "refused", "{name}");
        assert!(!out_path.exists(), "{name}: an output was published");
        assert!(
            scratch.entries().iter().all(|e| !e.contains("staging")),
            "{name}: a staging file is left"
        );
    }
}

#[test]
fn an_existing_output_is_never_replaced_without_overwrite() {
    let scratch = Scratch::new("overwrite");
    let out_path = scratch.write("out.json", b"precious");
    let input = example("valid/minimal.json");
    let out = run_path(&["decode", "--json", "--out"], &[&out_path, &input]);
    assert_eq!(code(&out), 4);
    let r = report(&out);
    assert_eq!(r["status"], "failed");
    assert_eq!(r["refusal"]["code"], "io.exists");
    assert_eq!(std::fs::read(&out_path).unwrap(), b"precious");
    let out = run_path(&["decode", "--overwrite", "--out"], &[&out_path, &input]);
    assert_eq!(code(&out), 0);
    assert_ne!(std::fs::read(&out_path).unwrap(), b"precious");
}

#[test]
fn the_input_limit_is_a_budget_refusal() {
    let input = example("valid/two-layer-board.json");
    let out = run_path(&["check", "--json", "--max-input-bytes", "100"], &[&input]);
    assert_eq!(code(&out), 5);
    let r = report(&out);
    assert_eq!(r["refusal"]["code"], "budget.max_input_bytes");
    assert_eq!(r["refusal"]["kind"], "budget");
    assert_eq!(
        code(&run_path(
            &["check", "--max-input-bytes", "10000000"],
            &[&input]
        )),
        0
    );
}

#[test]
fn a_missing_input_is_an_io_failure() {
    let scratch = Scratch::new("missing");
    let nothing = scratch.path("not-there.json");
    let out = run_path(&["check", "--json"], &[&nothing]);
    assert_eq!(code(&out), 4);
    let r = report(&out);
    assert_eq!(r["status"], "failed");
    assert_eq!(r["refusal"]["code"], "io.read");
}

#[test]
fn usage_errors_exit_two_and_still_produce_a_report_with_json() {
    for args in [
        &["bogus", "--json"][..],
        &["check", "--json"],
        &["check", "--json", "--wat", "x"],
        &["check", "--json", "a.json", "b.json"],
        &["decode", "--json", "a.json"],
        &["decode", "--json", "--out"],
        &["check", "--json", "--max-input-bytes", "lots", "a.json"],
        &["check", "--json", "--out", "x.json", "a.json"],
        &["schema", "--json", "--out", "x.json", "extra.json"],
    ] {
        let out = run(args);
        assert_eq!(code(&out), 2, "{args:?}");
        let r = report(&out);
        assert_eq!(r["status"], "refused", "{args:?}");
        assert_eq!(r["refusal"]["kind"], "usage", "{args:?}");
    }
    let none = run(&[]);
    assert_eq!(code(&none), 2);
    assert!(String::from_utf8_lossy(&none.stderr).contains("usage:"));
}

#[test]
fn help_prints_the_usage_and_succeeds() {
    let out = run(&["--help"]);
    assert_eq!(code(&out), 0);
    let text = String::from_utf8_lossy(&out.stdout);
    for word in [
        "decode",
        "dump",
        "check",
        "schema",
        "--json",
        "--strict",
        "exit codes",
    ] {
        assert!(text.contains(word), "{word}");
    }
}

#[test]
fn the_input_can_come_from_standard_input() {
    let mut child = bin()
        .args(["check", "--json", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&std::fs::read(example("valid/minimal.json")).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(code(&out), 0);
    assert_eq!(report(&out)["status"], "ok");
}

#[test]
fn the_report_can_be_saved_to_a_file() {
    let scratch = Scratch::new("report");
    let saved = scratch.path("report.json");
    let input = example("valid/unknown-values.json");
    let out = run_path(&["check", "--report"], &[&saved, &input]);
    assert_eq!(code(&out), 0);
    assert!(
        out.stdout.is_empty(),
        "no --json: nothing on standard output"
    );
    let r: Value = serde_json::from_slice(&std::fs::read(&saved).unwrap()).unwrap();
    assert_eq!(r["status"], "ok");
    assert!(r["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["code"] == "resource.unresolved"));
    // A report that cannot be written turns the exit code into a failure, never a success.
    let nowhere = scratch.path("no-such-folder/report.json");
    let out = run_path(&["check", "--report"], &[&nowhere, &input]);
    assert_eq!(code(&out), 4);
    // A saved report is not replaced without --overwrite either.
    let out = run_path(&["check", "--report"], &[&saved, &input]);
    assert_eq!(code(&out), 4);
    let out = run_path(&["check", "--overwrite", "--report"], &[&saved, &input]);
    assert_eq!(code(&out), 0);
}

#[test]
fn write_kicad_schematic_writes_the_accepted_file() {
    let scratch = Scratch::new("kicad-schematic");
    let file = scratch.path("two-resistors.kicad_sch");
    let input = example("valid/schematic-two-resistors.json");
    let out = run_path(
        &["write-kicad-schematic", "--json", "--out"],
        &[&file, &input],
    );
    assert_eq!(code(&out), 0);
    let r = report(&out);
    assert_eq!(r["target"], "KiCad 10 schematic (20260306)");
    assert_eq!(r["loss_counts"]["dropped"], 12);
    let want = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../dutchman-board-format-kicad/tests/schematics/two-resistors.kicad_sch");
    assert_eq!(std::fs::read(&file).unwrap(), std::fs::read(want).unwrap());

    let strict = scratch.path("strict.kicad_sch");
    let out = run_path(
        &["write-kicad-schematic", "--strict", "--out"],
        &[&strict, &input],
    );
    assert_eq!(code(&out), 3);
    assert!(!strict.exists());
    // A board example has no schematic to write.
    let board = example("valid/minimal.json");
    let out = run_path(&["write-kicad-schematic", "--out"], &[&strict, &board]);
    assert_eq!(code(&out), 3);
    // Without a file to write to, it is a usage error.
    assert_eq!(code(&run_path(&["write-kicad-schematic"], &[&input])), 2);
}

#[test]
fn the_schema_command_prints_the_generated_schema() {
    let want = pretty_bytes(&schema(), u64::MAX).unwrap();
    let out = run(&["schema"]);
    assert_eq!(code(&out), 0);
    assert_eq!(out.stdout, want);
    let scratch = Scratch::new("schema");
    let file = scratch.path("schema.json");
    let out = run_path(&["schema", "--out"], &[&file]);
    assert_eq!(code(&out), 0);
    assert_eq!(std::fs::read(&file).unwrap(), want);
    let parsed: Value = serde_json::from_slice(&want).unwrap();
    assert!(parsed["$id"].as_str().unwrap().contains("name.pcb"));
}
