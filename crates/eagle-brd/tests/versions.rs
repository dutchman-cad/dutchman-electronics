//! Eagle file versions: which `version` values the reader accepts, which committed boards
//! cover them, and what the older public boards' version-specific elements become.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{CopperItem, Hole, InputFormat, ReadError, ReadOutcome, Segment};
use eagle_brd::Eagle;
use std::path::{Path, PathBuf};

fn doc(version: &str) -> String {
    format!(
        "<eagle version=\"{version}\"><drawing><board><plain>\
         <wire x1=\"0\" y1=\"0\" x2=\"10\" y2=\"0\" width=\"0\" layer=\"20\"/>\
         <wire x1=\"10\" y1=\"0\" x2=\"10\" y2=\"5\" width=\"0\" layer=\"20\"/>\
         <wire x1=\"10\" y1=\"5\" x2=\"0\" y2=\"5\" width=\"0\" layer=\"20\"/>\
         <wire x1=\"0\" y1=\"5\" x2=\"0\" y2=\"0\" width=\"0\" layer=\"20\"/>\
         </plain></board></drawing></eagle>"
    )
}

/// Major versions 6 to 9 are accepted whatever the minor; anything else is refused with a
/// "not yet" error that names the version, never a partial board.
#[test]
fn the_version_gate() {
    let accepted = [
        "6", "6.4", "6.5.0", "7.3.0", "7.5.0", "8.0", "9.0.1", "9.6.2", "9.7.0", "9.99.9",
    ];
    for v in accepted {
        let r = Eagle
            .read(doc(v).as_bytes())
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(r.board.outline.outer.segments.len(), 4, "{v}");
    }
    for v in ["5", "5.12.3", "10", "10.0.0", "0", "", "x", ".9"] {
        match Eagle.read(doc(v).as_bytes()) {
            Err(ReadError::NotYet(m)) => assert!(m.contains(v), "{v}: {m}"),
            other => panic!("{v}: {other:?}"),
        }
    }
    let unversioned = b"<eagle><drawing><board/></drawing></eagle>";
    assert!(Eagle.read(unversioned).is_err());
}

fn boards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/fusion")
}

fn version_of(brd: &str) -> String {
    let at = brd.find("<eagle version=\"").unwrap() + 16;
    brd[at..].split('"').next().unwrap().to_string()
}

/// Every committed board was saved by Fusion Electronics as Eagle 9.7.0, so the committed
/// set covers that version and no other. Each is read here and compared with the numbers its
/// README.txt records: the outline size and the count of plated pad drills.
#[test]
fn committed_boards_cover_9_7_0() {
    let mut n = 0;
    for entry in std::fs::read_dir(boards_dir()).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() || dir.file_name().is_some_and(|n| n == "lib") {
            continue;
        }
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(dir.join(format!("{name}.brd"))).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert_eq!(version_of(text), "9.7.0", "{name}");
        let readme = std::fs::read_to_string(dir.join("README.txt")).unwrap();
        // "Board outline: 50 x 30, area ..." and "plated pad drills 2 [0.9, 0.9]".
        let key = "Board outline: ";
        let line = readme.lines().find(|l| l.starts_with(key)).unwrap();
        let mut size = line[key.len()..].split(',').next().unwrap().split(" x ");
        let want_w: f64 = size.next().unwrap().trim().parse().unwrap();
        let want_h: f64 = size.next().unwrap().trim().parse().unwrap();
        let key = "plated pad drills ";
        let pads_at = readme.find(key).unwrap() + key.len();
        let count = readme[pads_at..].split_whitespace().next().unwrap();
        let want_pads: usize = count.parse().unwrap();

        let r = Eagle.read(&bytes).unwrap();
        let (w, h) = extent(&r);
        assert!((w - want_w).abs() <= 0.001, "{name}: width {w} vs {want_w}");
        assert!(
            (h - want_h).abs() <= 0.001,
            "{name}: height {h} vs {want_h}"
        );
        let mut pads = 0;
        for c in &r.board.copper {
            let (hole, plated) = match c {
                CopperItem::Pad { hole, plated, .. }
                | CopperItem::PolygonPad { hole, plated, .. } => (hole, *plated),
                _ => continue,
            };
            if plated && matches!(hole, Some(Hole::Round { .. })) {
                pads += 1;
            }
        }
        assert_eq!(pads, want_pads, "{name}: plated pad drills");
        n += 1;
    }
    assert!(n >= 12, "only {n} committed boards found");
}

/// Width and height of the outer outline. The corner arcs of these boards lie inside the box
/// their end points make, so the end points bound them.
fn extent(r: &ReadOutcome) -> (f64, f64) {
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for s in &r.board.outline.outer.segments {
        let ends = match s {
            Segment::Line { from, to } => [(from.x, from.y), (to.x, to.y)],
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let p = |a: f64| {
                    (
                        center.x + radius * a.to_radians().cos(),
                        center.y + radius * a.to_radians().sin(),
                    )
                };
                [p(*start_deg), p(*end_deg)]
            }
        };
        for (x, y) in ends {
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
    }
    (hi.0 - lo.0, hi.1 - lo.1)
}

/// A `compatibility` block (older Eagle saves one with its warnings about newer features)
/// carries no design data. It is counted in a Dropped note, and its `note` children with it.
#[test]
fn compatibility_block_is_noted() {
    let text = "<eagle version=\"9.2.0\"><drawing><board><plain>\
        <wire x1=\"0\" y1=\"0\" x2=\"10\" y2=\"0\" width=\"0\" layer=\"20\"/>\
        <wire x1=\"10\" y1=\"0\" x2=\"10\" y2=\"5\" width=\"0\" layer=\"20\"/>\
        <wire x1=\"10\" y1=\"5\" x2=\"0\" y2=\"5\" width=\"0\" layer=\"20\"/>\
        <wire x1=\"0\" y1=\"5\" x2=\"0\" y2=\"0\" width=\"0\" layer=\"20\"/></plain></board>\
        <compatibility><note version=\"6.3\" minversion=\"6.2.2\" severity=\"warning\">\
        Since Version 6.2.2 text objects can contain more than one line.</note>\
        </compatibility></drawing></eagle>";
    let r = Eagle.read(text.as_bytes()).unwrap();
    let said = |what: &str| r.notes.iter().any(|n| n.message.contains(what));
    assert!(said("1 compatibility elements not read"), "{:?}", r.notes);
    assert!(said("1 note elements not read"), "{:?}", r.notes);
}

/// The pinned public boards (fetched, not committed) cover Eagle 6.4 to 9.6.2. Their saved
/// versions are listed in docs/eagle/fixtures.md; each is read, and the four that save a
/// `compatibility` block say so in a note rather than dropping it silently.
#[test]
fn public_boards_cover_6_to_9() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public Eagle boards: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    // Version as each pinned file saves it (read from its <eagle> element).
    let saved = [
        ("RedBot", "6.4"),
        ("Tiny-AVR-Programmer", "6.5.0"),
        ("WS2812_Breakout", "6.6.0"),
        ("Pro_Micro", "7.3.0"),
        ("OpenLog", "7.5.0"),
        ("Qwiic_Joystick", "9.0.1"),
        ("Artemis", "9.2.0"),
        ("Edge", "9.2.2"),
        ("Lipo_Fuel_Gauge", "9.6.2"),
        ("MicroMod_Processor_Board-ESP32", "9.6.2"),
    ];
    for (name, version) in saved {
        let Ok(bytes) = std::fs::read(Path::new(&dir).join(format!("{name}.brd"))) else {
            eprintln!("Skipping missing {name}");
            continue;
        };
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(version_of(&text), version, "{name}");
        let r = Eagle.read(&bytes).unwrap();
        if text.contains("<compatibility>") {
            assert!(
                r.notes
                    .iter()
                    .any(|n| n.message.contains("compatibility elements not read")),
                "{name}: {:?}",
                r.notes
            );
        }
    }
}
