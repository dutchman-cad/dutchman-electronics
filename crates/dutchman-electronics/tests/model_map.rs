//! `--model-map` and `--fail-on-boxes`, through the program.
#![cfg(feature = "kicad")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Three pads that are no package we know, and a text of its own.
const BOARD: &str = r#"(kicad_pcb (version 20241229) (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
  (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1)) (fill no) (layer "Edge.Cuts"))
  (footprint "test:ODD_PLUG" (layer "F.Cu") (at 10 10) (property "Reference" "X1")
    (property "Value" "PLUG")
    (pad "1" smd rect (at -4 0) (size 1 3) (layers "F.Cu"))
    (pad "2" smd rect (at 0 3) (size 2 1) (layers "F.Cu"))
    (pad "3" smd rect (at 5 -1) (size 1 1) (layers "F.Cu")))
  (footprint "test:SHAPE_A" (layer "F.Cu") (at 30 10) (property "Reference" "G1")
    (property "Value" "")
    (pad "1" smd rect (at 0 0) (size 7 5) (layers "F.Cu"))
    (pad "2" smd rect (at 6 4) (size 1 1) (layers "F.Cu"))))
"#;

fn run(words: &[&str], paths: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(words)
        .args(paths)
        .output()
        .unwrap()
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("odd.kicad_pcb"), BOARD).unwrap();
    let corners = [(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (0.0, 6.0)];
    let corner = |i: usize| {
        let (x, y) = corners[i % 4];
        board_model::Point { x, y }
    };
    let outline = board_model::Contour {
        segments: (0..4)
            .map(|i| board_model::Segment::Line {
                from: corner(i),
                to: corner(i + 1),
            })
            .collect(),
    };
    let plug = board_step::Solid {
        outline,
        openings: Vec::new(),
        axis: board_step::Axis::Z,
        from: 0.0,
        to: 4.0,
    };
    let step = board_step::solids(&[plug], "plug", "Plug").unwrap();
    std::fs::write(folder.join("plug.step"), step.text).unwrap();
    std::fs::write(
        folder.join("parts.csv"),
        "footprint,model,dx,rz,source\n*ODD_PLUG,plug.step,2,90,our own\n*SHAPE*,,,,\n",
    )
    .unwrap();
    folder
}

#[test]
fn a_table_gives_the_parts_their_models_and_ends_the_boxes() {
    let folder = folder("model-map-read");
    let board = folder.join("odd.kicad_pcb");
    let (out, table) = (folder.join("package"), folder.join("parts.csv"));

    let refused = run(
        &["read", "--json", "--fail-on-boxes", "--out"],
        &[&out, &board],
    );
    assert!(!refused.status.success());
    assert!(!out.exists());
    let reply: serde_json::Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!(reply["ok"], false);
    let parts = reply["without_model"].as_array().unwrap();
    let x1 = parts.iter().find(|p| p["designator"] == "X1").unwrap();
    assert_eq!((&x1["body"], &x1["value"]), (&"box".into(), &"PLUG".into()));
    assert!(x1["footprint"].as_str().unwrap().contains("ODD_PLUG"));
    assert_eq!(parts.len(), 2, "{reply}");

    let given = run(
        &["read", "--json", "--fail-on-boxes", "--out"],
        &[&out, &board, Path::new("--model-map"), &table],
    );
    let manifest: serde_json::Value = serde_json::from_slice(&given.stdout).unwrap();
    assert!(given.status.success(), "{manifest}");
    assert_eq!(manifest["model_sources"]["user"], 1);
    let parts = manifest["parts"].as_array().unwrap();
    let x1 = parts.iter().find(|p| p["name"] == "X1").unwrap();
    // The part sits at (10, -10) on the 1.6 mm board; its model is turned by 90 degrees and
    // moved by 2 mm.
    let place = |row: usize| x1["transform"][row][3].as_f64().unwrap();
    assert!((place(0) - 12.0).abs() < 1e-9 && (place(1) + 10.0).abs() < 1e-9);
    assert!((x1["transform"][1][0].as_f64().unwrap() - 1.0).abs() < 1e-9);
    assert!(!parts.iter().any(|p| p["name"] == "G1"));
    let notes = manifest["notes"].to_string();
    assert!(notes.contains("from the user's model map: X1"), "{notes}");
    assert!(notes.contains("that we do not use: source"), "{notes}");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_converted_board_brings_the_models_of_the_table() {
    let folder = folder("model-map-convert");
    let out = folder.join("new.kicad_pcb");
    let done = run(
        &["convert", "--to", "kicad", "--out"],
        &[
            &out,
            &folder.join("odd.kicad_pcb"),
            Path::new("--model-map"),
            &folder.join("parts.csv"),
        ],
    );
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let models = std::fs::read_dir(folder.join("3dmodels")).unwrap().count();
    assert_eq!(models, 1);
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("(model "), "{text}");
    std::fs::remove_dir_all(&folder).unwrap();
}
