//! Damaged and hostile files: every one gives an error or a note, and none takes long.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use board_model::{InputFormat, ReadError};
use common::{deflated, note, packed, read, stored, zip, DRAWING, PART, SHAPED, SKETCH};
use fritzing::Fritzing;

fn error(bytes: &[u8]) -> String {
    Fritzing.read(bytes).unwrap_err().to_string()
}

#[test]
fn a_file_cut_short_never_panics() {
    let whole = packed(SKETCH, PART, DRAWING);
    for end in (0..whole.len()).step_by(37) {
        assert!(Fritzing.read(&whole[..end]).is_err());
    }
    for end in (0..SHAPED.len()).step_by(41) {
        let _ = Fritzing.read(&SHAPED.as_bytes()[..end]);
    }
}

#[test]
fn a_changed_byte_never_panics() {
    let whole = packed(SKETCH, PART, DRAWING);
    for at in (0..whole.len()).step_by(29) {
        let mut bytes = whole.clone();
        bytes[at] ^= 0x55;
        let _ = Fritzing.read(&bytes);
    }
}

#[test]
fn an_archive_needs_exactly_one_sketch() {
    let sketch = || deflated("a.fz", SKETCH.as_bytes());
    let none = zip(&[stored("part.a.fzp", PART.as_bytes())]);
    assert!(error(&none).contains("holds 0 sketches"));
    let mut other = sketch();
    other.name = "b.fz".into();
    assert!(error(&zip(&[sketch(), other])).contains("holds 2 sketches"));
    assert!(error(&zip(&[sketch(), sketch()])).contains("holds a file twice"));
}

#[test]
fn headers_that_lie_are_refused() {
    let mut size = deflated("a.fz", SKETCH.as_bytes());
    size.size += 1;
    assert!(error(&zip(&[size])).contains("damaged"));
    let mut crc = deflated("a.fz", SKETCH.as_bytes());
    crc.crc ^= 1;
    assert!(error(&zip(&[crc])).contains("damaged"));
    let mut secret = deflated("a.fz", SKETCH.as_bytes());
    secret.flags = 1;
    assert!(matches!(
        Fritzing.read(&zip(&[secret])),
        Err(ReadError::NotYet(_))
    ));
    let mut method = deflated("a.fz", SKETCH.as_bytes());
    method.method = 14;
    assert!(matches!(
        Fritzing.read(&zip(&[method])),
        Err(ReadError::NotYet(_))
    ));
}

#[test]
fn files_that_share_bytes_are_refused() {
    let mut bytes = zip(&[
        stored("a.fz", SHAPED.as_bytes()),
        stored("b.fz", SHAPED.as_bytes()),
    ]);
    // Point the second entry of the list at the first file. The names then differ.
    let list = bytes.len() - 22 - 2 * (46 + 4);
    let second = list + 46 + 4;
    bytes[second + 42..second + 46].copy_from_slice(&[0; 4]);
    bytes[second + 46] = b'a';
    assert!(Fritzing.read(&bytes).is_err());
}

#[test]
fn xml_that_grows_is_refused() {
    let entity = format!(
        "<!DOCTYPE module [<!ENTITY a 'aaaaaaaa'>]>{}",
        SHAPED.split_once("-->").unwrap().1
    );
    assert!(error(entity.as_bytes()).contains("entities"));
    let deep = format!("<module fritzingVersion='1'>{}", "<a>".repeat(100_000));
    assert!(error(deep.as_bytes()).contains("too deep"));
    assert!(error(b"<module fritzingVersion='1'/>").contains("no instances"));
    assert!(error(b"<module moduleId='1' fritzingVersion='1'/>").contains("not a sketch"));
}

#[test]
fn a_sketch_without_a_board_says_so() {
    let sketch = "<module fritzingVersion='1'><instances/></module>";
    assert!(error(sketch.as_bytes()).contains("no circuit board"));
    let library = SKETCH.replace("TwoLayerRectanglePCBModuleID", "some-shield");
    assert!(error(library.as_bytes()).contains("comes from a library part"));
}

#[test]
fn a_bad_number_costs_only_its_own_item() {
    for bad in ["nan", "1e300", "", "49,5", "inf"] {
        let sketch = SKETCH.replacen("x=\"49.5\"", &format!("x=\"{bad}\""), 1);
        let out = read(sketch.as_bytes());
        note(&out, "omitted 1 trace: its place is unreadable");
        assert_eq!(out.board.components.len(), 4);
    }
    let sketch = SKETCH.replacen("0.4mm,0.3mm", "0.4mm", 1);
    note(
        &read(sketch.as_bytes()),
        "omitted 1 via: its size is unreadable",
    );
}

#[test]
fn a_connection_to_nothing_is_counted() {
    let sketch = SKETCH.replacen("modelIndex=\"7\" layer=\"copper0\"", "modelIndex=\"99\"", 1);
    note(&read(sketch.as_bytes()), "omitted 1 connection");
}

#[test]
fn an_unknown_element_in_a_trace_is_said() {
    let sketch = SKETCH.replacen(
        "wireFlags=\"4\"/>",
        "wireFlags=\"4\"><bend x=\"1\"/></geometry>",
        1,
    );
    note(&read(sketch.as_bytes()), "drawn straight");
}

#[test]
fn a_drawing_that_is_no_drawing_costs_only_the_pads() {
    for bad in ["", "<svg", "<html/>", "\u{0}", "<svg width='1in'/>"] {
        let out = read(&packed(SKETCH, PART, bad));
        note(&out, "omitted 9 pins' pads");
    }
    let without = zip(&[
        deflated("a.fz", SKETCH.as_bytes()),
        deflated("part.demo.fzp", PART.as_bytes()),
    ]);
    note(&read(&without), "the file does not hold the drawing");
}

#[test]
fn a_part_with_many_joined_pins_used_often_runs_into_the_limit() {
    let member = "<nodeMember connectorId=\"x\"/>";
    let part = PART.replacen(
        "<bus id=\"internal1\">",
        &format!("<bus id=\"internal1\">{}", member.repeat(100_000)),
        1,
    );
    assert_ne!(part, PART);
    let one = "<instance moduleIdRef=\"demo-part\" modelIndex=\"900\"><title>X</title><views>\
               <pcbView layer=\"copper0\"><geometry x=\"20\" y=\"20\"/></pcbView></views></instance>";
    let sketch = SKETCH.replacen(
        "  </instances>",
        &format!("{}</instances>", one.repeat(100)),
        1,
    );
    assert!(error(&packed(&sketch, &part, DRAWING)).contains("too much detail"));
}

#[test]
fn a_part_used_very_often_runs_into_the_limit() {
    // 8000 parts, each with a pad of about 600 points: more than the 4 million points that a sketch may have.
    let path = format!("M120 20{}V60z", "h0.1".repeat(600));
    let drawing = DRAWING.replacen(
        "<rect id=\"connector2pin\" x=\"120\" y=\"20\" width=\"60\" height=\"40\"",
        &format!("<path id=\"connector2pin\" d=\"{path}\""),
        1,
    );
    let one = "<instance moduleIdRef=\"demo-part\" modelIndex=\"900\"><title>X</title><views>\
               <pcbView layer=\"copper0\"><geometry x=\"20\" y=\"20\"/></pcbView></views></instance>";
    let sketch = SKETCH.replacen(
        "  </instances>",
        &format!("{}</instances>", one.repeat(8_000)),
        1,
    );
    assert!(error(&packed(&sketch, PART, &drawing)).contains("too much detail"));
}
