//! Part bodies without a model file (an outline with a height, or a ball) reach KiCad as STEP
//! files that we make. The boards are those of `altium-pcbdoc`; the numbers are those of its
//! `tests/boards/README.txt`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use std::collections::BTreeMap;

use board_model as b;
use board_model::InputFormat;
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_kicad::ModelFile;

/// The tolerance of a test board's numbers, in mm.
const TOLERANCE: f64 = 0.001;

fn board(name: &str) -> b::ReadOutcome {
    let path = format!(
        "{}/../altium-pcbdoc/tests/boards/{name}.PcbDoc",
        env!("CARGO_MANIFEST_DIR")
    );
    altium_pcbdoc::Altium
        .read(&std::fs::read(path).unwrap())
        .unwrap()
}

fn written(read: &b::ReadOutcome) -> (b::ReadOutcome, Vec<ModelFile>, Vec<Note>) {
    let document = board_neutral::convert_read_with_bodies(read, &Budget::default()).unwrap();
    let (encoded, files) =
        dutchman_board_format_kicad::encode_with_models(&document, &Budget::default(), false)
            .unwrap();
    let mut notes = document.notes;
    notes.extend(encoded.notes);
    let back = kicad_pcb::KiCad.read(&encoded.bytes).unwrap();
    (back, files, notes)
}

fn part<'a>(read: &'a b::ReadOutcome, designator: &str) -> &'a b::Placement {
    let found = read
        .board
        .components
        .iter()
        .find(|c| c.designator == designator);
    found.unwrap()
}

/// The file that a model of the written board links.
fn linked<'a>(model: &b::ModelRef, files: &'a [ModelFile]) -> &'a str {
    let b::ModelSource::External { file, .. } = &model.source else {
        panic!("{model:?}");
    };
    let found = files.iter().find(|f| file.ends_with(&f.path));
    std::str::from_utf8(&found.unwrap().bytes).unwrap()
}

/// The points of the vertices of a STEP file of ours.
fn vertices(step: &str) -> Vec<[f64; 3]> {
    let entities: BTreeMap<&str, &str> = step
        .lines()
        .filter_map(|line| line.strip_suffix(';')?.split_once('='))
        .collect();
    entities
        .values()
        .filter_map(|e| e.strip_prefix("VERTEX_POINT('',")?.strip_suffix(')'))
        .map(|id| {
            let numbers = entities[id]
                .strip_prefix("CARTESIAN_POINT('',(")
                .and_then(|p| p.strip_suffix("))"))
                .unwrap();
            let p: Vec<f64> = numbers.split(',').map(|n| n.parse().unwrap()).collect();
            [p[0], p[1], p[2]]
        })
        .collect()
}

/// The box of a model's vertices from its part's place, seen from the top: x and y from the
/// part's center, and z up from the top face (down from the bottom face for a bottom part).
/// Turns about Z only.
fn placed_box(part: &b::Placement, model: &b::ModelRef, files: &[ModelFile]) -> [f64; 6] {
    assert_eq!(&model.rotation_deg[..2], &[0.0, 0.0]);
    let (ms, mc) = model.rotation_deg[2].to_radians().sin_cos();
    let (ps, pc) = part.rotation_deg.to_radians().sin_cos();
    let flip = match part.side {
        b::Side::Top => 1.0,
        b::Side::Bottom => -1.0,
    };
    let mut found = [f64::MAX, f64::MIN, f64::MAX, f64::MIN, f64::MAX, f64::MIN];
    for [x, y, z] in vertices(linked(model, files)) {
        let (x, y) = (mc * x - ms * y, ms * x + mc * y);
        let [x, y, z] = [
            x + model.offset[0],
            y + model.offset[1],
            z + model.offset[2],
        ];
        // The part's frame: flipped about its X axis on the bottom, then turned about Z.
        let (y, z) = (y * flip, z * flip);
        let at = [pc * x - ps * y, ps * x + pc * y, z];
        for (i, v) in at.into_iter().enumerate() {
            found[2 * i] = found[2 * i].min(v);
            found[2 * i + 1] = found[2 * i + 1].max(v);
        }
    }
    found
}

fn near(got: &[f64], want: &[f64]) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < TOLERANCE, "{got:?} for {want:?}");
    }
}

fn about_bodies(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| n.message.contains("3D shape"))
        .collect()
}

#[test]
fn an_extruded_body_stands_where_the_board_has_it() {
    // The lopsided outline, on top, flipped, and flipped and turned.
    for (name, want) in [
        (
            "one-offset-extruded-resistor",
            [0.0, 1.6, -0.4, 0.4, 0.0, 0.45],
        ),
        (
            "one-bottom-extruded-resistor",
            [-1.6, 0.0, -0.4, 0.4, -0.45, 0.0],
        ),
        (
            "one-bottom-rotated-extruded-resistor",
            [-0.4, 0.4, 0.0, 1.6, -0.45, 0.0],
        ),
    ] {
        let (back, files, notes) = written(&board(name));
        assert_eq!(files.len(), 1, "{name}");
        let r1 = part(&back, "R1");
        let [model] = r1.models.as_slice() else {
            panic!("{name}: {:?}", r1.models);
        };
        near(&placed_box(r1, model, &files), &want);
        assert!(about_bodies(&notes).is_empty(), "{name}: {notes:?}");
    }
}

#[test]
fn every_body_of_a_part_is_written_with_its_color() {
    let (back, files, notes) = written(&board("body-two-extruded"));
    assert_eq!(files.len(), 2);
    let r1 = part(&back, "R1");
    let [main, second] = r1.models.as_slice() else {
        panic!("{:?}", r1.models);
    };
    near(
        &placed_box(r1, main, &files),
        &[-0.8, 0.8, -0.4, 0.4, 0.0, 0.45],
    );
    near(
        &placed_box(r1, second, &files),
        &[-0.4, 0.4, -0.2, 0.2, 0.45, 0.75],
    );
    // 128, 128, 128 and 0, 160, 224 of 255.
    assert!(linked(main, &files).contains("COLOUR_RGB('',0.501960784,0.501960784,0.501960784)"));
    assert!(linked(second, &files).contains("COLOUR_RGB('',0.,0.62745098,0.878431373)"));
    assert!(about_bodies(&notes).is_empty(), "{notes:?}");
}

#[test]
fn a_body_that_is_partly_see_through_keeps_its_opacity() {
    // README.txt: R1's extruded body is 32, 128, 224 at opacity 0.5, the box of one-resistor,
    // 1.6 by 0.8 and 0.45 tall.
    let source = board("one-colored-body-resistor");
    let text = board_text(&source);
    assert!(text.contains(".step\" (opacity 0.5) (offset"), "{text}");
    let (back, files, notes) = written(&source);
    let r1 = part(&back, "R1");
    let [model] = r1.models.as_slice() else {
        panic!("{:?}", r1.models);
    };
    near(
        &placed_box(r1, model, &files),
        &[-0.8, 0.8, -0.4, 0.4, 0.0, 0.45],
    );
    assert!(linked(model, &files).contains("COLOUR_RGB('',0.125490196,0.501960784,0.878431373)"));
    assert_eq!(model.opacity, Some(0.5));
    assert!(
        !notes.iter().any(|n| n.message.contains("opacity")),
        "{notes:?}"
    );
}

#[test]
fn a_cylinder_and_a_ball_are_solids_at_the_center_of_the_part() {
    // Radius 0.5: a cylinder 1 tall on the top face, and a ball centered on it. The files state
    // the radius as 19.685mil, which is 0.499999 mm.
    for (name, surface, height) in [
        ("body-cylinder", "CYLINDRICAL_SURFACE", 1.0),
        ("body-sphere", "SPHERICAL_SURFACE", 0.0),
    ] {
        let (back, files, notes) = written(&board(name));
        assert_eq!(files.len(), 1, "{name}");
        let r1 = part(&back, "R1");
        let [model] = r1.models.as_slice() else {
            panic!("{name}: {:?}", r1.models);
        };
        let step = linked(model, &files);
        assert!(
            step.contains(surface) && step.contains(",0.499999)"),
            "{step}"
        );
        assert!(step.contains("STYLED_ITEM"), "{step}");
        near(&model.offset, &[0.0, 0.0, 0.0]);
        let z = vertices(step).iter().fold(0.0_f64, |top, p| top.max(p[2]));
        near(&[z], &[height]);
        assert!(about_bodies(&notes).is_empty(), "{name}: {notes:?}");
    }
}

#[test]
fn tilted_cylinders_keep_their_turns() {
    for name in [
        "body-cylinder-rotx",
        "body-cylinder-roty",
        "body-cylinder-tilt-turn",
        "body-cylinder-bottom-tilt-turn",
        "body-cylinder-tilt-45",
    ] {
        let source = board(name);
        let (back, files, notes) = written(&source);
        let want = &part(&source, "R1").models;
        let got = &part(&back, "R1").models;
        assert!(!files.is_empty(), "{name}");
        assert_eq!(got.len(), want.len(), "{name}");
        for (got, want) in got.iter().zip(want) {
            // The circle of a tilted cylinder stands at the origin already.
            near(&got.offset, &want.offset);
            near(&turns(got.rotation_deg), &turns(want.rotation_deg));
        }
        assert!(about_bodies(&notes).is_empty(), "{name}: {notes:?}");
    }
}

/// The columns of the turns about X, then Y, then Z: the directions of the three axes.
fn turns([rx, ry, rz]: [f64; 3]) -> [f64; 9] {
    let [(a, d), (b, e), (c, f)] = [rx, ry, rz].map(|v| v.to_radians().sin_cos());
    [
        f * e,
        c * e,
        -b,
        f * b * a - c * d,
        c * b * a + f * d,
        e * a,
        f * b * d + c * a,
        c * b * d - f * a,
        e * d,
    ]
}

fn square(x: f64, y: f64, side: f64) -> b::Contour {
    let corners = [(x, y), (x + side, y), (x + side, y + side), (x, y + side)];
    let segments = (0..4)
        .map(|i| {
            let (from, to) = (corners[i], corners[(i + 1) % 4]);
            b::Segment::Line {
                from: b::Point {
                    x: from.0,
                    y: from.1,
                },
                to: b::Point { x: to.0, y: to.1 },
            }
        })
        .collect();
    b::Contour { segments }
}

fn extruded(outline: b::Contour, standoff: f64, height: f64) -> b::ModelSource {
    b::ModelSource::Extruded {
        outline,
        standoff,
        height,
    }
}

/// `one-offset-extruded-resistor` with these bodies in place of R1's, one part for each list.
fn with_bodies(parts: Vec<Vec<b::ModelSource>>) -> b::ReadOutcome {
    let mut read = board("one-offset-extruded-resistor");
    let r1 = read.board.components[0].clone();
    read.board.components = parts
        .into_iter()
        .enumerate()
        .map(|(i, sources)| {
            let mut part = r1.clone();
            part.designator = format!("X{i}");
            part.models = sources
                .into_iter()
                .map(|source| {
                    let mut model = r1.models[0].clone();
                    model.source = source;
                    model
                })
                .collect();
            part
        })
        .collect();
    read
}

#[test]
fn equal_shapes_share_one_file() {
    // The same square at two places and two heights above the board, and another size.
    let read = with_bodies(vec![
        vec![extruded(square(0.0, 0.0, 1.0), 0.0, 0.5)],
        vec![extruded(square(2.0, -3.0, 1.0), 0.25, 0.75)],
        vec![extruded(square(0.0, 0.0, 2.0), 0.0, 0.5)],
    ]);
    let (back, files, _) = written(&read);
    assert_eq!(files.len(), 2);
    let boxes: Vec<[f64; 6]> = (0..3)
        .map(|i| {
            let part = part(&back, &format!("X{i}"));
            placed_box(part, &part.models[0], &files)
        })
        .collect();
    near(&boxes[0], &[0.0, 1.0, 0.0, 1.0, 0.0, 0.5]);
    near(&boxes[1], &[2.0, 3.0, -3.0, -2.0, 0.25, 0.75]);
    near(&boxes[2], &[0.0, 2.0, 0.0, 2.0, 0.0, 0.5]);
}

#[test]
fn a_broken_outline_has_a_note_and_the_rest_is_written() {
    let bow = b::Contour {
        segments: [
            ((0.0, 0.0), (1.0, 1.0)),
            ((1.0, 1.0), (1.0, 0.0)),
            ((1.0, 0.0), (0.0, 1.0)),
            ((0.0, 1.0), (0.0, 0.0)),
        ]
        .into_iter()
        .map(|((ax, ay), (bx, by))| b::Segment::Line {
            from: b::Point { x: ax, y: ay },
            to: b::Point { x: bx, y: by },
        })
        .collect(),
    };
    let read = with_bodies(vec![
        vec![extruded(bow, 0.0, 0.5)],
        vec![extruded(b::Contour::default(), 0.0, 0.5)],
        // No height.
        vec![extruded(square(0.0, 0.0, 1.0), 0.5, 0.5)],
        vec![extruded(square(f64::NAN, 0.0, 1.0), 0.0, 0.5)],
        vec![extruded(square(0.0, 0.0, 1.0), 0.0, 0.5)],
    ]);
    let (back, files, notes) = written(&read);
    assert_eq!(files.len(), 1);
    assert_eq!(part(&back, "X4").models.len(), 1);
    for i in 0..4 {
        assert!(part(&back, &format!("X{i}")).models.is_empty(), "{i}");
        let path = format!("/components/{i}");
        assert!(
            about_bodies(&notes)
                .iter()
                .any(|n| n.field_paths.iter().any(|p| p == &path)),
            "{i}: {notes:?}"
        );
    }
}

#[test]
fn what_is_generated_is_bounded() {
    // One more shape than we make files for.
    let many = (0..2049_u32)
        .map(|i| {
            vec![extruded(
                square(0.0, 0.0, 1.0 + f64::from(i) * 0.001),
                0.0,
                0.5,
            )]
        })
        .collect();
    let (_, files, notes) = written(&with_bodies(many));
    assert_eq!(files.len(), 2048);
    assert_eq!(about_bodies(&notes).len(), 1);

    // An outline of more pieces than we take.
    let long = b::Contour {
        segments: vec![square(0.0, 0.0, 1.0).segments.remove(0); 1025],
    };
    let (_, files, notes) = written(&with_bodies(vec![vec![extruded(long, 0.0, 0.5)]]));
    assert!(files.is_empty());
    assert!(
        about_bodies(&notes)[0].message.contains("at most"),
        "{notes:?}"
    );
}

#[test]
fn a_document_for_another_target_has_no_made_files() {
    let document = board_neutral::convert_read(&board("one-offset-extruded-resistor")).unwrap();
    assert!(document.resources.is_empty());
    assert_eq!(about_bodies(&document.notes).len(), 1);
}

/// The KiCad board and its files, as text.
fn board_text(read: &b::ReadOutcome) -> String {
    let document = board_neutral::convert_read_with_bodies(read, &Budget::default()).unwrap();
    let (encoded, _) =
        dutchman_board_format_kicad::encode_with_models(&document, &Budget::default(), false)
            .unwrap();
    String::from_utf8(encoded.bytes).unwrap()
}

/// The box of a body of no part from the board's origin, seen from the top: z up from the top
/// face. Turns about Z only.
fn free_box(model: &b::ModelRef, files: &[ModelFile]) -> [f64; 6] {
    assert_eq!(&model.rotation_deg[..2], &[0.0, 0.0]);
    let (s, c) = model.rotation_deg[2].to_radians().sin_cos();
    let mut found = [f64::MAX, f64::MIN, f64::MAX, f64::MIN, f64::MAX, f64::MIN];
    for [x, y, z] in vertices(linked(model, files)) {
        let at = [
            c * x - s * y + model.offset[0],
            s * x + c * y + model.offset[1],
            z + model.offset[2],
        ];
        for (i, v) in at.into_iter().enumerate() {
            found[2 * i] = found[2 * i].min(v);
            found[2 * i + 1] = found[2 * i + 1].max(v);
        }
    }
    found
}

fn about_free(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| n.message.contains("belong"))
        .filter(|n| n.field_paths.iter().any(|p| p.starts_with("/free_models")))
        .collect()
}

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> b::Contour {
    let mut contour = square(x, y, 1.0);
    for segment in &mut contour.segments {
        if let b::Segment::Line { from, to } = segment {
            for p in [from, to] {
                p.x = x + (p.x - x) * width;
                p.y = y + (p.y - y) * height;
            }
        }
    }
    contour
}

/// `one-offset-extruded-resistor` with no body on R1 and these bodies of no part.
fn with_free(sources: Vec<b::ModelSource>) -> b::ReadOutcome {
    let mut read = board("one-offset-extruded-resistor");
    let model = read.board.components[0].models.remove(0);
    read.board.free_models = sources
        .into_iter()
        .map(|source| b::ModelRef {
            source,
            ..model.clone()
        })
        .collect();
    read
}

#[test]
fn a_body_of_no_part_is_written_on_a_stand_in() {
    // README.txt: the rounded slot, box (28, 13) to (38, 17), standoff 0, height 0.508. Its
    // ends are half circles of radius 2, so its corners run from x 30 to 36.
    let source = board("arc-region");
    let (back, files, notes) = written(&source);
    assert_eq!(files.len(), 1);
    let [model] = back.board.free_models.as_slice() else {
        panic!("{:?}", back.board.free_models);
    };
    let [x0, x1, y0, y1, z0, z1] = free_box(model, &files);
    near(
        &[(x0 + x1) / 2.0, y0, y1, z0, z1],
        &[33.0, 13.0, 17.0, 0.0, 0.508],
    );
    assert!(linked(model, &files).contains("CYLINDRICAL_SURFACE"));
    // The stand-in is no part.
    assert_eq!(back.board.components.len(), source.board.components.len());
    let text = board_text(&source);
    assert!(text.contains("bodies_of_no_part"), "{text}");
    assert!(text.contains("(attr board_only exclude_from_pos_files exclude_from_bom)"));
    assert!(text.contains("free-bodies-0") && !text.contains("(hide yes) (offset"));
    let [note] = about_free(&notes)[..] else {
        panic!("{notes:?}");
    };
    assert!(note.message.contains("case: 1."), "{note:?}");
    assert!(!note.message.contains("Hidden"), "{note:?}");
}

#[test]
fn a_board_with_only_bodies_of_no_part_keeps_their_side_height_and_turn() {
    let mut read = with_free(vec![
        // Above the board, and wholly below its top face.
        extruded(square(3.0, 4.0, 1.0), 0.0, 0.5),
        extruded(square(10.0, 20.0, 1.0), -2.0, -1.6),
        extruded(rectangle(0.0, 0.0, 2.0, 1.0), 0.25, 1.25),
    ]);
    read.board.free_models[2].rotation_deg = [0.0, 0.0, 90.0];
    read.board.free_models[2].offset = [5.0, 6.0, 0.0];
    read.board.components.clear();
    read.board.copper.clear();
    let (back, files, notes) = written(&read);
    assert!(
        back.board.components.is_empty(),
        "{:?}",
        back.board.components
    );
    let want = [
        [3.0, 4.0, 4.0, 5.0, 0.0, 0.5],
        [10.0, 11.0, 20.0, 21.0, -2.0, -1.6],
        [4.0, 5.0, 6.0, 8.0, 0.25, 1.25],
    ];
    assert_eq!(back.board.free_models.len(), want.len());
    for (model, want) in back.board.free_models.iter().zip(&want) {
        near(&free_box(model, &files), want);
    }
    let [note] = about_free(&notes)[..] else {
        panic!("{notes:?}");
    };
    assert!(note.message.contains("case: 3."), "{note:?}");
}

#[test]
fn a_see_through_body_of_no_part_stays_hidden() {
    let mut read = with_free(vec![extruded(square(3.0, 4.0, 1.0), 0.0, 0.5)]);
    read.board.free_models[0].opacity = Some(0.0);
    let (back, files, notes) = written(&read);
    assert_eq!(files.len(), 1);
    let text = board_text(&read);
    assert!(text.contains(".step\" (hide yes) (offset"), "{text}");
    // Our reader omits a hidden model, as KiCad does not show it.
    assert!(back.board.free_models.is_empty());
    let [note] = about_free(&notes)[..] else {
        panic!("{notes:?}");
    };
    assert!(note.message.contains("fully see-through: 1."), "{note:?}");
}

#[test]
fn a_broken_body_of_no_part_has_a_note_and_the_rest_is_written() {
    let read = with_free(vec![
        extruded(b::Contour::default(), 0.0, 0.5),
        extruded(square(3.0, 4.0, 1.0), 0.0, 0.5),
    ]);
    let (back, files, notes) = written(&read);
    assert_eq!(files.len(), 1);
    assert_eq!(back.board.free_models.len(), 1);
    assert!(about_free(&notes)
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p == "/free_models/0")));
}

#[test]
fn a_stand_in_holds_as_many_bodies_as_one_part() {
    let many = (0..65)
        .map(|i| extruded(square(f64::from(i), 0.0, 1.0), 0.0, 0.5))
        .collect();
    let mut read = with_free(many);
    // A part that has the stand-in's name keeps it.
    read.board.components[0].designator = "free-bodies-0".into();
    let (back, files, notes) = written(&read);
    assert_eq!(files.len(), 1);
    assert_eq!(back.board.free_models.len(), 65);
    let [note] = about_free(&notes)[..] else {
        panic!("{notes:?}");
    };
    assert!(note.message.contains("case: 65."), "{note:?}");
    let text = board_text(&read);
    assert!(text.contains("free-bodies-1"), "{text}");
}

#[test]
fn another_target_has_one_note_for_the_bodies_of_no_part() {
    let document = board_neutral::convert_read(&board("arc-region")).unwrap();
    assert!(document.resources.is_empty());
    assert!(document
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p == "/free_models")));
}
