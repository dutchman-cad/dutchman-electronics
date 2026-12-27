//! The `layers` listing and the part bodies of our own CC0 exports, through the public API:
//! every matrix layer in matrix order, what the reader does with it, and its counts.
use board_model::{LayerListing, ReadError, Severity, Side};
use odbpp::{read_job, Job, Tree, INFO_PATH, MATRIX_PATH};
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

type Failure = Box<dyn std::error::Error>;

fn root(board: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board)
}

fn job(board: &str) -> Result<Job, Failure> {
    let root = root(board);
    Ok(read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?)
}

fn listing(board: &str) -> Result<Vec<LayerListing>, Failure> {
    Ok(job(board)?.layer_listing_counted(&Folder(root(board))))
}

fn find<'a>(all: &'a [LayerListing], name: &str) -> Result<&'a LayerListing, Failure> {
    all.iter()
        .find(|l| l.name == name)
        .ok_or_else(|| format!("no layer {name}").into())
}

fn side_word(side: Option<Side>) -> &'static str {
    match side {
        Some(Side::Top) => "top",
        Some(Side::Bottom) => "bottom",
        None => "-",
    }
}

/// Every layer kind in one export: copper, mask, paste, silkscreen, components, dielectric,
/// documents and the outline. Each row is name, matrix type, drawn as, side and feature count.
#[test]
fn one_resistor_lists_every_kind_with_counts() -> Result<(), Failure> {
    let all = listing("k10-one-resistor")?;
    assert_eq!(all.len(), 26);
    let expect = [
        "COMP_+_TOP|COMPONENT|left-out|-|0",
        "F.SILKSCREEN|SILK_SCREEN|silkscreen-top|top|16",
        "F.PASTE|SOLDER_PASTE|left-out|-|2",
        "F.MASK|SOLDER_MASK|mask-top|top|2",
        "F.CU|SIGNAL|copper-1|top|2",
        "DIELECTRIC_1|DIELECTRIC|left-out|-|0",
        "B.CU|SIGNAL|copper-2|bottom|0",
        "B.MASK|SOLDER_MASK|mask-bottom|bottom|0",
        "B.PASTE|SOLDER_PASTE|left-out|-|0",
        "B.SILKSCREEN|SILK_SCREEN|silkscreen-bottom|bottom|0",
        "F.FAB|DOCUMENT|left-out|top|28",
        "EDGE.CUTS|DOCUMENT|outline|-|4",
        "USER.1|DOCUMENT|left-out|-|0",
    ];
    for row in expect {
        let want: Vec<&str> = row.split('|').collect();
        let name = want.first().copied().unwrap_or_default();
        let l = find(&all, name)?;
        let got = format!(
            "{}|{}|{}|{}|{}",
            l.name,
            l.kind.as_deref().unwrap_or_default(),
            l.drawn_as.name(),
            side_word(l.side),
            l.counts.total()
        );
        assert_eq!(got, row);
        let source = l.role_source.as_deref().unwrap_or_default();
        assert!(source.contains("context "), "{name}: {source}");
        assert!(source.contains("polarity POSITIVE"), "{name}: {source}");
    }
    assert_eq!(find(&all, "F.FAB")?.counts.lines, 28);
    assert_eq!(find(&all, "F.PASTE")?.counts.pads, 2);
    // Matrix order, as the matrix lists them.
    let names: Vec<&str> = all.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names.first(), Some(&"COMP_+_TOP"));
    assert_eq!(names.get(4), Some(&"F.CU"));
    assert_eq!(names.last(), Some(&"USER.4"));
    Ok(())
}

#[test]
fn four_layer_stackup_numbers_its_copper_and_draws_its_mask() -> Result<(), Failure> {
    let all = listing("k10-four-layer-stackup")?;
    assert_eq!(all.len(), 30);
    let drawn = |name: &str| -> Result<String, Failure> {
        let l = find(&all, name)?;
        Ok(format!("{} {}", l.drawn_as.name(), side_word(l.side)))
    };
    assert_eq!(drawn("F.CU")?, "copper-1 top");
    assert_eq!(drawn("IN1.CU")?, "copper-2 -");
    assert_eq!(drawn("IN2.CU")?, "copper-3 -");
    assert_eq!(drawn("B.CU")?, "copper-4 bottom");
    assert_eq!(drawn("F.MASK")?, "mask-top top");
    assert_eq!(drawn("B.MASK")?, "mask-bottom bottom");
    assert_eq!(drawn("EDGE.CUTS")?, "outline -");
    // Nine layers are drawn (four copper, two mask, two silkscreen, the outline); the other
    // twenty-one (components, dielectrics, paste, documents) are counted or left out.
    let left_out = all.iter().filter(|l| l.drawn_as.name() == "left-out");
    assert_eq!(left_out.count(), 21);
    Ok(())
}

#[test]
fn drill_layers_are_listed_as_plated_or_unplated_holes() -> Result<(), Failure> {
    let all = listing("k10-one-thru-hole-pads")?;
    let plated = find(&all, "DRILL_PLATED_F.CU-B.CU")?;
    assert_eq!(plated.kind.as_deref(), Some("DRILL"));
    assert_eq!(plated.drawn_as.name(), "plated-holes");
    assert_eq!(plated.counts.pads, 2);
    let unplated = find(&all, "DRILL_NON-PLATED_F.CU-B.CU")?;
    assert_eq!(unplated.drawn_as.name(), "unplated-holes");
    assert_eq!(unplated.counts.pads, 1);
    // The mask's three openings are counted on each side.
    assert_eq!(find(&all, "F.MASK")?.counts.pads, 3);
    assert_eq!(find(&all, "B.MASK")?.counts.pads, 3);
    Ok(())
}

/// No export carries a body or a height (docs/odbpp/format-notes.md, "Bodies"): the parts keep
/// no model and no height, and each package says so once.
#[test]
fn parts_have_no_body_and_each_package_says_so() -> Result<(), Failure> {
    let board = "k10-model-placements";
    let tree = Folder(root(board));
    let out = job(board)?.read(&tree)?;
    assert_eq!(out.board.components.len(), 4);
    for part in &out.board.components {
        assert!(part.models.is_empty() && part.height.is_none());
    }
    assert!(out.models.is_empty());
    let mut bodies = Vec::new();
    for note in &out.notes {
        if note.message.starts_with("No 3D body") {
            assert_eq!(note.severity, Severity::Info);
            bodies.push(note.message.as_str());
        }
    }
    assert_eq!(bodies, ["No 3D body available for package test_Part"]);
    Ok(())
}
