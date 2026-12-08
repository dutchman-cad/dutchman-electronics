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
        info::parse(b"UNITS=INCH\n"),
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
    let outcome = job.outcome();
    assert_eq!(outcome.board.name, "PCB");
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("not read yet")));
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.message.contains("2 key(s) or block(s)")));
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
