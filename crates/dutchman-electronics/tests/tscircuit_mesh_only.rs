#![cfg(feature = "tscircuit")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use dutchman_electronics::{
    download::{Downloader, Limits, Reply, Transport, Why},
    package::{build_selected, Selection},
};
use serde_json::Value;
use std::{io::Cursor, path::Path, time::Duration};

struct FixtureModels;
impl Transport for FixtureModels {
    fn get(&self, url: &str, _: Duration) -> Result<Reply, Why> {
        let bytes: &[u8] = match url {
            "https://mesh.example.test/part.obj" => include_bytes!("fixtures/mesh-only/part.obj"),
            "https://mesh.example.test/part.mtl" => include_bytes!("fixtures/mesh-only/part.mtl"),
            "https://mesh.example.test/part.glb" => include_bytes!("fixtures/mesh-only/part.glb"),
            _ => return Err(Why::Off),
        };
        Ok(Reply {
            status: 200,
            location: None,
            body: Box::new(Cursor::new(bytes.to_vec())),
        })
    }
}

fn part<'a>(manifest: &'a Value, name: &str) -> &'a Value {
    manifest["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap()
}

#[test]
fn mesh_only_urls_keep_materials_and_viewer_registration() -> Result<(), Box<dyn std::error::Error>>
{
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mesh-only/board.circuit.json");
    let bytes = std::fs::read(&path)?;
    let downloads = Downloader::new(Box::new(FixtureModels), None, true, Limits::default());
    let package = build_selected(
        &path,
        &bytes,
        &[],
        &[],
        &Selection {
            downloads: Some(&downloads),
            ..Selection::default()
        },
    )?;
    assert_eq!(package.manifest["missing_models"], serde_json::json!([]));
    assert_eq!(package.manifest["model_sources"]["standard"], 0);
    for (name, z, group) in [
        ("J1", 5.8, "Components top"),
        ("U1", -4.2, "Components bottom"),
    ] {
        let part = part(&package.manifest, name);
        assert_eq!(part["group"], group);
        assert_ne!(part["model_source"], "standard");
        // Fixture README derives this vertex independently in the viewer's frame.
        let transform = part["transform"].as_array().unwrap();
        for (row, expected) in transform.iter().zip([5., 8., z]) {
            let row = row.as_array().unwrap();
            let actual = row[0].as_f64().unwrap()
                + 2. * row[1].as_f64().unwrap()
                + 3. * row[2].as_f64().unwrap()
                + row[3].as_f64().unwrap();
            assert!(
                (actual - expected).abs() < 0.001,
                "{name}: {actual} != {expected}"
            );
        }
        let model = package.manifest["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == part["model"])
            .unwrap();
        let (_, step) = package
            .files
            .iter()
            .find(|(file, _)| Some(file.as_str()) == model["file"].as_str())
            .unwrap();
        let step = std::str::from_utf8(step)?;
        assert!(
            step.contains("COLOUR_RGB('',1.,0.,0.)"),
            "{name}: red material"
        );
        assert!(
            step.contains("COLOUR_RGB('',0.,1.,0.)"),
            "{name}: green material"
        );
        assert!(
            step.contains("CARTESIAN_POINT('',(1.,2.,3.))"),
            "{name}: mesh geometry"
        );
    }
    // The same U1 uses its supported footprint approximation only without a mesh.
    let unavailable = build_selected(&path, &bytes, &[], &[], &Selection::default())?;
    assert_eq!(
        part(&unavailable.manifest, "U1")["model_source"],
        "standard"
    );
    assert!(unavailable.manifest["missing_models"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["designator"] == "U1"));
    assert!(unavailable.manifest["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| {
            n["severity"] == "Dropped" && n["message"].as_str().is_some_and(|m| m.contains("J1"))
        }));
    Ok(())
}
