//! Blind, buried, and micro vias, and each protection of a via alone, on our own export
//! (`tests/cases/k10-via-protection.README.txt`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model::{CopperItem, LayerKind, ReadError, ReadOutcome};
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

fn read(name: &str) -> ReadOutcome {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cases")
        .join(name);
    let root = Folder(folder);
    let job = read_job(
        &std::fs::read(root.0.join(INFO_PATH)).unwrap(),
        &std::fs::read(root.0.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    job.read(&root).unwrap()
}

/// What the README.txt of the board says of one via.
struct Want {
    at: (f64, f64),
    size: f64,
    drill: f64,
    /// The first and the last copper layer, counted from the front.
    span: (usize, usize),
    /// Whether the mask covers it in front and behind.
    tented: [bool; 2],
    plugged: [bool; 2],
    covered: [bool; 2],
    filled: bool,
    capped: bool,
}

fn wanted() -> Vec<Want> {
    let through = |x: f64, y: f64| Want {
        at: (100.0 + x, -100.0 - y),
        size: 0.8,
        drill: 0.4,
        span: (0, 3),
        tented: [true; 2],
        plugged: [false; 2],
        covered: [false; 2],
        filled: false,
        capped: false,
    };
    let mut out = Vec::new();
    for (x, span, size, drill) in [
        (5.0, (0, 1), 0.8, 0.4),
        (11.0, (2, 3), 0.8, 0.4),
        (17.0, (1, 2), 0.8, 0.4),
        (23.0, (0, 1), 0.3, 0.1),
        (29.0, (2, 3), 0.3, 0.1),
        (35.0, (0, 3), 0.8, 0.4),
    ] {
        out.push(Want {
            size,
            drill,
            span,
            ..through(x, 5.0)
        });
    }
    for (x, sides) in [
        (5.0, [true, false]),
        (11.0, [false, true]),
        (17.0, [true, true]),
        (23.0, [false, false]),
    ] {
        out.push(Want {
            tented: sides,
            ..through(x, 11.0)
        });
        out.push(Want {
            covered: sides,
            ..through(x, 17.0)
        });
        out.push(Want {
            plugged: sides,
            ..through(x, 23.0)
        });
    }
    // A setting of "no" is not in the file, so it reads as unknown.
    for (x, y, filled, capped) in [
        (29.0, 11.0, true, false),
        (35.0, 11.0, false, false),
        (29.0, 17.0, false, true),
        (35.0, 17.0, false, false),
        (29.0, 23.0, true, true),
    ] {
        out.push(Want {
            filled,
            capped,
            ..through(x, y)
        });
    }
    out
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn check(out: &ReadOutcome) {
    let copper: Vec<usize> = (0..out.board.layers.len())
        .filter(|i| out.board.layers[*i].kind == LayerKind::Copper)
        .collect();
    assert_eq!(copper.len(), 4);
    let wanted = wanted();
    assert_eq!((wanted.len(), out.board.copper.len()), (23, 23));
    for want in wanted {
        let (x, y) = want.at;
        let found: Vec<_> = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { at, .. } if near(at.x, x) && near(at.y, y)))
            .collect();
        let [CopperItem::Via {
            protection,
            net,
            diameter,
            drill,
            tented,
            layers,
            ..
        }] = found.as_slice()
        else {
            panic!("({x}, {y}): {found:?}");
        };
        assert_eq!(net.as_deref(), Some("A"), "({x}, {y})");
        assert!(near(*diameter, want.size), "({x}, {y}): {diameter}");
        assert!(near(*drill, want.drill), "({x}, {y}): {drill}");
        let span = (copper[want.span.0], copper[want.span.1]);
        assert_eq!(*layers, Some(span), "({x}, {y})");
        assert_eq!(*tented, want.tented.map(Some), "tented ({x}, {y})");
        let yes = |set: bool| set.then_some(true);
        assert_eq!(
            protection.plugged,
            want.plugged.map(yes),
            "plugged ({x}, {y})"
        );
        assert_eq!(protection.filled, yes(want.filled), "filled ({x}, {y})");
        assert_eq!(protection.capped, yes(want.capped), "capped ({x}, {y})");
        assert_eq!(
            protection.covered,
            want.covered.map(yes),
            "covered ({x}, {y})"
        );
    }
}

#[test]
fn each_via_keeps_its_span_its_mask_and_its_protection() {
    check(&read("k10-via-protection"));
}

/// Each protection is a document layer of pads. All of them are read, so none is counted as lost.
#[test]
fn no_protection_layer_is_counted_as_omitted() {
    let out = read("k10-via-protection");
    for words in ["documentation feature(s)", "via protection feature(s)"] {
        assert!(!out.notes.iter().any(|n| n.message.contains(words)));
    }
}
