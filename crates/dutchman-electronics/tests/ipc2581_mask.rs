//! The solder mask overlays of IPC-2581 exports, which draw each opening at the size the file
//! states (crates/ipc2581/tests/boards).
#![cfg(feature = "ipc2581")]
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn board(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ipc2581/tests/boards")
        .join(format!("{name}.xml"))
}

fn read_json(path: &Path, name: &str) -> Result<serde_json::Value> {
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("ipc2581-mask-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir)?;
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(["read", &path.to_string_lossy(), "--out"])
        .arg(&out_dir)
        .arg("--json")
        .output()?;
    let _ = std::fs::remove_dir_all(&out_dir);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

/// The bounding box (min x, min y, max x, max y) of each hole of the overlay called `name`.
fn hole_boxes(v: &serde_json::Value, name: &str) -> Result<Vec<[f64; 4]>> {
    let overlay = v["overlays"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["name"] == name))
        .ok_or_else(|| format!("no overlay {name}"))?;
    let mut out = Vec::new();
    for ring in overlay["areas"]
        .get(0)
        .and_then(|a| a.get("holes"))
        .and_then(|h| h.as_array())
        .ok_or("no holes")?
    {
        let mut bounds = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for point in ring.as_array().ok_or("no ring")? {
            let (x, y) = (
                point.get(0).and_then(|v| v.as_f64()).ok_or("x")?,
                point.get(1).and_then(|v| v.as_f64()).ok_or("y")?,
            );
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        out.push(bounds);
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    Ok(out)
}

#[test]
fn drawn_mask_openings_are_not_grown_again() -> Result<()> {
    // F5: two openings of 0.9 x 0.95 at (124.2,-115) and (125.8,-115), on the top mask only.
    let v = read_json(&board("k10-one-resistor"), "f5")?;
    let holes = hole_boxes(&v, "Solder mask top")?;
    assert_eq!(holes.len(), 2, "{holes:?}");
    let want = [
        [123.75, -115.475, 124.65, -114.525],
        [125.35, -115.475, 126.25, -114.525],
    ];
    // The overlay's own outline is within 0.01 mm of the drawn opening; grown by the default
    // expansion it would be 0.1 mm wider on every side. The ODB++ overlays use the same bound.
    for (got, want) in holes.iter().zip(want) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 0.02, "{got:?} should be {want:?}");
        }
    }
    Ok(())
}
