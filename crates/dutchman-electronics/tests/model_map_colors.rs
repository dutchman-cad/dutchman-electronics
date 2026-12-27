#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Table colors through both command paths, using our CC0 resistor fixture.
#![cfg(feature = "kicad")]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let board = include_bytes!("../../kicad-pcb/tests/boards/one-resistor.kicad_pcb");
    std::fs::write(dir.join("resistor.kicad_pcb"), board).unwrap();
    std::fs::write(
        dir.join("parts.csv"),
        "board,reference,color\nresistor.kicad_pcb,R1,#123456\n",
    )
    .unwrap();
    dir
}

fn run(dir: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .current_dir(dir)
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(words)
        .output()
        .unwrap()
}

#[test]
fn read_recolors_a_standard_body_and_keeps_its_leads() {
    let dir = folder("model-map-color-read");
    let output = run(
        &dir,
        &[
            "read",
            "resistor.kicad_pcb",
            "--model-map",
            "parts.csv",
            "--out",
            "package",
            "--json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let parts = manifest["parts"].as_array().unwrap();
    assert_eq!(
        parts.iter().find(|p| p["name"] == "R1").unwrap()["color"],
        "#123456"
    );
    let leads = parts.iter().find(|p| p["name"] == "R1 leads").unwrap();
    assert_eq!(leads["color"], "#c8c8cc");
    assert_eq!(leads["roughness"], 0.35);
    assert!(manifest["notes"]
        .to_string()
        .contains("body color is #123456"));
}

#[test]
fn convert_carries_a_color_only_rows_body_in_its_step_files() {
    let dir = folder("model-map-color-convert");
    let output = run(
        &dir,
        &[
            "convert",
            "resistor.kicad_pcb",
            "--to",
            "kicad",
            "--out",
            "converted.kicad_pcb",
            "--model-map",
            "parts.csv",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(dir.join("converted.kicad_pcb")).unwrap();
    assert!(text.contains("(model "), "{text}");
    let steps: Vec<_> = std::fs::read_dir(dir.join("3dmodels"))
        .unwrap()
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert_eq!(steps.len(), 2);
    assert!(steps
        .iter()
        .any(|s| s.contains("COLOUR_RGB('',0.070588235,0.203921569,0.337254902)")));
    assert!(steps
        .iter()
        .any(|s| s.contains("COLOUR_RGB('',0.784313725,0.784313725,0.800000000)")));
}
