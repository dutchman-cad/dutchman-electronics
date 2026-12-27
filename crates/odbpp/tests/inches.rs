//! Each export in inches (`tests/inches/README.txt`) gives the board of its twin in millimeters:
//! the same objects, names, and nets, and every length within 0.001 mm. KiCad does not always write
//! the parts of a board in one order (`k10-model-placements`), so the order is not compared.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Board, Contour, CopperItem, Graphic, ReadError, ReadOutcome, Segment};
use odbpp::{read_job, Tree, Units, INFO_PATH, MATRIX_PATH};
use std::fmt::Debug;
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

/// Each export in inches, and the folder of its twin.
const PAIRS: [(&str, &str); 11] = [
    ("k10-four-layer-stackup", "boards"),
    ("k10-model-placements", "boards"),
    ("k10-one-track-arc-via", "boards"),
    ("k10-one-zone", "boards"),
    ("k10-outline-shapes", "boards"),
    ("k10-oval-drills", "cases"),
    ("k10-pad-corners", "cases"),
    ("k10-pad-shapes-turned", "cases"),
    ("k10-part-marks", "cases"),
    ("k10-silkscreen", "boards"),
    ("k10-via-tenting-spans", "boards"),
];

fn read(folder: &str, board: &str) -> (Units, ReadOutcome) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(folder)
        .join(board);
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH)).unwrap(),
        &std::fs::read(root.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    (job.info.units, job.read(&Folder(root)).unwrap())
}

/// A poured shape has corners less than 0.001 mm apart, which six decimals of an inch write as one
/// point: such sides go from both boards.
fn without_specks(board: &mut Board) {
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
}

/// The words and the numbers of a board's `Debug` text, in order. Each number has the name of its
/// field, or of the last field before it.
fn parts(board: &impl Debug) -> (String, Vec<(String, f64)>) {
    let text = format!("{board:?}");
    let (mut words, mut numbers) = (String::new(), Vec::new());
    let mut field = String::new();
    let mut quoted = false;
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))
            .unwrap_or(rest.len());
        let (token, after) = rest.split_at(end);
        match token.parse::<f64>() {
            Ok(n) if !quoted => numbers.push((field.clone(), n)),
            _ => {
                if !quoted && after.starts_with(':') {
                    field = token.to_string();
                }
                words.push_str(token);
            }
        }
        let mut others = after.chars();
        if let Some(c) = others.next() {
            quoted ^= c == '"';
            words.push(c);
        }
        rest = others.as_str();
    }
    (words, numbers)
}

/// Whether two numbers of the field `name` are the same. An angle worked out from points that are
/// each 0.00002 mm off is off by a hundredth of a degree where the arc is 0.1 mm wide.
fn same(name: &str, a: f64, b: f64) -> bool {
    if name.ends_with("deg") {
        let turn = (a - b).rem_euclid(360.0);
        return turn.min(360.0 - turn) < 0.03;
    }
    (a - b).abs() < 0.001
}

/// Whether two things have the same words and the same numbers.
fn alike(a: &impl Debug, b: &impl Debug) -> bool {
    let ((words_a, numbers_a), (words_b, numbers_b)) = (parts(a), parts(b));
    words_a == words_b
        && numbers_a.len() == numbers_b.len()
        && numbers_a
            .iter()
            .zip(&numbers_b)
            .all(|((field, x), (_, y))| same(field, *x, *y))
}

/// Puts `items` in the order of `others`. What has no match comes last, for the comparison to find.
fn put_in_order_of<T: Debug>(items: &mut Vec<T>, others: &[T]) {
    let mut left = std::mem::take(items);
    for other in others {
        if let Some(at) = left.iter().position(|item| alike(item, other)) {
            items.push(left.remove(at));
        }
    }
    items.append(&mut left);
}

#[test]
fn an_export_in_inches_is_the_board_of_its_twin() {
    for (name, folder) in PAIRS {
        let (units, inches) = read("inches", name);
        assert_eq!(units, Units::Inch, "{name}");
        let (units, millimeters) = read(folder, name);
        assert_eq!(units, Units::Mm, "{name}");
        let [mut a, mut b] = [inches.board, millimeters.board];
        without_specks(&mut a);
        without_specks(&mut b);
        put_in_order_of(&mut a.copper, &b.copper);
        put_in_order_of(&mut a.components, &b.components);
        put_in_order_of(&mut a.mask_openings, &b.mask_openings);
        put_in_order_of(&mut a.graphics, &b.graphics);
        let ((words_a, numbers_a), (words_b, numbers_b)) = (parts(&a), parts(&b));
        assert_eq!(words_a, words_b, "{name}");
        assert_eq!(numbers_a.len(), numbers_b.len(), "{name}");
        assert!(numbers_a.len() > 20, "{name}: {}", numbers_a.len());
        for ((field, x), (_, y)) in numbers_a.iter().zip(&numbers_b) {
            assert!(same(field, *x, *y), "{name}: {field}: {x} and {y}");
        }
        // Nothing is left out of one that is not left out of the other. A symbol's name holds its
        // size in the job's own unit, so the names are not compared, only the count before them.
        let said = |notes: &[board_model::Note]| -> Vec<String> {
            let named = "that is not understood (";
            let without_names = |m: &str| match m.split_once(named) {
                Some((said, names)) => format!("{said}{named}{} names", names.split(", ").count()),
                None => m.to_string(),
            };
            notes.iter().map(|n| without_names(&n.message)).collect()
        };
        assert_eq!(said(&inches.notes), said(&millimeters.notes), "{name}");
    }
}

/// The comparison above sees a difference: numbers, words, and angles.
#[test]
fn the_comparison_finds_a_moved_object() {
    let (_, read) = read("inches", "k10-one-track-arc-via");
    let mut moved = read.board.clone();
    let track = moved.copper.iter_mut().find_map(|c| match c {
        CopperItem::Track { to, .. } => Some(to),
        _ => None,
    });
    track.unwrap().x += 0.002;
    let ((words_a, a), (words_b, b)) = (parts(&read.board), parts(&moved));
    assert_eq!(words_a, words_b);
    let off = a.iter().zip(&b).filter(|((f, x), (_, y))| !same(f, *x, *y));
    assert_eq!(off.count(), 1);
    assert!(same("rotation_deg", 359.999, 0.0) && !same("rotation_deg", 359.0, 0.0));
}

/// The numbers of the source board (`k10-one-track-arc-via.README.txt`), read from inches.
#[test]
fn inches_give_the_numbers_of_the_source_board() {
    let (_, read) = read("inches", "k10-one-track-arc-via");
    let near = |a: f64, b: f64| (a - b).abs() < 0.001;
    let board = read.board;
    assert!(near(board.thickness.unwrap(), 1.6));
    assert!(board.copper.iter().any(|c| matches!(c,
        CopperItem::Track { from, to, width, .. }
            if near(from.x, 110.0) && near(from.y, -110.0) && near(to.x, 120.0) && near(*width, 0.5))));
    assert!(board.copper.iter().any(|c| matches!(c,
        CopperItem::TrackArc { center, radius, width, .. }
            if near(center.x, 130.0) && near(center.y, -115.0) && near(*radius, 5.0) && near(*width, 0.3))));
    assert!(board.copper.iter().any(|c| matches!(c,
        CopperItem::Via { at, diameter, drill, .. }
            if near(at.x, 140.0) && near(at.y, -120.0) && near(*diameter, 0.8) && near(*drill, 0.4))));
}
