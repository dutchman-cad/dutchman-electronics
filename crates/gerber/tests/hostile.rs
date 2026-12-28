//! Hostile and mutated input: every case is an `Ok` read with notes or a `ReadError`, never a
//! panic, and ends within a bounded time.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

#[path = "../../../tests/support/mutations.rs"]
mod mutations;

use std::path::Path;
use std::time::{Duration, Instant};

use gerber::{read_set, read_set_for_design, SetFile};

/// A generous limit for one read, for a slow debug build on a busy runner.
const LIMIT: Duration = Duration::from_secs(60);

fn folder(name: &str) -> Vec<SetFile> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let mut files: Vec<SetFile> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_file())
        .map(|e| SetFile {
            name: e.file_name().to_string_lossy().into_owned(),
            bytes: std::fs::read(e.path()).unwrap(),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

/// Reads a set, whatever the outcome, and fails when it takes too long.
fn survive(what: &str, entry: &str, files: &[SetFile]) {
    let start = Instant::now();
    let _ = read_set(entry, files);
    assert!(
        start.elapsed() < LIMIT,
        "{what}: took {:?}",
        start.elapsed()
    );
}

/// One file on its own as a layer, as the single-file reader sees it.
fn layer(what: &str, bytes: &[u8]) {
    survive(
        what,
        "x.gbr",
        &[SetFile {
            name: "x.gbr".into(),
            bytes: bytes.to_vec(),
        }],
    );
}

/// The small oval-drills set with one file replaced (or added) by `bytes`.
fn in_set(name: &str, bytes: Vec<u8>) -> (String, Vec<SetFile>) {
    let mut files = folder("kicad-oval-drills");
    match files.iter_mut().find(|f| f.name == name) {
        Some(f) => f.bytes = bytes,
        None => files.push(SetFile {
            name: name.to_string(),
            bytes,
        }),
    }
    (job_or_layer(&files), files)
}

fn job_or_layer(files: &[SetFile]) -> String {
    files
        .iter()
        .find(|f| f.name.ends_with(".gbrjob"))
        .or_else(|| files.iter().find(|f| f.name.ends_with(".gtl")))
        // Altium names its top copper file this way; a drills-only set starts at any file.
        .or_else(|| {
            files
                .iter()
                .find(|f| f.name.ends_with("Copper_Signal_Top.gbr"))
        })
        .or_else(|| files.first())
        .map(|f| f.name.clone())
        .unwrap()
}

fn all_boards() -> Vec<(String, Vec<SetFile>)> {
    [
        "altium-all-features",
        "kicad-all-features",
        "kicad-all-features-plain",
        "kicad-all-features-separate-drills",
        "kicad-oval-drills",
    ]
    .iter()
    .map(|n| (n.to_string(), folder(n)))
    .collect()
}

/// A file of a set that can be read alone: a layer or a drill file (in a set with a layer).
fn read_file_mutated(board: &str, f: &SetFile, bytes: Vec<u8>, what: &str) {
    let label = format!("{board}/{}: {what}", f.name);
    if f.name.ends_with(".gbrjob") {
        let (entry, files) = in_set("k10-oval-drills-job.gbrjob", bytes);
        survive(&label, &entry, &files);
    } else if f.name.to_ascii_lowercase().ends_with(".drl")
        || f.name.to_ascii_lowercase().ends_with(".txt")
    {
        // A drill file next to the oval board's layers.
        let (entry, files) = in_set(&f.name, bytes);
        survive(&label, &entry, &files);
    } else {
        layer(&label, &bytes);
    }
}

fn real_files() -> Vec<(String, SetFile)> {
    let mut out = Vec::new();
    for (board, files) in all_boards() {
        for f in files {
            if f.name != "README.txt" {
                out.push((board.clone(), f));
            }
        }
    }
    out
}

fn run(cases: usize) {
    for (board, f) in real_files() {
        for case in 0..cases {
            let bytes = mutations::mutate(&f.bytes, case);
            read_file_mutated(&board, &f, bytes, &format!("mutation {case}"));
        }
    }
}

#[test]
fn mutation_smoke() {
    run(8);
}

#[test]
#[ignore = "extended deterministic mutation campaign"]
fn mutation_full() {
    run(128);
}

#[test]
fn every_file_cut_at_many_offsets() {
    for (board, f) in real_files() {
        let step = (f.bytes.len() / 24).max(1);
        for end in (0..f.bytes.len()).step_by(step) {
            read_file_mutated(
                &board,
                &f,
                f.bytes[..end].to_vec(),
                &format!("cut at {end}"),
            );
        }
    }
}

/// Lines of a file, with their line ends.
fn lines(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes
        .split_inclusive(|b| *b == b'\n')
        .map(<[u8]>::to_vec)
        .collect()
}

#[test]
fn lines_deleted_repeated_and_swapped() {
    for (board, f) in real_files() {
        let ls = lines(&f.bytes);
        if ls.is_empty() {
            continue;
        }
        let step = (ls.len() / 12).max(1);
        for i in (0..ls.len()).step_by(step) {
            let mut deleted = ls.clone();
            deleted.remove(i);
            read_file_mutated(&board, &f, deleted.concat(), &format!("delete line {i}"));

            let mut repeated = ls.clone();
            repeated.insert(i, ls[i].clone());
            read_file_mutated(&board, &f, repeated.concat(), &format!("repeat line {i}"));

            let mut many = ls.clone();
            many.splice(i..i, std::iter::repeat_n(ls[i].clone(), 500));
            read_file_mutated(&board, &f, many.concat(), &format!("repeat line {i} x500"));

            let mut swapped = ls.clone();
            let j = (i + 1) % ls.len();
            swapped.swap(i, j);
            read_file_mutated(&board, &f, swapped.concat(), &format!("swap {i} {j}"));
        }
    }
}

fn replaced(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    String::from_utf8_lossy(bytes)
        .replace(from, to)
        .into_bytes()
}

#[test]
fn units_swapped_and_formats_changed() {
    for (board, f) in real_files() {
        for (from, to) in [
            ("%MOMM*%", "%MOIN*%"),
            ("%MOIN*%", "%MOMM*%"),
            ("METRIC", "INCH"),
            ("INCH", "METRIC"),
            ("%FSLAX46Y46*%", "%FSLAX24Y24*%"),
            ("%FSLAX46Y46*%", "%FSTAX46Y46*%"),
            ("%FSLAX46Y46*%", "%FSLAX99Y99*%"),
            ("G01*", "G03*"),
            ("G75*", "G74*"),
            ("%LPD*%", "%LPC*%"),
            ("D02*", "D01*"),
            ("G36*", "G37*"),
            ("G37*", "G36*"),
        ] {
            read_file_mutated(
                &board,
                &f,
                replaced(&f.bytes, from, to),
                &format!("{from} to {to}"),
            );
        }
    }
}

#[test]
fn a_set_without_its_job_file_or_with_files_missing() {
    for (board, files) in all_boards() {
        let entry = job_or_layer(&files);
        let without_job: Vec<SetFile> = files
            .iter()
            .filter(|f| !f.name.ends_with(".gbrjob"))
            .cloned()
            .collect();
        if let Some(top) = without_job.iter().find(|f| f.name.ends_with(".gtl")) {
            survive(&board, &top.name, &without_job);
        }
        for i in 0..files.len() {
            let mut fewer = files.clone();
            fewer.remove(i);
            if fewer.iter().any(|f| f.name == entry) {
                survive(&format!("{board} without file {i}"), &entry, &fewer);
            }
        }
        // The same file twice, and every file empty.
        let mut twice = files.clone();
        twice.extend(files.clone());
        survive(&format!("{board} twice"), &entry, &twice);
        let empty: Vec<SetFile> = files
            .iter()
            .map(|f| SetFile {
                name: f.name.clone(),
                bytes: Vec::new(),
            })
            .collect();
        survive(&format!("{board} empty"), &entry, &empty);
        survive(&format!("{board} no such entry"), "nothing.gbr", &files);
    }
}

#[test]
fn unknown_commands_and_attributes_are_noted_not_fatal() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n";
    for body in [
        "%ZZ,1,2,3*%\n",
        "%TF.NoSuchAttribute,a,b,c*%\n",
        "%TA.NoSuchAttribute*%\n",
        "%TO.N,,,*%\n",
        "%TD.Nothing*%\n%TD*%\n",
        "G99*\n",
        "M99*\n",
        "D0*\nD1*\nD2*\nD3*\n",
        "D4294967296*\n",
        "%ADD10Z,1*%\n",
        "%ADD10*%\n",
        "%ADD*%\n",
        "%ADD10C*%\n",
        "%ADD10C,*%\n",
        "%ADD10C,1,2,3,4,5,6,7,8,9*%\n",
        "%AMX*%\n",
        "%AM*%\n",
        "%LPX*%\n",
        "%LM*%\n%LR*%\n%LS*%\n",
        "%IP*%\n%IR*%\n%OF*%\n%SF*%\n",
        "G04 \u{feff}\u{0}*\n",
        "%TF.FileFunction*%\n",
        "%TF.FileFunction,Copper,L,Top*%\n",
        "%TF.FileFunction,Copper,L99999999999999999999,Top*%\n",
        "%TF.FilePolarity,Maybe*%\n",
        "%TF.SameCoordinates,\\u{110000}*%\n",
        "%%\n",
        "%\n",
        "*\n*\n*\n",
    ] {
        layer(body, format!("{head}{body}M02*\n").as_bytes());
        layer(body, format!("{head}{body}").as_bytes());
    }
}

#[test]
fn oversize_coordinates_and_counts() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\n";
    let nines = "9".repeat(5000);
    for body in [
        format!("X{nines}Y0D03*\n"),
        "X999999999999999Y999999999999999D03*\n".to_string(),
        "X-999999999999999Y-999999999999999D01*\n".to_string(),
        "X99999999999999999999D03*\n".to_string(),
        "X0Y0D01*\nX999999999999999Y999999999999999D01*\n".to_string(),
        "X1.5e300Y0D03*\n".to_string(),
        "X0Y0D03*\n".repeat(200_000),
        "X0Y0D02*\nX1Y1D01*\n".repeat(100_000),
        "X1Y1Y2X3X4D03*\n".to_string(),
        "XY D03*\n".to_string(),
        "X+Y-D03*\n".to_string(),
        format!("%ADD11C,{nines}*%\nD11*\nX0Y0D03*\n"),
        "%ADD11C,1e308*%\nD11*\nX0Y0D01*\nX1Y0D01*\n".to_string(),
        "%ADD11C,1e308*%\nD11*\nX0Y0D03*\n".to_string(),
        "%ADD11R,1e308X1e308*%\nD11*\nX0Y0D03*\n".to_string(),
        "%ADD11P,1e9X1000000000X0*%\nD11*\nX0Y0D03*\n".to_string(),
        "%ADD11P,1X99999999999*%\nD11*\nX0Y0D03*\n".to_string(),
        "%ADD99999999999C,1*%\n".to_string(),
        "%ADD2147483648C,1*%\nD2147483648*\n".to_string(),
        "%ADD10C,1*%\n".repeat(150_000),
        "%TA.A,1*%\n".repeat(100_000),
        "%TO.C,R1*%\n%TO.P,R1,1*%\nX0Y0D03*\n".repeat(50_000),
    ] {
        layer("oversize", format!("{head}{body}M02*\n").as_bytes());
    }
}

#[test]
fn zero_size_and_negative_apertures() {
    for aperture in [
        "C,0",
        "C,-1",
        "C,1,0",
        "C,1,-1",
        "C,1,2",
        "R,0X0",
        "R,-1X-1",
        "R,1X0",
        "O,0X0",
        "O,-1X1",
        "P,0X3",
        "P,1X2",
        "P,1X3X0X0",
        "P,1X3X360X0",
        "P,1X1000",
        "P,-1X3",
        "P,1X3X1X1",
        "C,nan",
        "C,inf",
        "C,1,1e999",
    ] {
        let text = format!(
            "%FSLAX46Y46*%\n%MOMM*%\n%ADD10{aperture}*%\nD10*\nX0Y0D03*\nX1000000Y0D01*\n\
             G36*\nX0Y0D02*\nX1000000Y0D01*\nX1000000Y1000000D01*\nG37*\nM02*\n"
        );
        layer(aperture, text.as_bytes());
    }
}

#[test]
fn macros_nested_self_referencing_and_huge() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n";
    let deep_parens = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
    let long_sum = vec!["1"; 20_000].join("+");
    let many_primitives = "1,1,1,0,0*\n".repeat(20_000);
    let many_vars = (1..5000)
        .map(|i| format!("${i}=${}+1*\n", i.max(2) - 1))
        .collect::<String>();
    let cases = [
        // A macro that names itself, and two that name each other.
        "%AMA*\n%ADD10A,1*%\n".to_string(),
        "%AMA*\n1,1,$1,0,0*\nA,1*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n1,1,$1,0,0*%\n%AMA*\n1,1,$1,0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        format!("%AMA*\n1,1,{deep_parens},0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n"),
        format!("%AMA*\n1,1,{long_sum},0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n"),
        format!("%AMA*\n{many_primitives}%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n"),
        format!("%AMA*\n{many_vars}1,1,$4999,0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n"),
        "%AMA*\n$1=$1x$1*\n1,1,$1,0,0*%\n%ADD10A,1e200*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n1,1,1/0,0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n$99999999999=1*\n1,1,$99999999999,0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n4,1,99999,0,0,1,1*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n4,1,3,0,0,1,1,2,2,0,0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n5,1,999999999,0,0,1,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n6,0,0,1,0.1,0.1,999999999,0.1,1,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n7,0,0,1,0,0.1,0,0*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n7,0,0,1,2,-1,1e300*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        concat!(
            "%AMA*\n20,1,1,0,0,0,0,0*\n21,1,-1,-1,0,0,0*\n22,1,0,0,0,0,0*%\n",
            "%ADD10A,1*%\nD10*\nX0Y0D03*\n"
        )
        .to_string(),
        "%AMA*\n0 comment*\n99,1,2,3*%\n%ADD10A,1*%\nD10*\nX0Y0D03*\n".to_string(),
        "%AMA*\n1,1,1,0,0*".to_string(),
        "%AMA*%\n%ADD10A*%\nD10*\nX0Y0D03*\n".to_string(),
        format!("%AM{}*\n1,1,1,0,0*%\n", "N".repeat(100_000)),
    ];
    for (i, body) in cases.iter().enumerate() {
        layer(
            &format!("macro {i}"),
            format!("{head}{body}M02*\n").as_bytes(),
        );
    }
    // Many macros, each used.
    let mut many = String::from(head);
    for i in 0..5000 {
        many.push_str(&format!("%AMM{i}*\n1,1,1,0,0*%\n%ADD{}M{i},1*%\n", i + 10));
    }
    layer("many macros", many.as_bytes());
}

#[test]
fn block_apertures_nested_self_referencing_and_unclosed() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\n";
    let nested = |n: usize| {
        let mut s = String::new();
        for i in 0..n {
            s.push_str(&format!("%ABD{}*%\n", 100 + i));
        }
        s.push_str("D10*\nX0Y0D03*\n");
        for _ in 0..n {
            s.push_str("%AB*%\n");
        }
        s
    };
    let mut cases = vec![
        // A block flashing itself.
        "%ABD100*%\nD100*\nX0Y0D03*\n%AB*%\nD100*\nX0Y0D03*\n".to_string(),
        // A block redefined inside itself, and closed with nothing open.
        "%ABD100*%\n%ABD100*%\nD10*\nX0Y0D03*\n%AB*%\n%AB*%\n".to_string(),
        "%AB*%\n%AB*%\n".to_string(),
        // Unclosed.
        "%ABD100*%\nD10*\nX0Y0D03*\n".to_string(),
        "%ABD0*%\n%AB*%\n".to_string(),
        "%ABD9*%\n%AB*%\n".to_string(),
        "%ABD99999999999*%\n%AB*%\n".to_string(),
        "%AB*%\n".to_string(),
        "%ABD100*%\n%AB*%\nD100*\nX0Y0D03*\n".to_string(),
        nested(8),
        nested(16),
        nested(17),
        nested(200),
    ];
    // A block of many objects flashed many times.
    let mut heavy = String::from("%ABD100*%\nD10*\n");
    heavy.push_str(&"X0Y0D03*\n".repeat(1000));
    heavy.push_str("%AB*%\nD100*\n");
    heavy.push_str(&"X1000000Y0D03*\n".repeat(1000));
    cases.push(heavy);
    // A block with a step and repeat inside, and the reverse.
    cases.push(
        "%ABD100*%\n%SRX10Y10I1J1*%\nD10*\nX0Y0D03*\n%SR*%\n%AB*%\nD100*\nX0Y0D03*\n".to_string(),
    );
    cases.push(
        "%SRX10Y10I1J1*%\n%ABD100*%\nD10*\nX0Y0D03*\n%AB*%\n%SR*%\nD100*\nX0Y0D03*\n".to_string(),
    );
    for (i, body) in cases.iter().enumerate() {
        layer(
            &format!("block {i}"),
            format!("{head}{body}M02*\n").as_bytes(),
        );
    }
}

#[test]
fn step_and_repeat_counts_and_nesting() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\n";
    let mut cases: Vec<String> = [
        "X1Y1I0J0",
        "X10Y10I1J1",
        "X100Y100I1J1",
        "X1000Y1000I1J1",
        "X100000Y100000I1J1",
        "X4294967295Y4294967295I1J1",
        "X99999999999999999999Y1I1J1",
        "X0Y0I1J1",
        "X-1Y-1I1J1",
        "X1.5Y1I1J1",
        "X2Y2I-1J-1",
        "X2Y2I1e300J1e300",
        "X2Y2Inan Jinf",
        "X2Y2",
        "X2Y2I1",
        "",
    ]
    .iter()
    .map(|sr| format!("%SR{sr}*%\nX0Y0D03*\n%SR*%\n"))
    .collect();
    // Unclosed, nested, and closed with nothing open.
    cases.push("%SRX3Y3I1J1*%\nX0Y0D03*\n".to_string());
    cases.push("%SR*%\n%SR*%\n".to_string());
    cases.push("%SRX3Y3I1J1*%\n%SRX3Y3I1J1*%\nX0Y0D03*\n%SR*%\n%SR*%\n".to_string());
    cases.push(format!(
        "{}X0Y0D03*\n{}",
        "%SRX2Y2I1J1*%\n".repeat(40),
        "%SR*%\n".repeat(40)
    ));
    // Repeats of a long run of objects, a region and a region inside.
    cases.push(format!(
        "%SRX30Y30I1J1*%\n{}%SR*%\n",
        "X0Y0D03*\n".repeat(1000)
    ));
    cases.push(
        "%SRX50Y50I1J1*%\nG36*\nX0Y0D02*\nX1000000Y0D01*\nX0Y1000000D01*\nG37*\n%SR*%\n"
            .to_string(),
    );
    for (i, body) in cases.iter().enumerate() {
        layer(&format!("sr {i}"), format!("{head}{body}M02*\n").as_bytes());
    }
}

/// A file the board does not use is not expanded: this one would pass the limit per file, and
/// thirty of them filled the memory.
#[test]
fn step_and_repeat_in_unused_files_makes_no_objects() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10R,1X1*%\n";
    let repeat = "%SRX1000Y1500I2J2*%\nD10*\nX0Y0D03*\nX0Y0D03*\n%SR*%\nM02*\n";
    let mut files = vec![SetFile {
        name: "top.gbr".into(),
        bytes: format!("%TF.FileFunction,Copper,L1,Top*%\n{head}D10*\nX0Y0D03*\nM02*\n").into(),
    }];
    files.extend((0..30).map(|i| SetFile {
        name: format!("x{i:02}.gbr"),
        bytes: format!("%TF.FileFunction,Drawing*%\n{head}{repeat}").into(),
    }));
    let out = read_set("top.gbr", &files).unwrap();
    assert_eq!(out.board.copper.len(), 1);
    let omitted = out
        .notes
        .iter()
        .find(|n| n.message.starts_with("omitted (drawing"))
        .unwrap();
    assert!(omitted.message.contains("x00.gbr") && omitted.message.contains("x29.gbr"));
}

#[test]
fn unclosed_regions_and_odd_arcs() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\n";
    let cases = [
        // Unclosed, empty, one point, open contour, and a region inside a region.
        "G36*\nX0Y0D02*\nX1000000Y0D01*\nX1000000Y1000000D01*\n",
        "G36*\nG37*\n",
        "G36*\nX0Y0D02*\nG37*\n",
        "G36*\nX0Y0D02*\nX1000000Y0D01*\nG37*\n",
        "G36*\nG36*\nX0Y0D02*\nX1000000Y0D01*\nX0Y1000000D01*\nG37*\nG37*\n",
        "G37*\nG37*\n",
        "G36*\nX0Y0D03*\nG37*\n",
        "G36*\nD10*\nX0Y0D02*\nX1Y1D01*\nX0Y1D01*\nG37*\n",
        // A contour that crosses itself, and one with zero area.
        "G36*\nX0Y0D02*\nX1000000Y1000000D01*\nX1000000Y0D01*\nX0Y1000000D01*\nG37*\n",
        "G36*\nX0Y0D02*\nX0Y0D01*\nX0Y0D01*\nX0Y0D01*\nG37*\n",
        "G36*\nX0Y0D02*\nX1000000Y0D01*\nX2000000Y0D01*\nX0Y0D01*\nG37*\n",
        // Arcs whose centre is not equidistant from both ends.
        "G75*\nG03*\nX0Y0D02*\nX2000000Y0I1000000J0D01*\n",
        "G75*\nG03*\nX0Y0D02*\nX2000000Y0I5000000J0D01*\n",
        "G75*\nG02*\nX0Y0D02*\nX2000000Y0I0J0D01*\n",
        "G75*\nG02*\nX0Y0D02*\nX0Y0I1000000J0D01*\n",
        "G75*\nG03*\nX0Y0D02*\nX0Y0I0J0D01*\n",
        "G75*\nG03*\nX0Y0D02*\nX1000000Y1000000I-999999999999J1D01*\n",
        "G74*\nG03*\nX0Y0D02*\nX1000000Y0I1000000J0D01*\n",
        "G74*\nG02*\nX0Y0D02*\nX2000000Y0I1000000J0D01*\n",
        "G03*\nX0Y0D02*\nX1000000Y0I1000000J0D01*\n",
        "G75*\nG03*\nX0Y0D02*\nX1000000Y1000000I1000000J0D01*\nX0Y0I1J1D01*\nX1Y1I1J1D03*\n",
        "G75*\nG36*\nG03*\nX0Y0D02*\nX2000000Y0I1000000J0D01*\nX0Y0I1000000J0D01*\nG37*\n",
        "G75*\nG03*\nX0Y0D02*\nX0Y0I0J1000000D01*\n",
        "G75*\nG03*\nX0Y0D02*\nX1Y0I500000J0D01*\n",
        "G75*\nG03*\nX0Y0D02*\nX999999999999Y999999999999I1J1D01*\n",
        "G02*\nG01*\nG02*\nG03*\nG75*\nG74*\nG75*\nX0Y0D01*\n",
        // Polarity and mirroring around all of them.
        "%LPC*%\nG36*\nX0Y0D02*\nX1000000Y0D01*\nX0Y1000000D01*\nG37*\n%LPD*%\nX0Y0D03*\n",
        "%LMXY*%\n%LR45*%\n%LS0*%\nX0Y0D03*\n%LS-1*%\nX1Y1D03*\n%LS1e300*%\nX2Y2D03*\n",
        "%LR1e308*%\nX0Y0D03*\n%LRnan*%\nX0Y0D03*\n",
    ];
    for (i, body) in cases.iter().enumerate() {
        layer(
            &format!("shape {i}"),
            format!("{head}{body}M02*\n").as_bytes(),
        );
    }
}

#[test]
fn a_region_with_a_huge_number_of_vertices() {
    let mut text = String::from("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nG36*\nX0Y0D02*\n");
    for i in 1..300_000u64 {
        text.push_str(&format!(
            "X{}Y{}D01*\n",
            (i * 7919) % 100_000_000,
            i * 13 % 99_999_999
        ));
    }
    text.push_str("G37*\nM02*\n");
    layer("long region", text.as_bytes());
}

fn drill_in_set(drill: &str) -> (String, Vec<SetFile>) {
    in_set("hostile.drl", drill.as_bytes().to_vec())
}

#[test]
fn excellon_files_with_missing_tools_and_absurd_sizes() {
    let cases = [
        // No tool definitions, a tool selected but never defined.
        "M48\nMETRIC\n%\nX1Y1\nM30\n",
        "M48\nMETRIC\n%\nT1\nX1Y1\nM30\n",
        "M48\nMETRIC\nT1C0.3\n%\nT2\nX1Y1\nM30\n",
        // Absurd, zero and negative sizes.
        "M48\nMETRIC\nT1C0\n%\nT1\nX1Y1\nM30\n",
        "M48\nMETRIC\nT1C-1\n%\nT1\nX1Y1\nM30\n",
        "M48\nMETRIC\nT1C1e308\n%\nT1\nX1Y1\nM30\n",
        "M48\nMETRIC\nT1C99999999999999999999\n%\nT1\nX1Y1\nM30\n",
        "M48\nMETRIC\nT1Cnan\n%\nT1\nX1Y1\nM30\n",
        "M48\nINCH\nT1C1000000\n%\nT1\nX1Y1\nX2Y2G85X3Y3\nM30\n",
        // Tool numbers out of range, repeated and redefined.
        "M48\nMETRIC\nT0C0.3\nT99999999999C0.3\nT1C0.3\n%\nT0\nX1Y1\nT99999999999\nX2Y2\nM30\n",
        "M48\nMETRIC\nT-1C0.3\n%\nT-1\nX1Y1\nM30\n",
        // Coordinates and routes.
        "M48\nMETRIC\nT1C0.3\n%\nT1\nX99999999999999999999Y1\nM30\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nX1e308Y-1e308\nM30\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nX1Y1G85X2Y2\nX3Y3G85\nG85X4\nM30\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nG00X1Y1\nM15\nG01X2Y2\nM16\nG02X3Y3I1J1\nG03\nM30\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nM15\nG01X2Y2\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nR100000X1Y1\nR-1X1Y1\nR0X1\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nX1Y1\nM25\nX1Y1\nM01\nM08\nM02\n",
        // Header oddities.
        "M48\nMETRIC,TZ,000.000\nMETRIC,LZ,00.0000000000000000000000\n%\nM30\n",
        "M48\nFMAT,3\nVER,9\nICI,ON\nICI,OFF\nM71\nM72\nM47,text\n%\nM30\n",
        "M48\n%\nM30\n",
        "M48\n",
        "M48\nM48\nM48\n%\n%\n%\nM30\nM30\n",
        "M48\n; #@! TF.FileFunction,Plated,1,999999999999\nMETRIC\n%\nM30\n",
        "M48\n; #@! TF.FileFunction,Plated,0,0\nMETRIC\nT1C0.3\n%\nT1\nX1Y1\nM30\n",
        "M48\n; #@! TF.FileFunction\n; #@! TA\n; #@!\nMETRIC\n%\nM30\n",
        "M48\nMETRIC\nT1C0.3F200S65B-1H1000Z0.1\n%\nT1\nX1Y1\nM30\n",
        "M48\nMETRIC\nT1C0.3\n%\nT1\nX1Y1\nT1\nT1\nT0\nM30\n",
    ];
    for (i, text) in cases.iter().enumerate() {
        let (entry, files) = drill_in_set(text);
        survive(&format!("drill {i}"), &entry, &files);
    }
}

#[test]
fn excellon_files_with_huge_counts() {
    let mut holes = String::from("M48\nMETRIC\nT1C0.3\n%\nT1\n");
    for i in 0..1_200_000u32 {
        holes.push_str(&format!("X{}Y{}\n", i % 5000, i / 5000));
    }
    holes.push_str("M30\n");
    let (entry, files) = drill_in_set(&holes);
    survive("1.2 million holes", &entry, &files);

    let mut tools = String::from("M48\nMETRIC\n");
    for i in 0..20_000u32 {
        tools.push_str(&format!("T{i}C0.{}\n", i % 900 + 100));
    }
    tools.push_str("%\nT1\nX1Y1\nM30\n");
    let (entry, files) = drill_in_set(&tools);
    survive("20000 tools", &entry, &files);

    let mut slots = String::from("M48\nMETRIC\nT1C0.3\n%\nT1\n");
    slots.push_str(&"X1Y1G85X2Y2\n".repeat(200_000));
    slots.push_str("M30\n");
    let (entry, files) = drill_in_set(&slots);
    survive("slots", &entry, &files);
}

#[test]
fn job_files_that_are_hostile() {
    let cases: Vec<String> = vec![
        "{}".into(),
        "{\"Header\":{}}".into(),
        "{\"Header\":{},\"GeneralSpecs\":{\"LayerNumber\":-1,\"BoardThickness\":1e999}}".into(),
        "{\"Header\":{},\"GeneralSpecs\":{\"LayerNumber\":99999999999999999999,\"Size\":{\"X\":\"a\",\"Y\":null}}}".into(),
        "{\"Header\":{},\"FilesAttributes\":[{},{\"Path\":1},{\"Path\":\"\"},{\"Path\":\"../../etc/passwd\",\"FileFunction\":\"Copper,L0,Top\"}]}".into(),
        "{\"Header\":{},\"FilesAttributes\":null,\"MaterialStackup\":7}".into(),
        "{\"Header\":{},\"MaterialStackup\":[{\"Type\":\"Copper\",\"Thickness\":-1},{\"Type\":\"Dielectric\",\"Thickness\":1e999}]}".into(),
        format!("{}{}", "[".repeat(100_000), "]".repeat(100_000)),
        format!("{{\"Header\":{}}}", "{\"a\":".repeat(100_000)),
        format!(
            "{{\"Header\":{{}},\"FilesAttributes\":[{}]}}",
            vec!["{\"Path\":\"x.gtl\",\"FileFunction\":\"Copper,L1,Top\"}"; 50_000].join(",")
        ),
        "{\"Header\":{},\"FilesAttributes\":[{\"Path\":\"k10-oval-drills-F_Cu.gtl\",\"FileFunction\":\"Copper,L1,Top\"}]}".into(),
        "\u{feff}{\"Header\":{}".into(),
    ];
    for (i, text) in cases.iter().enumerate() {
        let (entry, files) = in_set("k10-oval-drills-job.gbrjob", text.as_bytes().to_vec());
        survive(&format!("job {i}"), &entry, &files);
    }
}

#[test]
fn garbage_is_an_error() {
    for bytes in [
        &b""[..],
        &b"\x00\x00\x00\x00"[..],
        &b"\xff\xfe\xfd"[..],
        &b"%"[..],
        &b"%%%%%%%%"[..],
        &b"M48"[..],
        &b"{"[..],
    ] {
        layer("garbage", bytes);
    }
    let junk: Vec<u8> = (0..200_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    layer("junk", &junk);
    layer("percent run", &vec![b'%'; 300_000]);
    layer("star run", &vec![b'*'; 300_000]);
    layer(
        "long word",
        format!("%FSLAX46Y46*%{}", "X".repeat(5_000_000)).as_bytes(),
    );
}

// The boards below are original hand-written CC0 text.

fn file(name: &str, text: String) -> SetFile {
    SetFile {
        name: name.into(),
        bytes: text.into_bytes(),
    }
}

const MM: &str = "%FSLAX46Y46*%\n%MOMM*%\n";

#[test]
fn a_net_name_given_once_for_very_many_flashes_is_an_error() {
    // 300,000 flashes from one command, each on a net of 1,000 letters: 300 MB of names from a
    // file of 1 kB.
    let net = "n".repeat(1_000);
    let text = format!(
        "%TF.FileFunction,Copper,L1,Top*%\n{MM}%ADD10R,0.1X0.1*%\n%TO.N,{net}*%\nD10*\n\
         %SRX600Y500I1J1*%\nX0Y0D03*\n%SR*%\nM02*\n"
    );
    let error = read_set("top.gbr", &[file("top.gbr", text)]).unwrap_err();
    assert!(error
        .to_string()
        .contains("the names of nets, parts, and pins"));
}

#[test]
fn part_attributes_given_once_for_very_many_parts_are_an_error() {
    let value = "v".repeat(1_000);
    let attributes: String = (0..40).map(|i| format!("%TO.CX{i},{value}*%\n")).collect();
    let text = format!(
        "%TF.FileFunction,Component,L1,Top*%\n{MM}%TA.AperFunction,ComponentMain*%\n\
         %ADD10C,0.1*%\n%TO.C,U1*%\n{attributes}D10*\n{}M02*\n",
        "X0Y0D03*\n".repeat(10_000)
    );
    let error = read_set_for_design("parts.gbr", &[file("parts.gbr", text)]).unwrap_err();
    assert!(error.to_string().contains("the attributes of the parts"));
}

#[test]
fn holes_times_copper_layers_stop_at_a_limit() {
    // 10,100 through-hole pads on a board that says it has 1,000 copper layers. Each pad would
    // hold an entry for each of its 998 inner layers.
    let flashes: String = (0..10_100).map(|i| format!("X{i}000000Y0D03*\n")).collect();
    let copper = |function: &str| {
        format!(
            "%TF.FileFunction,{function}*%\n{MM}%TA.AperFunction,ComponentPad*%\n\
             %ADD10R,0.1X0.1*%\n%TD*%\nD10*\n{flashes}M02*\n"
        )
    };
    let hits: String = (0..10_100).map(|i| format!("X{i}.0Y0.0\n")).collect();
    let files = [
        file("top.gbr", copper("Copper,L1,Top")),
        file("bottom.gbr", copper("Copper,L1000,Bot")),
        file(
            "holes.drl",
            format!(
                "M48\n; #@! TF.FileFunction,Plated,1,1000,PTH\nMETRIC\nT1C0.01\n%\nT1\n{hits}M30\n"
            ),
        ),
    ];
    let out = read_set("top.gbr", &files).unwrap();
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("checks for the lands of holes")));
}

#[test]
fn notes_of_unmatched_squares_and_unknown_colors_are_counted() {
    let flashes: String = (0..50).map(|i| format!("X{i}000000Y0D03*\n")).collect();
    let colors: Vec<String> = (0..50)
        .map(|i| format!(r#"{{"Type":"SolderMask","Color":"Hue{i}"}}"#))
        .collect();
    let files = [
        file(
            "drill.gbr",
            format!(
                "%TF.FileFunction,Plated,1,2,PTH,Drill*%\n{MM}%ADD10R,1X1*%\nD10*\n{flashes}M02*\n"
            ),
        ),
        file(
            "board.gbrjob",
            format!(
                r#"{{"Header":{{}},"MaterialStackup":[{}]}}"#,
                colors.join(",")
            ),
        ),
    ];
    let out = read_set("board.gbrjob", &files).unwrap();
    let with = |words: &str| {
        out.notes
            .iter()
            .filter(|n| n.message.contains(words))
            .count()
    };
    assert_eq!(with("matches no plated round hole"), 20);
    assert_eq!(with("30 more rectangle(s)"), 1);
    assert_eq!(with("is not one the Job Format names"), 20);
    assert_eq!(with("30 more color(s)"), 1);
}

#[test]
fn repeating_nothing_very_often_costs_nothing() {
    // 20,000 commands that each repeat an empty statement 2,000,000 times.
    let text = format!(
        "%TF.FileFunction,Copper,L1,Top*%\n{MM}%ADD10C,1*%\nD10*\nX0Y0D03*\n{}M02*\n",
        "%SRX2000Y1000I1J1*%\n%SR*%\n".repeat(20_000)
    );
    layer("empty step and repeat", text.as_bytes());
}

/// The corners of a star polygon of `corners` corners (an odd number) around (100, 100) mm, in
/// millionths of a millimeter. Each edge crosses all others but its two neighbors.
fn star(corners: u32) -> Vec<(i64, i64)> {
    (0..corners)
        .map(|i| {
            let turns = f64::from(i * (corners / 2) % corners) / f64::from(corners);
            let (sin, cos) = (turns * std::f64::consts::TAU).sin_cos();
            let at = |v: f64| ((100.0 + 20.0 * v) * 1e6).round() as i64;
            (at(cos), at(sin))
        })
        .collect()
}

fn region(corners: &[(i64, i64)]) -> String {
    let mut text = String::from("G36*\n");
    for (i, (x, y)) in corners.iter().chain(corners.first()).enumerate() {
        text.push_str(&format!("X{x}Y{y}D0{}*\n", if i == 0 { 2 } else { 1 }));
    }
    text.push_str("G37*\n");
    text
}

#[test]
fn a_region_that_crosses_itself_too_often_is_left_out_by_name() {
    let square = region(&[
        (0, 0),
        (10_000_000, 0),
        (10_000_000, 10_000_000),
        (0, 10_000_000),
    ]);
    let head = format!("%TF.FileFunction,Copper,L1,Top*%\n{MM}");
    let read = |body: String| {
        let text = format!("{head}{body}M02*\n");
        read_set("top.gbr", &[file("top.gbr", text)]).unwrap()
    };
    // 2,001 corners, about 50 kB, make almost two million crossings, 30 times.
    let hostile = region(&star(2_001)).repeat(30);
    let out = read(format!("%TO.N,STAR*%\n{hostile}%TD*%\n{square}"));
    let named = |words: &str| {
        let with = out.notes.iter().filter(|n| n.message.contains(words));
        with.count()
    };
    assert_eq!(
        named("a region of net STAR around (100.000, 100.000) mm with 2001 edges was omitted"),
        1,
        "{:?}",
        out.notes
    );
    assert_eq!(named("10 more region(s) whose outline crosses itself"), 1);
    // The square after them is read as if they were not there.
    assert_eq!(out.board.copper, read(square.clone()).board.copper);
    assert_eq!(out.board.copper.len(), 1);
    // A star of five corners is filled.
    let out = read(region(&star(5)));
    assert!(
        !out.notes.iter().any(|n| n.message.contains("crosses")),
        "{:?}",
        out.notes
    );
    assert!(!out.board.copper.is_empty());
}

#[test]
fn a_macro_outline_that_crosses_itself_too_often_is_refused() {
    let corners: Vec<String> = star(2_001)
        .iter()
        .cycle()
        .take(2_002)
        .map(|(x, y)| format!("{:.4},{:.4}", *x as f64 / 1e6, *y as f64 / 1e6))
        .collect();
    let text = format!(
        "%TF.FileFunction,Copper,L1,Top*%\n{MM}%AMSTAR*4,1,2001,{},0*%\n%ADD10STAR*%\nD10*\n\
         X0Y0D03*\nM02*\n",
        corners.join(",")
    );
    let said = match read_set("top.gbr", &[file("top.gbr", text)]) {
        Ok(out) => format!("{:?}", out.notes),
        Err(error) => error.to_string(),
    };
    assert!(
        said.contains("its outline crosses itself too many times"),
        "{said}"
    );
}

#[test]
fn no_region_of_our_own_boards_is_left_out_for_its_crossings() {
    for (name, files) in all_boards() {
        let Ok(out) = read_set(&job_or_layer(&files), &files) else {
            continue;
        };
        assert!(
            !out.notes
                .iter()
                .any(|n| n.message.contains("crosses itself")),
            "{name}"
        );
    }
}
