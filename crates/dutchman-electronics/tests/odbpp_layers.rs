//! `--layer` and the drawings of an ODB++ job through the command itself: `layers`, `read`, and
//! `convert`, on our own CC0 exports.
#![cfg(all(feature = "odbpp", feature = "kicad"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, Point, ReadOutcome};
use dutchman_electronics::kicad_pcb;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn command(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()
        .unwrap()
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn job(path: &str) -> String {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../odbpp/tests");
    tests.join(path).to_string_lossy().into_owned()
}

/// Tells the folders of tests that run at the same time apart.
static FOLDERS: AtomicUsize = AtomicUsize::new(0);

/// A folder for one test, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let n = FOLDERS.fetch_add(1, Ordering::Relaxed);
        let name = format!("de-odb-layers-{tag}-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn package(board: &str, layers: &[&str]) -> Value {
    let dir = Scratch::new("read");
    let folder = dir.path("out");
    let mut args = vec!["read", board, "--out", &folder, "--json"];
    for layer in layers {
        args.extend(["--layer", *layer]);
    }
    let out = command(&args);
    assert!(out.status.success(), "{}", said(&out));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn kinds(manifest: &Value) -> Vec<(String, String)> {
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let overlays = manifest["overlays"].as_array().unwrap().iter();
    overlays
        .filter(|o| !o["areas"].as_array().unwrap().is_empty())
        .map(|o| (word(&o["kind"]), word(&o["side"])))
        .collect()
}

#[test]
fn read_draws_the_paste_and_the_fabrication_layer_when_asked() {
    let board = job("boards/k10-one-resistor");
    let has = |v: &Value, kind: &str, side: &str| {
        kinds(v).contains(&(kind.to_string(), side.to_string()))
    };
    let plain = package(&board, &[]);
    assert!(!has(&plain, "paste", "top"));
    let paste = package(&board, &["F.PASTE=paste-top"]);
    assert!(has(&paste, "paste", "top"), "{:?}", kinds(&paste));
    let notes = paste["notes"].to_string();
    assert!(!notes.contains("solder paste opening(s) are not drawn"));
    assert!(notes.contains("F.PASTE drawn as paste-top (mapping)"));
    // Nothing is printed on the bottom until the value on F.FAB goes there.
    assert!(!has(&plain, "silkscreen", "bottom"));
    let fab = package(&board, &["F.PASTE=none", "F.FAB=silkscreen-bottom"]);
    assert!(has(&fab, "silkscreen", "bottom"), "{:?}", kinds(&fab));
}

#[test]
fn read_swaps_two_copper_layers() {
    let board = job("boards/k10-one-track-arc-via");
    let copper = |v: &Value, side: &str| -> Value {
        let overlays = v["overlays"].as_array().unwrap().iter();
        let found = overlays
            .filter(|o| o["kind"] == "copper" && o["side"] == side && o["finish"].is_null())
            .map(|o| o["areas"].clone());
        Value::Array(found.collect())
    };
    let plain = package(&board, &[]);
    let swapped = package(&board, &["F.CU=copper-2", "B.CU=copper-1"]);
    let areas = |v: &Value| v[0].as_array().map(Vec::len);
    // Two pieces and a via on the front, one and the via on the back.
    assert_ne!(copper(&plain, "top"), copper(&swapped, "top"));
    assert_eq!(
        areas(&copper(&plain, "top")),
        areas(&copper(&swapped, "bottom"))
    );
    assert_eq!(
        areas(&copper(&plain, "bottom")),
        areas(&copper(&swapped, "top"))
    );
}

#[test]
fn layers_lists_the_roles_of_the_mapping() {
    let board = job("boards/k10-one-resistor");
    let out = command(&[
        "layers",
        &board,
        "--json",
        "--layer",
        "F.FAB=silkscreen-top",
    ]);
    assert!(out.status.success(), "{}", said(&out));
    let listed: Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = listed["layers"].as_array().unwrap();
    let fab = rows.iter().find(|r| r["name"] == "F.FAB").unwrap();
    assert_eq!(fab["drawn_as"], "silkscreen-top");
    assert_eq!(fab["counts"]["lines"], 28);
    let refused = command(&["layers", &board, "--layer", "F.Fab=none"]);
    assert!(!refused.status.success());
    assert!(said(&refused).contains("no layer named F.Fab; available layers: COMP_+_TOP, "));
}

#[test]
fn every_command_refuses_what_it_cannot_map() {
    let dir = Scratch::new("refused");
    let (folder, file) = (dir.path("out"), dir.path("out.kicad_pcb"));
    let board = job("boards/k10-one-resistor");
    let read = ["read", &board, "--out", &folder];
    let convert = ["convert", &board, "--to", "kicad", "--out", &file];
    for args in [&read[..], &convert[..]] {
        let mut args = args.to_vec();
        args.extend(["--layer", "Top=none"]);
        let out = command(&args);
        assert!(!out.status.success(), "{args:?}");
        assert!(said(&out).contains("no layer named Top"), "{}", said(&out));
    }
    assert!(!Path::new(&file).exists());
    // A board of another format takes a mapping with `read` only, for now.
    let kicad = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards/fab-layers.kicad_pcb");
    let kicad = kicad.to_string_lossy().into_owned();
    let layer = ["--layer", "F.Fab=none"];
    for start in [
        &["layers", kicad.as_str()][..],
        &["convert", kicad.as_str(), "--to", "kicad", "--out", &file][..],
    ] {
        let mut args = start.to_vec();
        args.extend(layer);
        let out = command(&args);
        assert!(!out.status.success(), "{args:?}");
        assert!(
            said(&out).contains("--layer for an ODB++ job only"),
            "{}",
            said(&out)
        );
    }
}

/// Converts a job to KiCad and reads the new board, with its own text.
fn converted(tag: &str, board: &str, more: &[&str]) -> (String, ReadOutcome) {
    let dir = Scratch::new(tag);
    let file = dir.path("out.kicad_pcb");
    let mut args = vec!["convert", board, "--to", "kicad", "--out", &file];
    args.extend(more);
    let out = command(&args);
    assert!(out.status.success(), "{}", said(&out));
    let bytes = std::fs::read(&file).unwrap();
    let read = kicad_pcb::read_for_design(&bytes, &kicad_pcb::Variables::default()).unwrap();
    (String::from_utf8(bytes).unwrap(), read)
}

fn close(p: Point, x: f64, y: f64) -> bool {
    (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001
}

/// The widths of the straight lines from (2, y) to (10, y) on a layer of the board.
fn rows(out: &ReadOutcome, layer: &str, y: f64) -> Vec<f64> {
    let at = out.board.layers.iter().position(|l| l.name == layer);
    let lines = out.board.graphics.iter().filter_map(|g| match g {
        Graphic::Line {
            layer,
            from,
            to,
            width,
            ..
        } if Some(*layer) == at
            && (close(*from, 2.0, y) && close(*to, 10.0, y)
                || close(*to, 2.0, y) && close(*from, 10.0, y)) =>
        {
            Some(*width)
        }
        _ => None,
    });
    lines.collect()
}

/// Each layer of `fab-layers` holds a 0.12 mm line in a row of its own (its README): the converted
/// board has them on KiCad's own layer where the job's name says which, else on a user layer that
/// shows the job's name.
#[test]
fn convert_puts_the_drawings_on_matching_kicad_layers() {
    let (text, out) = converted("drawings", &job("cases/fab-layers"), &[]);
    for (name, y) in [("B.Fab", -5.0), ("F.CrtYd", -7.0), ("B.CrtYd", -9.0)] {
        let widths = rows(&out, name, y);
        assert!(
            matches!(widths.as_slice(), [w] if (w - 0.12).abs() < 0.001),
            "{name}"
        );
    }
    for (name, y) in [
        ("TOP_ASSEMBLY", -3.0),
        ("USER.COMMENTS", -11.0),
        ("USER.DRAWINGS", -13.0),
        ("USER.ECO1", -15.0),
        ("USER.ECO2", -17.0),
        ("MARGIN", -19.0),
        ("USER.1", -21.0),
        ("BUILD_NOTES", -23.0),
    ] {
        // `(39 "User.1" user "TOP_ASSEMBLY")`
        let shown = format!(" user \"{name}\")");
        let before = text.split(&shown).next().filter(|b| b.len() < text.len());
        let layer = before.unwrap().rsplit('"').nth(1).unwrap();
        let widths = rows(&out, layer, y);
        assert!(
            matches!(widths.as_slice(), [w] if (w - 0.12).abs() < 0.001),
            "{name}"
        );
    }
}

#[test]
fn convert_moves_the_layers_that_the_mapping_names() {
    let board = job("cases/fab-layers");
    let map = ["--layer", "USER.1=silkscreen-top", "--layer", "MARGIN=none"];
    let (text, out) = converted("mapped", &board, &map);
    assert_eq!(rows(&out, "F.SilkS", -21.0).len(), 1);
    assert!(
        !text.contains("\"MARGIN\""),
        "an empty layer has no line in the table"
    );
    // The front copper goes to the back: both tracks of F.Cu and the one of B.Cu.
    let board = job("boards/k10-one-track-arc-via");
    let swap = ["--layer", "F.CU=copper-2", "--layer", "B.CU=copper-1"];
    let (_, out) = converted("swapped", &board, &swap);
    let on = |name: &str| {
        let at = out.board.layers.iter().position(|l| l.name == name);
        let copper = out.board.copper.iter();
        copper
            .filter(|item| match item {
                board_model::CopperItem::Track { layer, .. }
                | board_model::CopperItem::TrackArc { layer, .. } => Some(*layer) == at,
                _ => false,
            })
            .count()
    };
    assert_eq!((on("F.Cu"), on("B.Cu")), (1, 2));
}

#[test]
fn a_mapping_file_works_like_the_options() {
    let dir = Scratch::new("file");
    let map = dir.path("roles.txt");
    std::fs::write(&map, "# the front\nF.FAB = silkscreen-top\n").unwrap();
    let board = job("boards/k10-one-resistor");
    let from_file = command(&["layers", &board, "--layer-map", &map]);
    let from_words = command(&["layers", &board, "--layer", "F.FAB=silkscreen-top"]);
    assert!(from_file.status.success(), "{}", said(&from_file));
    assert_eq!(from_file.stdout, from_words.stdout);
}

/// Circuit JSON has fabrication notes and other notes, and a courtyard only for a part. The lines of
/// `fab-layers` that have a place are there, and a note says that the others are not.
#[cfg(feature = "tscircuit")]
#[test]
fn convert_keeps_the_drawings_in_circuit_json() {
    let dir = Scratch::new("circuit");
    let file = dir.path("out.circuit.json");
    let board = job("cases/fab-layers");
    let args = [
        "convert",
        &board,
        "--to",
        "tscircuit",
        "--out",
        &file,
        "--notes",
    ];
    let out = command(&args);
    assert!(out.status.success(), "{}", said(&out));
    let elements: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let elements = elements.as_array().unwrap();
    let near = |v: &Value, to: f64| v.as_f64().is_some_and(|v| (v - to).abs() < 0.001);
    let wide = |e: &Value| near(&e["stroke_width"], 0.12);
    // The line from x = 2 to x = 10 of `B.Fab`, on the bottom.
    assert!(elements.iter().any(|e| {
        let route = e["route"].as_array().map_or(&[][..], Vec::as_slice);
        e["type"] == "pcb_fabrication_note_path"
            && e["layer"] == "bottom"
            && wide(e)
            && route.len() == 2
            && route.iter().all(|p| near(&p["y"], -5.0))
            && [2.0, 10.0]
                .iter()
                .all(|x| route.iter().any(|p| near(&p["x"], *x)))
    }));
    // That of `User.Drawings`, which names its layer.
    assert!(elements.iter().any(|e| {
        e["type"] == "pcb_note_line"
            && e["name"] == "USER.DRAWINGS"
            && wide(e)
            && near(&e["y1"], -13.0)
            && near(&e["y2"], -13.0)
    }));
    let notes = std::fs::read_to_string(format!("{file}.notes.json")).unwrap();
    assert!(notes.to_lowercase().contains("courtyard"), "{notes}");
}

/// A job draws a drilled pad on each copper layer: the board has it once, also where its copper is
/// an outline. `k10-oval-drills` has nine holes, one of them of no pad.
#[test]
fn convert_gives_one_pad_for_each_hole() {
    let (_, out) = converted("holes", &job("cases/k10-oval-drills"), &[]);
    let copper = out.board.copper.iter();
    let holes: Vec<Option<&str>> = copper
        .filter_map(|c| match c {
            board_model::CopperItem::Pad {
                hole: Some(_),
                owner,
                ..
            }
            | board_model::CopperItem::PolygonPad {
                hole: Some(_),
                owner,
                ..
            } => Some(owner.as_deref()),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 9, "{holes:?}");
    let of = |part: &str| holes.iter().filter(|o| **o == Some(part)).count();
    assert_eq!((of("U1"), of("U2")), (5, 3));
}

/// The parts that the source marks "do not populate" keep the mark, and the stack its materials.
#[test]
fn convert_keeps_the_marks_of_parts_and_the_stack() {
    let (_, out) = converted("marks", &job("cases/k10-part-marks"), &[]);
    let absent = out.board.components.iter().filter(|c| !c.fitted);
    assert_eq!(absent.count(), 5);
    let (_, out) = converted("stack", &job("boards/k10-four-layer-stackup"), &[]);
    let sheets: Vec<_> = (out.board.strata.iter())
        .filter_map(|s| Some((s.material.as_deref()?, s.dielectric_type.as_deref())))
        .collect();
    let (core, prepreg) = (("fr4", Some("core")), ("fr4", Some("prepreg")));
    assert_eq!(sheets, [prepreg, core, prepreg]);
}
