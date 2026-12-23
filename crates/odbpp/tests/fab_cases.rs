//! What a board of real size holds, on our own export (`tests/cases/k10-fab-cases.README.txt`).

use board_model::{CopperItem, Hole, LayerKind, PadShape, ReadError};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::PathBuf;

struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

#[test]
fn turned_pads_drills_and_slots_are_read() -> Result<(), Box<dyn std::error::Error>> {
    let root = Folder(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cases/k10-fab-cases"));
    let job = read_job(
        &std::fs::read(root.0.join(INFO_PATH))?,
        &std::fs::read(root.0.join(MATRIX_PATH))?,
    )?;
    let out = job.read(&root)?;
    let board = out.board;
    let first = board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Copper)
        .ok_or("no copper")?;
    let pad = |x: f64, y: f64| {
        board.copper.iter().find_map(|item| match item {
            CopperItem::Pad {
                layer,
                at,
                shape,
                rotation_deg,
                hole,
                ..
            } if *layer == first && close(at.x, x) && close(at.y, y) => {
                Some((*shape, *rotation_deg, *hole))
            }
            _ => None,
        })
    };
    let turned = |x: f64, y: f64| pad(x, y).map(|(_, turn, _)| turn.rem_euclid(360.0));
    // Rounded rectangles turned 0, 30, and 90, then an oval and a rectangle turned 30.
    for (x, turn) in [(112.0, 0.0), (115.0, 30.0), (118.0, 90.0)] {
        let (shape, got, _) = pad(x, -118.0).ok_or("no rounded pad")?;
        assert!(
            matches!(shape, PadShape::RoundedRectangle { radius_ratio } if close(radius_ratio, 0.25)),
            "{shape:?}"
        );
        assert!(close(got.rem_euclid(360.0), turn), "{x}: {got}");
    }
    assert!(turned(121.0, -118.0).is_some_and(|t| close(t, 30.0)));
    assert!(turned(124.0, -118.0).is_some_and(|t| close(t, 30.0)));

    // A pad and a via drilled 0.6, and round drills in turned pads.
    for (x, y, drill) in [
        (110.0, -110.0, 0.6),
        (116.0, -110.0, 0.8),
        (119.0, -110.0, 0.7),
    ] {
        let (_, _, hole) = pad(x, y).ok_or("no drilled pad")?;
        assert!(
            matches!(hole, Some(Hole::Round { diameter }) if close(diameter, drill)),
            "{x}: {hole:?}"
        );
    }
    assert!(board.copper.iter().any(|item| matches!(item,
        CopperItem::Via { at, drill, diameter, .. }
            if close(at.x, 122.0) && close(*drill, 0.6) && close(*diameter, 1.2))));

    // Slots: the width, the length, and the turn on the board.
    for (x, width, length, turn) in [
        (126.0, 0.6, 1.6, 90.0),
        (130.0, 0.6, 1.6, 120.0),
        (134.0, 0.6, 1.6, 0.0),
        (138.0, 0.8, 1.8, 45.0),
    ] {
        let (_, pad_turn, hole) = pad(x, -110.0).ok_or("no slotted pad")?;
        let Some(Hole::Slot {
            width: w,
            length: l,
            rotation_deg,
        }) = hole
        else {
            return Err(format!("{x}: {hole:?}").into());
        };
        assert!(close(w, width) && close(l, length), "{x}: {w} {l}");
        let board_turn = (pad_turn + rotation_deg - turn + 90.0).rem_euclid(180.0);
        assert!(close(board_turn, 90.0), "{x}: {pad_turn} {rotation_deg}");
    }
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("drill record") || n.message.contains("symbol")));
    Ok(())
}
