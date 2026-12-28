//! Blind, buried, and micro vias, and each protection of a via alone, on our own exports
//! (`tests/cases/k10-via-protection.README.txt`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model::{CopperItem, InputFormat, LayerKind, ReadOutcome};
use ipc2581::Ipc2581;

const B: &str = include_str!("cases/k10-via-protection-b.xml");
const C: &str = include_str!("cases/k10-via-protection-c.xml");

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
        // Covering is not read.
        out.push(through(x, 17.0));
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
        assert_eq!(*tented, want.tented.map(Some), "({x}, {y})");
        let yes = |set: bool| set.then_some(true);
        assert_eq!(protection.plugged, want.plugged.map(yes), "({x}, {y})");
        assert_eq!(protection.filled, yes(want.filled), "({x}, {y})");
        assert_eq!(protection.capped, yes(want.capped), "({x}, {y})");
        // The file does not tell covering from tenting.
        assert_eq!(protection.covered, [None; 2], "({x}, {y})");
    }
}

#[test]
fn each_via_keeps_its_span_its_mask_and_its_protection() {
    check(&Ipc2581.read(C.as_bytes()).unwrap());
}

/// Read as if it were revision C, with the step type that revision C states and revision B does
/// not, the revision B export says the same.
#[test]
fn a_revision_b_export_has_the_same_vias() {
    check(&Ipc2581.read(B.as_bytes()).unwrap());
    assert_eq!(B.matches("revision=\"B\"").count(), 1);
    assert_eq!(B.matches("<Step name=").count(), 1);
    let text = B
        .replace("revision=\"B\"", "revision=\"C\"")
        .replace("<Step name=", "<Step type=\"BOARD\" name=");
    check(&Ipc2581.read(text.as_bytes()).unwrap());
}

const UNSAID: &str = "pads that cover or tent a via (the file does not say which) omitted";

/// The notes that count features of a drawn layer or records of a protection.
fn counted(out: &ReadOutcome) -> Vec<&str> {
    out.notes
        .iter()
        .map(|n| n.message.as_str())
        .filter(|m| {
            ["features omitted", "cover or tent", "via protection"]
                .iter()
                .any(|words| m.contains(words))
        })
        .collect()
}

/// Four pads cover a via and four tent one. The pads on the filling, plugging, and capping layers
/// are read, so no note counts them.
#[test]
fn only_covering_and_tenting_pads_are_counted() {
    let out = Ipc2581.read(C.as_bytes()).unwrap();
    assert_eq!(counted(&out), [format!("8 {UNSAID}")]);
    let fill = include_bytes!("boards/k10-via-fill.xml");
    assert!(counted(&Ipc2581.read(fill).unwrap()).is_empty());
}

/// A layer of a protection whose pads are not read has them counted, once each.
#[test]
fn pads_of_a_protection_layer_that_is_not_read_are_counted() {
    let layer = r#"<Layer layerFunction="HOLEFILL" polarity="POSITIVE" name="F.Cu_3" side="TOP"/>"#;
    assert_eq!(C.matches(layer).count(), 1);
    let text = C.replace(layer, &layer.replace(r#" side="TOP""#, ""));
    let out = Ipc2581.read(text.as_bytes()).unwrap();
    let notes = counted(&out);
    assert!(
        notes.contains(&"2 via protection features omitted"),
        "{notes:?}"
    );
    assert!(notes.contains(&"1 via protection layers without a side omitted"));
    let lone = out.board.copper.iter().any(
        |c| matches!(c, CopperItem::Via { protection, .. } if protection.plugged[0].is_some()),
    );
    assert!(!lone);
}

/// A pad that states no place protects no via that we know of.
#[test]
fn a_protection_pad_without_a_place_is_counted() {
    let start = C.find(r#"<LayerFeature layerRef="F.Cu_3">"#).unwrap();
    let (head, tail) = C.split_at(start);
    let from = tail.find("<Location").unwrap();
    let to = from + tail[from..].find("/>").unwrap() + 2;
    let text = format!("{head}{}{}", &tail[..from], &tail[to..]);
    let out = Ipc2581.read(text.as_bytes()).unwrap();
    let want = "1 via protection records that cannot be read omitted";
    assert!(counted(&out).contains(&want), "{:?}", counted(&out));
}
