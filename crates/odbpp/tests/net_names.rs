//! We compare our CC0 exports with their own EDA assignments and KiCad source boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{CopperItem, InputFormat, Point, ReadError, Segment};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::{collections::BTreeMap, path::PathBuf};

struct Folder(PathBuf);
impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            Ok(bytes) => Ok(Some(bytes)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut bytes| {
            bytes.truncate(most);
            bytes
        }))
    }
}

fn position(item: &CopperItem) -> Point {
    match item {
        CopperItem::Track { from, .. } => *from,
        CopperItem::TrackArc { center, .. } => *center,
        CopperItem::Pad { at, .. }
        | CopperItem::PolygonPad { at, .. }
        | CopperItem::Via { at, .. } => *at,
        CopperItem::Region { contour, .. } => match contour.segments.first().unwrap() {
            Segment::Line { from, .. } => *from,
            Segment::Arc { center, .. } => *center,
        },
    }
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001
}

fn counts(items: &[CopperItem]) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for item in items {
        if let Some(net) = item.net() {
            *counts.entry(net).or_default() += 1;
        }
    }
    counts
}

#[test]
fn every_export_keeps_its_feature_nets() -> Result<(), Box<dyn std::error::Error>> {
    let boards = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for entry in std::fs::read_dir(boards)? {
        let root = entry?.path();
        if !root.is_dir() {
            continue;
        }
        let name = root.file_name().unwrap().to_str().unwrap();
        let job = read_job(
            &std::fs::read(root.join(INFO_PATH))?,
            &std::fs::read(root.join(MATRIX_PATH))?,
        )?;
        let board = job.read(&Folder(root.clone()))?.board;
        let eda = std::fs::read_to_string(root.join("steps/pcb/eda/data"))?;
        let mut layers = Vec::new();
        let mut net = None;
        let mut checked = vec![false; board.copper.len()];
        for line in eda.lines() {
            let words: Vec<_> = line.split_whitespace().collect();
            match words.first().copied() {
                Some("LYR") => layers = words[1..].to_vec(),
                Some("NET") => net = words.get(1).copied().filter(|n| *n != "$NONE$"),
                Some("FID") => {
                    let layer = layers[words[2].parse::<usize>()?];
                    // EDA also references mask, filling, and capping features; those are not copper.
                    if !board.layers.iter().any(|l| {
                        l.kind == board_model::LayerKind::Copper
                            && l.name.eq_ignore_ascii_case(layer)
                    }) && words[1] != "H"
                    {
                        continue;
                    }
                    let features = std::fs::read_to_string(
                        root.join(format!("steps/pcb/layers/{layer}/features")),
                    )?;
                    let records: Vec<_> = features
                        .lines()
                        .enumerate()
                        .filter(|(_, s)| {
                            matches!(s.split_whitespace().next(), Some("P" | "L" | "A" | "S"))
                        })
                        .collect();
                    let (line_index, record) = records[words[3].parse::<usize>()?];
                    let fields: Vec<_> = record.split_whitespace().collect();
                    // These coordinates come from the referenced feature, not from README values.
                    let at = if fields[0] == "S" {
                        let ob = features
                            .lines()
                            .skip(line_index)
                            .find(|l| l.starts_with("OB "))
                            .unwrap();
                        let w: Vec<_> = ob.split_whitespace().collect();
                        Point {
                            x: w[1].parse()?,
                            y: w[2].parse()?,
                        }
                    } else {
                        let offset = if fields[0] == "A" { 5 } else { 1 };
                        Point {
                            x: fields[offset].parse()?,
                            y: fields[offset + 1].parse()?,
                        }
                    };
                    let mut found = false;
                    for (index, item) in board.copper.iter().enumerate() {
                        let kind_matches = match item {
                            CopperItem::Track { .. } => fields[0] == "L",
                            CopperItem::TrackArc { .. } => fields[0] == "A",
                            CopperItem::Region { .. } => fields[0] == "S",
                            _ => fields[0] == "P",
                        };
                        let layer_matches = match item {
                            CopperItem::Track { layer: index, .. }
                            | CopperItem::TrackArc { layer: index, .. }
                            | CopperItem::Pad { layer: index, .. }
                            | CopperItem::PolygonPad { layer: index, .. }
                            | CopperItem::Region { layer: index, .. } => {
                                words[1] == "H"
                                    || board.layers[*index].name.eq_ignore_ascii_case(layer)
                            }
                            CopperItem::Via { .. } => true,
                        };
                        if kind_matches && layer_matches && near(position(item), at) {
                            assert_eq!(item.net(), net, "{name}: {layer}: {record}");
                            checked[index] = true;
                            found = true;
                        }
                    }
                    assert!(found, "{name}: no copper for {layer}: {record}");
                }
                _ => {}
            }
        }
        // Unassigned nonplated holes have no EDA feature reference.
        for (item, checked) in board.copper.iter().zip(checked) {
            assert!(
                checked
                    || matches!(
                        item,
                        CopperItem::Pad {
                            plated: false,
                            hole: Some(_),
                            net: None,
                            ..
                        }
                    ),
                "{name}: unchecked {item:?}"
            );
        }
        let cadnet = std::fs::read_to_string(root.join("steps/pcb/netlists/cadnet/netlist"))?;
        let mut names = BTreeMap::new();
        for line in cadnet.lines() {
            let words: Vec<_> = line.split_whitespace().collect();
            if let Some(id) = words.first().and_then(|w| w.strip_prefix('$')) {
                names.insert(id.to_string(), words[1]);
            } else if let Some(net) = words.first().and_then(|id| names.get(*id)) {
                let at = Point {
                    x: words[2].parse()?,
                    y: words[3].parse()?,
                };
                // `$NONE$` is the netlist's name for "no net".
                let expected = (*net != "$NONE$").then_some(*net);
                assert!(
                    board
                        .copper
                        .iter()
                        .any(|c| near(position(c), at) && c.net() == expected),
                    "{name}: cadnet {line}"
                );
            }
        }
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../kicad-pcb/tests/boards/{name}.kicad_pcb"));
        if source.exists() {
            let kicad = kicad_pcb::KiCad.read(&std::fs::read(source)?)?.board;
            assert_eq!(counts(&board.copper), counts(&kicad.copper), "{name}");
            for net in counts(&board.copper).keys() {
                // Both readers convert the saved coordinates to Y up.
                let expected = kicad.copper.iter().find(|c| c.net() == Some(net)).unwrap();
                let at = position(expected);
                assert!(board.copper.iter().any(|c| c.net() == Some(*net) && (near(position(c), at) || matches!(c, CopperItem::Region { contour, .. } if contour.segments.iter().any(|s| matches!(s, Segment::Line { from, .. } if near(*from, at)))))), "{name}: {net} position");
            }
        }
    }
    Ok(())
}
