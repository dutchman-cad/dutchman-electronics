//! Solder mask openings and via tenting of our own CC0 exports (F4, F5, F7), read through the
//! public API. The numbers are those of the IPC-2581 reader for the same boards
//! (docs/ipc2581/format-notes.md) and are recorded in docs/odbpp/format-notes.md.
use board_model::{Board, Contour, CopperItem, ReadError, ReadOutcome, Segment, Side};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::{Path, PathBuf};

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

fn read(board: &str) -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?;
    Ok(job.read(&Folder(root))?)
}

/// The bounding box (min x, min y, max x, max y) of a contour.
fn bounds(c: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in &c.segments {
        match s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc { center, radius, .. } => {
                add(center.x - radius, center.y - radius);
                add(center.x + radius, center.y + radius);
            }
        }
    }
    b
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// The openings of a board as (side, center x, center y, width, height), by side and then x.
fn openings(b: &Board) -> Vec<(Side, f64, f64, f64, f64)> {
    let mut out: Vec<_> = b
        .mask_openings
        .iter()
        .map(|m| {
            let [x0, y0, x1, y1] = bounds(&m.contour);
            (m.side, (x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0, y1 - y0)
        })
        .collect();
    out.sort_by(|a, b| {
        (a.0 == Side::Bottom, a.1)
            .partial_cmp(&(b.0 == Side::Bottom, b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn tenting(b: &Board) -> Vec<(f64, [Option<bool>; 2])> {
    let mut out: Vec<_> = b
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { at, tented, .. } => Some((at.x, *tented)),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn notes(out: &ReadOutcome) -> Vec<String> {
    out.notes.iter().map(|n| n.message.clone()).collect()
}

#[test]
fn f4_openings_and_the_tenting_of_seven_vias() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-via-tenting-spans")?;
    let found = openings(&out.board);
    // Top (115,-115) and (125,-115); bottom (115,-115) and (120,-115); all round, 0.8 mm.
    let want = [
        (Side::Top, 115.0),
        (Side::Top, 125.0),
        (Side::Bottom, 115.0),
        (Side::Bottom, 120.0),
    ];
    assert_eq!(found.len(), want.len());
    for (o, (side, x)) in found.iter().zip(want) {
        assert_eq!(o.0, side);
        assert!(near(o.1, x) && near(o.2, -115.0), "{o:?}");
        assert!(near(o.3, 0.8) && near(o.4, 0.8), "{o:?}");
    }
    // Vias at x = 5, 10, 15, 20, 25, 30, 35 are tented on [both, both, neither, top, bottom,
    // both, both] (the board's README).
    let t = |a, b| [Some(a), Some(b)];
    let want = [
        (105.0, t(true, true)),
        (110.0, t(true, true)),
        (115.0, t(false, false)),
        (120.0, t(true, false)),
        (125.0, t(false, true)),
        (130.0, t(true, true)),
        (135.0, t(true, true)),
    ];
    let got = tenting(&out.board);
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!(near(g.0, w.0), "{g:?}");
        assert_eq!(g.1, w.1, "{g:?}");
    }
    // Every opening is as large as the copper under it.
    let text = notes(&out);
    assert!(
        text.iter().any(|n| n
            == "ODB++: 4 solder mask opening(s) are read as drawn (2 top, 2 bottom); 4 sit on a \
                pad or via of the same shape and center, larger than its copper by 0.000 mm on \
                every side"),
        "{text:?}"
    );
    assert!(!text.iter().any(|n| n.contains("tenting sides unavailable")));
    assert_eq!(out.board.solder_mask_expansion, Some(0.0));
    assert!(!text.iter().any(|n| n.contains("solder mask feature(s)")));
    Ok(())
}

#[test]
fn f3_has_no_mask_openings_so_its_via_is_tented() -> Result<(), Box<dyn std::error::Error>> {
    // k10-one-track-arc-via has both mask layers and no record on them: the via is covered.
    let out = read("k10-one-track-arc-via")?;
    assert!(out.board.mask_openings.is_empty());
    let got = tenting(&out.board);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].1, [Some(true), Some(true)]);
    assert!(!notes(&out).iter().any(|n| n.contains("solder mask")));
    Ok(())
}

#[test]
fn f5_openings_are_the_two_top_pads() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-resistor")?;
    let found = openings(&out.board);
    assert_eq!(found.len(), 2);
    for (o, x) in found.iter().zip([124.2, 125.8]) {
        assert_eq!(o.0, Side::Top);
        assert!(near(o.1, x) && near(o.2, -115.0), "{o:?}");
        assert!(near(o.3, 0.9) && near(o.4, 0.95), "{o:?}");
    }
    assert_eq!(out.board.solder_mask_expansion, Some(0.0));
    let text = notes(&out);
    assert!(
        text.iter().any(|n| n.contains("2 solder mask opening(s)")
            && n.contains("(2 top, 0 bottom)")
            && n.contains("2 sit on a pad or via")
            && n.contains("by 0.000 mm on every side")),
        "{text:?}"
    );
    // Paste has the same two records but the model has no place for paste: counted.
    assert!(
        text.iter()
            .any(|n| n == "ODB++: 2 solder paste feature(s) on 1 layer(s) are not read yet"),
        "{text:?}"
    );
    Ok(())
}

#[test]
fn f7_openings_cover_both_plated_pads_and_the_unplated_hole(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-thru-hole-pads")?;
    let found = openings(&out.board);
    assert_eq!(found.len(), 6);
    // Per side: round 1.8 at 120, oval 2.0 x 1.4 at 125, round 2.0 at 130 (the unplated hole).
    for (k, o) in found.iter().enumerate() {
        let (x, w, h) = match k % 3 {
            0 => (120.0, 1.8, 1.8),
            1 => (125.0, 2.0, 1.4),
            _ => (130.0, 2.0, 2.0),
        };
        assert_eq!(o.0, if k < 3 { Side::Top } else { Side::Bottom });
        assert!(near(o.1, x) && near(o.2, -115.0), "{o:?}");
        assert!(near(o.3, w) && near(o.4, h), "{o:?}");
    }
    assert_eq!(out.board.solder_mask_expansion, Some(0.0));
    let text = notes(&out);
    assert!(
        text.iter().any(|n| n.contains("6 solder mask opening(s)")
            && n.contains("(3 top, 3 bottom)")
            && n.contains("6 sit on a pad or via")
            && n.contains("by 0.000 mm on every side")),
        "{text:?}"
    );
    Ok(())
}

#[test]
fn every_export_reads_its_mask_without_warnings_or_unread_records(
) -> Result<(), Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for entry in std::fs::read_dir(boards)? {
        let path = entry?.path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let out = read(&name)?;
        let text = notes(&out);
        assert!(
            !text.iter().any(|n| n.contains("solder mask record(s)")
                || n.contains("solder mask layer(s)")
                || n.contains("tenting sides unavailable")
                || n.contains("solder mask feature(s)")),
            "{name}: {text:?}"
        );
        // Every via is tented on both sides or open on one: the mask says on each.
        for (_, t) in tenting(&out.board) {
            assert!(t.iter().all(Option::is_some), "{name}");
        }
        // Mask openings follow the explicit pads: none on the sides of a board without any.
        if name == "k10-empty-outline" {
            assert!(out.board.mask_openings.is_empty());
        }
    }
    Ok(())
}
