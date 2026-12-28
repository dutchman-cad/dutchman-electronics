//! The model files that lie beside a Circuit JSON file: loaded by their relative paths, so that a
//! converted board keeps its parts in 3D, and never read from anywhere else.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(all(feature = "altium", feature = "tscircuit"))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use board_model::{Board, InputFormat};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

/// A folder for one test, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("de-beside-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Runs the command with downloads turned off, which must not stop a local file.
fn run(arguments: &[&std::ffi::OsStr]) {
    let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(arguments)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

/// Converts to a Circuit JSON file, and gives the notes report.
fn convert(input: &Path, out: &Path) -> String {
    run(&[
        "convert".as_ref(),
        input.as_ref(),
        "--to".as_ref(),
        "tscircuit".as_ref(),
        "--notes".as_ref(),
        "--out".as_ref(),
        out.as_ref(),
    ]);
    let mut notes = out.as_os_str().to_owned();
    notes.push(".notes.json");
    std::fs::read_to_string(notes).unwrap()
}

/// The contents of the files in the `3dmodels` folder of a converted board.
fn models(folder: &Path) -> BTreeSet<Vec<u8>> {
    std::fs::read_dir(folder.join("3dmodels"))
        .map(|entries| {
            entries
                .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
                .collect()
        })
        .unwrap_or_default()
}

fn read(path: &Path) -> Board {
    CircuitJson
        .read(&std::fs::read(path).unwrap())
        .unwrap()
        .board
}

/// Whether two values agree within 0.001, in millimeters, degrees, or a factor.
fn close(a: [f64; 3], b: [f64; 3], turn: f64) -> bool {
    a.iter().zip(b).all(|(a, b)| {
        let d = (a - b).abs();
        d < 0.001 || (turn - d).abs() < 0.001
    })
}

#[test]
fn a_converted_board_keeps_its_models_when_it_is_read_again() {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    for name in [
        "body-arc-outline.PcbDoc",
        "one-step-resistor.PcbDoc",
        "one-offset-step-resistor.PcbDoc",
        "one-bottom-rotated-turned-step-resistor.PcbDoc",
        "one-bottom-tilted-step-resistor.PcbDoc",
    ] {
        let scratch = Scratch::new("again");
        let first = scratch.0.join("first/board.circuit.json");
        let second = scratch.0.join("second/board.circuit.json");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        std::fs::create_dir_all(second.parent().unwrap()).unwrap();
        convert(&boards.join(name), &first);
        let notes = convert(&first, &second);
        assert!(
            notes.contains("linked by a relative path were loaded"),
            "{name}: {notes}"
        );
        let written = models(first.parent().unwrap());
        assert!(!written.is_empty(), "{name}");
        assert_eq!(models(second.parent().unwrap()), written, "{name}");
        let (a, b) = (read(&first), read(&second));
        assert_eq!(a.components.len(), b.components.len(), "{name}");
        for part in &a.components {
            let again = b
                .components
                .iter()
                .find(|p| p.designator == part.designator)
                .unwrap();
            assert_eq!(part.models.len(), again.models.len(), "{name}");
            for (model, other) in part.models.iter().zip(&again.models) {
                assert!(close(model.offset, other.offset, 0.0), "{name}: {other:?}");
                assert!(
                    close(model.rotation_deg, other.rotation_deg, 360.0),
                    "{name}: {other:?}"
                );
                assert!(close(model.scale, other.scale, 0.0), "{name}: {other:?}");
            }
        }
    }
}

/// A STEP file that says which one it is.
fn step(mark: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards/linked-model/box-1608.step");
    let mut bytes = std::fs::read(path).unwrap();
    bytes.extend_from_slice(format!("\n/* {mark} */\n").as_bytes());
    bytes
}

/// A Circuit JSON board with one part for each link.
fn board(links: &[String]) -> Vec<u8> {
    let mut elements = vec![json!({
        "type": "pcb_board", "pcb_board_id": "b", "center": {"x": 0, "y": 0},
        "width": 100, "height": 100, "thickness": 1.6, "num_layers": 2
    })];
    for (i, link) in links.iter().enumerate() {
        let (source, pcb) = (format!("s{i}"), format!("p{i}"));
        let x = i * 3;
        elements.push(json!({
            "type": "source_component", "source_component_id": source,
            "name": format!("U{i}"), "ftype": "simple_chip"
        }));
        elements.push(json!({
            "type": "pcb_component", "pcb_component_id": pcb, "source_component_id": source,
            "center": {"x": x, "y": 0}, "width": 1, "height": 1, "rotation": 0, "layer": "top"
        }));
        elements.push(json!({
            "type": "cad_component", "cad_component_id": format!("c{i}"),
            "pcb_component_id": pcb, "source_component_id": source,
            "position": {"x": x, "y": 0, "z": 0.8}, "model_step_url": link
        }));
    }
    serde_json::to_vec(&Value::Array(elements)).unwrap()
}

#[test]
fn only_files_in_the_boards_folder_are_read() {
    let scratch = Scratch::new("hostile");
    let outside = scratch.write("outside.step", &step("OUTSIDE"));
    scratch.write("away/linked.step", &step("OUTSIDE"));
    scratch.write("board/3dmodels/plain.step", &step("PLAIN"));
    scratch.write("board/3dmodels/back.step", &step("BACKSLASH"));
    scratch.write("board/3dmodels/two words.step", &step("PERCENT"));
    let good = [
        "./3dmodels/plain.step".to_string(),
        "3dmodels\\back.step".to_string(),
        "3dmodels/two%20words.step".to_string(),
    ];
    // Links that only a Unix system can make join them below.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut refused = vec![
        "../outside.step".to_string(),
        "3dmodels/../../outside.step".to_string(),
        "3dmodels\\..\\..\\outside.step".to_string(),
        "%2e%2e/outside.step".to_string(),
        // An absolute path is not followed, also when it lies in the board's own folder.
        scratch
            .0
            .join("board/3dmodels/plain.step")
            .display()
            .to_string(),
        format!("file://{}", outside.display()),
        "C:\\models\\outside.step".to_string(),
        "\\\\server\\share\\outside.step".to_string(),
        "//server/share/outside.step".to_string(),
        "${KIPRJMOD}/outside.step".to_string(),
    ];
    #[cfg(unix)]
    {
        let board = scratch.0.join("board");
        std::os::unix::fs::symlink(&outside, board.join("3dmodels/link.step")).unwrap();
        std::os::unix::fs::symlink(scratch.0.join("away"), board.join("folder")).unwrap();
        refused.push("3dmodels/link.step".to_string());
        refused.push("folder/linked.step".to_string());
    }
    let missing = "3dmodels/gone.step".to_string();
    let links: Vec<String> = good
        .iter()
        .chain(&refused)
        .chain([&missing])
        .cloned()
        .collect();
    let input = scratch.write("board/in.circuit.json", &board(&links));

    let out = scratch.0.join("out/board.circuit.json");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let notes: Value = serde_json::from_str(&convert(&input, &out)).unwrap();
    let written = models(out.parent().unwrap());
    let expected: BTreeSet<_> = ["PLAIN", "BACKSLASH", "PERCENT"].map(step).into();
    assert_eq!(written, expected);
    let messages: Vec<&str> = notes["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|note| note["message"].as_str())
        .filter(|message| message.contains("was not loaded"))
        .collect();
    assert_eq!(messages.len(), refused.len() + 1, "{messages:#?}");
    // A link without its `file://` is what the note names.
    for link in refused.iter().chain([&missing]) {
        let named = format!("{:?}", link.strip_prefix("file://").unwrap_or(link));
        assert!(
            messages.iter().any(|m| m.contains(&named)),
            "{named}: {messages:#?}"
        );
    }

    // The command that makes a package follows the same rules.
    let package = scratch.0.join("package");
    run(&[
        "read".as_ref(),
        input.as_ref(),
        "--bodies".as_ref(),
        "file".as_ref(),
        "--out".as_ref(),
        package.as_ref(),
    ]);
    for entry in std::fs::read_dir(&package).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("/* OUTSIDE */"));
    }
}

#[test]
fn a_mesh_beside_the_board_is_converted_with_its_materials() {
    let scratch = Scratch::new("mesh");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mesh-only");
    for name in ["part.obj", "part.mtl"] {
        let bytes = std::fs::read(fixtures.join(name)).unwrap();
        scratch.write(&format!("meshes/{name}"), &bytes);
    }
    let input = scratch.write("in.circuit.json", &board(&["meshes/part.obj".to_string()]));
    let out = scratch.0.join("out/board.circuit.json");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let notes = convert(&input, &out);
    assert!(!notes.contains("unavailable"), "{notes}");
    let written = models(out.parent().unwrap());
    assert_eq!(written.len(), 1);
    assert!(written.iter().all(|m| m.starts_with(b"ISO-10303-21")));
}
