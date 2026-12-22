//! What a part of an Altium board owns moves with it in the KiCad file: its silkscreen, its
//! courtyard, its assembly drawing, and its texts are in its footprint, on the right side and in
//! the right place. The boards are our own CC0 boards, and the numbers are those of their
//! README.txt.
#![cfg(all(feature = "altium", feature = "kicad"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Graphic, Point, ReadOutcome, Side};
use dutchman_board_core::{Budget, Note};
use kicad_pcb::sexpr::Node;
use std::path::Path;

/// Millimeters: how close every number must be.
const TOL: f64 = 0.001;

struct Written {
    tree: Node,
    back: ReadOutcome,
    notes: Vec<Note>,
    text: String,
}

/// Converts a board to KiCad as `convert` does, after `change`.
fn written(name: &str, change: impl FnOnce(&mut ReadOutcome)) -> Written {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let bytes = std::fs::read(root.join(format!("{name}.PcbDoc"))).unwrap();
    let mut read = altium_pcbdoc::Altium.read_with_mechanical(&bytes).unwrap();
    altium_pcbdoc::special_strings::resolve_texts(&mut read.board, &[]);
    change(&mut read);
    let doc = board_neutral::convert_read(&read).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes.clone()).unwrap();
    let mut notes = doc.notes;
    notes.extend(written.notes);
    Written {
        tree: kicad_pcb::sexpr::parse(&text).unwrap(),
        back: kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap(),
        notes,
        text,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    near(a.0, b.0) && near(a.1, b.1)
}

/// Where a point of a footprint is on the board. KiCad only turns a footprint, on both sides.
fn placed(footprint: &Node, local: (f64, f64)) -> (f64, f64) {
    let at = footprint.child("at").unwrap();
    let turn = at.num(2).unwrap_or(0.0).to_radians();
    let (x, y) = (local.0, -local.1);
    (
        at.num(0).unwrap() + x * turn.cos() - y * turn.sin(),
        -at.num(1).unwrap() + x * turn.sin() + y * turn.cos(),
    )
}

fn footprint<'a>(tree: &'a Node, reference: &str) -> &'a Node {
    let named = |f: &&Node| {
        let mut fields = f.children("property");
        fields.any(|p| p.str_at(0) == Some("Reference") && p.str_at(1) == Some(reference))
    };
    tree.children("footprint").find(named).unwrap()
}

/// The lines of a footprint on this layer, on the board, with their widths.
type Line = ((f64, f64), (f64, f64), f64);
fn lines(footprint: &Node, layer: &str) -> Vec<Line> {
    let on = |l: &&Node| l.child("layer").and_then(|l| l.str_at(0)) == Some(layer);
    let end = |l: &Node, name: &str| placed(footprint, l.child(name).unwrap().pair().unwrap());
    let found = footprint.children("fp_line").filter(on);
    found
        .map(|l| {
            let stroke = l.child("stroke").unwrap();
            let width = stroke.child("width").unwrap().num(0).unwrap();
            (end(l, "start"), end(l, "end"), width)
        })
        .collect()
}

fn has(lines: &[Line], a: (f64, f64), b: (f64, f64), width: f64) -> bool {
    lines.iter().any(|(from, to, w)| {
        near(*w, width) && (close(*from, a) && close(*to, b) || close(*from, b) && close(*to, a))
    })
}

fn has_box(lines: &[Line], low: (f64, f64), high: (f64, f64), width: f64) -> bool {
    let corners = [low, (high.0, low.1), high, (low.0, high.1)];
    (0..4).all(|i| has(lines, corners[i], corners[(i + 1) % 4], width))
}

/// Whether a loss note is at this path.
fn lost(w: &Written, path: &str) -> bool {
    w.notes
        .iter()
        .any(|n| n.code == "target.feature_dropped" && n.field_paths.iter().any(|p| p == path))
}

#[test]
fn the_silkscreen_of_a_part_is_in_its_footprint_on_both_sides() {
    let w = written("small-board", |_| {});
    for (part, layer, a, b) in [
        ("R1", "F.SilkS", (24.0, 15.8), (26.0, 15.8)),
        ("R3", "B.SilkS", (36.0, 8.8), (38.0, 8.8)),
    ] {
        let lines = lines(footprint(&w.tree, part), layer);
        assert_eq!(lines.len(), 1, "{part}");
        assert!(has(&lines, a, b, 0.15), "{part}: {lines:?}");
    }
    // Two free lines and a free arc of 270 degrees, which KiCad has as two arcs.
    let drawn = |head: &str| w.tree.children(head).filter(|n| on_silk(n)).count();
    assert_eq!((drawn("gr_line"), drawn("gr_arc")), (2, 2));

    // Our reader finds each line in its place, with its part.
    for (part, side, a, b) in [
        (Some("R1"), Side::Top, (24.0, 15.8), (26.0, 15.8)),
        (Some("R3"), Side::Bottom, (36.0, 8.8), (38.0, 8.8)),
        (None, Side::Top, (5.0, 27.0), (45.0, 27.0)),
        (None, Side::Bottom, (10.0, 4.0), (40.0, 4.0)),
    ] {
        let point = |p: &Point| (p.x, p.y);
        let found = w.back.board.graphics.iter().any(|g| {
            matches!(g, Graphic::Line { layer, from, to, owner, .. }
                if owner.as_deref() == part
                    && w.back.board.layers[*layer].side == Some(side)
                    && (close(point(from), a) && close(point(to), b)
                        || close(point(from), b) && close(point(to), a)))
        });
        assert!(found, "{part:?} {a:?}: {:?}", w.back.board.graphics);
    }
    for i in 0..6 {
        assert!(!lost(&w, &format!("/graphics/{i}/owner")));
        assert!(!lost(
            &w,
            &format!("/boards/board/graphics/graphic-{i}/owner")
        ));
    }
}

fn on_silk(node: &Node) -> bool {
    let layer = node.child("layer").and_then(|l| l.str_at(0));
    matches!(layer, Some("F.SilkS" | "B.SilkS"))
}

#[test]
fn the_courtyard_and_the_assembly_drawing_of_a_part_are_in_its_footprint() {
    let w = written("mech-layer-kinds", |_| {});
    let r1 = footprint(&w.tree, "R1");
    let yard = lines(r1, "F.CrtYd");
    assert_eq!(yard.len(), 4);
    assert!(has_box(&yard, (23.2, 14.0), (26.8, 16.0), 0.05), "{yard:?}");
    let fab = lines(r1, "F.Fab");
    assert_eq!(fab.len(), 4);
    assert!(has_box(&fab, (24.2, 14.6), (25.8, 15.4), 0.1), "{fab:?}");
    // KiCad has no layer for component outlines, so they are on a user layer with that name.
    let entry = "user \"Top Component Outline\")";
    let number = w.text.split_once(entry).unwrap().0.rsplit('(').next();
    let user = number.unwrap().split('"').nth(1).unwrap();
    let outline = lines(r1, user);
    assert_eq!(outline.len(), 4);
    assert!(
        has_box(&outline, (23.6, 14.4), (26.4, 15.6), 0.1),
        "{outline:?}"
    );
    // The track on Bottom Courtyard belongs to no part.
    let free = w.tree.children("gr_line").find(|l| {
        l.child("layer").and_then(|l| l.str_at(0)) == Some("B.CrtYd")
            && close(
                l.child("start").and_then(Node::pair).unwrap(),
                (20.0, -10.0),
            )
            && close(l.child("end").and_then(Node::pair).unwrap(), (30.0, -10.0))
    });
    assert!(free.is_some());
}

#[test]
fn the_drawing_of_a_turned_bottom_part_keeps_its_place() {
    // mechanical-pair-bottom-resistor: R1 at (25, 15), rotation 180, on the bottom, with five
    // tracks of its own on Mechanical 15. One is the pin-1 mark (25.4, 15.5) to (25.9, 15.0).
    let w = written("mechanical-pair-bottom-resistor", |_| {});
    let r1 = footprint(&w.tree, "R1");
    assert_eq!(r1.child("layer").and_then(|l| l.str_at(0)), Some("B.Cu"));
    let user = lines(r1, "User.1");
    assert_eq!(user.len(), 5);
    assert!(
        user.iter().any(|(a, b, _)| {
            let mark = [(25.4, 15.5), (25.9, 15.0)];
            close(*a, mark[0]) && close(*b, mark[1]) || close(*a, mark[1]) && close(*b, mark[0])
        }),
        "{user:?}"
    );
}

#[test]
fn the_reference_is_the_text_that_shows_it() {
    // The board shows the text "R1" and hides the comment "10k".
    for turn in [0.0, 90.0, 180.0, -90.0] {
        let mut want = None;
        let w = written("one-resistor-silkscreen", |read| {
            let texts = &mut read.board.texts;
            let [text] = texts.as_mut_slice() else {
                panic!("{texts:?}")
            };
            text.rotation_deg = turn;
            read.board.components[0].rotation_deg = 37.0;
            want = Some(text.clone());
        });
        let want = want.unwrap();
        let r1 = footprint(&w.tree, "R1");
        let reference = r1
            .children("property")
            .find(|p| p.str_at(0) == Some("Reference"))
            .unwrap();
        let at = reference.child("at").unwrap();
        let place = placed(r1, (at.num(0).unwrap(), at.num(1).unwrap()));
        assert!(close(place, (want.at.x, want.at.y)), "{turn}: {place:?}");
        assert!(!reference.is_yes("hide"));
        assert_eq!(reference.is_yes("unlocked"), turn == 180.0 || turn == -90.0);
        let value = r1
            .children("property")
            .find(|p| p.str_at(0) == Some("Value"))
            .unwrap();
        assert_eq!(value.str_at(1), Some("10k"));
        assert!(value.is_yes("hide"));

        // The designator is there once, and reads as it does in Altium.
        assert_eq!(w.text.matches("\"R1\"").count(), 1);
        let [text] = w.back.board.texts.as_slice() else {
            panic!("{:?}", w.back.board.texts)
        };
        assert_eq!(text.content, "R1");
        assert!(close((text.at.x, text.at.y), (want.at.x, want.at.y)));
        assert!(near(text.height, want.height));
        let apart = (text.rotation_deg - turn).rem_euclid(360.0);
        assert!(near(apart, 0.0) || near(apart, 360.0), "{turn}: {apart}");
        assert_eq!(text.mirrored, want.mirrored);
        assert!(!lost(&w, "/boards/board/texts/text-0/owner"));
        // Altium's own letters are a real loss, so that note stays.
        assert!(lost(&w, "/boards/board/texts/text-0/font"));
    }
}
