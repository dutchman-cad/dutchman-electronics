//! `convert` as a person runs it: our CC0 boards into every target, read back against the numbers
//! in their README.txt, and the cases where it must write nothing.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use board_model::{Board, CopperItem, InputFormat, Point};
use dutchman_board_core::{CommandReport, Severity, Status};

/// A folder for one test, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("de-convert-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// The names of the files in the folder, hidden ones too.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn altium(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards")
        .join(name)
}

fn kicad(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards")
        .join(name)
}

fn convert(input: &Path, to: &str, out: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .arg("convert")
        .arg(input)
        .args(["--to", to, "--out"])
        .arg(out)
        .args(extra)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn close(p: Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

/// one-net's README.txt: a track on Top Layer from (10, 15) to (20, 15), 0.500 wide, net GND.
fn has_the_track(board: &Board) -> bool {
    board.copper.iter().any(|c| match c {
        CopperItem::Track {
            from,
            to,
            width,
            net,
            ..
        } => {
            near(*width, 0.5)
                && net.as_deref() == Some("GND")
                && ((close(*from, 10.0, 15.0) && close(*to, 20.0, 15.0))
                    || (close(*from, 20.0, 15.0) && close(*to, 10.0, 15.0)))
        }
        _ => false,
    })
}

#[test]
fn an_altium_board_becomes_every_target() {
    let scratch = Scratch::new("targets");
    for (to, name) in [
        ("kicad", "b.kicad_pcb"),
        ("tscircuit", "b.circuit.json"),
        ("neutral", "b.json"),
    ] {
        let out = scratch.0.join(name);
        let done = convert(&altium("one-net.PcbDoc"), to, &out, &[]);
        assert!(done.status.success(), "{to}: {}", text(&done.stderr));
        assert_eq!(text(&done.stdout), format!("wrote {}\n", out.display()));
        let bytes = std::fs::read(&out).unwrap();
        match to {
            "kicad" => assert!(has_the_track(&kicad_pcb::KiCad.read(&bytes).unwrap().board)),
            "tscircuit" => {
                let back = tscircuit_json::CircuitJson.read(&bytes).unwrap().board;
                assert!(near(back.thickness.unwrap(), 1.6));
                assert!(has_the_track(&back));
                let elements: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert!(elements
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["type"] == "source_net" && e["name"] == "GND"));
            }
            _ => {
                let budget = dutchman_board_core::Budget::default();
                let back = dutchman_board_format_neutral::decode(&bytes, &budget).unwrap();
                let board = &back.document.boards["board"];
                assert_eq!(board.routes.len(), 1);
                let route = board.routes.values().next().unwrap();
                let (start, end) = route.path[0].endpoints().unwrap();
                assert!(near(start.x, 10.0) && near(start.y, 15.0));
                assert!(near(end.x, 20.0) && near(end.y, 15.0));
            }
        }
    }
    // Without --notes there is nothing but the files asked for.
    assert_eq!(scratch.files(), ["b.circuit.json", "b.json", "b.kicad_pcb"]);
}

#[test]
fn a_kicad_board_becomes_circuit_json() {
    let scratch = Scratch::new("kicad");
    let out = scratch.0.join("r.circuit.json");
    let done = convert(&kicad("k10-one-resistor.kicad_pcb"), "tscircuit", &out, &[]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    let back = tscircuit_json::CircuitJson
        .read(&std::fs::read(&out).unwrap())
        .unwrap()
        .board;
    // one-resistor.README.txt: R1 at (25, 15), pads 0.9 x 0.95 at 24.2 and 25.8. The page adds
    // 100 to both, and the reader turns Y up.
    assert_eq!(back.components.len(), 1);
    assert_eq!(back.components[0].designator, "R1");
    assert!(close(back.components[0].at, 125.0, -115.0));
    for x in [124.2, 125.8] {
        assert!(
            back.copper.iter().any(|c| matches!(
                c,
                CopperItem::Pad { at, size_x, size_y, .. }
                    if close(*at, x, -115.0) && near(*size_x, 0.9) && near(*size_y, 0.95)
            )),
            "{x}: {:?}",
            back.copper
        );
    }
}

#[test]
fn losses_are_summed_up_and_listed_in_full_on_request() {
    let scratch = Scratch::new("notes");
    let out = scratch.0.join("r.kicad_pcb");
    let done = convert(&altium("one-resistor.PcbDoc"), "kicad", &out, &["--notes"]);
    let summary = text(&done.stderr);
    assert!(done.status.success(), "{summary}");
    let first = summary.lines().next().unwrap();
    assert!(
        first.ends_with(" things did not carry over to KiCad, or only in part:"),
        "{summary}"
    );
    // Each line is a count and a name; pad numbers come along, so none is listed.
    assert!(
        summary.lines().skip(1).any(|l| {
            let mut words = l.split_whitespace();
            words.next().is_some_and(|n| n.parse::<u64>().is_ok()) && words.next().is_some()
        }),
        "{summary}"
    );
    assert!(!summary.contains("pad number"), "{summary}");
    assert_eq!(scratch.files(), ["r.kicad_pcb", "r.kicad_pcb.notes.json"]);
    let notes = scratch.0.join("r.kicad_pcb.notes.json");
    let report: CommandReport = serde_json::from_slice(&std::fs::read(&notes).unwrap()).unwrap();
    assert_eq!(report.command, "convert");
    assert_eq!(report.status, Status::Ok);
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(report.artifacts.len(), 1);
    assert_eq!(report.artifacts[0].bytes, bytes.len() as u64);
    assert_eq!(
        report.artifacts[0].sha256,
        dutchman_board_format_neutral::sha256_hex(&bytes)
    );
    let of = |severity: Severity| {
        report
            .notes
            .iter()
            .filter(|n| n.severity == severity)
            .map(|n| n.count)
            .sum::<u64>()
    };
    assert!(report.loss_counts.dropped > 0);
    assert_eq!(report.loss_counts.dropped, of(Severity::Dropped));
    assert_eq!(report.loss_counts.degraded, of(Severity::Degraded));
    // The adapter's notes and the writer's are both there.
    for path in ["/components/0", "/boards/board/components"] {
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.field_paths.iter().any(|p| p == path)),
            "{path}"
        );
    }
    // The document's own notes are listed once, also by the writer that repeats them.
    let out = scratch.0.join("r.circuit.json");
    let done = convert(
        &altium("one-resistor.PcbDoc"),
        "tscircuit",
        &out,
        &["--notes"],
    );
    assert!(done.status.success(), "{}", text(&done.stderr));
    let notes = scratch.0.join("r.circuit.json.notes.json");
    let report: CommandReport = serde_json::from_slice(&std::fs::read(notes).unwrap()).unwrap();
    let once = report
        .notes
        .iter()
        .filter(|n| n.field_paths == ["/components/0"])
        .count();
    assert_eq!(once, 1);
}

#[test]
fn strict_mode_refuses_a_loss_and_writes_nothing() {
    let scratch = Scratch::new("strict");
    let out = scratch.0.join("r.kicad_pcb");
    let board = altium("one-resistor.PcbDoc");
    let done = convert(&board, "kicad", &out, &["--strict", "--notes"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(done.stdout.is_empty());
    let said = text(&done.stderr);
    assert!(said.contains("did not carry over to KiCad"), "{said}");
    assert!(
        said.ends_with("--strict refuses a conversion that loses anything; nothing was written\n"),
        "{said}"
    );
    assert!(scratch.files().is_empty());
}

#[test]
fn an_existing_file_stays_unless_forced() {
    let scratch = Scratch::new("existing");
    let out = scratch.0.join("b.kicad_pcb");
    let board = altium("one-net.PcbDoc");
    std::fs::write(&out, b"mine").unwrap();
    let done = convert(&board, "kicad", &out, &["--notes"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        text(&done.stderr),
        format!(
            "{} already exists; add --force to replace it\n",
            out.display()
        )
    );
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
    assert_eq!(scratch.files(), ["b.kicad_pcb"]);

    let done = convert(&board, "kicad", &out, &["--notes", "--force"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    let written = std::fs::read(&out).unwrap();
    assert!(has_the_track(
        &kicad_pcb::KiCad.read(&written).unwrap().board
    ));
    assert_eq!(scratch.files(), ["b.kicad_pcb", "b.kicad_pcb.notes.json"]);

    // An existing notes file alone is reason enough to stop.
    std::fs::remove_file(&out).unwrap();
    let done = convert(&board, "kicad", &out, &["--notes"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("b.kicad_pcb.notes.json already exists"));
    assert_eq!(scratch.files(), ["b.kicad_pcb.notes.json"]);
}

#[test]
fn the_board_itself_is_never_replaced() {
    let scratch = Scratch::new("itself");
    let board = scratch.0.join("r.kicad_pcb");
    let bytes = std::fs::read(kicad("k10-one-resistor.kicad_pcb")).unwrap();
    std::fs::write(&board, &bytes).unwrap();
    let done = convert(&board, "kicad", &board, &["--force"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("is the board to convert or its project"));
    assert_eq!(std::fs::read(&board).unwrap(), bytes);
    assert_eq!(scratch.files(), ["r.kicad_pcb"]);
}

#[test]
fn the_board_inside_a_project_is_never_replaced() {
    let scratch = Scratch::new("project");
    let names = ["variants-board.PcbDoc", "variants-project.PrjPcb"];
    for name in names {
        std::fs::copy(altium("variants-project").join(name), scratch.0.join(name)).unwrap();
    }
    let [board, project] = names.map(|name| scratch.0.join(name));
    let bytes = std::fs::read(&board).unwrap();
    let done = convert(&project, "kicad", &board, &["--force"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("is the board to convert or its project"));
    assert_eq!(std::fs::read(&board).unwrap(), bytes);
    assert_eq!(scratch.files(), names);
}

#[test]
fn an_unknown_target_is_a_usage_mistake() {
    let scratch = Scratch::new("target");
    let out = scratch.0.join("b.brd");
    let done = convert(&altium("one-net.PcbDoc"), "eagle", &out, &[]);
    assert_eq!(done.status.code(), Some(2));
    assert!(done.stdout.is_empty());
    let said = text(&done.stderr);
    assert!(
        said.starts_with(
            "cannot convert to \"eagle\": --to needs kicad, tscircuit, or neutral\nusage: "
        ),
        "{said}"
    );
    assert!(scratch.files().is_empty());
}

#[test]
fn an_unread_kicad_version_gives_no_empty_board() {
    let scratch = Scratch::new("version");
    let board = scratch.0.join("old.kicad_pcb");
    std::fs::write(&board, b"(kicad_pcb (version 20171130) (host pcbnew 5.1))").unwrap();
    let out = scratch.0.join("old.circuit.json");
    let done = convert(&board, "tscircuit", &out, &[]);
    assert_eq!(done.status.code(), Some(1));
    let said = text(&done.stderr);
    assert!(said.starts_with("cannot convert "), "{said}");
    assert!(said.contains("20171130"), "{said}");
    assert_eq!(scratch.files(), ["old.kicad_pcb"]);
}
