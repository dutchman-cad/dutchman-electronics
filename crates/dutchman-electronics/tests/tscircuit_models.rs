//! The 3D models of our CC0 Altium boards, on both sides, stand in the same place after writing
//! Circuit JSON and reading it back: each corner of a box in the model's frame lands where the
//! document puts it, within 0.001 mm.
#![cfg(all(feature = "altium", feature = "tscircuit"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ModelSource};
use dutchman_board_model::{Document, Side};
use dutchman_electronics::convert::{self, Request, Target};
use std::path::{Path, PathBuf};

/// A part's side, place, and turn, which take a point of its frame into the board's. `half` is
/// half the board's thickness.
fn placed([x, y, z]: [f64; 3], bottom: bool, at: [f64; 2], degrees: f64, half: f64) -> [f64; 3] {
    let face = if bottom { -1.0 } else { 1.0 };
    let (s, c) = degrees.to_radians().sin_cos();
    let (y, z) = (face * y, face * z);
    [
        at[0] + c * x - s * y,
        at[1] + s * x + c * y,
        face * half + z,
    ]
}

/// A model that is scaled, turned about X, then Y, then Z, and moved.
fn turned(point: [f64; 3], scale: [f64; 3], degrees: [f64; 3], offset: [f64; 3]) -> [f64; 3] {
    let mut p = [0, 1, 2].map(|i: usize| point[i] * scale[i]);
    for (axis, angle) in degrees.into_iter().enumerate() {
        let (s, c) = angle.to_radians().sin_cos();
        let [x, y, z] = p;
        p = match axis {
            0 => [x, c * y - s * z, s * y + c * z],
            1 => [c * x + s * z, y, -s * x + c * z],
            _ => [c * x - s * y, s * x + c * y, z],
        };
    }
    [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]
}

/// The corners of a box that no turn or mirror maps onto itself.
fn corners() -> impl Iterator<Item = [f64; 3]> {
    (0..8_u8).map(|i| {
        let pick = |bit: u8, high: f64| if i & bit == 0 { 0.0 } else { high };
        [pick(1, 3.0), pick(2, 2.0), pick(4, 1.0)]
    })
}

fn convert(board: &str, folder: &Path) -> (Document, PathBuf) {
    let request = Request {
        input: Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards")
            .join(board),
        target: Target::Tscircuit,
        out: folder.join("board.circuit.json"),
        notes: false,
        strict: false,
        force: true,
        board: None,
        project: None,
        entry: None,
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        module_map: None,
        heatsink_map: None,
        layer_map: Default::default(),
    };
    let mut document = None;
    let outcome = convert::run_seen(&request, &mut |made| document = Some(made.document.clone()));
    outcome.written.unwrap();
    (document.unwrap(), request.out)
}

#[test]
fn models_of_parts_on_both_sides_keep_their_places() {
    let folder = std::env::temp_dir().join(format!("de-tsc-models-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).unwrap();
    let mut compared = [0_usize; 2];
    for board in [
        "one-step-resistor.PcbDoc",
        "one-offset-step-resistor.PcbDoc",
        "one-rotated-step-resistor.PcbDoc",
        "one-turned-step-resistor.PcbDoc",
        "one-tilted-step-resistor.PcbDoc",
        "one-bottom-step-resistor.PcbDoc",
        "one-bottom-turned-step-resistor.PcbDoc",
        "one-bottom-rotated-turned-step-resistor.PcbDoc",
        "one-bottom-tilted-step-resistor.PcbDoc",
        "one-bottom-rotated-extruded-resistor.PcbDoc",
    ] {
        let (document, out) = convert(board, &folder);
        let bytes = std::fs::read(out).unwrap();
        let elements: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        let half = elements
            .iter()
            .find_map(|e| e["thickness"].as_f64())
            .unwrap()
            / 2.0;
        let read = tscircuit_json::CircuitJson.read(&bytes).unwrap().board;
        for source in document.boards.values().flat_map(|b| b.components.values()) {
            if source.models.is_empty() {
                continue;
            }
            let part = read
                .components
                .iter()
                .find(|p| p.designator == source.designator)
                .unwrap();
            assert_eq!(part.models.len(), source.models.len(), "{board}");
            for (was, is) in source.models.iter().zip(&part.models) {
                let ModelSource::External { file, .. } = &is.source else {
                    panic!("{board}: a linked file");
                };
                let held = std::fs::read(folder.join(file)).unwrap();
                assert!(held.starts_with(b"ISO-10303-21"), "{board}: {file}");
                let place = &source.placement;
                let bottom = place.side == Side::Bottom;
                compared[usize::from(bottom)] += 1;
                let m = was.transform.matrix;
                for corner in corners() {
                    let local = [0, 1, 2].map(|row: usize| {
                        let row = &m[row * 4..row * 4 + 4];
                        row[0] * corner[0] + row[1] * corner[1] + row[2] * corner[2] + row[3]
                    });
                    let at = [place.position.x, place.position.y];
                    let expected = placed(local, bottom, at, place.rotation, half);
                    let local = turned(corner, is.scale, is.rotation_deg, is.offset);
                    let at = [part.at.x, part.at.y];
                    let side = part.side == board_model::Side::Bottom;
                    let found = placed(local, side, at, part.rotation_deg, half);
                    for (a, b) in expected.iter().zip(found) {
                        assert!((a - b).abs() < 0.001, "{board}: {expected:?} {found:?}");
                    }
                }
            }
        }
    }
    assert!(compared.iter().all(|n| *n > 0), "{compared:?}");
    std::fs::remove_dir_all(folder).ok();
}
