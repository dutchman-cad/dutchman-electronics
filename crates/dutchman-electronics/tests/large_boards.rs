//! Reading time on large boards.
//!
//! `largest_board_of_each_format_reads_within_ten_seconds` is ignored by default: it reads the
//! largest test board of each format and prints the time and the neutral model's item counts.
//! Run it with `cargo test --release -p dutchman-electronics --test large_boards -- --ignored
//! --nocapture` (the release job of the CI workflow does). The synthetic tests build boards of
//! 20,000 items of each kind in memory and need no files.
use board_model::{Board, InputFormat};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn files_under(dir: &Path, out: &mut Vec<(u64, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, out);
        } else if let Ok(meta) = entry.metadata() {
            out.push((meta.len(), path));
        }
    }
}

/// The biggest test file whose lower-case name ends with one of `suffixes`.
fn largest(crate_dir: &str, suffixes: &[&str]) -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_dir)
        .join("tests");
    let mut all = Vec::new();
    files_under(&root, &mut all);
    all.into_iter()
        .filter(|(_, path)| {
            let name = path.to_string_lossy().to_ascii_lowercase();
            suffixes.iter().any(|s| name.ends_with(s))
        })
        // Hostile-input fixtures are meant to be refused, not read.
        .filter(|(_, path)| !path.to_string_lossy().contains("hostile"))
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
        .map(|(_, path)| path)
}

fn counts(board: &Board) -> String {
    format!(
        "copper={} mask_openings={} graphics={} texts={} components={} layers={}",
        board.copper.len(),
        board.mask_openings.len(),
        board.graphics.len(),
        board.texts.len(),
        board.components.len(),
        board.layers.len()
    )
}

fn read_timed(
    format: &dyn InputFormat,
    bytes: &[u8],
) -> Result<(Duration, board_model::ReadOutcome), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let outcome = format.read(bytes)?;
    Ok((start.elapsed(), outcome))
}

#[test]
#[ignore = "timing run; see docs/performance.md"]
fn largest_board_of_each_format_reads_within_ten_seconds() -> Result<(), Box<dyn std::error::Error>>
{
    let mut slow = Vec::new();
    let mut seen = 0;
    let single_files: [(&str, &[&str]); 6] = [
        ("altium-pcbdoc", &[".pcbdoc"]),
        ("kicad-pcb", &[".kicad_pcb"]),
        ("eagle-brd", &[".brd"]),
        ("tscircuit-json", &[".circuit.json"]),
        ("ipc2581", &[".xml"]),
        ("gencad", &[".cad"]),
    ];
    for (crate_dir, suffixes) in single_files {
        let Some(path) = largest(crate_dir, suffixes) else {
            continue;
        };
        let bytes = std::fs::read(&path)?;
        let Some(format) = dutchman_electronics::detect(
            &bytes[..bytes.len().min(dutchman_electronics::DETECT_HEAD_BYTES)],
            dutchman_electronics::extension_of(&path).as_deref(),
        ) else {
            continue;
        };
        let (took, outcome) = read_timed(format.as_ref(), &bytes)?;
        seen += 1;
        println!(
            "{}: {:.3} s, {} bytes, {}",
            format.id(),
            took.as_secs_f64(),
            bytes.len(),
            counts(&outcome.board)
        );
        if took > Duration::from_secs(10) {
            slow.push(format.id());
        }
    }
    // A Gerber set: the largest folder of fab outputs.
    #[cfg(feature = "gerber")]
    {
        let mut folders: Vec<(u64, PathBuf)> = Vec::new();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gerber/tests/boards");
        for entry in std::fs::read_dir(&root)?.flatten() {
            if entry.path().is_dir() {
                let mut files = Vec::new();
                files_under(&entry.path(), &mut files);
                folders.push((files.iter().map(|f| f.0).sum(), entry.path()));
            }
        }
        folders.sort();
        if let Some((_, folder)) = folders.pop() {
            let mut files = Vec::new();
            let mut entry_name = None;
            for entry in std::fs::read_dir(&folder)?.flatten() {
                let bytes = std::fs::read(entry.path())?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if gerber::is_set_file(&bytes[..bytes.len().min(4096)]) {
                    entry_name.get_or_insert_with(|| name.clone());
                    files.push(gerber::SetFile { name, bytes });
                }
            }
            if let Some(entry_name) = entry_name {
                let start = Instant::now();
                let outcome = gerber::read_set(&entry_name, &files)?;
                let took = start.elapsed();
                seen += 1;
                println!(
                    "gerber: {:.3} s, {} files, {}",
                    took.as_secs_f64(),
                    files.len(),
                    counts(&outcome.board)
                );
                if took > Duration::from_secs(10) {
                    slow.push("gerber");
                }
            }
        }
    }
    // An ODB++ job: the largest archive.
    #[cfg(feature = "odbpp")]
    if let Some(path) = largest("odbpp", &[".tgz", ".tar.gz", ".zip"]) {
        let bytes = std::fs::read(&path)?;
        let start = Instant::now();
        if let Some(outcome) = dutchman_electronics::read_odbpp_archive(&bytes)? {
            let took = start.elapsed();
            seen += 1;
            println!(
                "odbpp: {:.3} s, {} bytes, {}",
                took.as_secs_f64(),
                bytes.len(),
                counts(&outcome.board)
            );
            if took > Duration::from_secs(10) {
                slow.push("odbpp");
            }
        }
    }
    assert!(seen >= 3, "we expected to find boards of several formats");
    assert!(slow.is_empty(), "reads over 10 s: {slow:?}");
    Ok(())
}

const ITEMS: usize = 20_000;
/// Two seconds on a release build. An unoptimized build runs this code about ten times slower, so
/// it gets ten times the time: a loop that is quadratic in the items still misses it by far.
const LIMIT: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(20)
} else {
    Duration::from_secs(2)
};

fn assert_fast(
    format: &dyn InputFormat,
    bytes: &[u8],
    minimum_copper: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let (took, outcome) = read_timed(format, bytes)?;
    println!(
        "{}: {:.3} s, {}",
        format.id(),
        took.as_secs_f64(),
        counts(&outcome.board)
    );
    assert!(
        outcome.board.copper.len() >= minimum_copper,
        "{} kept {} copper items",
        format.id(),
        outcome.board.copper.len()
    );
    assert!(took < LIMIT, "{} took {took:?}", format.id());
    Ok(())
}

/// Pads, vias, holes, tracks, and a zone with a fill, in a 20,000-item grid.
#[cfg(feature = "kicad")]
#[test]
fn kicad_board_of_20000_items_reads_in_under_two_seconds() -> Result<(), Box<dyn std::error::Error>>
{
    use std::fmt::Write;
    let mut s = String::from("(kicad_pcb (version 20241229) (generator timing) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user)) (net 0 \"\") (gr_rect (start 0 0) (end 400 400) (stroke (width 0.1) (type default)) (fill no) (layer \"Edge.Cuts\"))\n");
    for i in 0..ITEMS {
        let (x, y) = (2.0 + (i % 140) as f64 * 2.5, 2.0 + (i / 140) as f64 * 2.5);
        writeln!(s, "(footprint \"t\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 0.8 0.6) (layers \"F.Cu\" \"F.Mask\")) (pad \"2\" thru_hole circle (at 1 0) (size 1 1) (drill 0.5) (layers \"*.Cu\" \"*.Mask\")))")?;
        writeln!(
            s,
            "(via (at {x} {}) (size 0.7) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net 0))",
            y + 1.0
        )?;
        writeln!(
            s,
            "(segment (start {x} {y}) (end {} {y}) (width 0.12) (layer \"F.Cu\") (net 0))",
            x + 0.6
        )?;
    }
    s.push_str("(zone (net 0) (net_name \"\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.1) (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts (xy 1 1) (xy 399 1) (xy 399 399) (xy 1 399))) (filled_polygon (layer \"B.Cu\") (pts (xy 1 1) (xy 399 1) (xy 399 399) (xy 1 399))))\n)");
    assert_fast(&kicad_pcb::KiCad, s.as_bytes(), ITEMS)
}

/// Pads, vias, and a pour with one gap for each via, so pours meet every pad and hole.
#[cfg(feature = "tscircuit")]
#[test]
fn circuit_json_board_of_20000_items_reads_in_under_two_seconds(
) -> Result<(), Box<dyn std::error::Error>> {
    use serde_json::json;
    let mut rows = vec![
        json!({"type":"pcb_board","pcb_board_id":"board","center":{"x":200,"y":200},"width":400,"height":400,"thickness":1.6,"num_layers":2}),
    ];
    let mut gaps = Vec::new();
    for i in 0..ITEMS {
        let (x, y) = (2.0 + (i % 140) as f64 * 2.5, 2.0 + (i / 140) as f64 * 2.5);
        rows.push(json!({"type":"pcb_smtpad","pcb_smtpad_id":format!("p{i}"),"shape":"rect","layer":"top","x":x,"y":y,"width":0.8,"height":0.6}));
        rows.push(json!({"type":"pcb_via","pcb_via_id":format!("v{i}"),"x":x,"y":y+1.0,"outer_diameter":0.7,"hole_diameter":0.3,"layers":["top","bottom"]}));
        rows.push(json!({"type":"pcb_plated_hole","pcb_plated_hole_id":format!("h{i}"),"shape":"circle","x":x+1.0,"y":y,"outer_diameter":1.0,"hole_diameter":0.5,"layers":["top","bottom"]}));
        gaps.push(json!({"vertices":[{"x":x-0.5,"y":y+0.5},{"x":x+0.5,"y":y+0.5},{"x":x+0.5,"y":y+1.5},{"x":x-0.5,"y":y+1.5}]}));
    }
    rows.push(json!({"type":"pcb_copper_pour","pcb_copper_pour_id":"plane","layer":"bottom","shape":"brep","brep_shape":{"outer_ring":{"vertices":[{"x":1,"y":1},{"x":399,"y":1},{"x":399,"y":399},{"x":1,"y":399}]},"inner_rings":gaps}}));
    let bytes = serde_json::to_vec(&rows)?;
    assert_fast(&tscircuit_json::CircuitJson, &bytes, ITEMS)
}

/// Elements with pads, vias, drilled holes, and a polygon pour over them.
#[cfg(feature = "eagle")]
#[test]
fn eagle_board_of_20000_items_reads_in_under_two_seconds() -> Result<(), Box<dyn std::error::Error>>
{
    use std::fmt::Write;
    let template = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../eagle-brd/tests/boards/fusion/f12-design-rules/f12-design-rules.brd"),
    )?;
    let (head, tail) = template
        .split_once("</board>")
        .ok_or("the template board has no end")?;
    let mut s = String::from(head);
    s.push_str("<elements>\n");
    let mut signal = String::from("<signals>\n<signal name=\"N$1\">\n<polygon width=\"0.2\" layer=\"16\"><vertex x=\"-5\" y=\"-5\"/><vertex x=\"500\" y=\"-5\"/><vertex x=\"500\" y=\"500\"/><vertex x=\"-5\" y=\"500\"/></polygon>\n");
    for i in 0..ITEMS {
        let (x, y) = (2.0 + (i % 140) as f64 * 2.5, 40.0 + (i / 140) as f64 * 2.5);
        writeln!(s, "<element name=\"R{i}\" library=\"fixtures\" package=\"R0603\" value=\"\" x=\"{x}\" y=\"{y}\"/>")?;
        writeln!(
            signal,
            "<via x=\"{x}\" y=\"{}\" extent=\"1-16\" drill=\"0.3\"/>",
            y + 1.0
        )?;
        writeln!(
            signal,
            "<wire x1=\"{x}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" width=\"0.15\" layer=\"1\"/>",
            x + 0.6
        )?;
    }
    s.push_str("</elements>\n");
    s.push_str(&signal);
    s.push_str("</signal>\n</signals>\n</board>");
    s.push_str(tail);
    assert_fast(&eagle_brd::Eagle, s.as_bytes(), ITEMS)
}
