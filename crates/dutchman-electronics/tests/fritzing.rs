//! A Fritzing sketch through the command: found by its contents, read into a package, and
//! converted. The numbers are those of `crates/fritzing/tests/boards/two-parts/README.txt`.
#![cfg(all(feature = "fritzing", feature = "kicad"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use board_model::{CopperItem, InputFormat, Point};

/// A folder for one test, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("de-fritzing-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// The sketch with its part as an archive of this name.
    fn sketch(&self, name: &str) -> PathBuf {
        let boards =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../fritzing/tests/boards/two-parts");
        let files = ["sketch.fz", "part.demo.fzp", "svg.pcb.demo.svg"]
            .map(|file| (file, std::fs::read(boards.join(file)).unwrap()));
        let path = self.0.join(name);
        std::fs::write(&path, stored_zip(&files)).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let low = crc & 1;
            crc >>= 1;
            if low == 1 {
                crc ^= 0xEDB8_8320;
            }
        }
    }
    !crc
}

/// A ZIP archive of files that are not compressed (APPNOTE 4.3.6).
fn stored_zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::<u8>::new(), Vec::<u8>::new());
    let long = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    for (name, data) in files {
        let at = out.len();
        // The fields that both headers have. The length of the name takes two bytes, and the two
        // zeros after it are the length of the extra field.
        let mut same = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        same.extend(crc32(data).to_le_bytes());
        same.extend(long(data.len()));
        same.extend(long(data.len()));
        same.extend(long(name.len()));
        out.extend(b"PK\x03\x04");
        out.extend(&same);
        out.extend(name.as_bytes());
        out.extend(data);
        list.extend(b"PK\x01\x02\x14\0");
        list.extend(&same);
        list.extend([0; 10]);
        list.extend(long(at));
        list.extend(name.as_bytes());
    }
    let start = out.len();
    let count = u8::try_from(files.len()).unwrap();
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([count, 0, count, 0]);
    out.extend(long(list.len()));
    out.extend(long(start));
    out.extend([0, 0]);
    out
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn is_at(p: Point, x: f64, y: f64) -> bool {
    (p.x - x).abs() <= 0.001 && (p.y - y).abs() <= 0.001
}

#[test]
fn a_sketch_is_found_whatever_its_name() {
    let scratch = Scratch::new("detect");
    for name in ["a.fzz", "a.zip", "a.txt"] {
        let path = scratch.sketch(name);
        let out = run(&["detect", path.to_str().unwrap(), "--json"]);
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(reply["format"], "fritzing", "{name}: {reply}");
        assert_eq!(reply["detection"], "yes", "{name}: {reply}");
    }
}

#[test]
fn a_sketch_becomes_a_package() {
    let scratch = Scratch::new("read");
    let path = scratch.sketch("a.fzz");
    let folder = scratch.0.join("package");
    let out = run(&[
        "read",
        path.to_str().unwrap(),
        "--out",
        folder.to_str().unwrap(),
        "--json",
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(std::fs::read_dir(&folder).unwrap().next().is_some());

    // The files inside a sketch are not a choice, unlike those of fab outputs.
    let refused = run(&[
        "read",
        path.to_str().unwrap(),
        "--out",
        folder.to_str().unwrap(),
        "--entry",
        "sketch.fz",
        "--json",
    ]);
    assert!(!refused.status.success());
    let said = text(&refused.stdout) + &text(&refused.stderr);
    assert!(said.contains("is a Fritzing sketch"), "{said}");
}

#[test]
fn a_sketch_becomes_a_kicad_board() {
    let scratch = Scratch::new("convert");
    let path = scratch.sketch("a.fzz");
    let file = scratch.0.join("a.kicad_pcb");
    let out = run(&[
        "convert",
        path.to_str().unwrap(),
        "--to",
        "kicad",
        "--out",
        file.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let board = kicad_pcb::KiCad
        .read(&std::fs::read(&file).unwrap())
        .unwrap()
        .board;
    // KiCad counts Y downward and keeps the origin, so only distances are compared.
    let via = board.copper.iter().find_map(|item| match item {
        CopperItem::Via {
            at,
            drill,
            diameter,
            net,
            ..
        } => Some((*at, *drill, *diameter, net.clone())),
        _ => None,
    });
    let (via, drill, diameter, net) = via.unwrap();
    assert!((drill - 0.4).abs() <= 0.001 && (diameter - 1.0).abs() <= 0.001);
    assert_eq!(net.as_deref(), Some("SDA"));
    // Pin 2 of U1 is 14.3933 - 11.43 to the left of the via, on the same height.
    let has_pin = board.copper.iter().any(|item| match item {
        CopperItem::Pad { at, net, .. } => {
            net.as_deref() == Some("SDA")
                && is_at(
                    Point {
                        x: at.x - via.x,
                        y: at.y - via.y,
                    },
                    -2.9633,
                    0.0,
                )
        }
        _ => false,
    });
    assert!(has_pin, "{:#?}", board.copper);
}

#[test]
fn the_sketch_value_names_an_led_when_its_part_supplies_pads() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let parts = root.join("../fritzing/tests/boards/two-parts");
    let sketch = root.join("tests/boards/board-data/formats/red.fz");
    let bytes = stored_zip(&[
        ("sketch.fz", std::fs::read(sketch).unwrap()),
        (
            "part.demo.fzp",
            std::fs::read(parts.join("part.demo.fzp")).unwrap(),
        ),
        (
            "svg.pcb.demo.svg",
            std::fs::read(parts.join("svg.pcb.demo.svg")).unwrap(),
        ),
    ]);
    let package = dutchman_electronics::package::build_selected(
        Path::new("red.fzz"),
        &bytes,
        &[],
        &[],
        &Default::default(),
    )
    .unwrap();
    let (_, data) = package
        .files
        .iter()
        .find(|(name, _)| name == "board-data.json")
        .unwrap();
    let board: serde_json::Value = serde_json::from_slice(data).unwrap();
    assert_eq!(board["source"]["format"], "fritzing");
    assert_eq!(board["leds"][0]["ref"], "D1");
    let light = &board["leds"][0]["channels"][0];
    assert_eq!(light["color"], "red");
    assert_eq!(light["from"]["color"], "layout");
    assert!(light["rail"].is_null());
}
