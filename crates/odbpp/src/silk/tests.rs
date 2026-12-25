//! Silkscreen from small hand-made trees. The real exports are read in `tests/silk.rs`.
use super::*;

const INFO: &[u8] = b"UNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\n";
const PROFILE: &str =
    "UNITS=MM\nF 1\nS P 0\nOB 0 0 I\nOS 0 0\nOS 10 0\nOS 10 10\nOS 0 10\nOS 0 0\nOE\nSE\n";

fn layer(row: u32, kind: &str, name: &str) -> String {
    format!("LAYER {{\nROW={row}\nCONTEXT=BOARD\nTYPE={kind}\nNAME={name}\nPOLARITY=POSITIVE\n}}\n")
}

struct Mem(BTreeMap<String, Vec<u8>>);

impl Tree for Mem {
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

/// A job with silkscreen above the copper, between its layers, and below it.
fn job(top: &str, bottom: &str) -> (Job, Mem) {
    let matrix = format!(
        "STEP {{\nCOL=1\nNAME=PCB\n}}\n{}{}{}{}{}",
        layer(1, "SILK_SCREEN", "F.SILKSCREEN"),
        layer(2, "SIGNAL", "F.CU"),
        layer(3, "SILK_SCREEN", "MID.SILKSCREEN"),
        layer(4, "SIGNAL", "B.CU"),
        layer(5, "SILK_SCREEN", "B.SILKSCREEN"),
    );
    let mut files = BTreeMap::new();
    files.insert("steps/pcb/profile".to_string(), PROFILE.as_bytes().to_vec());
    files.insert(
        "steps/pcb/layers/f.silkscreen/features".to_string(),
        top.as_bytes().to_vec(),
    );
    files.insert(
        "steps/pcb/layers/mid.silkscreen/features".to_string(),
        b"UNITS=MM\nF 0\n".to_vec(),
    );
    files.insert(
        "steps/pcb/layers/b.silkscreen/features".to_string(),
        bottom.as_bytes().to_vec(),
    );
    let job = read_job(INFO, matrix.as_bytes()).expect("job");
    (job, Mem(files))
}

fn read(top: &str) -> Result<ReadOutcome, ReadError> {
    let (job, t) = job(top, "UNITS=MM\nF 0\n");
    job.read(&t)
}

fn messages(out: &ReadOutcome) -> Vec<String> {
    out.notes.iter().map(|n| n.message.clone()).collect()
}

const FEATURES: &str = "UNITS=MM\n#\nF 7\n$0 r150.0\n$1 r200.0\n$2 donut_r4150.0x3850.0\n\
$3 rect2000.0x1000.0\n@0 .string\n&0 AB\n&1 two words\n#\n\
L 1 1 2 1 0 P 0\n\
L 3 3 3 4 1 P 0 ;0=0\n\
L 3 4 4 4 1 P 0 ;0=1\n\
A 5 5 6 4 5 4 0 P 0 Y\n\
P 7 7 2 P 0 8 0.0\n\
P 2 8 3 P 0 8 90.0\n\
S P 0\nOB 0 0 I\nOS 0 0\nOS 1 0\nOS 1 1\nOS 0 0\nOE\nSE\n";

#[test]
fn records_become_graphics_on_a_silkscreen_layer_of_their_side() -> Result<(), ReadError> {
    let out = read(FEATURES)?;
    let b = &out.board;
    let silk: Vec<usize> = b
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == LayerKind::Silkscreen)
        .map(|(i, _)| i)
        .collect();
    // Above the copper, between its layers (no side), and below it.
    let sides: Vec<Option<Side>> = silk
        .iter()
        .filter_map(|i| b.layers.get(*i))
        .map(|l| l.side)
        .collect();
    assert_eq!(sides, [Some(Side::Top), None, Some(Side::Bottom)]);
    let top = *silk.first().ok_or_else(|| bad("no layer"))?;
    let bottom = *silk.get(2).ok_or_else(|| bad("no layer"))?;
    assert_eq!(b.layers.get(top).and_then(|l| l.pair), Some(bottom));
    assert_eq!(b.layers.get(bottom).and_then(|l| l.pair), Some(top));
    assert!(b.graphics.iter().all(|g| match g {
        Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. } => *layer == top,
    }));
    let lines: Vec<(f64, f64)> = b
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line { from, width, .. } => Some((from.x, *width)),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [(1.0, 0.15), (3.0, 0.2), (3.0, 0.2)]);
    // The arc runs clockwise from (5,5) to (6,4) about (5,4): our arcs run counter-clockwise,
    // so it starts at 0 degrees and ends at 90.
    assert!(b.graphics.iter().any(|g| matches!(g, Graphic::Arc { center, radius, start_deg, end_deg, width, .. }
        if center.x == 5.0 && center.y == 4.0 && (*radius - 1.0).abs() < 1e-9
            && start_deg.abs() < 1e-9 && (end_deg - 90.0).abs() < 1e-9 && (*width - 0.15).abs() < 1e-9)));
    // The ring is a circle of radius 2 and width 0.15.
    assert!(b
        .graphics
        .iter()
        .any(|g| matches!(g, Graphic::Path { contour, width, .. }
        if (*width - 0.15).abs() < 1e-9
            && contour.segments.len() == 4
            && contour.segments.iter().all(|s| matches!(s, Segment::Arc { center, radius, .. }
                if center.x == 7.0 && center.y == 7.0 && (*radius - 2.0).abs() < 1e-9)))));
    // The rectangle turned by 90 degrees is 1 wide and 2 high about (2,8).
    let area = b.graphics.iter().find_map(|g| match g {
        Graphic::Area { contour, holes, .. } if holes.is_empty() && contour.segments.len() == 4 => {
            let xs: Vec<f64> = contour
                .segments
                .iter()
                .filter_map(|s| match s {
                    Segment::Line { from, .. } => Some(from.x),
                    _ => None,
                })
                .collect();
            Some(xs)
        }
        _ => None,
    });
    let xs = area.ok_or_else(|| bad("no rectangle"))?;
    assert!(xs
        .iter()
        .all(|x| (x - 1.5).abs() < 1e-9 || (x - 2.5).abs() < 1e-9));
    // The surface is a filled area of three corners.
    assert!(b
        .graphics
        .iter()
        .any(|g| matches!(g, Graphic::Area { contour, .. } if contour.segments.len() == 3)));
    let counts = b
        .layers
        .get(top)
        .and_then(|l| l.counts)
        .ok_or_else(|| bad("no counts"))?;
    assert_eq!(
        (counts.lines, counts.arcs, counts.pads, counts.areas),
        (3, 1, 2, 1)
    );
    // Two text strokes, kept as strokes, and said so.
    let m = messages(&out);
    assert!(
        m.iter()
            .any(|n| n.contains("2 silkscreen stroke(s) spell text (AB, two words)")),
        "{m:?}"
    );
    assert!(m
        .iter()
        .any(|n| n.contains("1 silkscreen layer(s) lie between")));
    assert!(
        !m.iter().any(|n| n.contains("silkscreen feature(s)")),
        "{m:?}"
    );
    Ok(())
}

#[test]
fn what_is_not_understood_is_counted_never_guessed() -> Result<(), ReadError> {
    let out = read(
        "UNITS=MM\nF 6\n$0 r150.0\n$1 square500.0\n$2 donut_r100.0x200.0\n#\n\
L 1 1 2 1 0 N 0\n\
L 1 1 2 1 1 P 0\n\
L 1 1 x 1 0 P 0\n\
A 5 5 6 4 5 4 0 P 0 N\n\
P 1 1 2 P 0 8 0.0\n\
Q 1 1\n",
    )?;
    assert!(out.board.graphics.is_empty());
    let m = messages(&out);
    let wanted = [
        "1 silkscreen record(s) are omitted: negative polarity",
        "silkscreen record(s) are omitted: a symbol that is not understood (donut_r100.0x200.0, square500.0)",
        "1 silkscreen record(s) are omitted: numbers that could not be read",
        "1 silkscreen record(s) are omitted: an arc whose direction",
        "1 silkscreen record(s) are omitted: a record that is not understood",
    ];
    for w in wanted {
        assert!(m.iter().any(|n| n.contains(w)), "{w} in {m:?}");
    }
    Ok(())
}

#[test]
fn a_text_stroke_without_a_string_is_a_plain_line() -> Result<(), ReadError> {
    let out = read("UNITS=MM\nF 1\n$0 r150.0\n#\nL 1 1 2 1 0 P 0\n")?;
    assert_eq!(out.board.graphics.len(), 1);
    assert!(!messages(&out).iter().any(|n| n.contains("spell text")));
    Ok(())
}

#[test]
fn hostile_silkscreen_is_refused_not_crashed_on() {
    let err = |text: &[u8]| {
        let (job, mut t) = job("", "UNITS=MM\nF 0\n");
        t.0.insert(
            "steps/pcb/layers/f.silkscreen/features".into(),
            text.to_vec(),
        );
        match job.read(&t) {
            Err(ReadError::Invalid(s)) => s,
            Err(ReadError::NotYet(s)) => s,
            Err(ReadError::TooLarge { .. }) => "too large".into(),
            Ok(_) => "read succeeded".into(),
        }
    };
    assert!(err(b"UNITS=MM\n\xff\xfe\n").contains("UTF-8"));
    assert!(err(b"UNITS=MICRON\nF 0\n").contains("MICRON"));
    let long = format!("UNITS=MM\nL {}\n", "1 ".repeat(3000));
    assert!(err(long.as_bytes()).contains("line longer"));
    let symbols: String = (0..4100).map(|i| format!("${i} r100.0\n")).collect();
    assert!(err(symbols.as_bytes()).contains("too many symbols"));
    let texts: String = (0..4100).map(|i| format!("&{i} t\n")).collect();
    assert!(err(texts.as_bytes()).contains("too many attribute texts"));
    assert!(err(b"UNITS=MM\nS P 0\nOB 0 0 I\n").contains("not closed"));
    let huge = vec![b'#'; MAX_FEATURE_BYTES + 1];
    assert_eq!(err(&huge), "too large");
    // Bad numbers and unknown attribute indexes are counted or ignored, never fatal.
    let (job2, mut t) = job("", "UNITS=MM\nF 0\n");
    t.0.insert(
        "steps/pcb/layers/f.silkscreen/features".into(),
        b"UNITS=MM\n@0 .string\n&9 x\n$0 r150.0\nL 1 1 2 2 0 P 0 ;0=99999999999999999999\nL 1 1 2 2 0 P 0 ;0=-1\nL 1 1 nan 2 0 P 0\n".to_vec(),
    );
    assert!(job2.read(&t).is_ok());
}
