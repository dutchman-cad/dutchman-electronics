//! One board written in millimeters and in inches must read as one board.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{Board, Contour, CopperItem, Graphic, InputFormat, ReadOutcome, Segment};
use ipc2581::Ipc2581;

const BOARDS: [&str; 7] = [
    "k10-oval-drills",
    "k10-model-placements",
    "k10-four-layer-stackup",
    "k10-one-zone",
    "k10-via-fill",
    "k10-outline-shapes",
    "k10-drawings",
];

fn text(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/twins")
        .join(format!("{name}.xml"));
    std::fs::read_to_string(path).unwrap()
}

fn read(xml: &str) -> ReadOutcome {
    Ipc2581.read(xml.as_bytes()).unwrap()
}

/// A poured shape has corners less than 0.001 mm apart, which six decimals of an inch write as one
/// point (`k10-one-zone`): such sides go from both boards.
fn without_specks(mut board: Board) -> Board {
    let clean = |c: &mut Contour| {
        c.segments.retain(|s| {
            !matches!(s, Segment::Line { from, to }
                if (from.x - to.x).hypot(from.y - to.y) < 0.001)
        });
    };
    for item in &mut board.copper {
        if let CopperItem::Region { contour, holes, .. } = item {
            clean(contour);
            holes.iter_mut().for_each(clean);
        }
    }
    for graphic in &mut board.graphics {
        if let Graphic::Area { contour, holes, .. } = graphic {
            clean(contour);
            holes.iter_mut().for_each(clean);
        }
    }
    board
}

/// Every field of a board, one to a line.
fn lines(board: &Board) -> Vec<String> {
    format!("{board:#?}").lines().map(str::to_string).collect()
}

/// The number at the end of a line such as `x: 1.5,`, and what stands before it.
fn number(line: &str) -> Option<(&str, f64)> {
    let line = line.trim_end_matches(',');
    let at = line.rfind(' ').map_or(0, |i| i + 1);
    Some((&line[..at], line[at..].parse().ok()?))
}

/// Every length agrees within 0.001 mm, every angle within 0.02 degrees (0.001 mm on an arc of 3 mm),
/// and everything else is the same.
fn same(what: &str, a: &Board, b: &Board) {
    let [a, b] = [a, b].map(|board| lines(&without_specks(board.clone())));
    assert_eq!(a.len(), b.len(), "{what}");
    for (i, (a, b)) in a.iter().zip(&b).enumerate() {
        match (number(a), number(b)) {
            (Some((name, x)), Some((other, y))) => {
                assert_eq!(name, other, "{what}, line {i}");
                let apart = if name.contains("_deg") {
                    let turn = (x - y).rem_euclid(360.0);
                    turn.min(360.0 - turn) / 20.0
                } else {
                    (x - y).abs()
                };
                assert!(apart <= 0.001, "{what}, line {i}: {a} != {b}");
            }
            _ => assert_eq!(a, b, "{what}, line {i}"),
        }
    }
}

#[test]
fn a_board_in_inches_is_the_board_in_millimeters() {
    for name in BOARDS {
        let mm = read(&text(&format!("{name}.C.mm")));
        let inch = read(&text(&format!("{name}.C.in")));
        same(name, &mm.board, &inch.board);
        assert_eq!(mm.notes, inch.notes, "{name}");
    }
}

/// Numbers of the source board, so that two wrong readings cannot agree with each other.
#[test]
fn inches_arrive_as_the_millimeters_of_the_source() {
    let board = read(&text("k10-drawings.C.in")).board;
    let close = |a: f64, b: f64| assert!((a - b).abs() <= 0.001, "{a} != {b}");
    close(board.thickness.unwrap(), 1.6);
    let part = board
        .components
        .iter()
        .find(|c| c.designator == "R2")
        .unwrap();
    close(part.at.x, 128.0);
    close(part.at.y, -110.0);
    close(part.rotation_deg, 30.0);
    let sizes: Vec<(f64, f64)> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            board_model::CopperItem::Pad { size_x, size_y, .. } => Some((*size_x, *size_y)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes.len(), 15);
    for (x, y) in sizes {
        close(x, 1.0);
        close(y, 0.6);
    }
}

/// The text of one element with all that it holds.
fn element<'a>(xml: &'a str, name: &str) -> &'a str {
    let from = xml.find(&format!("<{name} ")).unwrap();
    let end = format!("</{name}>");
    let to = xml[from..].find(&end).unwrap() + from + end.len();
    &xml[from..to]
}

#[test]
fn a_dictionary_keeps_its_own_unit() {
    let mm = text("k10-drawings.C.mm");
    let inch = text("k10-drawings.C.in");
    let expected = read(&mm);
    let mut mixed = mm.clone();
    for name in ["DictionaryLineDesc", "DictionaryStandard", "DictionaryUser"] {
        mixed = mixed.replacen(element(&mm, name), element(&inch, name), 1);
        assert!(mixed.contains(&format!("<{name} units=\"INCH\">")));
        same(name, &expected.board, &read(&mixed).board);
    }
    assert!(mixed.contains("<CadHeader units=\"MILLIMETER\">"));
}

#[test]
fn a_unit_that_is_missing_unknown_or_contradicted_is_refused() {
    let inch = text("k10-drawings.C.in");
    let refused = |xml: String, why: &str| {
        let error = Ipc2581.read(xml.as_bytes()).unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    };
    for name in [
        "CadHeader",
        "DictionaryLineDesc",
        "DictionaryStandard",
        "DictionaryUser",
    ] {
        let stated = format!("<{name} units=\"INCH\">");
        assert!(inch.contains(&stated), "{name}");
        let xml = |new: &str| inch.replacen(&stated, &format!("<{name}{new}>"), 1);
        refused(xml(""), &format!("{name} states no units"));
        refused(xml(" units=\"MICRON\""), "unsupported units MICRON");
        refused(xml(" units=\"\""), "unsupported units");
    }
    refused(
        inch.replacen(
            "<CadHeader units=\"INCH\">",
            "<CadHeader units=\"MILLIMETER\"/><CadHeader units=\"INCH\">",
            1,
        ),
        "two different units",
    );
}

#[test]
fn a_size_past_the_limit_after_conversion_is_refused() {
    let inch = text("k10-drawings.C.in");
    let corner = "<PolyBegin x=\"6.299213\" y=\"-5.511811\"/>";
    assert!(inch.contains(corner));
    // 4000 inches are 101,600 mm. The number itself is within the limit.
    for x in ["4000.0", "1e300", "NaN"] {
        let xml = inch.replace(corner, &format!("<PolyBegin x=\"{x}\" y=\"-5.511811\"/>"));
        let error = Ipc2581.read(xml.as_bytes()).unwrap_err().to_string();
        assert!(error.contains("number outside limits"), "{error}");
    }
}
