#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! `--layer` with an IPC-2581 board, on each command that takes it.
#![cfg(all(feature = "ipc2581", feature = "kicad"))]

use board_model::{Graphic, InputFormat, LayerKind, Side};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn board() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ipc2581/tests/twins/k10-drawings.C.mm.xml")
        .to_string_lossy()
        .into_owned()
}

fn command(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()
        .unwrap()
}

/// An empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("ipc2581-layer-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn layers_shows_the_new_role() {
    let board = board();
    let role = |args: &[&str], name: &str| {
        let mut words = vec!["layers", board.as_str(), "--json"];
        words.extend(args);
        let out = command(&words);
        assert!(out.status.success());
        let v = json(&out);
        let rows = v["layers"].as_array().unwrap();
        let row = rows.iter().find(|row| row["name"] == name).unwrap();
        row["drawn_as"].as_str().unwrap().to_string()
    };
    assert_eq!(role(&[], "F.Fab"), "left-out");
    let fab = ["--layer", "F.Fab=silkscreen-top"];
    assert_eq!(role(&fab, "F.Fab"), "silkscreen-top");
    assert_eq!(role(&fab, "B.Fab"), "left-out");
    let swap = ["--layer", "F.Cu=copper-2", "--layer", "B.Cu=copper-1"];
    assert_eq!(role(&swap, "F.Cu"), "copper-2");
    assert_eq!(role(&swap, "B.Cu"), "copper-1");
}

#[test]
fn every_command_refuses_a_layer_that_is_not_there_or_keeps_its_role() {
    let board = board();
    let folder = folder("refused");
    let package = folder.join("package").to_string_lossy().into_owned();
    let file = folder.join("out.kicad_pcb").to_string_lossy().into_owned();
    for (map, why) in [
        ("Nope=silkscreen-top", "layer mapping: no layer named Nope"),
        (
            "Edge.Cuts=silkscreen-top",
            "layer mapping: Edge.Cuts is the board edge and keeps its role",
        ),
    ] {
        for words in [
            &["layers", board.as_str()][..],
            &["read", &board, "--out", &package],
            &["convert", &board, "--to", "kicad", "--out", &file],
        ] {
            let mut words = words.to_vec();
            words.extend(["--layer", map]);
            let out = command(&words);
            assert_eq!(out.status.code(), Some(1), "{words:?}");
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(said.contains(why), "{words:?}: {said}");
        }
    }
    assert!(!Path::new(&file).exists());
    // A role that does not exist is a mistake in the command.
    for command_word in ["layers", "convert"] {
        let out = command(&[command_word, &board, "--layer", "F.Fab=nothing"]);
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains("unknown layer role nothing"));
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn read_draws_the_mapped_layer() {
    let board = board();
    let folder = folder("read");
    let ink = |name: &str, extra: &[&str]| {
        let out = folder.join(name).to_string_lossy().into_owned();
        let mut words = vec!["read", board.as_str(), "--out", &out, "--json"];
        words.extend(extra);
        let out = command(&words);
        assert!(out.status.success());
        let v = json(&out);
        v["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["kind"] == "silkscreen" && o["side"] == "top")
            .map(|o| o["areas"].as_array().unwrap().len())
            .sum::<usize>()
    };
    let plain = ink("plain", &[]);
    assert!(ink("fab", &["--layer", "F.Fab=silkscreen-top"]) > plain);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn convert_writes_the_mapped_layer() {
    let board = board();
    let folder = folder("convert");
    let map = folder.join("roles.txt");
    std::fs::write(
        &map,
        "# ink from the fabrication layer\nF.Fab = silkscreen-top\nF.Silkscreen = none\n",
    )
    .unwrap();
    let ink = |name: &str, extra: &[&str]| {
        let path = folder.join(name);
        let out = path.to_string_lossy().into_owned();
        let mut words = vec!["convert", board.as_str(), "--to", "kicad", "--out", &out];
        words.extend(extra);
        let out = command(&words);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let written = kicad_pcb::KiCad
            .read(&std::fs::read(&path).unwrap())
            .unwrap()
            .board;
        written
            .graphics
            .iter()
            .filter(|g| {
                let (Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. }
                | Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. }) = g;
                let layer = &written.layers[*layer];
                layer.kind == LayerKind::Silkscreen && layer.side == Some(Side::Top)
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    let plain = ink("plain.kicad_pcb", &[]);
    let roles = map.to_string_lossy().into_owned();
    let mapped = ink("mapped.kicad_pcb", &["--layer-map", &roles]);
    assert!(!mapped.is_empty() && mapped != plain);
    // The arc of R1's fabrication drawing: center (112, 111) in KiCad, radius 1.
    let arc = |all: &[Graphic]| {
        all.iter().any(|g| {
            matches!(g, Graphic::Arc { center, radius, .. }
                if (center.x - 112.0).abs() <= 0.001
                    && (center.y + 111.0).abs() <= 0.001
                    && (radius - 1.0).abs() <= 0.001)
        })
    };
    assert!(arc(&mapped));
    assert!(!arc(&plain));
    let _ = std::fs::remove_dir_all(folder);
}

#[cfg(feature = "gencad")]
#[test]
fn a_layer_listing_does_not_offer_mapping_for_gencad() {
    let board =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../gencad/tests/boards/k10-empty-outline.cad");
    let board = board.to_string_lossy();
    let out = command(&["layers", &board, "--layer", "TOP=none"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("layer mapping for this format"));
}
