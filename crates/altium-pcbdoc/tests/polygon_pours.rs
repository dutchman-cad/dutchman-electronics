//! Saved pour modes, checked against tests/boards/README.txt, pour-modes.PcbDoc.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat, ReadOutcome, Segment};

const TOLERANCE: f64 = 0.001;

fn read_modes() -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/pour-modes.PcbDoc");
    Ok(Altium.read(&std::fs::read(path)?)?)
}

#[test]
fn solid_pour_keeps_its_saved_region() -> Result<(), Box<dyn std::error::Error>> {
    let out = read_modes()?;
    let regions: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Region {
                contour,
                holes,
                net,
                ..
            } => Some((contour, holes, net)),
            _ => None,
        })
        .collect();
    let [(contour, holes, net)] = regions.as_slice() else {
        return Err(format!("expected one solid region: {regions:?}").into());
    };
    // README.txt: Solid occupies x 2..12, y 10..20, a square on GND.
    assert_eq!(contour.segments.len(), 4);
    assert!(holes.is_empty());
    assert_eq!(net.as_deref(), Some("GND"));
    for (x, y) in [(2.0, 10.0), (12.0, 10.0), (12.0, 20.0), (2.0, 20.0)] {
        assert!(
            contour.segments.iter().any(|segment| matches!(segment,
                Segment::Line { from, .. }
                    if (from.x - x).abs() <= TOLERANCE && (from.y - y).abs() <= TOLERANCE
            )),
            "missing ({x}, {y}): {contour:?}"
        );
    }
    Ok(())
}

fn check_tracks(left: f64, count: usize) -> Result<(), Box<dyn std::error::Error>> {
    let out = read_modes()?;
    let tracks: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Track {
                from,
                to,
                width,
                net,
                layer,
            } if from.x >= left - TOLERANCE && from.x <= left + 10.0 + TOLERANCE => {
                Some((from, to, width, net, layer))
            }
            _ => None,
        })
        .collect();
    // README.txt: 24 tracks for 90 degrees, 34 for 45 degrees, four for None;
    // all are 0.300 mm wide on Top Layer, in a GND pour, within a 10 x 10 mm square.
    assert_eq!(tracks.len(), count);
    for (from, to, width, net, layer) in tracks {
        assert!((width - 0.3).abs() <= TOLERANCE);
        // Known gap: these pour tracks belong to GND but have no net of their own, and we
        // have not yet found how a track names its pour, so they are read without a net.
        assert_eq!(net.as_deref(), None);
        assert_eq!(out.board.layers[*layer].name, "Top Layer");
        for point in [from, to] {
            assert!(point.x >= left - TOLERANCE && point.x <= left + 10.0 + TOLERANCE);
            assert!(point.y >= 10.0 - TOLERANCE && point.y <= 20.0 + TOLERANCE);
        }
    }
    Ok(())
}

#[test]
fn ninety_degree_pour_keeps_saved_tracks() -> Result<(), Box<dyn std::error::Error>> {
    check_tracks(14.0, 24)
}

#[test]
fn forty_five_degree_pour_keeps_saved_tracks() -> Result<(), Box<dyn std::error::Error>> {
    check_tracks(26.0, 34)
}

#[test]
fn outline_only_pour_keeps_saved_tracks() -> Result<(), Box<dyn std::error::Error>> {
    check_tracks(38.0, 4)
}

#[test]
fn polygon_settings_without_saved_copper_do_not_create_a_fill(
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Cursor;

    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/one-pour.PcbDoc");
    let mut file = cfb::CompoundFile::open(Cursor::new(std::fs::read(path)?))?;
    // Synthetic absence of saved copper, not evidence of a shelved polygon's encoding.
    // Keep Polygons6 intact: its outline must never substitute for saved copper.
    for stream in ["/Regions6/Data", "/ShapeBasedRegions6/Data"] {
        file.create_stream(stream)?;
    }
    file.flush()?;
    let out = Altium.read(&file.into_inner().into_inner())?;
    assert!(out.board.copper.is_empty(), "{:?}", out.board.copper);
    assert!(out
        .notes
        .iter()
        .any(|note| note.message.contains("polygon pour settings")));
    Ok(())
}
