use super::*;

const INFO: &[u8] = b"JOB_NAME=job\nUNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\nODB_SOURCE=Some EDA\nSAVE_APP=Some EDA 1\n";
const MATRIX: &[u8] = b"STEP {\n    COL=1\n    NAME=PCB\n}\n\nLAYER {\n    ROW=2\n    CONTEXT=BOARD\n    TYPE=SIGNAL\n    NAME=B.CU\n    POLARITY=POSITIVE\n}\n\nLAYER {\n    ROW=1\n    CONTEXT=BOARD\n    TYPE=SIGNAL\n    NAME=A+B=C\n    POLARITY=POSITIVE\n}\n";

fn invalid<T: std::fmt::Debug>(r: Result<T, ReadError>) -> String {
    match r {
        Err(ReadError::Invalid(why)) => why,
        other => format!("not Invalid: {other:?}"),
    }
}

#[test]
fn a_text_is_walked_by_its_lines_without_a_list_of_them() {
    let text = b"one\r\n\n  two words \n\t\nthree";
    let mut lines = text_lines(text, 100, "a file").expect("reads");
    assert_eq!(lines.next(), Some("one"));
    // A second walk starts where the first one is.
    let rest: Vec<&str> = lines.clone().collect();
    assert_eq!(rest, ["two words", "three"]);
    assert_eq!(lines.count(), 2);
    assert_eq!(text_lines(b"", 100, "a file").expect("reads").count(), 0);
    // A fault on the last line is found before the first line is given.
    let long = [&b"one\n"[..], &[b'x'; MAX_LINE_BYTES + 1]].concat();
    let refused = |bytes: &[u8]| invalid(text_lines(bytes, 10_000, "a file").map(Iterator::count));
    assert_eq!(refused(&long), "a file has a line longer than 4096 bytes");
    assert_eq!(refused(b"one\n\xff"), "a file is not UTF-8");
    assert!(matches!(
        text_lines(text, 5, "a file").map(Iterator::count),
        Err(ReadError::TooLarge { .. })
    ));
}

#[test]
fn info_gives_units_version_and_programs() -> Result<(), ReadError> {
    let info = info::parse(INFO)?;
    assert_eq!(info.units, Units::Mm);
    assert_eq!(info.version, Some((8, 1)));
    assert_eq!(info.job_name.as_deref(), Some("job"));
    assert_eq!(info.source.as_deref(), Some("Some EDA"));
    assert_eq!(info.save_app.as_deref(), Some("Some EDA 1"));
    assert_eq!(info.unknown_keys, 0);
    Ok(())
}

#[test]
fn info_refuses_what_it_cannot_trust() {
    assert!(invalid(info::parse(b"JOB_NAME=job\n")).contains("UNITS"));
    assert!(invalid(info::parse(b"UNITS=MM\nUNITS=MM\n")).contains("twice"));
    assert!(invalid(info::parse(b"UNITS=MM\nnot a pair\n")).contains("KEY=VALUE"));
    assert!(invalid(info::parse(
        b"UNITS=MM\nODB_VERSION_MAJOR=x\nODB_VERSION_MINOR=1\n"
    ))
    .contains("not a number"));
    assert!(invalid(info::parse(b"UNITS=MM\n\xff\n")).contains("UTF-8"));
    let long = format!("UNITS=MM\nJOB_NAME={}\n", "x".repeat(300));
    assert!(invalid(info::parse(long.as_bytes())).contains("too long"));
    let huge = format!("UNITS=MM\nJOB_NAME={}\n", "x".repeat(5000));
    assert!(invalid(info::parse(huge.as_bytes())).contains("line longer"));
    let many: String = (0..1001).map(|i| format!("K{i}=1\n")).collect();
    assert!(invalid(info::parse(many.as_bytes())).contains("too many"));
    assert!(matches!(
        info::parse(&vec![b'a'; MAX_INFO_BYTES + 1]),
        Err(ReadError::TooLarge { .. })
    ));
    assert!(matches!(
        info::parse(b"UNITS=MICRON\n"),
        Err(ReadError::NotYet(why)) if why.contains("MICRON")
    ));
    assert!(matches!(
        info::parse(b"UNITS=\n"),
        Err(ReadError::NotYet(_))
    ));
}

#[test]
fn info_without_a_version_still_reads() -> Result<(), ReadError> {
    let info = info::parse(b"UNITS=MM\nEXTRA=1\n")?;
    assert_eq!(info.version, None);
    assert_eq!(info.unknown_keys, 1);
    Ok(())
}

#[test]
fn matrix_sorts_by_row_and_splits_names_at_the_first_equals() -> Result<(), ReadError> {
    let m = matrix::parse(MATRIX)?;
    assert_eq!(m.steps.len(), 1);
    let names: Vec<&str> = m.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["A+B=C", "B.CU"]);
    assert_eq!(m.layers.first().map(|l| l.row), Some(1));
    Ok(())
}

#[test]
fn matrix_refuses_bad_structure() {
    let step = "STEP {\nCOL=1\nNAME=PCB\n}\n";
    let layer = |row: &str, name: &str| {
        format!(
            "LAYER {{\nROW={row}\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME={name}\nPOLARITY=POSITIVE\n}}\n"
        )
    };
    let check = |text: String, wanted: &str| {
        let why = invalid(matrix::parse(text.as_bytes()));
        assert!(why.contains(wanted), "{why} should mention {wanted}");
    };
    check(String::new(), "no step");
    check("STEP {\nCOL=1\n".into(), "not closed");
    check("garbage\n".into(), "expected a block");
    check("A {\nB {\n}\n}\n".into(), "KEY=VALUE");
    check(format!("{step}{}", layer("0", "A")), "ROW");
    check(format!("{step}{}", layer("x", "A")), "ROW");
    check(
        format!("{step}{}{}", layer("1", "A"), layer("1", "B")),
        "row 1",
    );
    check(
        format!("{step}{}{}", layer("1", "A"), layer("2", "A")),
        "twice",
    );
    // Folder names ignore case, so these two layers would read one folder's files twice.
    check(
        format!("{step}{}{}", layer("1", "F.CU"), layer("2", "f.cu")),
        "folder of another layer",
    );
    check("STEP {\nNAME=PCB\n}\n".into(), "COL");
    check("STEP {\nCOL=1\nCOL=2\nNAME=P\n}\n".into(), "twice");
    let keys: String = (0..65).map(|i| format!("K{i}=1\n")).collect();
    check(format!("STEP {{\n{keys}}}\n"), "too many keys");
    let steps: String = (0..257)
        .map(|i| format!("STEP {{\nCOL=1\nNAME=S{i}\n}}\n"))
        .collect();
    check(steps, "too many steps");
    let layers: String = (1..=4097)
        .map(|i| layer(&i.to_string(), &format!("L{i}")))
        .collect();
    check(format!("{step}{layers}"), "too many layers");
}

#[test]
fn matrix_counts_what_it_skips() -> Result<(), ReadError> {
    let text = "STEP {\nCOL=1\nNAME=PCB\nEXTRA=1\n}\nOTHER {\nA=1\n}\n";
    let m = matrix::parse(text.as_bytes())?;
    assert_eq!((m.unknown_keys, m.unknown_blocks), (1, 1));
    let job = read_job(INFO, text.as_bytes())?;
    assert_eq!(job.matrix.unknown_keys, 1);
    assert_eq!(job.matrix.unknown_blocks, 1);
    Ok(())
}

#[test]
fn roots_are_found_at_the_top_or_one_directory_down() {
    let job = ["matrix/matrix", "misc/info", "steps/pcb/profile"];
    assert_eq!(find_root(job), Ok(Some(String::new())));
    let wrapped = ["job/matrix/matrix", "job/misc/info"];
    assert_eq!(find_root(wrapped), Ok(Some("job/".into())));
    assert_eq!(find_root(["matrix/matrix"]), Ok(None));
    assert_eq!(find_root(["a/b/matrix/matrix", "a/b/misc/info"]), Ok(None));
    assert_eq!(find_root(["/matrix/matrix", "/misc/info"]), Ok(None));
    assert!(find_root([
        "a/matrix/matrix",
        "a/misc/info",
        "b/matrix/matrix",
        "b/misc/info"
    ])
    .is_err());
    assert_eq!(find_root([]), Ok(None));
}

#[test]
fn the_format_never_claims_a_single_file() {
    assert_eq!(Odbpp.detect(b"matrix", None), Detection::No);
    assert!(matches!(Odbpp.read(b""), Err(ReadError::NotYet(_))));
}

// ---- Outline and stack, from small hand-made trees -------------------------------------------

use board_model::{Segment, Severity as Sev};

struct MemTree(BTreeMap<String, Vec<u8>>);

impl Tree for MemTree {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match self.0.get(path) {
            Some(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            other => Ok(other.cloned()),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self
            .0
            .get(path)
            .map(|b| b.get(..most.min(b.len())).unwrap_or_default().to_vec()))
    }
}

const STACK_MATRIX: &str = "STEP {\nCOL=1\nNAME=PCB\n}\n\
LAYER {\nROW=1\nCONTEXT=BOARD\nTYPE=SOLDER_MASK\nNAME=F.MASK\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=2\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME=F.CU\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=3\nCONTEXT=BOARD\nTYPE=DIELECTRIC\nNAME=DIELECTRIC_1\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=4\nCONTEXT=BOARD\nTYPE=SIGNAL\nNAME=B.CU\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=5\nCONTEXT=BOARD\nTYPE=SOLDER_MASK\nNAME=B.MASK\nPOLARITY=POSITIVE\n}\n\
LAYER {\nROW=6\nCONTEXT=MISC\nTYPE=DOCUMENT\nNAME=EDGE.CUTS\nPOLARITY=POSITIVE\n}\n";
const SQUARE: &str =
    "UNITS=MM\nF 1\nS P 0\nOB 0 0 I\nOS 0 0\nOS 10 0\nOS 10 10\nOS 0 10\nOS 0 0\nOE\nSE\n";
const SQUARE_EDGES: &str = "UNITS=MM\nF 4\n$0 r100.0\nL 0 0 10 0 0 P 0\nL 10 0 10 10 0 P 0\nL 10 10 0 10 0 P 0\nL 0 10 0 0 0 P 0\n";

fn tree(matrix: &str, profile: &str, edges: Option<&str>) -> (Job, MemTree) {
    let mut files = BTreeMap::new();
    files.insert("steps/pcb/profile".to_string(), profile.as_bytes().to_vec());
    if let Some(e) = edges {
        files.insert(
            "steps/pcb/layers/edge.cuts/features".to_string(),
            e.as_bytes().to_vec(),
        );
    }
    for (layer, t) in [
        ("f.mask", "0.010"),
        ("f.cu", "0.0350"),
        ("dielectric_1", "1.510"),
        ("b.cu", "0.0350"),
        ("b.mask", "0.010"),
    ] {
        files.insert(
            format!("steps/pcb/layers/{layer}/attrlist"),
            format!(".layer_dielectric={t}\n.material=x\n").into_bytes(),
        );
    }
    let job = read_job(INFO, matrix.as_bytes()).expect("matrix");
    (job, MemTree(files))
}

fn good() -> (Job, MemTree) {
    tree(STACK_MATRIX, SQUARE, Some(SQUARE_EDGES))
}

fn read_err(job: &Job, t: &MemTree) -> String {
    match job.read(t) {
        Err(e) => e.to_string(),
        Ok(_) => "read succeeded".into(),
    }
}

fn notes_of(job: &Job, t: &MemTree) -> Vec<String> {
    job.read(t)
        .expect("reads")
        .notes
        .iter()
        .map(|n| format!("{:?}: {}", n.severity, n.message))
        .collect()
}

#[test]
fn a_small_job_reads_its_outline_and_stack() {
    let (job, t) = good();
    let out = job.read(&t).expect("reads");
    let b = &out.board;
    assert_eq!(b.outline.outer.segments.len(), 4);
    assert!((signed_area(&b.outline.outer) - 100.0).abs() < 1e-9);
    assert!((b.thickness.unwrap_or(0.0) - 1.6).abs() < 1e-9);
    let names: Vec<&str> = b.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["F.CU", "B.CU", "EDGE.CUTS"]);
    // The outline, two copper layers and two mask layers are drawn; nothing is lost silently.
    let listing = job.layer_listing();
    let drawn: Vec<String> = listing.iter().map(|l| l.drawn_as.name()).collect();
    assert_eq!(
        drawn.join(","),
        "mask-top,copper-1,left-out,copper-2,mask-bottom,outline"
    );
    assert_eq!(
        listing.get(1).and_then(|l| l.side),
        Some(board_model::Side::Top)
    );
    assert_eq!(
        listing.get(3).and_then(|l| l.side),
        Some(board_model::Side::Bottom)
    );
}

#[test]
fn without_the_outline_layer_the_profile_polygon_is_used_and_says_so() {
    let (job, t) = tree(STACK_MATRIX, SQUARE, None);
    let notes = notes_of(&job, &t);
    assert!(
        notes.iter().any(|n| n.contains("no EDGE.CUTS layer")),
        "{notes:?}"
    );
    let (job, t) = tree(
        &STACK_MATRIX.replace("EDGE.CUTS", "OTHER"),
        SQUARE,
        Some(SQUARE_EDGES),
    );
    assert!(notes_of(&job, &t)
        .iter()
        .any(|n| n.contains("no EDGE.CUTS layer")));
}

#[test]
fn edges_that_do_not_close_or_are_not_understood_are_counted() {
    let open = SQUARE_EDGES.replace("L 0 10 0 0 0 P 0\n", "");
    let (job, t) = tree(STACK_MATRIX, SQUARE, Some(&open));
    let out = job.read(&t).expect("reads");
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    let notes = notes_of(&job, &t);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("3 record(s)") && n.contains("not part of the outline")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("no exact edges")),
        "{notes:?}"
    );
    // An arc whose direction flag is not the one we measured is left to the polygon.
    let arc = format!("{SQUARE_EDGES}A 0 0 1 1 0 1 0 P 0 N\nX 1 2\n");
    let (job, t) = tree(STACK_MATRIX, SQUARE, Some(&arc));
    assert!(notes_of(&job, &t).iter().any(|n| n.contains("2 record(s)")));
    // A circle that is in no cutout is counted too.
    let circle = format!("{SQUARE_EDGES}$1 donut_r3100.0x2900.0\nP 5 5 1 P 0 8 0.0\n");
    let (job, t) = tree(STACK_MATRIX, SQUARE, Some(&circle));
    assert!(notes_of(&job, &t).iter().any(|n| n.contains("1 record(s)")));
}

#[test]
fn a_hole_and_a_circle_become_cutouts_with_exact_circles() {
    let profile =
        "UNITS=MM\nF 1\nS P 0\nOB 0 0 I\nOS 0 0\nOS 10 0\nOS 10 10\nOS 0 10\nOS 0 0\nOE\n\
                   OB 6.5 5 H\nOS 6.5 5\nOS 5 6.5\nOS 3.5 5\nOS 5 3.5\nOS 6.5 5\nOE\nSE\n";
    let edges = format!("{SQUARE_EDGES}$1 donut_r3100.0x2900.0\nP 5 5 1 P 0 8 0.0\n");
    let (job, t) = tree(STACK_MATRIX, profile, Some(&edges));
    let out = job.read(&t).expect("reads");
    let cut = out.board.outline.cutouts.first().expect("cutout");
    assert!(
        matches!(cut.segments.as_slice(), [Segment::Arc { radius, .. }] if (radius - 1.5).abs() < 1e-9)
    );
    assert!(signed_area(cut) < 0.0);
}

#[test]
fn hostile_profiles_are_refused_not_crashed_on() {
    let (job, t) = good();
    let check = |job: &Job, t: &MemTree, wanted: &str| {
        let why = read_err(job, t);
        assert!(why.contains(wanted), "{why} should mention {wanted}");
    };
    for number in ["NaN", "inf", "1e9"] {
        let mut t2 = MemTree(t.0.clone());
        t2.0.insert(
            "steps/pcb/profile".into(),
            SQUARE
                .replace("OS 10 10", &format!("OS {number} 10"))
                .into_bytes(),
        );
        check(&job, &t2, "not two numbers");
    }
    for (bad_profile, wanted) in [
        (SQUARE.replace("OS 0 0\nOE", "OS 1 1\nOE"), "not closed"),
        (
            SQUARE.replace("OB 0 0 I", "OB 0 0 X"),
            "neither island nor hole",
        ),
        (SQUARE.replace("OB 0 0 I", "OB 0 0 H"), "no board contour"),
        (SQUARE.replace("OE\n", ""), "out of place"),
        (SQUARE.replace("SE\n", "OB 0 0 I\n"), "not closed"),
        (SQUARE.replace("OB 0 0 I", "OS 0 0"), "outside a contour"),
        (format!("{SQUARE}S P 0\nSE\n"), "several surfaces"),
        (SQUARE.replace("S P 0", "S P 0\nS P 0"), "inside a surface"),
        (SQUARE.replace("OE\n", "OE\nOC 1 2 3\n"), "not understood"),
        (SQUARE.replace("UNITS=MM", "UNITS=MICRON"), "MICRON"),
        (
            SQUARE.replace("SE\n", "OB 1 1 I\nOS 1 1\nOS 2 1\nOS 2 2\nOS 1 1\nOE\nSE\n"),
            "several board contours",
        ),
        (format!("{SQUARE}{}", "x".repeat(5000)), "line longer"),
        (String::new(), "no board contour"),
    ] {
        let mut t2 = MemTree(t.0.clone());
        t2.0.insert("steps/pcb/profile".into(), bad_profile.into_bytes());
        check(&job, &t2, wanted);
    }
    let mut t2 = MemTree(t.0.clone());
    t2.0.insert("steps/pcb/profile".into(), vec![0xff, 0xfe]);
    check(&job, &t2, "UTF-8");
    t2.0.insert(
        "steps/pcb/profile".into(),
        vec![b'#'; MAX_FEATURE_BYTES + 1],
    );
    assert!(matches!(job.read(&t2), Err(ReadError::TooLarge { .. })));
    t2.0.remove("steps/pcb/profile");
    check(&job, &t2, "no steps/pcb/profile");
}

#[test]
fn profile_and_edge_counts_are_bounded() {
    let (job, t) = good();
    let contours: String = (0..10_001)
        .map(|_| "OB 0 0 H\nOS 0 0\nOS 1 0\nOS 1 1\nOS 0 0\nOE\n")
        .collect();
    let profile = SQUARE.replace("SE\n", &format!("{contours}SE\n"));
    let mut t2 = MemTree(t.0.clone());
    t2.0.insert("steps/pcb/profile".into(), profile.into_bytes());
    assert!(read_err(&job, &t2).contains("too many contours"));
    let points: String = (0..1_000_001).map(|_| "OS 0 0\n").collect();
    let profile = SQUARE.replace("OS 0 0\nOE", &format!("{points}OS 0 0\nOE"));
    t2.0.insert("steps/pcb/profile".into(), profile.into_bytes());
    assert!(read_err(&job, &t2).contains("too many points"));
    let mut t3 = MemTree(t.0.clone());
    let edges: String = (0..10_001).map(|_| "L 0 0 1 1 0 P 0\n").collect();
    t3.0.insert(
        "steps/pcb/layers/edge.cuts/features".into(),
        edges.into_bytes(),
    );
    assert!(read_err(&job, &t3).contains("too many records"));
    let symbols: String = (0..4097).map(|i| format!("${i} r1\n")).collect();
    t3.0.insert(
        "steps/pcb/layers/edge.cuts/features".into(),
        symbols.into_bytes(),
    );
    assert!(read_err(&job, &t3).contains("too many symbols"));
    t3.0.insert(
        "steps/pcb/layers/edge.cuts/features".into(),
        b"UNITS=MICRON\n".to_vec(),
    );
    assert!(matches!(job.read(&t3), Err(ReadError::NotYet(_))));
}

#[test]
fn a_stack_that_cannot_be_read_gets_the_default_with_a_warning() {
    let (job, t) = good();
    let ok = job.read(&t).expect("reads");
    assert!(!ok.notes.iter().any(|n| n.message.contains("no stack-up")));
    assert!(!ok.board.thickness_assumed);
    assert_eq!(ok.board.stack.map(|s| s.mask), Some([0.01; 2]));
    for (path, content, why) in [
        (
            "steps/pcb/layers/dielectric_1/attrlist",
            None,
            "no attrlist",
        ),
        (
            "steps/pcb/layers/dielectric_1/attrlist",
            Some(".material=x\n"),
            "no .layer_dielectric",
        ),
        (
            "steps/pcb/layers/f.cu/attrlist",
            Some(".layer_dielectric=-1\n"),
            "0 to 100",
        ),
        (
            "steps/pcb/layers/f.cu/attrlist",
            Some(".layer_dielectric=NaN\n"),
            "0 to 100",
        ),
        (
            "steps/pcb/layers/f.cu/attrlist",
            Some(".layer_dielectric=1000\n"),
            "0 to 100",
        ),
        (
            "steps/pcb/layers/f.cu/attrlist",
            Some(".layer_dielectric=1\n.layer_dielectric=2\n"),
            "twice",
        ),
    ] {
        let mut t2 = MemTree(t.0.clone());
        match content {
            Some(c) => t2.0.insert(path.into(), c.as_bytes().to_vec()),
            None => t2.0.remove(path),
        };
        let out = job.read(&t2).expect("still reads");
        assert_eq!(out.board.thickness, Some(1.6));
        let note = out
            .notes
            .iter()
            .find(|n| n.message.contains("no stack-up"))
            .map(|n| (n.severity, n.message.clone()));
        let note = note.expect("a warning");
        assert_eq!(note.0, Sev::Warning);
        assert!(note.1.contains(why), "{} should mention {why}", note.1);
        assert_eq!(out.board.layers.len(), 3);
    }
    // One signal layer is no stack either.
    let one = STACK_MATRIX.replace("TYPE=SIGNAL\nNAME=B.CU", "TYPE=DOCUMENT\nNAME=B.CU");
    let (job, t) = tree(&one, SQUARE, Some(SQUARE_EDGES));
    let out = job.read(&t).expect("reads");
    assert!(out.notes.iter().any(|n| n.message.contains("no stack-up")));
}

#[test]
fn names_that_could_not_be_folders_are_never_opened() {
    for name in ["../x", "a/b", "a\\b", ".."] {
        let matrix = STACK_MATRIX.replace("DIELECTRIC_1", name);
        let (job, t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
        let out = job.read(&t).expect("reads");
        assert!(
            out.notes.iter().any(|n| n.message.contains("no stack-up")),
            "{name}"
        );
    }
    let matrix = STACK_MATRIX.replace("NAME=PCB", "NAME=../x");
    let (job, t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    assert!(read_err(&job, &t).contains("folder name"));
}

#[test]
fn layers_with_content_are_counted_in_notes() {
    let matrix = format!(
        "{STACK_MATRIX}LAYER {{\nROW=7\nCONTEXT=BOARD\nTYPE=SOLDER_PASTE\nNAME=F.PASTE\nPOLARITY=POSITIVE\n}}\n\
LAYER {{\nROW=8\nCONTEXT=BOARD\nTYPE=DOCUMENT\nNAME=F.DOC\nPOLARITY=POSITIVE\n}}\n"
    );
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert(
        "steps/pcb/layers/f.paste/features".into(),
        b"UNITS=MM\n#\nF 2\n$0 r500.0\nP 1 1 0 P 0 8 0.0\nL 0 0 1 1 0 P 0\nL 0 0 1 1 0 N 0\n"
            .to_vec(),
    );
    t.0.insert(
        "steps/pcb/layers/f.mask/features".into(),
        b"UNITS=MM\n#\nF 3\n#\nL 0 0 1 1 0 P 0\n".to_vec(),
    );
    t.0.insert(
        "steps/pcb/layers/f.cu/features".into(),
        b"UNITS=MM\nF 0\n".to_vec(),
    );
    t.0.insert("steps/pcb/eda/data".into(), b"x".to_vec());
    let notes = notes_of(&job, &t);
    // The mask is read now: its one line is counted by the mask step, not by the declared count.
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("Dropped: ODB++: 1 solder mask record(s) are omitted")),
        "{notes:?}"
    );
    // Paste is read, its pad and line both: only the negative line is left out.
    assert!(
        notes.iter().any(|n| n.starts_with(
            "Dropped: ODB++: 1 solder paste record(s) are omitted: negative polarity"
        )),
        "{notes:?}"
    );
    assert!(!notes.iter().any(|n| n.contains("solder paste feature(s)")));
    assert!(!notes
        .iter()
        .any(|n| n.contains("components are omitted (not supported yet)")));
    assert!(notes.iter().any(|n| n.contains("declare no feature count")));
    assert!(!notes.iter().any(|n| n.contains("copper feature")));
}

// ---- Copper, from small hand-made features files --------------------------------------------

use board_model::{CopperItem, PadShape};

const SYMBOLS: &str =
    "UNITS=MM\n#\nF 6\n$0 r500.0\n$1 rect900.0x950.0\n$2 oval2000.0x1400.0\n$3 r1800.0\n\
@0 .pad_usage\n@1 .smd\n";

fn copper_job(front: &str) -> (Job, MemTree) {
    let (job, mut t) = good();
    t.0.insert(
        "steps/pcb/layers/f.cu/features".into(),
        front.as_bytes().to_vec(),
    );
    (job, t)
}

fn copper_of(front: &str) -> Vec<CopperItem> {
    let (job, t) = copper_job(front);
    job.read(&t).expect("reads").board.copper
}

fn copper_err(front: &str) -> String {
    let (job, t) = copper_job(front);
    read_err(&job, &t)
}

#[test]
fn copper_records_become_tracks_arcs_pads_and_regions() {
    let text = format!(
        "{SYMBOLS}L 1 2 3 4 0 P 0\nA 0 5 5 0 0 0 0 P 0 Y\n\
P 10 -10 1 P 0 8 0.0 ;0=0,1\nP 11 -10 1 P 0 9 90.0 ;0=0,1\nP 12 -10 1 P 0 8 270.0 ;0=0\n\
P 13 -10 2 P 0 8 180.0 ;0=0\nP 14 -10 3 P 0 8 33.0 ;0=0\n\
S P 0\nOB 0 0 I\nOS 0 0\nOS 10 0\nOS 10 10\nOS 0 10\nOS 0 0\nOE\n\
OB 2 2 H\nOS 2 2\nOS 4 2\nOS 4 4\nOS 2 4\nOS 2 2\nOE\nSE\n"
    );
    let copper = copper_of(&text);
    assert_eq!(copper.len(), 8);
    assert!(
        matches!(&copper[0], CopperItem::Track { width, net: None, .. } if (*width - 0.5).abs() < 1e-9)
    );
    assert!(
        matches!(&copper[1], CopperItem::TrackArc { radius, start_deg, end_deg, .. }
        if (*radius - 5.0).abs() < 1e-9 && start_deg.abs() < 1e-9 && (end_deg - 90.0).abs() < 1e-9)
    );
    let turns: Vec<f64> = copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { rotation_deg, .. } => Some(*rotation_deg),
            _ => None,
        })
        .collect();
    // 8 is clockwise (270 is a quarter turn counter-clockwise), 9 is as written; a round pad
    // has no turn.
    assert_eq!(turns, [0.0, 90.0, 90.0, 180.0, 0.0]);
    assert!(
        matches!(&copper[5], CopperItem::Pad { shape: PadShape::Oval, size_x, size_y, .. }
        if (*size_x - 2.0).abs() < 1e-9 && (*size_y - 1.4).abs() < 1e-9)
    );
    let CopperItem::Region { contour, holes, .. } = &copper[7] else {
        panic!("no region");
    };
    assert_eq!((contour.segments.len(), holes.len()), (4, 1));
    assert!((signed_area(contour).abs() - 100.0).abs() < 1e-9);
    assert!(holes
        .iter()
        .all(|h| (signed_area(h).abs() - 4.0).abs() < 1e-9));
}

/// A cut as long as half the shorter side leaves no straight end there; a longer one, a corner
/// that does not exist, and one named twice are no pad we know.
#[test]
fn a_pad_with_cut_corners_is_its_outline() {
    let read = |name: &str| copper_of(&format!("UNITS=MM\n$0 {name}\nP 5 5 0 P 0 9 90.0\n"));
    for (name, corners) in [
        ("rect3000.0x2000.0xc500.0x1", 5),
        ("rect3000.0x2000.0xc500.0x1234", 8),
        ("rect3000.0x2000.0xc1000.0x14", 5),
        ("rect3000.0x2000.0xc1000.0x4321", 6),
    ] {
        let copper = read(name);
        let [CopperItem::PolygonPad { at, shapes, .. }] = copper.as_slice() else {
            panic!("{name}: {copper:?}");
        };
        assert_eq!((at.x, at.y, shapes.len()), (5.0, 5.0, 1), "{name}");
        assert_eq!(shapes[0].segments.len(), corners, "{name}");
    }
    let area: f64 = match read("rect3000.0x2000.0xc500.0x13").as_slice() {
        [CopperItem::PolygonPad { shapes, .. }] => signed_area(&shapes[0]),
        other => panic!("{other:?}"),
    };
    assert!((area - 5.75).abs() < 1e-9, "{area}");
    for name in [
        "rect3000.0x2000.0xc1100.0x1",
        "rect3000.0x2000.0xc500.0x5",
        "rect3000.0x2000.0xc500.0x0",
        "rect3000.0x2000.0xc500.0x11",
        "rect3000.0x2000.0xc500.0x",
        "rect3000.0x2000.0xc500.0x1x2",
        "rect3000.0x2000.0xcNaNx1",
    ] {
        assert!(read(name).is_empty(), "{name}");
    }
}

/// A pad of a part drawn as an area: the islands of one surface are one pad, at its pin. One with a
/// hole in its copper stays an area, which the pad's outline cannot say, with a note.
#[test]
fn a_surface_of_a_pin_is_its_pad() {
    let (job, mut t) = part_job("R1");
    let island = |x: u32| {
        format!(
            "OB {x} 0 I\nOS {x} 0\nOS {x} 1\nOS {} 0\nOS {x} 0\nOE\n",
            x + 1
        )
    };
    let hole = "OB 0.1 0.1 H\nOS 0.1 0.1\nOS 0.1 0.2\nOS 0.2 0.1\nOS 0.1 0.1\nOE\n";
    t.0.insert(
        "steps/pcb/eda/data".into(),
        b"LYR f.cu\nNET A\nSNT TOP T 0 0\nFID C 0 1\n".to_vec(),
    );
    let mut read = |last: &str| {
        let front = format!(
            "UNITS=MM\nS P 0\n{}SE\nS P 0\n{}{}{last}SE\n",
            island(8),
            island(0),
            island(4)
        );
        t.0.insert("steps/pcb/layers/f.cu/features".into(), front.into_bytes());
        job.read(&t).expect("reads")
    };
    let copper = read("").board.copper;
    let [CopperItem::Region { .. }, CopperItem::PolygonPad {
        number,
        owner,
        net,
        shapes,
        ..
    }] = copper.as_slice()
    else {
        panic!("{copper:?}");
    };
    assert_eq!(shapes.len(), 2);
    assert_eq!(
        [number, owner, net].map(|s| s.as_deref()),
        [Some("1"), Some("R1"), Some("A")]
    );
    let out = read(hole);
    let nets: Vec<Option<&str>> = (out.board.copper.iter())
        .filter(|c| matches!(c, CopperItem::Region { .. }))
        .map(CopperItem::net)
        .collect();
    assert_eq!(nets, [None, Some("A"), Some("A")]);
    assert!(out.notes.iter().any(|n| n
        .message
        .starts_with("ODB++: 1 pad(s) of parts with a hole inside their copper")));
}

#[test]
fn copper_that_is_not_understood_is_counted_never_guessed() {
    let (job, t) = copper_job(&format!(
        "{SYMBOLS}$4 donut_r3100.0x2900.0\n$5 rect1.0x2.0xc0.5\n\
L 1 2 3 4 1 P 0\nL 1 2 3 4 4 P 0\nL 1 2 3 4 0 N 0\nL 1 2 x 4 0 P 0\n\
A 5 0 0 5 0 0 0 P 0 N\nA 5 0 0 6 0 0 0 P 0 Y\n\
P 1 1 4 P 0 8 0.0\nP 1 1 3 N 0 8 0.0\nP 1 1 1 P 0 7 0.0\n\
P 1 1 3 P 0 8 0.0 ;0=2\nP 1 1 9 P 0 8 0.0\nT 1 1 x\n\
S N 0\nOB 0 0 I\nOS 0 0\nOS 1 0\nOS 1 1\nOS 0 0\nOE\nSE\n\
S P 0\nOB 0 0 I\nOS 0 0\nOC 1 0 0 1\nOE\nSE\n"
    ));
    let out = job.read(&t).expect("reads");
    assert!(out.board.copper.is_empty());
    let notes: Vec<String> = out.notes.iter().map(|n| n.message.clone()).collect();
    let find = |what: &str| notes.iter().find(|n| n.contains(what)).cloned();
    assert!(
        find("negative polarity").is_some_and(|n| n.contains("3 copper record(s)")),
        "{notes:?}"
    );
    // One of the symbol records names an index the table lacks, one a rect with a suffix we do not know,
    // one a donut; all are named.
    let symbol = find("symbol that is not understood").expect("symbol note");
    assert!(
        symbol.contains("donut_r3100.0x2900.0") && symbol.contains("rect1.0x2.0xc0.5"),
        "{symbol}"
    );
    assert!(
        find("not `Y`").is_some_and(|n| n.contains("2 copper")),
        "{notes:?}"
    );
    assert!(find("other than 8 and 9").is_some());
    assert!(find("usage other than").is_some());
    assert!(find("numbers that could not").is_some());
    assert!(find("record that is not understood").is_some());
    assert!(find("open, has an arc").is_some_and(|n| n.contains("1 copper")));
}

#[test]
fn via_pads_are_counted_not_drawn_without_drills() {
    let (job, t) = copper_job(&format!(
        "{SYMBOLS}P 1 1 3 P 0 8 0.0 ;0=1\nP 2 1 3 P 0 8 0.0 ;0=1,1=0\nP 3 1 3 P 0 8 0.0 ;0=0\n"
    ));
    let out = job.read(&t).expect("reads");
    assert_eq!(out.board.copper.len(), 1);
    let counts = out
        .board
        .layers
        .first()
        .and_then(|l| l.counts)
        .expect("counts");
    assert_eq!((counts.vias, counts.pads), (2, 1));
    assert!(out.notes.iter().any(|n| n.message.contains("2 via pad(s)")));
}

#[test]
fn net_names_follow_the_feature_position() {
    let (job, mut t) = copper_job(&format!(
        "{SYMBOLS}P 1 1 3 P 0 8 0.0 ;0=0\nL 1 2 3 4 0 P 0\nL 1 2 3 4 0 P 0\n"
    ));
    t.0.insert(
        "steps/pcb/eda/data".into(),
        b"HDR x\nUNITS=MM\nLYR b.cu drill f.cu\n#NET 0\nNET $NONE$ \nSNT TRC\nFID C 2 2\n\
#NET 1\nNET SIG \nSNT TRC\nFID C 2 0\nFID C 2 1\nFID C 0 1\nFID H 1 0\nNET GND \nSNT TRC\nFID C 0 0\n"
            .to_vec(),
    );
    let out = job.read(&t).expect("reads");
    let nets: Vec<Option<String>> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track { net, .. } => Some(net.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(nets, [Some("SIG".to_string()), None]);
    // Every feature is listed, the last one under `$NONE$`.
    assert!(out.board.nets_stated);
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Pad { net: Some(n), .. } if n == "SIG")));
    // Part ownership now uses eda/data too; malformed text is refused.
    t.0.insert("steps/pcb/eda/data".into(), vec![b'x'; 5000]);
    assert!(job.read(&t).is_err());
}

#[test]
fn hostile_copper_is_refused_not_crashed_on() {
    assert!(copper_err("UNITS=MICRON\nF 0\n").contains("MICRON"));
    assert!(copper_err("UNITS=MM\nS P 0\nOB 0 0 I\n").contains("not closed"));
    assert!(copper_err("UNITS=MM\nS P 0\nOB 0 0 I\nOB 1 1 I\n").contains("not closed"));
    assert!(copper_err("UNITS=MM\nS P 0\nS P 0\n").contains("not closed"));
    let long = format!("UNITS=MM\nL {}\n", "1 ".repeat(3000));
    assert!(copper_err(&long).contains("line longer"));
    let symbols: String = (0..4097).map(|i| format!("${i} r1.0\n")).collect();
    assert!(copper_err(&format!("UNITS=MM\n{symbols}")).contains("too many symbols"));
    let records = "L 0 0 1 1 0 P 0\n".repeat(1_000_001);
    assert!(copper_err(&format!("UNITS=MM\n$0 r1.0\n{records}")).contains("too many records"));
    let points = "OS 1 1\n".repeat(1_000_001);
    assert!(
        copper_err(&format!("UNITS=MM\nS P 0\nOB 0 0 I\n{points}OE\nSE\n"))
            .contains("too many surface points")
    );
    let contours = "OB 0 0 I\nOE\n".repeat(10_001);
    assert!(copper_err(&format!("UNITS=MM\nS P 0\n{contours}SE\n")).contains("too many contours"));
    assert!(matches!(
        {
            let (job, mut t) = good();
            t.0.insert(
                "steps/pcb/layers/f.cu/features".into(),
                vec![b'#'; MAX_FEATURE_BYTES + 1],
            );
            job.read(&t)
        },
        Err(ReadError::TooLarge { .. })
    ));
    // Numbers that are not finite or are huge are counted, not read.
    let (job, t) = copper_job(&format!(
        "{SYMBOLS}L 1 NaN 3 4 0 P 0\nL 1e300 2 3 4 0 P 0\nP inf 1 3 P 0 8 0.0\n"
    ));
    let out = job.read(&t).expect("reads");
    assert!(out.board.copper.is_empty());
    assert!(out.notes.iter().any(|n| n
        .message
        .contains("3 copper record(s) are omitted: numbers")));
    // Symbols of zero, negative or absurd size mean nothing.
    for name in [
        "r0", "r-5", "r1e9", "rect0x5", "oval5x", "r", "rectx", "oval5",
    ] {
        assert_eq!(symbol_of(name), None, "{name}");
    }
}

fn symbol_of(name: &str) -> Option<()> {
    let (job, t) = copper_job(&format!(
        "UNITS=MM\n$0 {name}\nP 1 1 0 P 0 8 0.0\nL 1 1 2 2 0 P 0\n"
    ));
    let out = job.read(&t).expect("reads");
    (!out.board.copper.is_empty()).then_some(())
}

#[test]
fn hostile_drill_features_are_refused() {
    let matrix = format!("{STACK_MATRIX}LAYER {{\nROW=7\nCONTEXT=BOARD\nTYPE=DRILL\nNAME=DRILLS\nPOLARITY=POSITIVE\nSTART_NAME=F.CU\nEND_NAME=B.CU\n}}\n");
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert(
        "steps/pcb/layers/drills/tools".into(),
        b"UNITS=MM\nTOOLS {\nTYPE=VIA\nFINISH_SIZE=0.4\nDRILL_SIZE=0.4\n}\n".to_vec(),
    );
    for text in [
        "UNITS=MICRON".to_string(),
        "F 100001".to_string(),
        "x".repeat(4097),
        "$0 r400\n$0 r400".to_string(),
    ] {
        t.0.insert("steps/pcb/layers/drills/features".into(), text.into_bytes());
        assert!(job.read(&t).is_err());
    }
}

#[test]
fn drill_hits_join_the_copper_pads_at_their_centers() {
    let matrix = format!("{STACK_MATRIX}LAYER {{\nROW=7\nCONTEXT=BOARD\nTYPE=DRILL\nNAME=DRILLS\nPOLARITY=POSITIVE\nSTART_NAME=F.CU\nEND_NAME=B.CU\n}}\n");
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert(
        "steps/pcb/layers/f.cu/features".into(),
        format!(
            "{SYMBOLS}P 5 5 0 P 0 8 0.0 ;0=1\nP 20 20 0 P 0 8 0.0 ;0=1\nP 7 5 3 P 0 8 0.0 ;0=0\n"
        )
        .into_bytes(),
    );
    t.0.insert(
        "steps/pcb/layers/drills/tools".into(),
        b"UNITS=MM\nTOOLS {\nTYPE=VIA\nFINISH_SIZE=0.4\nDRILL_SIZE=0.4\n}\n\
TOOLS {\nTYPE=PLATED\nFINISH_SIZE=1.0\nDRILL_SIZE=1.0\n}\n\
TOOLS {\nTYPE=NON_PLATED\nFINISH_SIZE=2.0\nDRILL_SIZE=2.0\n}\n"
            .to_vec(),
    );
    t.0.insert(
        "steps/pcb/layers/drills/features".into(),
        b"UNITS=MM\n$0 r400.0\n$1 r1000.0\n$2 r2000.0\nP 5 5 0 P 0 8 0.0\nP 7 5 1 P 0 8 0.0\n\
P 12 5 2 P 0 8 0.0\nP 15 5 0 P 0 8 0.0\n"
            .to_vec(),
    );
    let out = job.read(&t).expect("reads");
    let near = |a: f64, b: f64| (a - b).abs() < 0.001;
    let vias: Vec<(f64, f64, f64)> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                ..
            } => Some((at.x, *diameter, *drill)),
            _ => None,
        })
        .collect();
    // The via at 5 takes the 0.5 ring of its pad; the one at 15 has none and keeps its drill.
    assert_eq!(vias.len(), 2);
    assert!(vias
        .iter()
        .any(|v| near(v.0, 5.0) && near(v.1, 0.5) && near(v.2, 0.4)));
    assert!(vias
        .iter()
        .any(|v| near(v.0, 15.0) && near(v.1, 0.4) && near(v.2, 0.4)));
    let holes: Vec<(f64, f64, f64, bool)> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                at,
                size_x,
                hole: Some(board_model::Hole::Round { diameter }),
                plated,
                ..
            } => Some((at.x, *size_x, *diameter, *plated)),
            _ => None,
        })
        .collect();
    // The 1.8 mm pad gets the 1.0 hole, plated; the 2.0 hole has no pad and is one of its own size.
    assert_eq!(holes.len(), 2, "{holes:?}");
    assert!(holes
        .iter()
        .any(|h| near(h.0, 7.0) && near(h.1, 1.8) && near(h.2, 1.0) && h.3));
    assert!(holes
        .iter()
        .any(|h| near(h.0, 12.0) && near(h.1, 2.0) && near(h.2, 2.0) && !h.3));
    let notes: Vec<String> = out.notes.iter().map(|n| n.message.clone()).collect();
    assert!(
        notes.iter().any(|n| n.contains("1 via pad(s)")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("1 via drill hit(s)")),
        "{notes:?}"
    );
}

#[test]
fn root_search_bounds_duplicate_paths_and_path_bytes() {
    assert!(find_root_within(["a", "a", "a"], 2).is_err());
    assert!(find_root_within([MATRIX_PATH, INFO_PATH], 2)
        .unwrap()
        .is_some());
    let long = "x".repeat(MAX_LINE_BYTES + 1);
    assert!(find_root([long.as_str()]).is_err());
    assert!(find_root(std::iter::repeat("a")).is_err());
}

// ---- Small inputs whose records multiply each other ------------------------------------------

/// One more matrix layer of a type and a name, with further lines of its block.
fn with_layer(row: usize, kind: &str, name: &str, more: &str) -> String {
    format!("LAYER {{\nROW={row}\nCONTEXT=BOARD\nTYPE={kind}\nNAME={name}\nPOLARITY=POSITIVE\n{more}}}\n")
}

/// A job with one tool of 0.4 mm and `hits` via hits, all at (5, 5).
fn drilled_job(hits: usize) -> (Job, MemTree) {
    let drills = with_layer(7, "DRILL", "DRILLS", "START_NAME=F.CU\nEND_NAME=B.CU\n");
    let plugs = with_layer(8, "DOCUMENT", "PLUGGING_FRONT", "");
    let matrix = format!("{STACK_MATRIX}{drills}{plugs}");
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert(
        "steps/pcb/layers/drills/tools".into(),
        b"UNITS=MM\nTOOLS {\nTYPE=VIA\nFINISH_SIZE=0.4\nDRILL_SIZE=0.4\n}\n".to_vec(),
    );
    let records = "P 5 5 0 P 0 8 0.0\n".repeat(hits);
    t.0.insert(
        "steps/pcb/layers/drills/features".into(),
        format!("UNITS=MM\n$0 r400.0\n{records}").into_bytes(),
    );
    (job, t)
}

#[test]
fn many_pads_and_hits_at_one_position_are_refused() {
    let pads = |n: usize| format!("{SYMBOLS}{}", "P 5 5 0 P 0 8 0.0 ;0=1\n".repeat(n)).into_bytes();
    let path = "steps/pcb/layers/f.cu/features";
    // 4,500 x 4,500 is just over the limit of 20,000,000 tests.
    let (job, mut t) = drilled_job(4500);
    t.0.insert(path.into(), pads(4500));
    let why = read_err(&job, &t);
    assert!(why.contains("pads and hits at one position"), "{why}");
    // Many pads under a few hits are read.
    let (job, mut t) = drilled_job(3);
    t.0.insert(path.into(), pads(4500));
    assert_eq!(job.read(&t).expect("reads").board.copper.len(), 3);
}

#[test]
fn many_vias_and_protection_records_at_one_position_are_refused() {
    let plugs = |n: usize| format!("{SYMBOLS}{}", "P 5 5 0 P 0 8 0.0\n".repeat(n)).into_bytes();
    let path = "steps/pcb/layers/plugging_front/features";
    let (job, mut t) = drilled_job(4500);
    t.0.insert(path.into(), plugs(4500));
    let why = read_err(&job, &t);
    assert!(
        why.contains("via protection records at one position"),
        "{why}"
    );
    let (job, mut t) = drilled_job(3);
    t.0.insert(path.into(), plugs(4500));
    let board = job.read(&t).expect("reads").board;
    assert_eq!(board.copper.len(), 3);
    assert!(board.copper.iter().all(|c| matches!(c,
        CopperItem::Via { protection, .. } if protection.plugged == [Some(true), None])));
}

/// `TENTING_FRONT` and `TENTING_BACK` say which vias are covered. A solder mask layer says it of
/// every via, so it has the last word; without one, the mark is all there is.
#[test]
fn tenting_marks_count_where_no_mask_says_otherwise() {
    let drills = with_layer(7, "DRILL", "DRILLS", "START_NAME=F.CU\nEND_NAME=B.CU\n");
    let marks = with_layer(8, "DOCUMENT", "TENTING_FRONT", "")
        + &with_layer(9, "DOCUMENT", "TENTING_BACK", "");
    let (_, files) = drilled_job(1);
    let read = |matrix: &str, front: Option<&str>| {
        let job = read_job(INFO, format!("{matrix}{drills}{marks}").as_bytes()).expect("matrix");
        let mut t = MemTree(files.0.clone());
        for (layer, text) in [
            ("tenting_front", Some("P 5 5 0 P 0 8 0.0\n")),
            ("tenting_back", Some("")),
            ("f.mask", front),
            ("b.mask", front.map(|_| "")),
        ] {
            if let Some(text) = text {
                let path = format!("steps/pcb/layers/{layer}/features");
                t.0.insert(path, format!("UNITS=MM\n$0 r800.0\n{text}").into_bytes());
            }
        }
        let out = job.read(&t).expect("reads");
        let tented = out.board.copper.iter().find_map(|c| match c {
            CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        });
        let notes: Vec<String> = out.notes.into_iter().map(|n| n.message).collect();
        (tented.expect("a via"), notes.join("\n"))
    };
    let bare = STACK_MATRIX.replace("SOLDER_MASK", "SILK_SCREEN");
    let (tented, notes) = read(&bare, None);
    assert_eq!(tented, [Some(true), None]);
    assert!(notes.contains("1 via tenting sides unavailable"), "{notes}");
    assert!(!notes.contains("documentation feature(s)"), "{notes}");
    let (tented, notes) = read(STACK_MATRIX, Some(""));
    assert_eq!(tented, [Some(true); 2]);
    assert!(!notes.contains("tenting mark"), "{notes}");
    let (tented, notes) = read(STACK_MATRIX, Some("P 5 5 0 P 0 8 0.0\n"));
    assert_eq!(tented, [Some(false), Some(true)]);
    assert!(notes.contains("1 via tenting mark(s) omitted"), "{notes}");
}

/// The separate netlist against the nets of the layout.
#[test]
fn the_cadnet_netlist_is_compared_and_fills_what_the_layout_does_not_say() {
    let front = "UNITS=MM\n$0 r500.0\nP 1 1 0 P 0 8 0.0\nP 2 1 0 P 0 8 0.0\nP 3 1 0 P 0 8 0.0\n";
    let (job, t) = copper_job(front);
    let read = |eda: &str, points: &str| {
        let mut t = MemTree(t.0.clone());
        t.0.insert("steps/pcb/eda/data".into(), eda.as_bytes().to_vec());
        let list = format!("H optimize n staggered n\n$0 $NONE$\n$1 A\n$2 B\n#\n{points}");
        t.0.insert(
            "steps/pcb/netlists/cadnet/netlist".into(),
            list.into_bytes(),
        );
        let out = job.read(&t).expect("reads");
        let nets: Vec<Option<String>> = (out.board.copper.iter())
            .map(|c| c.net().map(str::to_string))
            .collect();
        let notes: Vec<String> = out.notes.into_iter().map(|n| n.message).collect();
        let said: Vec<String> = notes.into_iter().filter(|n| n.contains("cadnet")).collect();
        (nets, said)
    };
    let name = |n: &str| Some(n.to_string());
    let eda = "LYR f.cu\nNET $NONE$\nFID C 0 2\nNET A\nFID C 0 0\nNET B\nFID C 0 1\n";
    let points = "1 0 1 1 T 0.5 0.5 e s\n2 0 2 1 T 0.5 0.5 e s\n0 0 3 1 T 0.5 0.5 e s\n";
    // Both say the same, so there is nothing to say.
    let nets = vec![name("A"), name("B"), None];
    assert_eq!(read(eda, points), (nets.clone(), vec![]));
    // Another net, a place without a pad, the bottom side, and a line that is no point.
    let (kept, said) = read(
        eda,
        "2 0 1 1 T\n1 0 9 9 T\n1 0 1 1 D\n7 0 1 1 T\nx\n1 0 3 1 T\n",
    );
    assert_eq!(kept, nets);
    assert_eq!(said.len(), 3, "{said:?}");
    for (count, what) in [
        ("2 record(s)", "cannot be read"),
        ("2 point(s)", "no pad or via"),
        ("2 point(s)", "another net"),
    ] {
        let found = said.iter().any(|n| n.contains(count) && n.contains(what));
        assert!(found, "{count} {what}: {said:?}");
    }
    // The layout does not name the second pad, so its net comes from here.
    let (filled, said) = read("LYR f.cu\nNET A\nFID C 0 0\n", points);
    assert_eq!(filled, nets);
    assert!(
        matches!(said.as_slice(), [one] if one.contains("1 pad(s) and via(s) have their net")),
        "{said:?}"
    );
}

/// A sheet without a thickness leaves a gap, so no sheets are given and what is said of them is
/// counted; a copper weight that is not the thickness is counted too.
#[test]
fn a_stack_with_a_gap_lists_no_sheets() {
    let (job, t) = good();
    let read = |path: &str, text: &str| {
        let mut t = MemTree(t.0.clone());
        let path = format!("steps/pcb/layers/{path}/attrlist");
        t.0.insert(path, text.as_bytes().to_vec());
        let out = job.read(&t).expect("reads");
        let said = (out.notes.iter())
            .find(|n| n.message.contains("stack attribute(s)"))
            .map(|n| n.message.clone());
        (out.board.strata, said)
    };
    let (sheets, said) = read("f.cu", ".layer_dielectric=0.035\n.copper_weight=35.0\n");
    assert_eq!(sheets.len(), 5);
    assert_eq!(sheets[2].material.as_deref(), Some("x"));
    assert_eq!(said, None);
    let (sheets, said) = read("f.cu", ".layer_dielectric=0.035\n.copper_weight=70.0\n");
    assert_eq!(sheets.len(), 5);
    assert!(said.is_some_and(|n| n.starts_with("ODB++: 1 stack")));
    for weight in ["unknown", "NaN", "inf", "-35.0"] {
        let text = format!(".layer_dielectric=0.035\n.copper_weight={weight}\n");
        let (sheets, said) = read("f.cu", &text);
        assert_eq!(sheets.len(), 5);
        assert!(said.is_some_and(|n| n.starts_with("ODB++: 1 stack")));
    }
    let (sheets, said) = read("dielectric_1", ".layer_dielectric=0\n.loss_tangent=0.02\n");
    assert!(sheets.is_empty());
    // The material of the four others, and the loss tangent.
    assert!(said.is_some_and(|n| n.starts_with("ODB++: 5 stack")));
    // A mask without a thickness is no gap.
    assert_eq!(read("f.mask", ".layer_dielectric=0\n").0.len(), 4);
}

#[test]
fn attributes_past_the_first_64_of_a_file_share_one_note() {
    let long = format!(".A{}", "x".repeat(4000));
    let mut text = format!("UNITS=MM\n$0 r500.0\n@0 {long}\nL 0 0 1 1 0 P 0 ;0\n");
    for i in 1..70 {
        text.push_str(&format!("@{i} .name_{i}\nL 0 0 1 1 0 P 0 ;{i}\n"));
    }
    let (job, t) = copper_job(&text);
    let notes = notes_of(&job, &t);
    let of = |what: &str| notes.iter().filter(|n| n.contains(what)).count();
    assert_eq!(of("1 occurrence(s) of feature attribute "), 64);
    assert_eq!(
        of("6 occurrence(s) of 6 other feature attribute(s) on F.CU (features) are not read"),
        1
    );
    // A long name is cut short in its note.
    assert_eq!(of(".Axxx"), 1);
    assert!(notes.iter().all(|n| n.len() < 400));
}

#[test]
fn the_attributes_of_many_layers_share_a_limit_of_notes() {
    const LAYERS: usize = 40;
    let mut matrix = STACK_MATRIX.to_string();
    for i in 0..LAYERS {
        matrix.push_str(&with_layer(20 + i, "DOCUMENT", &format!("DOC_{i}"), ""));
    }
    let mut text = String::from("UNITS=MM\n$0 r500.0\n");
    for i in 0..64 {
        text.push_str(&format!("@{i} .name_{i}\nL 0 0 1 1 0 P 0 ;{i}\n"));
    }
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    for i in 0..LAYERS {
        t.0.insert(
            format!("steps/pcb/layers/doc_{i}/features"),
            text.clone().into_bytes(),
        );
    }
    let notes = notes_of(&job, &t);
    let of = |what: &str| notes.iter().filter(|n| n.contains(what)).count();
    assert_eq!(of("1 occurrence(s) of feature attribute "), 2000);
    // 31 layers of 64 are 1,984. The next has 16 of its own, and one note counts each layer's rest.
    assert_eq!(of("48 occurrence(s) of 48 other feature attribute(s)"), 1);
    assert_eq!(of("64 occurrence(s) of 64 other feature attribute(s)"), 8);
}

/// A job with the part `name` on the top, and silkscreen above and below the copper.
fn part_job(name: &str) -> (Job, MemTree) {
    let parts = with_layer(7, "COMPONENT", "COMP_+_TOP", "");
    let matrix = format!("{STACK_MATRIX}{parts}").replace("SOLDER_MASK", "SILK_SCREEN");
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert(
        "steps/pcb/layers/comp_+_top/components".into(),
        format!("UNITS=MM\nCMP 0 1 2 0 N {name} PKG\nTOP 0 0 0 0 N 0 0 1\n").into_bytes(),
    );
    (job, t)
}

fn silk_text(name: &str, strokes: usize) -> Vec<u8> {
    let records = "L 0 0 1 1 0 P 0 ;0=0\n".repeat(strokes);
    format!("UNITS=MM\n$0 r150.0\n@0 .string\n&0 {name}\n{records}").into_bytes()
}

#[test]
fn a_text_belongs_to_the_part_it_names_on_its_own_side() {
    let (job, mut t) = part_job("R1");
    let (top, bottom) = (
        "steps/pcb/layers/f.mask/features",
        "steps/pcb/layers/b.mask/features",
    );
    let owners = |t: &MemTree| -> Vec<Option<String>> {
        let board = job.read(t).expect("reads").board;
        board
            .graphics
            .iter()
            .filter_map(|g| match g {
                board_model::Graphic::Line { owner, .. } => Some(owner.clone()),
                _ => None,
            })
            .collect()
    };
    t.0.insert(top.into(), silk_text("R1", 2));
    t.0.insert(bottom.into(), silk_text("R1", 1));
    let part = Some("R1".to_string());
    assert_eq!(owners(&t), [part.clone(), part, None]);
    t.0.insert(top.into(), silk_text("R2", 1));
    assert_eq!(owners(&t), [None, None]);
}

#[test]
fn a_long_part_name_is_not_copied_without_limit() {
    // 17,000 copies of 4,000 bytes are over the limit of 64 MiB.
    let name = "R".repeat(4000);
    let (job, mut t) = part_job(&name);
    assert!(job.read(&t).is_ok());
    t.0.insert(
        "steps/pcb/layers/f.mask/features".into(),
        silk_text(&name, 17_000),
    );
    let why = read_err(&job, &t);
    assert!(why.contains("silkscreen repeats too many bytes"), "{why}");

    let features: String = (0..17_000).map(|i| format!("FID C 0 {i}\n")).collect();
    let (job, mut t) = part_job(&name);
    t.0.insert(
        "steps/pcb/eda/data".into(),
        format!("LYR f.cu\nNET A\nSNT TOP T 0 0\n{features}").into_bytes(),
    );
    let why = read_err(&job, &t);
    assert!(why.contains("pins repeat too many bytes"), "{why}");
}

// ---- Blind vias ------------------------------------------------------------------------------

/// A four-layer job with one via hit at (5, 5) in each of the spans given, and via pads there:
/// the layer, the symbol, and the net of each.
fn blind_job(spans: &[(&str, &str)], pads: &[(&str, &str, &str)]) -> (Job, MemTree) {
    let mut matrix = "STEP {\nCOL=1\nNAME=PCB\n}\n".to_string();
    let copper = ["F.CU", "IN1.CU", "IN2.CU", "B.CU"];
    for (i, name) in copper.iter().enumerate() {
        matrix.push_str(&with_layer(i + 1, "SIGNAL", name, ""));
    }
    for (i, (start, end)) in spans.iter().enumerate() {
        let more = format!("START_NAME={start}\nEND_NAME={end}\n");
        matrix.push_str(&with_layer(i + 5, "DRILL", &format!("DRILLS{i}"), &more));
    }
    let (job, mut t) = tree(&matrix, SQUARE, None);
    for i in 0..spans.len() {
        let folder = format!("steps/pcb/layers/drills{i}");
        t.0.insert(
            format!("{folder}/tools"),
            b"UNITS=MM\nTOOLS {\nTYPE=VIA\nFINISH_SIZE=0.3\nDRILL_SIZE=0.3\n}\n".to_vec(),
        );
        t.0.insert(
            format!("{folder}/features"),
            b"UNITS=MM\n$0 r300.0\nP 5 5 0 P 0 8 0.0\n".to_vec(),
        );
    }
    let mut nets = "LYR f.cu in1.cu in2.cu b.cu\n".to_string();
    for (layer, symbol, net) in pads {
        t.0.insert(
            format!("steps/pcb/layers/{layer}/features"),
            format!("UNITS=MM\n$0 {symbol}\n@0 .pad_usage\nP 5 5 0 P 0 8 0.0 ;0=1\n").into_bytes(),
        );
        let index = copper.iter().position(|c| c.to_lowercase() == *layer);
        let index = index.expect("a copper layer");
        nets.push_str(&format!("NET {net}\nFID C {index} 0\n"));
    }
    t.0.insert("steps/pcb/eda/data".into(), nets.into_bytes());
    (job, t)
}

type Ring<'a> = (f64, Option<&'a str>, Option<(usize, usize)>);

/// Each via's ring, net, and layers.
fn rings(out: &ReadOutcome) -> Vec<Ring<'_>> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                diameter,
                net,
                layers,
                ..
            } => Some((*diameter, net.as_deref(), *layers)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_blind_via_takes_the_ring_and_net_of_a_pad_on_its_own_layers() {
    let spans = [("F.CU", "IN1.CU"), ("IN2.CU", "B.CU")];
    let pads = [
        ("f.cu", "r600.0", "OTHER"),
        ("in1.cu", "r600.0", "OTHER"),
        ("in2.cu", "r800.0", "SIG"),
        ("b.cu", "r800.0", "SIG"),
    ];
    let (job, t) = blind_job(&spans, &pads);
    let out = job.read(&t).expect("reads");
    assert_eq!(
        rings(&out),
        [
            (0.6, Some("OTHER"), Some((0, 1))),
            (0.8, Some("SIG"), Some((2, 3)))
        ]
    );
    // Without the upper via, its two pads match no drill hit, and that is said.
    let (job, t) = blind_job(&spans[1..], &pads);
    let out = job.read(&t).expect("reads");
    assert_eq!(rings(&out), [(0.8, Some("SIG"), Some((2, 3)))]);
    assert!(out.notes.iter().any(|n| n
        .message
        .contains("2 via pad(s) on copper layers match no via drill hit")));
}

#[test]
fn vias_keep_rings_of_different_sizes_by_layer() {
    let read = |bottom| {
        let pads = [("f.cu", "r600.0", "SIG"), ("b.cu", bottom, "SIG")];
        let (job, t) = blind_job(&[("F.CU", "B.CU")], &pads);
        let out = job.read(&t).expect("reads");
        assert_eq!(rings(&out), [(0.6, Some("SIG"), Some((0, 3)))]);
        assert!(!out
            .notes
            .iter()
            .any(|n| n.message.contains("different sizes")));
        out.board.via_rings.into_values().collect::<Vec<_>>()
    };
    assert_eq!(read("r600.0"), Vec::<Vec<(usize, f64)>>::new());
    // The inner layers have no via pad, so nothing is said of them.
    assert_eq!(read("r800.0"), [vec![(3, 0.8)]]);
}

#[test]
fn copper_and_silkscreen_layers_without_a_features_file_are_counted() {
    let silk = with_layer(7, "SILK_SCREEN", "F.SILK", "");
    let (job, mut t) = tree(&format!("{STACK_MATRIX}{silk}"), SQUARE, Some(SQUARE_EDGES));
    let said = |t: &MemTree, what: &str| {
        let what = format!("Dropped: ODB++: {what} layer(s) have no features file");
        notes_of(&job, t).iter().any(|n| n.starts_with(&what))
    };
    let folder = "steps/pcb/layers";
    let empty = b"UNITS=MM\nF 0\n".to_vec();
    t.0.insert(format!("{folder}/f.cu/features"), empty.clone());
    // A file of another name is not the one that is read.
    t.0.insert(format!("{folder}/b.cu/other"), empty.clone());
    assert!(said(&t, "1 copper") && said(&t, "1 silkscreen"));
    t.0.insert(format!("{folder}/b.cu/features"), empty.clone());
    t.0.insert(format!("{folder}/f.silk/features"), empty);
    assert!(!said(&t, "1 copper") && !said(&t, "1 silkscreen"));
}

#[test]
fn parts_follow_the_unit_of_their_own_file() {
    let (job, mut t) = part_job("R1");
    let at = job.read(&t).expect("reads").board.components[0].at;
    assert_eq!((at.x, at.y), (1.0, 2.0));
    let path = "steps/pcb/layers/comp_+_top/components";
    let text = String::from_utf8(t.0[path].clone()).expect("text");
    let inches = text.replace("UNITS=MM", "UNITS=INCH");
    t.0.insert(path.into(), inches.into_bytes());
    let at = job.read(&t).expect("reads").board.components[0].at;
    assert!((at.x - 25.4).abs() < 1e-9 && (at.y - 50.8).abs() < 1e-9);
    let microns = text.replace("UNITS=MM", "UNITS=MICRON");
    t.0.insert(path.into(), microns.into_bytes());
    assert!(matches!(job.read(&t), Err(ReadError::NotYet(why)) if why.contains("MICRON")));
}

#[test]
fn a_line_without_length_at_a_corner_does_not_replace_the_outline() {
    let dot = SQUARE_EDGES.replace("$0 r100.0\n", "$0 r100.0\nL 0 0 0 0 0 P 0\n");
    let (job, t) = tree(STACK_MATRIX, SQUARE, Some(&dot));
    let out = job.read(&t).expect("reads");
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert!((signed_area(&out.board.outline.outer) - 100.0).abs() < 1e-9);
    let notes = notes_of(&job, &t);
    assert!(notes.iter().any(|n| n.contains("1 record(s)")), "{notes:?}");
    assert!(!notes.iter().any(|n| n.contains("no exact edges")));
}

#[test]
fn a_feature_past_the_first_100_000_still_has_its_part() {
    let (job, mut t) = part_job("R1");
    let front = format!(
        "UNITS=MM\n$0 r500.0\n@0 .pad_usage\n{}P 5 5 0 P 0 8 0.0 ;0=0\n",
        "L 0 0 1 1 0 P 0\n".repeat(100_000)
    );
    t.0.insert("steps/pcb/layers/f.cu/features".into(), front.into_bytes());
    t.0.insert(
        "steps/pcb/eda/data".into(),
        b"LYR f.cu\nNET A\nSNT TOP T 0 0\nFID C 0 100000\n".to_vec(),
    );
    let board = job.read(&t).expect("reads").board;
    assert!(board.copper.iter().any(|c| matches!(c,
        CopperItem::Pad { owner: Some(part), number: Some(pin), .. } if part == "R1" && pin == "1")));
}

#[test]
fn one_odd_drill_hit_or_tool_does_not_refuse_the_board() {
    let matrix = format!(
        "{STACK_MATRIX}{}",
        with_layer(7, "DRILL", "DRILLS", "START_NAME=F.CU\nEND_NAME=B.CU\n")
    );
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    let good = "TOOLS {\nTYPE=VIA\nFINISH_SIZE=0.4\nDRILL_SIZE=0.4\n}\n";
    let vias = |job: &Job, t: &MemTree| {
        let out = job.read(t).expect("reads");
        let count = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { .. }))
            .count();
        let notes: Vec<String> = out.notes.iter().map(|n| n.message.clone()).collect();
        (count, notes)
    };
    for (tools, hit, note) in [
        (
            good.to_string(),
            "P NaN 5 0 P 0 8 0.0",
            "1 drill record(s) on DRILLS are not understood",
        ),
        (
            good.to_string(),
            "P 6 5 1 P 0 8 0.0",
            "1 drill hit(s) on DRILLS have no one tool",
        ),
        (
            format!("{good}TOOLS {{\nFINISH_SIZE=0.5\nDRILL_SIZE=0.5\n}}\n"),
            "P 6 5 1 P 0 8 0.0",
            "DRILLS: 1 drill tool(s) without a usable finished size or type",
        ),
        (
            format!("THICKNESS=1\n{good}"),
            "",
            "DRILLS: 1 drill tool setting(s) omitted",
        ),
    ] {
        t.0.insert("steps/pcb/layers/drills/tools".into(), tools.into_bytes());
        let features = format!("UNITS=MM\n$0 r400.0\n$1 r500.0\nP 5 5 0 P 0 8 0.0\n{hit}\n");
        t.0.insert(
            "steps/pcb/layers/drills/features".into(),
            features.into_bytes(),
        );
        let (count, notes) = vias(&job, &t);
        assert_eq!(count, 1, "{notes:?}");
        assert!(notes.iter().any(|n| n.contains(note)), "{notes:?}");
    }
}

/// A tool that drills 0.6 mm for a hole of 0.5 mm: the hole stays, whichever size its hit names.
#[test]
fn a_drill_larger_than_its_finished_hole_keeps_the_hole() {
    let matrix = format!(
        "{STACK_MATRIX}{}",
        with_layer(7, "DRILL", "DRILLS", "START_NAME=F.CU\nEND_NAME=B.CU\n")
    );
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert(
        "steps/pcb/layers/drills/tools".into(),
        b"UNITS=MM\nTOOLS {\nTYPE=VIA\nTYPE2=OTHER\nFINISH_SIZE=0.5\nDRILL_SIZE=0.6\n}\n".to_vec(),
    );
    for size in ["500.0", "600.0"] {
        let features = format!("UNITS=MM\n$0 r{size}\nP 5 5 0 P 0 8 0.0\n");
        t.0.insert(
            "steps/pcb/layers/drills/features".into(),
            features.into_bytes(),
        );
        let out = job.read(&t).expect("reads");
        let drills: Vec<f64> = (out.board.copper.iter())
            .filter_map(|c| match c {
                CopperItem::Via { drill, .. } => Some(*drill),
                _ => None,
            })
            .collect();
        assert_eq!(drills, [0.5], "{size}");
        for note in [
            "1 drill tool(s) whose drill size is not the finished size",
            "1 drill tool setting(s) omitted",
        ] {
            let said = out.notes.iter().any(|n| n.message.contains(note));
            assert!(said, "{note}: {:?}", out.notes);
        }
    }
}

#[test]
fn a_contour_inside_a_contour_drops_only_its_surface() {
    let (job, t) = copper_job(&format!(
        "{SYMBOLS}S P 0\nOB 0 0 I\nOB 1 1 I\nOS 2 1\nOS 2 2\nOS 1 1\nOE\nSE\nL 1 2 3 4 0 P 0\n"
    ));
    let out = job.read(&t).expect("reads");
    assert!(matches!(
        out.board.copper.as_slice(),
        [CopperItem::Track { .. }]
    ));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("open, has an arc")));
}

#[test]
fn an_unreadable_netlist_or_document_layer_does_not_refuse_the_board() {
    let matrix = format!("{STACK_MATRIX}{}", with_layer(7, "DOCUMENT", "NOTES", ""));
    let (job, mut t) = tree(&matrix, SQUARE, Some(SQUARE_EDGES));
    t.0.insert("steps/pcb/netlists/cadnet/netlist".into(), vec![255]);
    t.0.insert("steps/pcb/layers/notes/features".into(), vec![255]);
    let notes = notes_of(&job, &t);
    for what in [
        "the cadnet netlist cannot be read",
        "the feature attributes on NOTES (features) cannot be counted",
    ] {
        assert!(notes.iter().any(|n| n.contains(what)), "{notes:?}");
    }
}

// ---- Units -----------------------------------------------------------------------------------

/// The small job, its files without a unit line of their own, in a job of the unit `units`.
fn unsaid(units: &str) -> (Job, MemTree) {
    let (_, mut t) = copper_job(&format!(
        "{SYMBOLS}L 1 2 3 4 0 P 0\nP 5 5 1 P 0 8 30.0 ;0=0,1\n"
    ));
    for bytes in t.0.values_mut() {
        let text = String::from_utf8(std::mem::take(bytes)).expect("text");
        *bytes = text.replace("UNITS=MM\n", "").into_bytes();
    }
    let info = format!("UNITS={units}\n");
    let job = read_job(info.as_bytes(), STACK_MATRIX.as_bytes()).expect("job");
    (job, t)
}

/// The track's end and width, the pad's place, size, and turn, and the outline's area.
fn measures(job: &Job, t: &MemTree) -> [f64; 7] {
    let board = job.read(t).expect("reads").board;
    let mut out = [0.0; 7];
    for item in &board.copper {
        match item {
            CopperItem::Track { to, width, .. } => {
                out[0] = to.y;
                out[1] = *width;
            }
            CopperItem::Pad {
                at,
                size_x,
                rotation_deg,
                ..
            } => {
                out[2] = at.x;
                out[3] = *size_x;
                out[4] = *rotation_deg;
            }
            _ => {}
        }
    }
    out[5] = signed_area(&board.outline.outer);
    out[6] = board.thickness.unwrap_or_default();
    out
}

fn same(a: [f64; 7], b: [f64; 7]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
}

#[test]
fn a_file_without_a_unit_line_is_in_the_unit_of_its_job() {
    let mm = [4.0, 0.5, 5.0, 0.9, 330.0, 100.0, 1.6];
    let (job, t) = unsaid("MM");
    assert!(same(measures(&job, &t), mm), "{:?}", measures(&job, &t));
    // The same numbers in inches: lengths grow 25.4 times, an angle stays.
    let (job, t) = unsaid("INCH");
    let inch = [101.6, 12.7, 127.0, 22.86, 330.0, 64516.0, 40.64];
    assert!(same(measures(&job, &t), inch), "{:?}", measures(&job, &t));
}

#[test]
fn a_file_that_states_its_unit_uses_that_one() {
    // The job is in inches; its copper file says millimeters.
    let (job, mut t) = unsaid("INCH");
    let path = "steps/pcb/layers/f.cu/features";
    let text = String::from_utf8(t.0[path].clone()).expect("text");
    t.0.insert(path.into(), format!("UNITS=MM\n{text}").into_bytes());
    let mixed = [4.0, 0.5, 5.0, 0.9, 330.0, 64516.0, 40.64];
    assert!(same(measures(&job, &t), mixed), "{:?}", measures(&job, &t));
    // The unit line counts wherever it stands, and twice the same unit is one unit.
    t.0.insert(
        path.into(),
        format!("UNITS=MM\n{text}UNITS=MM\n").into_bytes(),
    );
    assert!(same(measures(&job, &t), mixed));
    t.0.insert(
        path.into(),
        format!("UNITS=MM\n{text}UNITS=INCH\n").into_bytes(),
    );
    assert!(read_err(&job, &t).contains("two different units"));
}

#[test]
fn a_length_is_bounded_after_it_is_in_millimeters() {
    // 100,000 mm is the limit: 3,900 inches are under it, 4,000 are over it.
    let copper = |x: &str| {
        let (job, t) = copper_job(&format!(
            "UNITS=INCH\n$0 r10.0\nL {x} 0 1 1 0 P 0\nL 0 0 1 1 0 P 0\n"
        ));
        job.read(&t).expect("reads").board.copper.len()
    };
    assert_eq!(copper("3900"), 2);
    for x in ["4000", "1e300", "1.7e308", "inf", "NaN"] {
        assert_eq!(copper(x), 1, "{x}");
    }
    // A symbol of 100 mm is the largest: 3,900 mils are 99.06 mm.
    let symbol = |name: &str| {
        let (job, t) = copper_job(&format!("UNITS=INCH\n$0 {name}\nL 0 0 1 1 0 P 0\n"));
        job.read(&t).expect("reads").board.copper.len()
    };
    assert_eq!((symbol("r3900"), symbol("r4000")), (1, 0));
}
