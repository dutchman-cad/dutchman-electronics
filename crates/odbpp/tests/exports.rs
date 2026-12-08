//! Our own CC0 exports, read through the public API; expected values are in each export's files
//! and recorded in docs/odbpp/format-notes.md.
use odbpp::{read_job, Job, Units, INFO_PATH, MATRIX_PATH};
use std::path::Path;

fn job(board: &str) -> Result<Job, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    Ok(read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?)
}

#[test]
fn one_track_arc_via() -> Result<(), Box<dyn std::error::Error>> {
    let job = job("k10-one-track-arc-via")?;
    assert_eq!(job.info.units, Units::Mm);
    assert_eq!(job.info.version, Some((8, 1)));
    assert_eq!(job.info.source.as_deref(), Some("KiCad EDA"));
    assert_eq!(job.info.save_app.as_deref(), Some("KiCad EDA 10.0.8"));
    assert_eq!(job.info.job_name.as_deref(), Some("job"));
    assert_eq!(job.matrix.steps.len(), 1);
    assert_eq!(
        job.matrix.steps.first().map(|s| s.name.as_str()),
        Some("PCB")
    );
    let listing = job.layer_listing();
    let names: Vec<&str> = listing.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names.join(","),
        "COMP_+_TOP,F.SILKSCREEN,F.PASTE,F.MASK,F.CU,DIELECTRIC_1,B.CU,B.MASK,B.PASTE,\
         B.SILKSCREEN,F.ADHESIVE,B.ADHESIVE,USER.DRAWINGS,USER.COMMENTS,USER.ECO1,USER.ECO2,\
         EDGE.CUTS,MARGIN,B.COURTYARD,F.COURTYARD,B.FAB,F.FAB,USER.1,USER.2,USER.3,USER.4,\
         DRILL_PLATED_F.CU-B.CU"
    );
    assert_eq!(listing.len(), 27);
    let kind = |n: usize| listing.get(n).and_then(|l| l.kind.as_deref());
    assert_eq!(kind(0), Some("COMPONENT"));
    assert_eq!(kind(4), Some("SIGNAL"));
    assert_eq!(kind(5), Some("DIELECTRIC"));
    assert_eq!(kind(26), Some("DRILL"));
    let drill = job.matrix.layers.last();
    assert_eq!(
        drill.and_then(|l| l.span.clone()),
        Some(("F.CU".into(), "B.CU".into()))
    );
    assert_eq!(drill.map(|l| l.row), Some(27));
    assert_eq!(
        job.matrix
            .layers
            .get(5)
            .and_then(|l| l.dielectric_type.as_deref()),
        Some("CORE")
    );
    assert_eq!((job.matrix.unknown_keys, job.matrix.unknown_blocks), (0, 0));
    assert_eq!(job.outcome().board.name, "PCB");
    Ok(())
}

#[test]
fn four_layer_stackup() -> Result<(), Box<dyn std::error::Error>> {
    let job = job("k10-four-layer-stackup")?;
    let layers = &job.matrix.layers;
    assert_eq!(layers.len(), 30);
    let copper: Vec<&str> = layers
        .iter()
        .filter(|l| l.kind == "SIGNAL")
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(copper, ["F.CU", "IN1.CU", "IN2.CU", "B.CU"]);
    let dielectrics: Vec<(&str, &str)> = layers
        .iter()
        .filter(|l| l.kind == "DIELECTRIC")
        .filter_map(|l| Some((l.name.as_str(), l.dielectric_type.as_deref()?)))
        .collect();
    assert_eq!(
        dielectrics,
        [
            ("DIELECTRIC_1", "PREPREG"),
            ("DIELECTRIC_2", "CORE"),
            ("DIELECTRIC_3", "PREPREG")
        ]
    );
    let rows: Vec<u32> = layers.iter().map(|l| l.row).collect();
    assert_eq!(rows, (1..=30).collect::<Vec<u32>>());
    assert!(layers.iter().all(|l| l.polarity == "POSITIVE"));
    assert!(layers
        .iter()
        .all(|l| l.context == "BOARD" || l.context == "MISC"));
    Ok(())
}

#[test]
fn every_export_reads() -> Result<(), Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut count = 0;
    for entry in std::fs::read_dir(boards)? {
        let path = entry?.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let job = job(name)?;
            assert_eq!(job.info.units, Units::Mm, "{name}");
            assert_eq!(job.matrix.steps.len(), 1, "{name}");
            let signals = job.matrix.layers.iter().filter(|l| l.kind == "SIGNAL");
            assert!(signals.count() >= 2, "{name}");
            count += 1;
        }
    }
    assert_eq!(count, 11);
    Ok(())
}
