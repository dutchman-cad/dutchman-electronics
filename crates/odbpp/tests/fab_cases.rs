//! What a board of real size holds, on our own export (`tests/cases/k10-fab-cases.README.txt`).

use board_model::{CopperItem, Graphic, Hole, LayerKind, PadShape, ReadError, Segment, Side};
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

#[test]
fn drawings_on_the_mask_are_openings() -> Result<(), Box<dyn std::error::Error>> {
    let root = Folder(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cases/k10-fab-cases"));
    let job = read_job(
        &std::fs::read(root.0.join(INFO_PATH))?,
        &std::fs::read(root.0.join(MATRIX_PATH))?,
    )?;
    let out = job.read(&root)?;
    // The bounds of each opening's straight sides: the triangle in front, the line behind.
    let bounds = |side: Side| {
        out.board
            .mask_openings
            .iter()
            .filter(|o| o.side == side)
            .map(|o| {
                let mut b = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
                for segment in &o.contour.segments {
                    if let Segment::Line { from, to } = segment {
                        for p in [from, to] {
                            b = [b[0].min(p.x), b[1].max(p.x), b[2].min(p.y), b[3].max(p.y)];
                        }
                    }
                }
                b
            })
            .collect::<Vec<_>>()
    };
    assert!(bounds(Side::Top).iter().any(|b| close(b[0], 110.0)
        && close(b[1], 116.0)
        && close(b[2], -107.0)
        && close(b[3], -104.0)));
    assert!(bounds(Side::Bottom).iter().any(|b| close(b[0], 130.0)
        && close(b[1], 136.0)
        && close(b[2], -105.25)
        && close(b[3], -104.75)));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("solder mask record")
            || n.message.contains("solder paste record")));
    Ok(())
}

/// An arc is an opening with round ends, and a circle that is not filled a ring.
#[test]
fn arcs_and_rings_on_mask_and_paste_are_openings() -> Result<(), Box<dyn std::error::Error>> {
    let root = Folder(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cases/k10-mask-arcs"));
    let job = read_job(
        &std::fs::read(root.0.join(INFO_PATH))?,
        &std::fs::read(root.0.join(MATRIX_PATH))?,
    )?;
    let out = job.read(&root)?;
    let board = &out.board;
    // The radius of each arc segment about (x, y) in the openings of one side.
    let radii = |side: Side, x: f64, y: f64| {
        let mut found: Vec<f64> = board
            .mask_openings
            .iter()
            .filter(|o| o.side == side)
            .flat_map(|o| {
                o.contour
                    .segments
                    .iter()
                    .chain(o.holes.iter().flat_map(|h| &h.segments))
            })
            .filter_map(|s| match s {
                Segment::Arc { center, radius, .. } if close(center.x, x) && close(center.y, y) => {
                    Some((radius * 1000.0).round() / 1000.0)
                }
                _ => None,
            })
            .collect();
        found.sort_by(f64::total_cmp);
        found.dedup();
        found
    };
    assert_eq!(radii(Side::Top, 110.0, -110.0), [3.75, 4.25]);
    assert_eq!(radii(Side::Top, 110.0, -122.0), [2.85, 3.15]);
    assert_eq!(radii(Side::Top, 130.0, -122.0), [2.0]);
    assert_eq!(radii(Side::Bottom, 134.0, -110.0), [2.8, 3.2]);
    // The long arc keeps its three quarters.
    assert!(board.mask_openings.iter().any(|o| o.side == Side::Bottom
        && o.contour
            .segments
            .iter()
            .any(|s| s.sweep_deg().is_some_and(|d| close(d, 270.0)))));
    assert!(board.graphics.iter().any(|g| matches!(g,
        Graphic::Arc { center, radius, start_deg, end_deg, width, .. }
            if close(center.x, 120.0) && close(center.y, -110.0) && close(*radius, 4.0)
                && close(*start_deg, 0.0) && close(*end_deg, 90.0) && close(*width, 0.5))));
    assert!(board.graphics.iter().any(|g| matches!(g,
        Graphic::Area { holes, .. } if holes.len() == 1)));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("solder mask record")
            || n.message.contains("solder paste record")));
    Ok(())
}
