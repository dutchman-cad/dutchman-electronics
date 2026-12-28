//! The silkscreen and drawing layers of our own Gerber files cover the same ink as lines, arcs,
//! and areas as they did as areas alone.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::path::{Path as FilePath, PathBuf};

use board_model::Point;

use super::*;

/// How far, in mm, the two may lie apart along an edge: the tolerance of this repository.
const TOLERANCE: f64 = 0.001;

/// The Gerber files under a folder of tests.
fn gerbers(folder: &FilePath, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            gerbers(&path, found);
        } else {
            // Our Gerber files start with a `%` command; no other file of the tests does.
            let bytes = std::fs::read(&path).unwrap();
            if bytes.starts_with(b"%") && bytes.windows(4).any(|w| w == b"%FSL") {
                found.push(path);
            }
        }
    }
}

/// What a layer covers as a design file has it: each line and arc with its width, here as a
/// round pen moved along short chords, and each area. Also the number of lines and arcs.
fn ink(objects: &[Object]) -> (Vec<Area>, usize) {
    let mut graphics = Vec::new();
    let mut areas = Vec::new();
    let mut lines = 0;
    for piece in apart(objects, &mut Kept::default()).unwrap() {
        match piece {
            Piece::Line { segment, width, .. } => {
                lines += 1;
                draw(&mut graphics, 0, segment, width, None);
            }
            Piece::Fill { areas: more, .. } => areas.extend(more),
        }
    }
    for graphic in graphics {
        let Graphic::Path { contour, width, .. } = graphic else {
            panic!("{graphic:?}");
        };
        // A path does not jump: each segment starts where the one before it ended.
        for pair in contour.segments.windows(2) {
            let gap = shape::dist(shape::ends(&pair[0]).1, shape::ends(&pair[1]).0);
            assert!(gap <= TOLERANCE, "{gap}: {pair:?}");
        }
        for segment in contour.segments {
            for chord in course(vec![segment]).windows(2) {
                let pen = shape::stadium(chord[0], chord[1], width / 2.0);
                areas.push(Area::solid(pen));
            }
        }
    }
    (areas, lines)
}

/// The points along segments that go on from each other, with the end of the last one.
fn course(segments: Vec<Segment>) -> Vec<Point> {
    let end = segments.last().map(|s| shape::ends(s).1);
    let mut points = shape::flatten(&Contour { segments });
    points.extend(end);
    points
}

fn union(areas: &[Area]) -> Vec<Area> {
    let parts: Vec<(bool, &Area)> = areas.iter().map(|a| (true, a)).collect();
    shape::render(&parts).unwrap()
}

/// The pieces of `one` outside `two` that are more than a sliver along an edge.
fn beyond(one: &[Area], two: &[Area]) -> Vec<Area> {
    let two: Vec<&Area> = two.iter().collect();
    let edge = |c: &Contour| -> f64 {
        let points = course(c.segments.clone());
        points.windows(2).map(|w| shape::dist(w[0], w[1])).sum()
    };
    shape::subtract(one, &two)
        .unwrap()
        .into_iter()
        .filter(|a| {
            let edges = edge(&a.outer) + a.holes.iter().map(edge).sum::<f64>();
            size(std::slice::from_ref(a)) > edges * TOLERANCE
        })
        .collect()
}

#[test]
fn lines_arcs_and_areas_cover_what_the_areas_covered() {
    let mut files = Vec::new();
    let tests = FilePath::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    gerbers(&tests, &mut files);
    let (mut compared, mut lines) = (0, 0);
    for path in files {
        let file = crate::layer::read(&std::fs::read(&path).unwrap()).unwrap();
        let function = file.function.as_deref().unwrap_or_default();
        // Copper stays as it is, and is large.
        if function.first().is_some_and(|f| f == "Copper") {
            continue;
        }
        let before = union(&image(&file.objects).unwrap());
        let (after, found) = ink(&file.objects);
        let after = union(&after);
        let lost = beyond(&before, &after);
        let gained = beyond(&after, &before);
        assert!(lost.is_empty(), "{}: lost {lost:?}", path.display());
        assert!(gained.is_empty(), "{}: gained {gained:?}", path.display());
        compared += 1;
        lines += found;
    }
    assert!(
        compared > 20 && lines > 100,
        "{compared} files, {lines} lines"
    );
}

/// Many short draws become one path: each only looks at the end of the path before it.
#[test]
fn many_short_draws_are_one_path() {
    let mut graphics = Vec::new();
    for i in 0..200_000 {
        let at = |i: i32| shape::pt(f64::from(i) * 0.01, 0.0);
        let segment = Segment::Line {
            from: at(i),
            to: at(i + 1),
        };
        draw(&mut graphics, 0, segment, 0.1, None);
    }
    assert_eq!(graphics.len(), 1);
}

/// A drawing copies the name of its part, so a part with a very long name has none tied to it.
#[test]
fn a_very_long_part_name_is_not_tied_to() {
    let long = "R".repeat(MAX_OWNER_NAME + 1);
    let at = Bounds {
        min: Point { x: 0.0, y: 0.0 },
        max: Point { x: 1.0, y: 1.0 },
    };
    let made = BTreeMap::from([
        (long.clone(), (Side::Top, at)),
        ("R1".into(), (Side::Top, at)),
    ]);
    let board = Board {
        components: crate::component::from_pads(&made),
        ..Board::default()
    };
    let parts = parts_by_name(&board);
    assert!(parts.contains_key("R1") && !parts.contains_key(&long));
}
