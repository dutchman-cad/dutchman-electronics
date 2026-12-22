//! The parts' 3D models reach KiCad as STEP files beside the board. The board is `k10-model-placements` of the KiCad
//! reader, whose model is a link to a file it does not hold; we give its parts a file of our own
//! bytes instead. The numbers are those of `model-placements.README.txt`: where KiCad's own
//! export puts each model.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model as b;
use board_model::InputFormat;
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_kicad::ModelFile;

/// Not a real solid: the writer and the reader keep the bytes as they are.
const STEP: &[u8] = b"ISO-10303-21;\nDATA;\n#1=BOX;\nENDSEC;\nEND-ISO-10303-21;\n";

type M = [[f64; 3]; 3];

fn mul(a: &M, o: &M) -> M {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * o[k][j]).sum()))
}

fn turn(axis: usize, degrees: f64) -> M {
    let (s, c) = degrees.to_radians().sin_cos();
    match axis {
        0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

fn axis_angle(a: [f64; 3], t: f64) -> M {
    let (s, c) = t.sin_cos();
    let u = 1.0 - c;
    let cross = [[0.0, -a[2], a[1]], [a[2], 0.0, -a[0]], [-a[1], a[0], 0.0]];
    [0, 1, 2].map(|i| {
        [0, 1, 2].map(|j| if i == j { c } else { 0.0 } + a[i] * a[j] * u + cross[i][j] * s)
    })
}

fn own(model: &b::ModelRef) -> M {
    let [x, y, z] = model.rotation_deg;
    mul(&turn(2, z), &mul(&turn(1, y), &turn(0, x)))
}

/// The turn and the offset of a part's model in board directions: the part's frame is turned
/// about Z, and a bottom part's is then flipped about its own X axis.
fn in_board(part: &b::Placement) -> (M, [f64; 3]) {
    let flip = match part.side {
        b::Side::Top => turn(0, 0.0),
        b::Side::Bottom => turn(0, 180.0),
    };
    let frame = mul(&turn(2, part.rotation_deg), &flip);
    let model = &part.models[0];
    let offset = [0, 1, 2].map(|i| (0..3).map(|k| frame[i][k] * model.offset[k]).sum());
    (mul(&frame, &own(model)), offset)
}

fn close(a: &M, o: &M) -> bool {
    (0..3).all(|i| (0..3).all(|j| (a[i][j] - o[i][j]).abs() < 1e-6))
}

fn source() -> b::ReadOutcome {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../kicad-pcb/tests/boards/k10-model-placements.kicad_pcb"
    );
    let mut read = kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap();
    for part in &mut read.board.components {
        part.models[0].source = b::ModelSource::Embedded { id: "a".into() };
    }
    read.models = vec![file("a", "box.step", STEP)];
    read
}

fn file(id: &str, name: &str, bytes: &[u8]) -> b::EmbeddedModel {
    b::EmbeddedModel {
        id: id.into(),
        name: name.into(),
        step: bytes.to_vec(),
    }
}

fn written(read: &b::ReadOutcome, budget: &Budget) -> (String, Vec<ModelFile>, Vec<Note>) {
    let document = board_neutral::convert_read_within(read, budget).unwrap();
    let (encoded, files) =
        dutchman_board_format_kicad::encode_with_models(&document, &Budget::default(), false)
            .unwrap();
    let mut notes = document.notes;
    notes.extend(encoded.notes);
    (String::from_utf8(encoded.bytes).unwrap(), files, notes)
}

/// The path from the board's folder that each `model` line links.
fn links(text: &str) -> Vec<&str> {
    text.split("(model \"${KIPRJMOD}/")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect()
}

/// The stem and the ending of a model file's name, without its folder and digest.
fn named(path: &str) -> (&str, &str) {
    let name = path.strip_prefix("3dmodels/").unwrap();
    let (rest, ending) = name.rsplit_once('.').unwrap();
    let (stem, digest) = rest.rsplit_once('-').unwrap();
    assert!(
        digest.len() == 12 && digest.bytes().all(|c| c.is_ascii_hexdigit()),
        "{path}"
    );
    (stem, ending)
}

fn read_back(text: &str) -> b::ReadOutcome {
    kicad_pcb::KiCad.read(text.as_bytes()).unwrap()
}

fn part<'a>(read: &'a b::ReadOutcome, designator: &str) -> &'a b::Placement {
    let found = read
        .board
        .components
        .iter()
        .find(|c| c.designator == designator);
    found.unwrap()
}

fn noted(notes: &[Note], path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p == path))
}

#[test]
fn each_model_stands_where_kicad_itself_puts_it() {
    let (text, _, _) = written(&source(), &Budget::default());
    let back = read_back(&text);
    let third = 0.577_350_27;
    let expect = [
        ("U1", [2.0, 1.0, -0.5], [third, third, third], 2.094_395_1),
        (
            "U2",
            [-0.5, 1.0, -0.25],
            [third, -third, -third],
            4.188_790_2,
        ),
        ("U3", [0.0, 0.0, 0.0], [-third, -third, -third], 2.094_395_1),
        (
            "U4",
            [1.0, 1.5, 0.3],
            [-0.862_856_21, -0.357_406_74, 0.357_406_74],
            1.717_771_5,
        ),
    ];
    for (designator, offset, axis, angle) in expect {
        let (turned, moved) = in_board(part(&back, designator));
        for (got, wanted) in moved.iter().zip(offset) {
            assert!((got - wanted).abs() < 0.001, "{designator} {moved:?}");
        }
        assert!(
            close(&turned, &axis_angle(axis, angle)),
            "{designator} {turned:?}"
        );
    }
}

#[test]
fn a_model_of_many_parts_is_stored_once_and_keeps_its_bytes() {
    let mut read = source();
    let parts = read.board.components.clone();
    for i in 0..300 {
        let mut copy = parts[i % parts.len()].clone();
        copy.designator = format!("X{i}");
        read.board.components.push(copy);
    }
    let (text, files, notes) = written(&read, &Budget::default());
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].bytes, STEP);
    assert_eq!(named(&files[0].path), ("box", "step"));
    assert_eq!(links(&text), vec![files[0].path.as_str(); 304]);
    assert!(!notes.iter().any(|n| n
        .field_paths
        .iter()
        .any(|p| p.starts_with("/resources") || p.contains("/models/"))));
}

#[test]
fn the_board_alone_counts_the_models_in_one_note() {
    let document = board_neutral::convert_read(&source()).unwrap();
    let alone = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    assert!(!String::from_utf8(alone.bytes).unwrap().contains("(model "));
    let about: Vec<&Note> = alone
        .notes
        .iter()
        .filter(|n| {
            n.field_paths
                .iter()
                .any(|p| p.starts_with("/resources") || p.contains("/models"))
        })
        .collect();
    assert_eq!(about.len(), 1, "{about:?}");
    assert_eq!(about[0].count, 4);
}

#[test]
fn the_models_of_altium_boards_keep_their_bytes() {
    for (name, different) in [("two-step-models", 2), ("shared-step-model", 1)] {
        let path = format!(
            "{}/../altium-pcbdoc/tests/boards/{name}.PcbDoc",
            env!("CARGO_MANIFEST_DIR")
        );
        let read = altium_pcbdoc::Altium
            .read(&std::fs::read(path).unwrap())
            .unwrap();
        let (text, files, _) = written(&read, &Budget::default());
        assert_eq!(files.len(), different, "{name}");
        assert_eq!(links(&text).len(), 2, "{name}");
        for model in &read.models {
            assert!(files.iter().any(|f| f.bytes == model.step), "{name}");
        }
    }
}

#[test]
fn turns_at_a_quarter_and_unequal_scales_are_kept() {
    let mut read = source();
    let turns = [
        [30.0, 90.0, 40.0],
        [10.0, -90.0, 20.0],
        [0.0, 90.0, 0.0],
        [-170.0, 35.0, 260.0],
    ];
    for (part, rotation) in read.board.components.iter_mut().zip(turns) {
        part.models[0].rotation_deg = rotation;
        part.models[0].scale = [1.0, 2.0, 0.5];
    }
    let (text, _, _) = written(&read, &Budget::default());
    let back = read_back(&text);
    for wanted in &read.board.components {
        let got = &part(&back, &wanted.designator).models[0];
        assert!(close(&own(got), &own(&wanted.models[0])), "{got:?}");
        let model = &wanted.models[0];
        for (a, o) in got.scale.iter().zip(model.scale) {
            assert!((a - o).abs() < 1e-6);
        }
        for (a, o) in got.offset.iter().zip(model.offset) {
            assert!((a - o).abs() < 0.001);
        }
    }
}

#[test]
fn hostile_names_become_plain_and_different_files_stay_apart() {
    let mut read = source();
    let names = [
        "../../x\"y.step",
        "C:\\models\\X_Y.STEP",
        "..",
        "a|b\n(c).stp",
    ];
    read.models = Vec::new();
    for (i, (part, name)) in read.board.components.iter_mut().zip(names).enumerate() {
        let id = format!("m{i}");
        part.models[0].source = b::ModelSource::Embedded { id: id.clone() };
        let mut bytes = STEP.to_vec();
        bytes.extend(std::iter::repeat_n(b' ', i));
        read.models.push(file(&id, name, &bytes));
    }
    let (text, files, _) = written(&read, &Budget::default());
    let mut got: Vec<(&str, &str)> = files.iter().map(|f| named(&f.path)).collect();
    got.sort_unstable();
    assert_eq!(
        got,
        [
            ("X_Y", "step"),
            ("__", "step"),
            ("a_b_(c)", "stp"),
            ("x_y", "step")
        ]
    );
    for file in &files {
        assert!(file.bytes.starts_with(STEP));
        assert!(links(&text).contains(&file.path.as_str()));
    }
}

#[test]
fn hidden_models_stay_hidden() {
    let mut read = source();
    let count = read.board.components.len();
    for part in &mut read.board.components {
        part.models_hidden = true;
    }
    let (text, files, notes) = written(&read, &Budget::default());
    assert!(files.is_empty());
    assert!(links(&text).is_empty());
    for i in 0..count {
        assert!(noted(&notes, &format!("/components/{i}")), "{notes:?}");
    }
}

#[test]
fn what_cannot_be_written_has_a_note_at_the_part() {
    let mut read = source();
    let parts = &mut read.board.components;
    parts[0].models[0].source = b::ModelSource::External {
        file: "gone.step".into(),
        checksum: None,
    };
    parts[1].models[0].source = b::ModelSource::Extruded {
        outline: b::Contour {
            segments: Vec::new(),
        },
        standoff: 0.0,
        height: 1.0,
    };
    parts[2].models[0].offset[0] = f64::NAN;
    parts[3].models[0].scale = [-1.0, 1.0, 1.0];
    let (text, files, notes) = written(&read, &Budget::default());
    assert!(!text.contains("(model ") && files.is_empty());
    // A body without a file is noted at its part, a model that cannot be used at the model.
    assert!(noted(&notes, "/components/1"));
    for i in [0, 2, 3] {
        assert!(noted(&notes, &format!("/components/{i}/models/0")), "{i}");
    }
}

#[test]
fn a_model_that_is_not_step_or_is_too_large_is_left_out() {
    let mut read = source();
    read.models = vec![file("a", "box.wrl", b"#VRML V2.0 utf8\n")];
    let (text, files, notes) = written(&read, &Budget::default());
    assert!(!text.contains("(model ") && files.is_empty());
    assert!(noted(
        &notes,
        "/boards/board/components/component-0/models/0"
    ));

    // Over what one string of the neutral file may hold.
    let budget = Budget {
        max_string_bytes: 16,
        ..Budget::default()
    };
    let (text, files, notes) = written(&source(), &budget);
    assert!(!text.contains("(model ") && files.is_empty());
    assert!(noted(&notes, "/components/0/models/0"));

    // Over what the KiCad writer takes, in a document that holds it.
    let mut large = STEP.to_vec();
    large.resize((32 << 20) + 1, b' ');
    let mut read = source();
    read.models = vec![file("a", "box.step", &large)];
    let budget = Budget {
        max_string_bytes: 64 << 20,
        max_input_bytes: 256 << 20,
        ..Budget::default()
    };
    let (text, files, notes) = written(&read, &budget);
    assert!(!text.contains("(model ") && files.is_empty());
    assert!(noted(
        &notes,
        "/boards/board/components/component-0/models/0"
    ));
}
