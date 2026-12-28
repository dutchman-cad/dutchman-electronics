//! ODB++ jobs through the command: `detect` and `layers` on a folder and on a ZIP, on our CC0
//! exports (crates/odbpp/tests/boards).
#![cfg(feature = "odbpp")]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn command(args: &[&str]) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()?)
}

fn board(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../odbpp/tests/boards")
        .join(name)
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn scratch(name: &str) -> Result<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("odbpp-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn copy_job(from: &Path, to: &Path) -> Result<()> {
    for rel in ["misc/info", "matrix/matrix"] {
        let target = to.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from.join(rel), target)?;
    }
    Ok(())
}

#[test]
fn a_job_folder_is_detected() -> Result<()> {
    let folder = board("k10-one-track-arc-via");
    let path = folder.to_string_lossy().into_owned();
    let out = command(&["detect", &path])?;
    assert!(out.status.success());
    assert_eq!(text(&out), "yes (odbpp)\n");
    let out = command(&["detect", &path, "--json"])?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(v["detection"], "yes");
    assert_eq!(v["format"], "odbpp");
    Ok(())
}

#[test]
fn a_folder_around_the_job_is_detected_and_a_plain_folder_is_not() -> Result<()> {
    let outer = scratch("wrapped")?;
    copy_job(&board("k10-empty-outline"), &outer.join("job"))?;
    let out = command(&["detect", &outer.to_string_lossy()])?;
    assert_eq!(text(&out).lines().next(), Some("yes (odbpp)"));
    let empty = scratch("empty")?;
    let out = command(&["detect", &empty.to_string_lossy()])?;
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("cannot read "));
    // Only one of the two files is not a job.
    let half = scratch("half")?;
    std::fs::create_dir_all(half.join("misc"))?;
    std::fs::copy(
        board("k10-empty-outline").join("misc/info"),
        half.join("misc/info"),
    )?;
    let out = command(&["detect", &half.to_string_lossy()])?;
    assert!(!out.status.success());
    Ok(())
}

#[test]
fn a_broken_gzip_is_not_detected() -> Result<()> {
    let dir = scratch("tgz")?;
    let file = dir.join("job.tgz");
    std::fs::write(&file, [0x1f, 0x8b, 8, 0, 0, 0, 0, 0])?;
    let out = command(&["detect", &file.to_string_lossy()])?;
    assert_eq!(text(&out).lines().next(), Some("no (none)"));
    Ok(())
}

#[test]
fn the_layers_of_a_job_folder_are_listed() -> Result<()> {
    let folder = board("k10-one-track-arc-via");
    let out = command(&["layers", &folder.to_string_lossy(), "--json"])?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(v["format"], "odbpp");
    let layers = v["layers"].as_array().ok_or("no layers")?;
    assert_eq!(layers.len(), 27);
    assert_eq!(layers[0]["name"], "COMP_+_TOP");
    assert_eq!(layers[0]["kind"], "COMPONENT");
    assert_eq!(layers[4]["name"], "F.CU");
    assert_eq!(layers[4]["kind"], "SIGNAL");
    assert_eq!(layers[4]["drawn_as"], "copper-1");
    assert_eq!(layers[4]["side"], "top");
    assert_eq!(layers[6]["name"], "B.CU");
    assert_eq!(layers[6]["drawn_as"], "copper-2");
    assert_eq!(layers[16]["name"], "EDGE.CUTS");
    assert_eq!(layers[16]["drawn_as"], "outline");
    assert_eq!(layers[2]["drawn_as"], "left-out");
    assert_eq!(layers[26]["name"], "DRILL_PLATED_F.CU-B.CU");
    assert_eq!(layers[26]["kind"], "DRILL");
    let human = command(&["layers", &folder.to_string_lossy()])?;
    assert!(human.status.success());
    assert!(text(&human).contains("DRILL_PLATED_F.CU-B.CU"));
    Ok(())
}

#[test]
fn the_listing_says_what_is_drawn_and_what_is_counted() -> Result<()> {
    let folder = board("k10-one-thru-hole-pads");
    let out = command(&["layers", &folder.to_string_lossy(), "--json"])?;
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let layers = v["layers"].as_array().ok_or("no layers")?;
    let find = |name: &str| layers.iter().find(|l| l["name"] == name).ok_or("none");
    let mask = find("F.MASK")?;
    assert_eq!(mask["drawn_as"], "mask-top");
    assert_eq!(mask["side"], "top");
    assert_eq!(mask["counts"]["pads"], 3);
    let plated = find("DRILL_PLATED_F.CU-B.CU")?;
    assert_eq!(plated["drawn_as"], "plated-holes");
    assert_eq!(plated["counts"]["pads"], 2);
    assert_eq!(
        find("DRILL_NON-PLATED_F.CU-B.CU")?["drawn_as"],
        "unplated-holes"
    );
    let silk = find("F.SILKSCREEN")?;
    assert_eq!(silk["counts"]["lines"], 10);
    let paste = find("F.PASTE")?;
    assert_eq!(paste["drawn_as"], "left-out");
    let source = paste["role_source"].as_str().ok_or("no role_source")?;
    assert!(source.starts_with("matrix row 3, context BOARD, polarity POSITIVE;"));
    assert!(source.contains("read as paste openings; the package does not draw them"));
    // The people-readable form says the same on one line per layer.
    let human = text(&command(&["layers", &folder.to_string_lossy()])?);
    let line = human
        .lines()
        .find(|l| l.starts_with("F.MASK"))
        .ok_or("no F.MASK line")?;
    assert!(line.contains("mask-top") && line.contains("SOLDER_MASK"));
    assert!(line.contains("matrix row 4, context BOARD, polarity POSITIVE"));
    Ok(())
}

fn read_json(path: &Path, out_dir: &Path) -> Result<(bool, serde_json::Value, String)> {
    let out = command(&[
        "read",
        &path.to_string_lossy(),
        "--out",
        &out_dir.to_string_lossy(),
        "--json",
    ])?;
    // With `--json` an error may be reported on stdout: keep both.
    let stderr = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stderr),
        if out.status.success() {
            String::new()
        } else {
            String::from_utf8_lossy(&out.stdout).into_owned()
        }
    );
    let v = serde_json::from_slice(&out.stdout).unwrap_or(serde_json::Value::Null);
    Ok((out.status.success(), v, stderr))
}

fn notes_of(v: &serde_json::Value) -> Vec<String> {
    v["notes"]
        .as_array()
        .map(|a| a.iter().map(|n| n.to_string()).collect())
        .unwrap_or_default()
}

#[test]
fn a_job_folder_is_read_into_a_board_package() -> Result<()> {
    let out_dir = scratch("read-out")?;
    let (ok, v, stderr) = read_json(&board("k10-outline-shapes"), &out_dir)?;
    let step = std::fs::metadata(out_dir.join("board.step")).map(|m| m.len());
    assert!(ok, "{stderr}\n{v}");
    assert_eq!(v["schema"], "dutchman.parts/1");
    assert_eq!(v["source"]["format"], "odbpp");
    assert_eq!(v["name"], "PCB");
    assert!(step.is_ok_and(|n| n > 0));
    // The separate netlist is read, and it says nothing else than the layout.
    let notes = notes_of(&v);
    assert!(!notes.iter().any(|n| n.contains("cadnet")), "{notes:?}");
    // A board with content says how much.
    let (ok, v, stderr) = read_json(&board("k10-one-track-arc-via"), &out_dir)?;
    assert!(ok, "{stderr}");
    let notes = notes_of(&v);
    // Nothing is left out silently: what is not read is counted in notes.
    assert!(notes.iter().any(|n| n.contains(".geometry")), "{notes:?}");
    // Copper and drills are read: the via pads are matched to the drill hit.
    assert!(
        !notes.iter().any(|n| n.contains("copper feature(s)")),
        "{notes:?}"
    );
    assert!(!notes.iter().any(|n| n.contains("via pad(s)")), "{notes:?}");
    assert!(
        !notes.iter().any(|n| n.contains("finished hole sizes")),
        "{notes:?}"
    );
    // The four-layer export reads with its four copper layers in the stack.
    let job = board("k10-four-layer-stackup");
    let written = out_dir.join("four-layer.json");
    let (from, to) = (job.to_string_lossy(), written.to_string_lossy());
    let out = command(&["convert", &from, "--to", "neutral", "--out", &to])?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let document: serde_json::Value = serde_json::from_slice(&std::fs::read(&written)?)?;
    let board = &document["boards"]["board"];
    let strata = board["stackup"]["strata"].as_array().ok_or("no stack")?;
    let copper: Vec<&str> = (strata.iter())
        .filter_map(|s| s["layer"].as_str())
        .map(|id| &board["layers"][id])
        .filter(|l| l["kind"] == "copper")
        .filter_map(|l| l["name"].as_str())
        .collect();
    assert_eq!(copper, ["F.CU", "IN1.CU", "IN2.CU", "B.CU"]);
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

#[test]
fn a_damaged_or_odd_job_is_refused_with_a_reason() -> Result<()> {
    let out_dir = scratch("read-refused")?;
    // No profile.
    let no_profile = scratch("no-profile")?;
    copy_job(&board("k10-empty-outline"), &no_profile)?;
    let (ok, _, stderr) = read_json(&no_profile, &out_dir)?;
    assert!(!ok);
    assert!(stderr.contains("has no steps/pcb/profile"), "{stderr}");
    // A profile that is not closed.
    let broken = scratch("broken-profile")?;
    copy_job(&board("k10-empty-outline"), &broken)?;
    std::fs::create_dir_all(broken.join("steps/pcb"))?;
    std::fs::write(
        broken.join("steps/pcb/profile"),
        "UNITS=MM\nS P 0\nOB 0 0 I\nOS 0 0\nOS 1 0\nOE\nSE\n",
    )?;
    let (ok, _, stderr) = read_json(&broken, &out_dir)?;
    assert!(!ok);
    assert!(stderr.contains("not closed"), "{stderr}");
    // A job takes no `--board`.
    let out = command(&[
        "read",
        &board("k10-empty-outline").to_string_lossy(),
        "--out",
        &out_dir.to_string_lossy(),
        "--board",
        "x",
    ])?;
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ODB++ job"));
    let plain = scratch("plain-folder")?;
    let out = command(&["layers", &plain.to_string_lossy()])?;
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("cannot read "));
    Ok(())
}

/// Every file under `dir`, as (path from `dir` with `/`, bytes).
fn all_files(dir: &Path, rel: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let shown = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        if path.is_dir() {
            all_files(&path, &shown, out)?;
        } else {
            out.push((shown, std::fs::read(&path)?));
        }
    }
    Ok(())
}

#[test]
fn a_zip_of_a_whole_job_reads_like_its_folder() -> Result<()> {
    let mut files = Vec::new();
    all_files(&board("k10-outline-shapes"), "", &mut files)?;
    let dir = scratch("zip-read")?;
    let mut results = Vec::new();
    for (file, prefix) in [("top.zip", ""), ("wrapped.zip", "job/")] {
        let named: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(n, b)| (format!("{prefix}{n}"), b.clone()))
            .collect();
        let refs: Vec<(&str, Vec<u8>)> =
            named.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
        let path = dir.join(file);
        std::fs::write(&path, stored_zip(&refs)?)?;
        let out_dir = dir.join(format!("out-{file}"));
        let (ok, v, stderr) = read_json(&path, &out_dir)?;
        assert!(ok, "{file}: {stderr}");
        results.push(v["notes"].clone());
    }
    let (ok, folder, stderr) = read_json(&board("k10-outline-shapes"), &dir.join("out-folder"))?;
    assert!(ok, "{stderr}");
    assert_eq!(results[0], folder["notes"]);
    assert_eq!(results[1], folder["notes"]);
    Ok(())
}

#[test]
fn info_names_the_format() -> Result<()> {
    let out = command(&["info", "--json"])?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    assert!(v["formats"]
        .as_array()
        .ok_or("no formats")?
        .iter()
        .any(|f| f["id"] == "odbpp"));
    assert!(v["commands"]["layers"]["formats"]
        .as_array()
        .ok_or("no formats")?
        .iter()
        .any(|f| f == "odbpp"));
    Ok(())
}

/// The CRC-32 of a ZIP entry (reflected polynomial 0xEDB88320).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A ZIP of stored (uncompressed) entries, written here so no binary archive is committed.
fn stored_zip(files: &[(&str, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = u32::try_from(out.len())?;
        let (crc, size, name_len) = (
            crc32(data),
            u32::try_from(data.len())?,
            u16::try_from(name.len())?,
        );
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for value in [crc, size, size] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for value in [crc, size, size] {
            central.extend_from_slice(&value.to_le_bytes());
        }
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let start = u32::try_from(out.len())?;
    let count = u16::try_from(files.len())?;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&u32::try_from(central.len())?.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    Ok(out)
}

#[test]
fn a_zip_of_a_job_is_detected_and_its_layers_listed() -> Result<()> {
    let source = board("k10-four-layer-stackup");
    let info = std::fs::read(source.join("misc/info"))?;
    let matrix = std::fs::read(source.join("matrix/matrix"))?;
    let dir = scratch("zip")?;
    for (file, prefix) in [("top.zip", ""), ("wrapped.zip", "job/")] {
        let path = dir.join(file);
        let misc = format!("{prefix}misc/info");
        let mat = format!("{prefix}matrix/matrix");
        std::fs::write(
            &path,
            stored_zip(&[(&misc, info.clone()), (&mat, matrix.clone())])?,
        )?;
        let shown = path.to_string_lossy();
        let out = command(&["detect", &shown])?;
        assert_eq!(text(&out), "yes (odbpp)\n", "{file}");
        let out = command(&["layers", &shown, "--json"])?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
        assert_eq!(v["format"], "odbpp");
        assert_eq!(v["layers"].as_array().map(Vec::len), Some(30), "{file}");
    }
    // A ZIP with neither job nor Gerber files is not detected.
    let other = dir.join("other.zip");
    std::fs::write(&other, stored_zip(&[("notes.txt", b"hello".to_vec())])?)?;
    let out = command(&["detect", &other.to_string_lossy()])?;
    assert_eq!(text(&out).lines().next(), Some("no (none)"));
    Ok(())
}

#[test]
fn drill_holes_reach_the_step_and_manifest() -> Result<()> {
    let out_dir = scratch("drills")?;
    let (ok, v, stderr) = read_json(&board("k10-one-thru-hole-pads"), &out_dir)?;
    assert!(ok, "{stderr}");
    assert!(v.to_string().contains("plating"), "{v}");
    assert!(std::fs::metadata(out_dir.join("plating.step"))?.len() > 0);
    let step = std::fs::read_to_string(out_dir.join("board.step"))?;
    // Round drill walls are cylinders; the rectangular outline has none.
    assert!(step.matches("CYLINDRICAL_SURFACE").count() >= 3);
    assert!(!notes_of(&v).iter().any(|n| n.contains("were not cut")));
    Ok(())
}

/// The bounding box (min x, min y, max x, max y) of every ring of the overlay called `name`.
fn overlay_box(v: &serde_json::Value, name: &str) -> Result<(usize, [f64; 4])> {
    let overlay = v["overlays"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["name"] == name))
        .ok_or_else(|| format!("no overlay {name}"))?;
    let areas = overlay["areas"].as_array().ok_or("no areas")?;
    let mut bounds = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for area in areas {
        for point in area["outer"].as_array().ok_or("no outer ring")? {
            let (x, y) = (point[0].as_f64().ok_or("x")?, point[1].as_f64().ok_or("y")?);
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
    }
    Ok((areas.len(), bounds))
}

fn assert_box(got: [f64; 4], want: [f64; 4]) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 0.01, "{got:?} should be {want:?}");
    }
}

#[test]
fn copper_is_in_the_manifest_overlays() -> Result<()> {
    let out_dir = scratch("copper-overlays")?;
    // Two SMD pads of 0.9 x 0.95 at (124.2,-115) and (125.8,-115).
    let (ok, v, stderr) = read_json(&board("k10-one-resistor"), &out_dir)?;
    assert!(ok, "{stderr}");
    let (areas, bounds) = overlay_box(&v, "Copper top")?;
    assert_eq!(areas, 2);
    assert_box(bounds, [123.75, -115.475, 126.25, -114.525]);
    // The top track and arc: from x = 110 - 0.25 to the via ring's edge at 140 + 0.4, which the
    // via (diameter 0.8 at (140,-120)) now adds on both sides.
    let (ok, v, stderr) = read_json(&board("k10-one-track-arc-via"), &out_dir)?;
    assert!(ok, "{stderr}");
    let (_, top) = overlay_box(&v, "Copper top")?;
    assert!(
        (top[0] - 109.75).abs() < 0.01 && (top[2] - 140.4).abs() < 0.01,
        "{top:?}"
    );
    let (_, bottom) = overlay_box(&v, "Copper bottom")?;
    assert!(
        (bottom[0] - 109.8).abs() < 0.01 && (bottom[2] - 140.4).abs() < 0.01,
        "{bottom:?}"
    );
    // The saved pour of F8, 105 to 145 across, with the clearance cut around the via.
    let (ok, v, stderr) = read_json(&board("k10-one-zone"), &out_dir)?;
    assert!(ok, "{stderr}");
    let (areas, bounds) = overlay_box(&v, "Copper top")?;
    // Two areas: the pour, and the via's 0.8 mm ring, which now lies in the pour's clearance.
    assert_eq!(areas, 2);
    assert_box(bounds, [105.0, -125.0, 145.0, -105.0]);
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

/// The bounding box (min x, min y, max x, max y) of each hole ring of the first area of the
/// overlay called `name`: the openings of a solder mask overlay.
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

/// The overlay rings come out a hair larger than the drawn opening, within 0.02 mm.
fn assert_close(got: [f64; 4], want: [f64; 4]) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 0.02, "{got:?} should be {want:?}");
    }
}

#[test]
fn mask_openings_are_in_the_manifest_overlays() -> Result<()> {
    let out_dir = scratch("mask-overlays")?;
    // F5: two openings of 0.9 x 0.95 at (124.2,-115) and (125.8,-115), on the top mask only.
    let (ok, v, stderr) = read_json(&board("k10-one-resistor"), &out_dir)?;
    assert!(ok, "{stderr}");
    let holes = hole_boxes(&v, "Solder mask top")?;
    assert_eq!(holes.len(), 2, "{holes:?}");
    assert_close(holes[0], [123.75, -115.475, 124.65, -114.525]);
    assert_close(holes[1], [125.35, -115.475, 126.25, -114.525]);
    let notes = notes_of(&v);
    assert!(
        notes.iter().any(|n| n.contains("2 solder mask opening(s)")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.contains("solder mask feature(s)")),
        "{notes:?}"
    );
    // F4: the vias open on the top mask are those at 115 and 125, as the notes say: the other
    // five are tented, so the file's tenting is not guessed.
    let (ok, v, stderr) = read_json(&board("k10-via-tenting-spans"), &out_dir)?;
    assert!(ok, "{stderr}");
    let notes = notes_of(&v);
    assert!(
        notes.iter().any(|n| n.contains("4 solder mask opening(s)")),
        "{notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("drawn tented; the file doesn't say")),
        "{notes:?}"
    );
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

#[test]
fn silkscreen_and_its_text_are_in_the_manifest_overlays() -> Result<()> {
    let out_dir = scratch("silkscreen-overlays")?;
    // F9: a line, an arc, a circle, a triangle and the stroked text HELLO, on the top face.
    let (ok, v, stderr) = read_json(&board("k10-silkscreen"), &out_dir)?;
    assert!(ok, "{stderr}");
    let (areas, bounds) = overlay_box(&v, "Silkscreen top")?;
    assert!(areas >= 1, "{areas}");
    // From the line's round end at x = 105 - 0.075 to the circle's outer edge at 135 + 2 + 0.075,
    // and from the line's upper edge at y = -105 + 0.075 down to the triangle's apex.
    assert!((bounds[0] - 104.925).abs() < 0.05, "{bounds:?}");
    assert!((bounds[2] - 137.075).abs() < 0.05, "{bounds:?}");
    assert!((bounds[3] + 104.925).abs() < 0.05, "{bounds:?}");
    assert!(bounds[1] < -126.0 && bounds[1] > -126.3, "{bounds:?}");
    // The text is kept as strokes and says so.
    let notes = notes_of(&v);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("27 silkscreen stroke(s) spell text (HELLO)")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.contains("silkscreen feature(s)")),
        "{notes:?}"
    );
    // The listing draws the silkscreen layers as such, with counts.
    let folder = board("k10-silkscreen");
    let out = command(&["layers", &folder.to_string_lossy(), "--json"])?;
    assert!(out.status.success());
    let l: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let layers = l["layers"].as_array().ok_or("no layers")?;
    assert_eq!(layers[1]["name"], "F.SILKSCREEN");
    assert_eq!(layers[1]["drawn_as"], "silkscreen-top");
    assert_eq!(layers[1]["side"], "top");
    assert_eq!(layers[1]["counts"]["lines"], 31);
    assert_eq!(layers[1]["counts"]["arcs"], 1);
    assert_eq!(layers[1]["counts"]["pads"], 1);
    assert_eq!(layers[9]["name"], "B.SILKSCREEN");
    assert_eq!(layers[9]["drawn_as"], "silkscreen-bottom");
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

#[test]
fn parts_reach_the_package_manifest() -> Result<()> {
    let out_dir = scratch("parts-out")?;
    let (ok, v, stderr) = read_json(&board("k10-one-resistor"), &out_dir)?;
    assert!(ok, "{stderr}");
    // The one resistor is placed, whichever body it ends up with (a standard 0603 body or
    // none): the manifest counts it under exactly one model source. Without the parts step
    // the board has no components and every count is zero.
    let placed: u64 = v["model_sources"]
        .as_object()
        .ok_or("no model sources")?
        .values()
        .filter_map(serde_json::Value::as_u64)
        .sum();
    assert_eq!(placed, 1, "{v}");
    Ok(())
}

/// Whether some area of the overlay called `name` is a ring about `center`: its outer boundary
/// at `outer` and its one hole at `inner` from it, within 0.01 mm.
fn has_ring(
    v: &serde_json::Value,
    name: &str,
    center: [f64; 2],
    outer: f64,
    inner: f64,
) -> Result<bool> {
    let overlay = v["overlays"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["name"] == name))
        .ok_or_else(|| format!("no overlay {name}"))?;
    let on = |ring: &serde_json::Value, radius: f64| -> bool {
        ring.as_array().is_some_and(|points| {
            !points.is_empty()
                && points.iter().all(|p| {
                    let (x, y) = (
                        p[0].as_f64().unwrap_or(f64::NAN),
                        p[1].as_f64().unwrap_or(f64::NAN),
                    );
                    ((x - center[0]).hypot(y - center[1]) - radius).abs() < 0.01
                })
        })
    };
    Ok(overlay["areas"]
        .as_array()
        .ok_or("no areas")?
        .iter()
        .any(|a| {
            on(&a["outer"], outer)
                && a["holes"]
                    .as_array()
                    .is_some_and(|h| h.len() == 1 && h.first().is_some_and(|r| on(r, inner)))
        }))
}

#[test]
fn the_silkscreen_circle_is_a_ring_in_both_readers_overlays() -> Result<()> {
    let out_dir = scratch("silk-circle")?;
    // F9's circle: radius 2 about (135,-108), width 0.15, so a ring from 1.925 to 2.075.
    let ipc =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ipc2581/tests/boards/k10-silkscreen.xml");
    for (label, path) in [("ODB++", board("k10-silkscreen")), ("IPC-2581", ipc)] {
        let (ok, v, stderr) = read_json(&path, &out_dir)?;
        assert!(ok, "{label}: {stderr}");
        assert!(
            has_ring(&v, "Silkscreen top", [135.0, -108.0], 2.075, 1.925)?,
            "{label}: no ring in the top silkscreen overlay"
        );
    }
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

/// A ustar archive of the files, written here so no binary archive is committed.
fn ustar(files: &[(&str, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for (name, data) in files {
        let mut header = [0u8; 512];
        let field = header.get_mut(..name.len()).ok_or("tar name too long")?;
        field.copy_from_slice(name.as_bytes());
        let size = format!("{:011o}\0", data.len());
        header
            .get_mut(124..136)
            .ok_or("tar header")?
            .copy_from_slice(size.as_bytes());
        header.get_mut(148..156).ok_or("tar header")?.fill(b' ');
        *header.get_mut(156).ok_or("tar header")? = b'0';
        header
            .get_mut(257..263)
            .ok_or("tar header")?
            .copy_from_slice(b"ustar\0");
        let sum: usize = header.iter().map(|v| usize::from(*v)).sum();
        header
            .get_mut(148..156)
            .ok_or("tar header")?
            .copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    Ok(out)
}

/// A gzip file holding `data`.
fn gzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![31, 139, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend(miniz_oxide::deflate::compress_to_vec(data, 6));
    out.extend(crc32(data).to_le_bytes());
    out.extend(u32::try_from(data.len())?.to_le_bytes());
    Ok(out)
}

/// The whole job `name` as (path, bytes) files, each path put after `prefix`.
fn job_files(name: &str, prefix: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    all_files(&board(name), "", &mut files)?;
    files.retain(|(n, _)| !n.ends_with(".README.txt"));
    files.sort();
    Ok(files
        .into_iter()
        .map(|(n, b)| (format!("{prefix}{n}"), b))
        .collect())
}

fn archive_of(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    ustar(&refs)
}

#[test]
fn a_tar_or_tgz_of_a_whole_job_reads_like_its_folder() -> Result<()> {
    let dir = scratch("tgz-read")?;
    for job in ["k10-one-track-arc-via", "k10-four-layer-stackup"] {
        let (ok, folder, stderr) = read_json(&board(job), &dir.join(format!("out-{job}")))?;
        assert!(ok, "{stderr}");
        let want_step = std::fs::read(dir.join(format!("out-{job}")).join("board.step"))?;
        for (ext, prefix) in [
            ("tar", ""),
            ("tgz", ""),
            ("tar.gz", "job/"),
            ("tar", "job/"),
        ] {
            let tar = archive_of(&job_files(job, prefix)?)?;
            let bytes = if ext == "tar" { tar } else { gzip(&tar)? };
            let file = format!("{job}-{}.{ext}", prefix.trim_end_matches('/'));
            let path = dir.join(&file);
            std::fs::write(&path, bytes)?;
            let shown = path.to_string_lossy();
            let out = command(&["detect", &shown])?;
            assert_eq!(text(&out), "yes (odbpp)\n", "{file}");
            let out = command(&["layers", &shown, "--json"])?;
            assert!(out.status.success(), "{file}");
            let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
            assert_eq!(v["format"], "odbpp", "{file}");
            let out_dir = dir.join(format!("out-{file}"));
            let (ok, v, stderr) = read_json(&path, &out_dir)?;
            assert!(ok, "{file}: {stderr}");
            assert_eq!(v["notes"], folder["notes"], "{file}");
            assert_eq!(v["name"], folder["name"], "{file}");
            assert_eq!(v["source"]["format"], "odbpp", "{file}");
            assert_eq!(
                std::fs::read(out_dir.join("board.step"))?,
                want_step,
                "{file}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The exit status and message of `read` on `bytes` saved as `file`; the command must not crash.
fn read_refused(dir: &Path, file: &str, bytes: &[u8]) -> Result<String> {
    let path = dir.join(file);
    std::fs::write(&path, bytes)?;
    let (ok, v, stderr) = read_json(&path, &dir.join(format!("out-{file}")))?;
    assert!(!ok, "{file}: {v}");
    assert!(!stderr.contains("panicked"), "{file}: {stderr}");
    assert!(!stderr.trim().is_empty(), "{file}: no reason given");
    Ok(stderr)
}

#[test]
fn hostile_tar_archives_of_a_job_are_refused() -> Result<()> {
    let dir = scratch("tgz-hostile")?;
    let good = job_files("k10-one-track-arc-via", "")?;
    // A path that leaves the tree, and an absolute one.
    for name in ["../misc/info", "/misc/info", "a/../../misc/info"] {
        let mut files = good.clone();
        files.push((name.to_string(), b"x".to_vec()));
        let tar = archive_of(&files)?;
        read_refused(&dir, "up.tar", &tar)?;
        read_refused(&dir, "up.tgz", &gzip(&tar)?)?;
    }
    // A file named twice is not guessed at.
    let mut twice = good.clone();
    twice.push(("matrix/matrix".to_string(), b"STEP {\n}\n".to_vec()));
    read_refused(&dir, "twice.tar", &archive_of(&twice)?)?;
    // An entry over the limit.
    let mut big = good.clone();
    for (n, b) in &mut big {
        if n == "matrix/matrix" {
            *b = vec![b'#'; 4 * 1024 * 1024 + 1];
        }
    }
    let stderr = read_refused(&dir, "big.tgz", &gzip(&archive_of(&big)?)?)?;
    assert!(stderr.contains("too large"), "{stderr}");
    // Too many entries.
    let mut many = good.clone();
    for i in 0..100_001 {
        many.push((format!("extra/{i}"), Vec::new()));
    }
    read_refused(&dir, "many.tgz", &gzip(&archive_of(&many)?)?)?;
    // A truncated gzip, a damaged one, and a tar cut short.
    let whole = gzip(&archive_of(&good)?)?;
    let half = whole.get(..whole.len() / 2).ok_or("short")?;
    read_refused(&dir, "cut.tgz", half)?;
    let mut flipped = whole.clone();
    let last = flipped.len().checked_sub(6).ok_or("short")?;
    *flipped.get_mut(last).ok_or("short")? ^= 0xff;
    read_refused(&dir, "flipped.tgz", &flipped)?;
    let tar = archive_of(&good)?;
    read_refused(&dir, "cut.tar", tar.get(..tar.len() / 2).ok_or("short")?)?;
    // Detection says no for a damaged archive, without failing.
    let out = command(&["detect", &dir.join("cut.tgz").to_string_lossy()])?;
    assert_eq!(text(&out).lines().next(), Some("no (none)"));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The reader reads the paste openings; the package does not draw them, and says so.
#[test]
fn paste_is_noted_and_not_drawn_in_the_package() -> Result<()> {
    let (ok, v, stderr) = read_json(&board("k10-one-resistor"), &scratch("paste-out")?)?;
    assert!(ok, "{stderr}\n{v}");
    let notes = notes_of(&v);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("2 solder paste opening(s) are not drawn")),
        "{notes:?}"
    );
    let overlays = v["overlays"].as_array().ok_or("no overlays")?;
    assert!(!overlays.is_empty());
    assert!(overlays.iter().all(|o| o["kind"] != "paste"));
    Ok(())
}

/// A conversion keeps the paste openings that a package leaves out.
#[test]
fn a_conversion_keeps_the_solder_paste() -> Result<()> {
    let job = board("k10-one-resistor");
    let dir = scratch("paste-convert")?;
    for (target, file) in [("neutral", "out.json"), ("kicad", "out.kicad_pcb")] {
        let written = dir.join(file);
        let out = command(&[
            "convert",
            &job.to_string_lossy(),
            "--to",
            target,
            "--out",
            &written.to_string_lossy(),
            "--notes",
        ])?;
        let said = format!("{}{}", text(&out), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{said}");
        assert!(!said.contains("not drawn"), "{said}");
    }
    let text = std::fs::read_to_string(dir.join("out.kicad_pcb"))?;
    assert!(text.contains("(layer \"F.Paste\")"), "{text}");
    let document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("out.json"))?)?;
    let board = &document["boards"]["board"];
    let layers = board["layers"].as_object().ok_or("no layers")?;
    let graphics = board["graphics"].as_object().ok_or("no graphics")?;
    let paste = graphics
        .values()
        .filter(|g| {
            g["layer"]
                .as_str()
                .and_then(|id| layers.get(id))
                .is_some_and(|l| l["kind"] == "paste")
        })
        .count();
    assert_eq!(paste, 2);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
