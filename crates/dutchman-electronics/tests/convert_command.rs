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

/// What the command says about the files it wrote, in their order.
fn wrote(files: &[&Path]) -> String {
    files
        .iter()
        .map(|f| format!("wrote {}\n", f.display()))
        .collect()
}

fn json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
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
        let project = scratch.0.join("b.kicad_pro");
        let files = [out.as_path(), project.as_path()];
        let files = if to == "kicad" {
            &files[..]
        } else {
            &files[..1]
        };
        assert_eq!(text(&done.stdout), wrote(files));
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
    // Without --notes there is nothing but the files asked for and the KiCad project.
    assert_eq!(
        scratch.files(),
        ["b.circuit.json", "b.json", "b.kicad_pcb", "b.kicad_pro"]
    );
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
    // R1's extruded body comes as a model file that we make.
    assert_eq!(
        scratch.files(),
        [
            "3dmodels",
            "r.kicad_pcb",
            "r.kicad_pcb.notes.json",
            "r.kicad_pro"
        ]
    );
    let notes = scratch.0.join("r.kicad_pcb.notes.json");
    let report: CommandReport = serde_json::from_slice(&std::fs::read(&notes).unwrap()).unwrap();
    assert_eq!(report.command, "convert");
    assert_eq!(report.status, Status::Ok);
    let bytes = std::fs::read(&out).unwrap();
    // The board, the model file, and the project.
    assert_eq!(report.artifacts.len(), 3);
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
    assert!(report
        .notes
        .iter()
        .any(|n| n.code == "rule.opaque_retained"));
    assert!(report.notes.iter().any(|n| n
        .field_paths
        .iter()
        .any(|p| p.starts_with("/boards/board/layers/"))));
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
    let places: Vec<(&str, &str)> = report
        .notes
        .iter()
        .filter(|n| n.code == "rule.opaque_retained")
        .flat_map(|n| {
            n.field_paths
                .iter()
                .map(|p| (n.message.as_str(), p.as_str()))
        })
        .collect();
    assert!(!places.is_empty());
    let different: std::collections::BTreeSet<_> = places.iter().collect();
    assert_eq!(different.len(), places.len(), "{places:?}");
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
    assert_eq!(
        scratch.files(),
        ["b.kicad_pcb", "b.kicad_pcb.notes.json", "b.kicad_pro"]
    );

    // An existing notes file alone is reason enough to stop.
    std::fs::remove_file(&out).unwrap();
    std::fs::remove_file(scratch.0.join("b.kicad_pro")).unwrap();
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

/// dense-board's README.txt: track width 0.150 to 0.500 (0.200 preferred), clearance 0.254, and
/// no track, via, hole, or ring smaller than those or KiCad's own minimums. Its hole size rule is at
/// Altium's 1 mil.
#[test]
fn board_rules_become_the_minimums_of_a_kicad_project() {
    let scratch = Scratch::new("rules");
    let out = scratch.0.join("dense.kicad_pcb");
    let done = convert(&altium("dense-board.PcbDoc"), "kicad", &out, &["--notes"]);
    let summary = text(&done.stderr);
    assert!(done.status.success(), "{summary}");
    let project = scratch.0.join("dense.kicad_pro");
    let notes = scratch.0.join("dense.kicad_pcb.notes.json");
    // Its STEP models, and the files made for its extruded bodies.
    let models = wrote_with_models(&text(&done.stdout), &out, &[&project, &notes]);

    let written = json(&project);
    assert_eq!(written["meta"]["filename"], "dense.kicad_pro");
    let rules = written["board"]["design_settings"]["rules"]
        .as_object()
        .unwrap();
    assert_eq!(rules.len(), 4);
    // Altium's 10 mil between two holes.
    assert!(near(rules["min_hole_to_hole"].as_f64().unwrap(), 0.254));
    assert!(near(rules["min_clearance"].as_f64().unwrap(), 0.254));
    assert!(near(
        rules["min_through_hole_diameter"].as_f64().unwrap(),
        0.0254
    ));
    assert!(near(rules["min_track_width"].as_f64().unwrap(), 0.150));

    let report: CommandReport = serde_json::from_slice(&std::fs::read(&notes).unwrap()).unwrap();
    let artifacts: Vec<_> = report.artifacts.iter().map(|a| a.path.as_str()).collect();
    let data = out.with_extension("board-data.json");
    let expected: Vec<&str> = [&out, &data]
        .into_iter()
        .chain(&models)
        .chain([&project])
        .map(|p| p.to_str().unwrap())
        .collect();
    assert_eq!(artifacts, expected);
    let bytes = std::fs::read(&project).unwrap();
    let listed = report.artifacts.last().unwrap();
    assert_eq!(listed.bytes, bytes.len() as u64);
    assert_eq!(
        listed.sha256,
        dutchman_board_format_neutral::sha256_hex(&bytes)
    );
    // What the project holds is not listed as lost; what it has no place for is, by name.
    let paths: Vec<&str> = report
        .notes
        .iter()
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect();
    assert!(!paths.contains(&"/project"));
    assert!(!paths.contains(&"/boards/board/rules"));
    // The board's own notes on the rules give way to the project's.
    assert!(!report.notes.iter().any(|n| n
        .message
        .starts_with("A KiCad board file holds no design rules")));
    assert!(!paths.iter().any(|p| p.ends_with("/constraint/min")));
    for field in ["preferred", "max"] {
        assert!(
            paths.iter().any(|p| p.starts_with("/boards/board/rules/")
                && p.ends_with(&format!("/constraint/{field}"))),
            "{field}"
        );
    }
    assert!(!summary.contains("design rule details"), "{summary}");
    assert!(!summary.contains("design rule min"), "{summary}");
}

/// f03's parts have eight empty attributes each. One gets a part number here, and the KiCad file
/// and the Circuit JSON file state it.
#[test]
#[cfg(feature = "eagle")]
fn fusion_part_attributes_reach_kicad_and_circuit_json() {
    let saved = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eagle-brd/tests/boards/fusion/f03-smd/f03-smd.brd");
    let scratch = Scratch::new("fusion-attributes");
    let changed = scratch.0.join("parts.brd");
    let numbered = std::fs::read_to_string(&saved).unwrap().replacen(
        "name=\"MPN\" value=\"\"",
        "name=\"MPN\" value=\"TEST-PART-1\"",
        1,
    );
    std::fs::write(&changed, numbered).unwrap();

    let kicad = scratch.0.join("parts.kicad_pcb");
    let done = convert(&changed, "kicad", &kicad, &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let written = std::fs::read_to_string(&kicad).unwrap();
    assert!(written.contains("(property \"MPN\" \"TEST-PART-1\" "));
    assert!(written.contains("(property \"VPN\" \"\" "));
    assert!(written.contains("(property \"Datasheet\" \"\" "));

    let circuit = scratch.0.join("parts.circuit.json");
    let done = convert(&changed, "tscircuit", &circuit, &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let stated: Vec<serde_json::Value> = json(&circuit)
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e.get("manufacturer_part_number").cloned())
        .collect();
    assert_eq!(stated, ["TEST-PART-1"]);
}

/// The fields of a KiCad board's parts are the same after one and after two conversions.
#[test]
#[cfg(feature = "kicad")]
fn kicad_part_fields_are_the_same_after_two_conversions() {
    let read = |path: &Path| {
        let out = kicad_pcb::KiCad
            .read(&std::fs::read(path).unwrap())
            .unwrap();
        let mut parts: Vec<_> = out
            .board
            .components
            .into_iter()
            // A stand-in for holes of no part has no designator.
            .filter(|p| !p.designator.is_empty())
            .map(|p| (p.designator, p.properties))
            .collect();
        parts.sort();
        parts
    };
    let scratch = Scratch::new("kicad-fields");
    let source = kicad("k10-all-features.kicad_pcb");
    let once = scratch.0.join("once.kicad_pcb");
    let done = convert(&source, "kicad", &once, &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let twice = scratch.0.join("twice.kicad_pcb");
    let done = convert(&once, "kicad", &twice, &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let fields = read(&source);
    assert!(fields.iter().any(|(_, f)| f.contains_key("MPN")));
    assert_eq!(read(&once), fields);
    assert_eq!(read(&twice), fields);
}

/// Names and values.
type Pairs<'a> = &'a [(&'a str, &'a str)];

/// f12's README.txt: every clearance 0.2 mm, and 0.5 mm from copper to the board's edge. The
/// second board is the same file with other clearances, both below what KiCad would use.
#[test]
#[cfg(feature = "eagle")]
fn fusion_design_rules_reach_the_kicad_project() {
    let saved = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eagle-brd/tests/boards/fusion/f12-design-rules/f12-design-rules.brd");
    let scratch = Scratch::new("fusion-rules");
    let changed = scratch.0.join("closer.brd");
    let closer = std::fs::read_to_string(&saved)
        .unwrap()
        .replace("value=\"0.2mm\"", "value=\"0.15mm\"")
        .replace(
            "name=\"mdCopperDimension\" value=\"0.5mm\"",
            "name=\"mdCopperDimension\" value=\"0.3mm\"",
        );
    std::fs::write(&changed, closer).unwrap();
    for (input, name, clearance, edge) in [
        (saved.as_path(), "saved", 0.2, 0.5),
        (changed.as_path(), "changed", 0.15, 0.3),
    ] {
        let out = scratch.0.join(format!("{name}.kicad_pcb"));
        let done = convert(input, "kicad", &out, &[]);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        let project = json(&out.with_extension("kicad_pro"));
        let rules = &project["board"]["design_settings"]["rules"];
        assert!(
            near(rules["min_clearance"].as_f64().unwrap(), clearance),
            "{rules}"
        );
        assert!(
            near(rules["min_copper_edge_clearance"].as_f64().unwrap(), edge),
            "{rules}"
        );
        // KiCad's own class Default has 0.2 mm, so only a smaller clearance has to state it.
        let class = &project["net_settings"]["classes"][0];
        if clearance < 0.2 {
            assert_eq!(class["name"], "Default");
            assert!(
                near(class["clearance"].as_f64().unwrap(), clearance),
                "{class}"
            );
        } else {
            assert!(class.is_null(), "{class}");
        }
    }
}

#[test]
fn project_parameters_become_text_variables() {
    let scratch = Scratch::new("variables");
    // The boards' README files: all-features.PrjPcb and k10-text-vars.kicad_pro, each beside its
    // board, hold these.
    let cases: [(PathBuf, &str, Pairs); 2] = [
        (
            altium("all-features.PcbDoc"),
            "a",
            &[("BoardRevision", "A"), ("PCBNumber", "DN-0001")],
        ),
        (
            kicad("k10-text-vars.kicad_pcb"),
            "k",
            &[
                ("BOARD_ID", "${PCB_NUMBER}-${REVISION}"),
                ("FINISH", "ENIG"),
                ("PCB_NUMBER", "DN-0042"),
            ],
        ),
    ];
    for (board, name, expected) in cases {
        let out = scratch.0.join(format!("{name}.kicad_pcb"));
        let done = convert(&board, "kicad", &out, &[]);
        assert!(done.status.success(), "{}", text(&done.stderr));
        let project = std::fs::read(scratch.0.join(format!("{name}.kicad_pro"))).unwrap();
        let mut variables = kicad_pcb::project_variables(&project).unwrap();
        variables.sort();
        let expected: Vec<_> = expected
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        assert_eq!(variables, expected, "{name}");
    }
}

#[test]
fn a_board_without_rules_gets_no_project_file() {
    let scratch = Scratch::new("no-rules");
    let out = scratch.0.join("r.kicad_pcb");
    let board = kicad("k10-one-resistor.kicad_pcb");
    let done = convert(&board, "kicad", &out, &[]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(text(&done.stdout), wrote(&[&out]));
    assert_eq!(scratch.files(), ["r.kicad_pcb"]);

    // A project that was there is left alone, even with --force, and we say so.
    let project = scratch.0.join("r.kicad_pro");
    std::fs::write(&project, b"mine").unwrap();
    let done = convert(&board, "kicad", &out, &["--force"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(text(&done.stdout), wrote(&[&out]));
    assert!(text(&done.stderr).contains(&format!(
        "{} was there before and stays as it is",
        project.display()
    )));
    assert_eq!(std::fs::read(&project).unwrap(), b"mine");
}

#[test]
fn an_existing_project_file_stays_unless_forced() {
    let scratch = Scratch::new("existing-project");
    let out = scratch.0.join("b.kicad_pcb");
    let project = scratch.0.join("b.kicad_pro");
    let board = altium("dense-board.PcbDoc");
    std::fs::write(&project, b"mine").unwrap();
    let done = convert(&board, "kicad", &out, &["--notes"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(done.stdout.is_empty());
    let said = text(&done.stderr);
    assert!(
        said.ends_with(&format!(
            "{} already exists; add --force to replace it\n",
            project.display()
        )),
        "{said}"
    );
    assert_eq!(std::fs::read(&project).unwrap(), b"mine");
    assert_eq!(scratch.files(), ["b.kicad_pro"]);

    // The message names every file in the way.
    std::fs::write(&out, b"mine too").unwrap();
    let done = convert(&board, "kicad", &out, &[]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        text(&done.stderr),
        format!(
            "{} and {} already exist; add --force to replace them\n",
            out.display(),
            project.display()
        )
    );
    assert_eq!(std::fs::read(&out).unwrap(), b"mine too");

    let done = convert(&board, "kicad", &out, &["--force"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    wrote_with_models(&text(&done.stdout), &out, &[&project]);
    std::fs::remove_file(out.with_extension("board-data.json")).unwrap();
    let models = scratch.0.join("3dmodels");
    assert_eq!(json(&project)["meta"]["filename"], "b.kicad_pro");
    std::fs::remove_dir_all(&models).unwrap();

    // A folder in the project's place cannot be replaced, so there is no board either.
    std::fs::remove_file(&out).unwrap();
    std::fs::remove_file(&project).unwrap();
    std::fs::create_dir(&project).unwrap();
    let done = convert(&board, "kicad", &out, &["--force", "--notes"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("b.kicad_pro is a folder, not a file"));
    assert_eq!(scratch.files(), ["b.kicad_pro"]);
}

#[test]
fn the_project_of_the_board_itself_is_never_written() {
    let scratch = Scratch::new("own-project");
    let [board, project] =
        ["k10-text-vars.kicad_pcb", "k10-text-vars.kicad_pro"].map(|name| scratch.0.join(name));
    std::fs::copy(kicad("k10-text-vars.kicad_pcb"), &board).unwrap();
    std::fs::copy(kicad("k10-text-vars.kicad_pro"), &project).unwrap();
    let bytes = std::fs::read(&project).unwrap();
    // The project of this name is the one beside the board.
    let out = scratch.0.join("k10-text-vars");
    let refused = |extra: &[&str]| {
        let done = convert(&board, "kicad", &out, extra);
        assert_eq!(done.status.code(), Some(1));
        let said = text(&done.stderr);
        assert!(said.contains("belongs to the board to convert"), "{said}");
    };
    refused(&["--force"]);
    assert_eq!(std::fs::read(&project).unwrap(), bytes);
    assert_eq!(
        scratch.files(),
        ["k10-text-vars.kicad_pcb", "k10-text-vars.kicad_pro"]
    );

    // Nor does the board get a project it did not have.
    std::fs::remove_file(&project).unwrap();
    let other = kicad("k10-text-vars.kicad_pro");
    refused(&["--project", other.to_str().unwrap()]);
    assert_eq!(scratch.files(), ["k10-text-vars.kicad_pcb"]);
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
    std::fs::write(&board, b"(kicad_pcb (version 20171129) (host pcbnew 5.1))").unwrap();
    let out = scratch.0.join("old.circuit.json");
    let done = convert(&board, "tscircuit", &out, &[]);
    assert_eq!(done.status.code(), Some(1));
    let said = text(&done.stderr);
    assert!(said.starts_with("cannot convert "), "{said}");
    assert!(said.contains("20171129"), "{said}");
    assert_eq!(scratch.files(), ["old.kicad_pcb"]);
}

/// Checks that the command says it wrote the board, its LED data, then every file in the folder of the
/// models beside it, then `after`; gives the model files in the order it names them.
fn wrote_with_models(said: &str, board: &Path, after: &[&Path]) -> Vec<PathBuf> {
    let folder = board.parent().unwrap().join("3dmodels");
    let paths: Vec<PathBuf> = said
        .lines()
        .map(|line| PathBuf::from(line.strip_prefix("wrote ").unwrap()))
        .collect();
    let models = paths[2..paths.len() - after.len()].to_vec();
    assert_eq!(paths[1], board.with_extension("board-data.json"));
    assert_eq!(paths[0], board);
    assert_eq!(paths[paths.len() - after.len()..], *after);
    let mut named = models.clone();
    named.sort();
    let mut held: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    held.sort();
    assert!(held.len() > 1, "{held:?}");
    assert_eq!(named, held);
    models
}

/// The one file in the folder of the models.
fn the_model(folder: &Path) -> PathBuf {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    files.remove(0)
}

#[test]
fn a_parts_model_is_written_beside_the_kicad_board_and_no_other_file_is_replaced() {
    let scratch = Scratch::new("models");
    let out = scratch.0.join("m.kicad_pcb");
    let board = altium("one-step-resistor.PcbDoc");
    let done = convert(&board, "kicad", &out, &[]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    let model = the_model(&scratch.0.join("3dmodels"));
    let read = altium_pcbdoc::Altium
        .read(&std::fs::read(&board).unwrap())
        .unwrap();
    let held = std::fs::read(&model).unwrap();
    assert_eq!(held, read.models[0].step);
    let name = model.file_name().unwrap().to_str().unwrap();
    let link = format!("(model \"${{KIPRJMOD}}/3dmodels/{name}\"");
    assert!(std::fs::read_to_string(&out).unwrap().contains(&link));
    assert!(text(&done.stdout).contains(name));

    // A model that is there with the same bytes stays, also for a second board.
    let second = scratch.0.join("n.kicad_pcb");
    let done = convert(&board, "kicad", &second, &[]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert!(!text(&done.stdout).contains(name));

    // Another file under its name is not replaced, and nothing else is written.
    std::fs::write(&model, b"mine").unwrap();
    let third = scratch.0.join("o.kicad_pcb");
    let done = convert(&board, "kicad", &third, &[]);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains("--force"));
    assert_eq!(std::fs::read(&model).unwrap(), b"mine");
    assert!(!third.exists());
    let done = convert(&board, "kicad", &third, &["--force"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(std::fs::read(&model).unwrap(), held);
}

#[test]
fn a_file_where_the_models_folder_goes_stops_the_conversion() {
    let scratch = Scratch::new("folder");
    std::fs::write(scratch.0.join("3dmodels"), b"mine").unwrap();
    let out = scratch.0.join("m.kicad_pcb");
    let done = convert(&altium("one-step-resistor.PcbDoc"), "kicad", &out, &[]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(scratch.files(), ["3dmodels"]);
}

#[test]
fn force_writes_over_no_file_of_the_set_that_is_read() {
    let scratch = Scratch::new("set");
    let set =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../gerber/tests/boards/kicad-oval-drills");
    for entry in std::fs::read_dir(set).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), scratch.0.join(entry.file_name())).unwrap();
        }
    }
    let job = scratch.0.join("k10-oval-drills-job.gbrjob");
    let copper = scratch.0.join("k10-oval-drills-F_Cu.gtl");
    let before = std::fs::read(&copper).unwrap();
    let done = convert(&job, "neutral", &copper, &["--force"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    assert!(
        text(&done.stderr).contains("is a file this conversion reads"),
        "{}",
        text(&done.stderr)
    );
    assert_eq!(std::fs::read(&copper).unwrap(), before);
    // A file beside the set that is not one of it is replaced as asked.
    let out = scratch.0.join("out.json");
    std::fs::write(&out, b"old").unwrap();
    let done = convert(&job, "neutral", &out, &["--force"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
}

#[test]
fn a_kicad_board_of_another_name_keeps_its_project() {
    let scratch = Scratch::new("renamed");
    let board = scratch.0.join("a.kicad_pcb-bak");
    let out = scratch.0.join("a.kicad_pcb");
    let project = scratch.0.join("a.kicad_pro");
    std::fs::copy(kicad("k10-project-rules.kicad_pcb"), &board).unwrap();
    std::fs::copy(kicad("k10-project-rules.kicad_pro"), &project).unwrap();
    std::fs::write(&out, b"old").unwrap();
    let before = std::fs::read(&project).unwrap();
    let done = convert(&board, "kicad", &out, &["--force"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    assert_eq!(std::fs::read(&project).unwrap(), before);
    assert_eq!(std::fs::read(&out).unwrap(), b"old");
}

#[test]
fn a_project_without_its_board_stays_even_with_force() {
    let scratch = Scratch::new("lone-project");
    let out = scratch.0.join("b.kicad_pcb");
    let project = scratch.0.join("b.kicad_pro");
    std::fs::write(&project, b"mine").unwrap();
    let done = convert(&altium("dense-board.PcbDoc"), "kicad", &out, &["--force"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    assert_eq!(std::fs::read(&project).unwrap(), b"mine");
    assert_eq!(scratch.files(), ["b.kicad_pro"]);
}

#[test]
fn force_writes_over_no_project_beside_the_board() {
    let scratch = Scratch::new("beside");
    let board = scratch.0.join("a.kicad_pcb");
    std::fs::copy(kicad("k10-project-rules.kicad_pcb"), &board).unwrap();
    for name in ["a.kicad_pro", "a.kicad_dru"] {
        let kept = scratch.0.join(name);
        std::fs::write(&kept, b"{}").unwrap();
        let done = convert(&board, "neutral", &kept, &["--force"]);
        assert_eq!(
            done.status.code(),
            Some(1),
            "{name}: {}",
            text(&done.stderr)
        );
        assert_eq!(std::fs::read(&kept).unwrap(), b"{}");
    }
}

/// The model that the board names is a person's own, whichever way the board writes its path.
#[test]
fn force_writes_over_no_model_that_the_board_names() {
    let scratch = Scratch::new("named-model");
    let folder = scratch.0.join("board");
    for made in ["board/shapes", "lib"] {
        std::fs::create_dir_all(scratch.0.join(made)).unwrap();
    }
    let source = std::fs::read_to_string(kicad("k10-one-resistor.kicad_pcb")).unwrap();
    let (before, link) = source.split_once("(model \"").unwrap();
    let (_, after) = link.split_once('"').unwrap();
    let board = folder.join("a.kicad_pcb");
    let inner = folder.join("shapes").join("part.step");
    let outer = scratch.0.join("lib").join("part.step");
    let full = outer.display().to_string().replace('\\', "\\\\");
    for (name, model, kept) in [
        ("shapes/part.step", &inner, true),
        (r"shapes\\part.step", &inner, true),
        ("Shapes/PART.STEP", &inner, true),
        ("../board/shapes/part.step", &inner, true),
        (r"D:\\old\\shapes\\part.step", &inner, true),
        ("../lib/part.step", &outer, true),
        (full.as_str(), &outer, true),
        ("shapes/xpart.step", &inner, false),
    ] {
        std::fs::write(&board, format!("{before}(model \"{name}\"{after}")).unwrap();
        std::fs::write(model, b"mine").unwrap();
        let done = convert(&board, "neutral", model, &["--force"]);
        let said = text(&done.stderr);
        assert_eq!(done.status.success(), !kept, "{name}: {said}");
        let mine = std::fs::read(model).unwrap() == b"mine";
        assert_eq!(mine, kept, "{name}");
        if kept {
            assert!(said.contains("part.step"), "{name}: {said}");
            assert!(said.contains("in another folder"), "{name}: {said}");
        }
    }
}

/// Our own output is replaced as asked, also when the board converted is one we wrote, and a
/// model of ours that was changed comes back.
#[test]
fn a_second_forced_run_replaces_our_own_output() {
    let scratch = Scratch::new("again");
    let first = scratch.0.join("a.kicad_pcb");
    let second = scratch.0.join("next").join("b.kicad_pcb");
    std::fs::create_dir_all(scratch.0.join("next")).unwrap();
    for (board, out) in [
        (altium("one-step-resistor.PcbDoc"), &first),
        (first.clone(), &second),
    ] {
        let done = convert(&board, "kicad", out, &[]);
        assert!(done.status.success(), "{}", text(&done.stderr));
        let model = the_model(&out.parent().unwrap().join("3dmodels"));
        let held = std::fs::read(&model).unwrap();
        std::fs::write(&model, b"changed").unwrap();
        for _ in 0..2 {
            let done = convert(&board, "kicad", out, &["--force"]);
            assert!(done.status.success(), "{}", text(&done.stderr));
            assert_eq!(std::fs::read(&model).unwrap(), held);
        }
    }
}

#[test]
fn the_writer_has_the_same_work_limit_as_the_reading() {
    // An outline that is a comb of long, thin teeth, as scripts/work-limit-board.py writes it.
    // Telling that it does not cross itself takes about 7 units of work for each tooth squared:
    // for 4,200 teeth more than the default limit of 100,000,000, which the writer had.
    let mut points = vec![(0.0, 0.0)];
    for tooth in 0..4200 {
        let low = f64::from(2 * tooth) * 0.01;
        let (high, next) = (low + 0.01, low + 0.02);
        points.extend([(100.0, low), (100.0, high), (1.0, high), (1.0, next)]);
    }
    points.push((0.0, 84.0));
    let corners: String = points
        .iter()
        .map(|(x, y)| format!("(xy {x} {y:.2})\n"))
        .collect();
    let board = format!(
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         (gr_poly (pts\n{corners})\n\
         (stroke (width 0.05) (type solid)) (fill no) (layer \"Edge.Cuts\")))\n"
    );
    let scratch = Scratch::new("work-limit");
    let input = scratch.0.join("comb.kicad_pcb");
    std::fs::write(&input, board).unwrap();
    let out = scratch.0.join("out.kicad_pcb");
    let output = convert(&input, "kicad", &out, &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
