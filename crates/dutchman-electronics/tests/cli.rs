//! The command as Dutchman runs it: one JSON object on stdout per call.

use std::process::Command;

fn run(args: &[&str]) -> Result<(bool, serde_json::Value), Box<dyn std::error::Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(args)
        .output()?;
    let value = serde_json::from_slice(&out.stdout)?;
    Ok((out.status.success(), value))
}

#[test]
fn version_is_one_line_for_the_launcher() -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .arg("--version")
        .output()?;
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(
        String::from_utf8(out.stdout)?,
        format!("dutchman-electronics {}\n", env!("CARGO_PKG_VERSION"))
    );
    Ok(())
}

#[test]
fn info_json_is_one_module_info_object() -> Result<(), Box<dyn std::error::Error>> {
    let (ok, v) = run(&["info", "--json"])?;
    assert!(ok);
    assert_eq!(v["schema"], "dutchman.module-info/1");
    assert_eq!(v["name"], "electronics");
    assert_eq!(v["interface"], 1);
    Ok(())
}

#[test]
fn detect_json_reads_a_file() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("de-detect-{}.txt", std::process::id()));
    std::fs::write(&path, b"plain text")?;
    let result = run(&["detect", &path.to_string_lossy(), "--json"]);
    std::fs::remove_file(&path)?;
    let (ok, v) = result?;
    assert!(ok);
    assert_eq!(v["schema"], "dutchman.module-detect/1");
    assert_eq!(v["detection"], "no");
    Ok(())
}

#[test]
fn detect_json_reports_a_missing_file() -> Result<(), Box<dyn std::error::Error>> {
    let (ok, v) = run(&["detect", "/no/such/board.PcbDoc", "--json"])?;
    assert!(!ok);
    assert_eq!(v["ok"], false);
    Ok(())
}

/// A test board from the Altium reader's own folder (CC0, numbers in its README.txt).
#[cfg(feature = "altium")]
fn test_board(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards")
        .join(name)
}

#[cfg(feature = "altium")]
#[test]
fn read_writes_a_parts_package() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-{}", std::process::id()));
    let board = test_board("outline-with-hole.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    let step = std::fs::read_to_string(out.join("board.step"));
    let manifest = std::fs::read(out.join("manifest.json"));
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    // The folder holds the same manifest the command prints.
    let on_disk: serde_json::Value = serde_json::from_slice(&manifest?)?;
    assert_eq!(on_disk, v);
    assert_eq!(v["schema"], "dutchman.parts/1");
    assert_eq!(v["units"], "mm");
    assert_eq!(v["source"]["format"], "altium_pcbdoc");
    assert_eq!(v["models"][0]["file"], "board.step");
    assert_eq!(v["parts"][0]["name"], "Board");
    assert_eq!(v["parts"][0]["model"], "board");
    let step = step?;
    assert!(step.starts_with("ISO-10303-21;"));
    // The board is 50 x 30 x 1.6 mm (README.txt), to 0.001 mm.
    let max = |axis: usize| {
        numbers_of(&step, "CARTESIAN_POINT('',(")
            .iter()
            .map(|p| p[axis])
            .fold(f64::MIN, f64::max)
    };
    assert!((max(0) - 50.0).abs() < 0.001, "x {}", max(0));
    assert!((max(1) - 30.0).abs() < 0.001, "y {}", max(1));
    assert!((max(2) - 1.6).abs() < 0.001, "z {}", max(2));
    // The 3 mm hole: two half cylinders of radius 1.5.
    let radii: Vec<f64> = step
        .lines()
        .filter(|l| l.contains("CYLINDRICAL_SURFACE("))
        .filter_map(|l| l.rsplit(',').next())
        .filter_map(|r| r.trim_end_matches(");").parse().ok())
        .collect();
    assert_eq!(radii.len(), 2, "hole");
    assert!(radii.iter().all(|r| (r - 1.5).abs() < 0.001), "{radii:?}");
    Ok(())
}

/// Both output paths keep the same JSON tokens, without formatting whitespace.
#[cfg(any(feature = "altium", feature = "kicad"))]
fn compact_read(board: &std::path::Path, label: &str) -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-compact-{label}-{}", std::process::id()));
    let result = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .arg("read")
        .arg(board)
        .arg("--out")
        .arg(&out)
        .arg("--json")
        .output()?;
    let manifest = std::fs::read(out.join("manifest.json"));
    std::fs::remove_dir_all(&out)?;
    assert!(result.status.success(), "{:?}", result.stderr);
    let manifest = manifest?;
    let value: serde_json::Value = serde_json::from_slice(&manifest)?;
    let pretty = serde_json::to_vec_pretty(&value)?;
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&pretty)?, value);
    assert_eq!(manifest, serde_json::to_vec(&value)?);
    assert!(!manifest.contains(&b'\n'));
    assert!(!manifest.windows(2).any(|pair| pair == b"  "));
    assert!(manifest.len() < pretty.len());
    // stdout retains its one newline delimiter after the compact object.
    let mut reply = manifest;
    reply.push(b'\n');
    assert_eq!(result.stdout, reply);
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn read_altium_manifest_is_compact() -> Result<(), Box<dyn std::error::Error>> {
    compact_read(&test_board("outline-with-hole.PcbDoc"), "altium")
}

#[cfg(feature = "kicad")]
#[test]
fn read_kicad_manifest_is_compact() -> Result<(), Box<dyn std::error::Error>> {
    compact_read(&kicad_board("outline-shapes.kicad_pcb"), "kicad")
}

/// The numbers inside the parentheses after `prefix`, for every line that has it.
#[cfg(feature = "altium")]
fn numbers_of(text: &str, prefix: &str) -> Vec<Vec<f64>> {
    text.lines()
        .filter_map(|l| l.split_once(prefix))
        .map(|(_, rest)| {
            rest.split(')')
                .next()
                .unwrap_or_default()
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect()
        })
        .collect()
}

#[test]
fn read_reports_a_file_it_cannot_read() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-bad-{}", std::process::id()));
    let (ok, v) = run(&[
        "read",
        "/no/such/board.PcbDoc",
        "--out",
        &out.to_string_lossy(),
        "--json",
    ])?;
    assert!(!ok);
    assert_eq!(v["schema"], "dutchman.parts/1");
    assert_eq!(v["ok"], false);
    assert!(!out.exists());
    Ok(())
}

/// A test board from the KiCad reader's own folder (CC0, numbers in its README.txt).
#[cfg(feature = "kicad")]
fn kicad_board(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards")
        .join(name)
}

#[cfg(feature = "kicad")]
#[test]
fn info_lists_kicad_beside_altium() -> Result<(), Box<dyn std::error::Error>> {
    let (ok, v) = run(&["info", "--json"])?;
    assert!(ok);
    let ids: Vec<&str> = v["formats"]
        .as_array()
        .map(|a| a.iter().filter_map(|f| f["id"].as_str()).collect())
        .unwrap_or_default();
    assert!(ids.contains(&"kicad_pcb"), "{ids:?}");
    assert!(v["extensions"]
        .as_array()
        .is_some_and(|a| a.iter().any(|e| e == "kicad_pcb")));
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn detect_json_picks_the_kicad_reader() -> Result<(), Box<dyn std::error::Error>> {
    let board = kicad_board("one-resistor.kicad_pcb");
    let (ok, v) = run(&["detect", &board.to_string_lossy(), "--json"])?;
    assert!(ok);
    assert_eq!(v["detection"], "yes");
    assert_eq!(v["format"], "kicad_pcb");
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn read_writes_a_parts_package_for_a_kicad_board() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-kicad-{}", std::process::id()));
    let board = kicad_board("outline-shapes.kicad_pcb");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    let step = std::fs::read_to_string(out.join("board.step"));
    let _ = std::fs::remove_dir_all(&out);
    let (ok, v) = result?;
    assert!(ok, "{v}");
    assert_eq!(v["schema"], "dutchman.parts/1");
    assert_eq!(v["source"]["format"], "kicad_pcb");
    assert_eq!(v["name"], "outline-shapes");
    assert!(!step?.is_empty());
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn read_places_a_kicad_part_with_its_model_note() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-kicad-part-{}", std::process::id()));
    let board = kicad_board("one-resistor.kicad_pcb");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    let _ = std::fs::remove_dir_all(&out);
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let notes = v["notes"].to_string();
    assert!(notes.contains("3D model file"), "{notes}");
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn read_says_why_an_older_kicad_file_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-read-old-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let board = dir.join("old.kicad_pcb");
    std::fs::write(
        &board,
        "(kicad_pcb (version 20171129) (host pcbnew 5.1.12))",
    )?;
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &dir.join("out").to_string_lossy(),
        "--json",
    ]);
    let _ = std::fs::remove_dir_all(&dir);
    let (ok, v) = result?;
    assert!(!ok);
    assert_eq!(v["ok"], false);
    assert!(
        v["error"]
            .as_str()
            .is_some_and(|e| e
                .starts_with("This board's KiCad file version 20171129 is outside what we read")),
        "{v}"
    );
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn every_kicad_test_board_gives_a_package_with_a_board_solid(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = kicad_board("");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("kicad_pcb") {
            continue;
        }
        let out = std::env::temp_dir().join(format!(
            "de-kicad-all-{}-{}",
            std::process::id(),
            path.file_stem().and_then(|s| s.to_str()).unwrap_or("x")
        ));
        let result = run(&[
            "read",
            &path.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
            "--json",
        ]);
        let solid = out.join("board.step").is_file();
        let _ = std::fs::remove_dir_all(&out);
        let (ok, v) = result?;
        assert!(ok && solid, "{}: {v}", path.display());
        assert_eq!(v["source"]["format"], "kicad_pcb");
        count += 1;
    }
    assert!(count >= 9);
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn read_survives_absurd_numbers_in_a_kicad_board() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-read-absurd-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let board = dir.join("big.kicad_pcb");
    std::fs::write(
        &board,
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user))\n\
         (gr_rect (start 0 0) (end 50 30) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n\
         (gr_rect (start 5 5) (end 1e300 1e300) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n\
         (via (at 10 10) (size 1e300) (drill 1e300) (layers \"F.Cu\" \"B.Cu\"))\n\
         (via (at 1e300 1e300) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\"))\n\
         (segment (start 1 1) (end 2 2) (width 1e300) (layer \"F.Cu\"))\n\
         (gr_text \"HI\" (at 10 10) (layer \"F.SilkS\") (effects (font (size 1e300 1e300) (thickness 1e300))))\n\
         (gr_circle (center 20 20) (end 1e300 20) (layer \"F.SilkS\") (stroke (width 0.1) (type default))))",
    )?;
    let out = dir.join("out");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    let step = std::fs::read_to_string(out.join("board.step"));
    let manifest = std::fs::read_to_string(out.join("manifest.json"));
    let _ = std::fs::remove_dir_all(&dir);
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let step = step?.to_ascii_lowercase();
    assert!(
        !step.contains("inf")
            && !step.contains("nan")
            && !step.contains("e+3")
            && !step.contains("e300")
    );
    let manifest = manifest?.to_ascii_lowercase();
    assert!(!manifest.contains("inf\"") && !manifest.contains("nan"));
    assert!(v["notes"].to_string().contains("beyond 100 m"), "{v}");
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn an_unrelated_dropped_note_is_not_added_to_another_failure(
) -> Result<(), Box<dyn std::error::Error>> {
    // The outline is there but flat, so the board cannot be made for that reason; the reader's
    // note about the dimension has nothing to do with it and must not be tacked on.
    let dir = std::env::temp_dir().join(format!("de-read-flat-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let board = dir.join("flat.kicad_pcb");
    std::fs::write(
        &board,
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         (dimension (type aligned))\n\
         (gr_rect (start 0 0) (end 0 5) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default))))",
    )?;
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &dir.join("out").to_string_lossy(),
        "--json",
    ]);
    let _ = std::fs::remove_dir_all(&dir);
    let (ok, v) = result?;
    assert!(!ok, "{v}");
    assert!(!v.to_string().contains("dimension"), "{v}");
    Ok(())
}

/// The test project in the Altium reader's folder (CC0, see its README.txt).
#[cfg(feature = "altium")]
fn test_project() -> std::path::PathBuf {
    test_board("param-project/param-project.PrjPcb")
}

#[cfg(feature = "altium")]
#[test]
fn read_opens_a_projects_board_with_its_parameters() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-prj-{}", std::process::id()));
    let result = run(&[
        "read",
        &test_project().to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
        "--board",
        "PARAM-BOARD-2",
        "--param",
        "BoardRevision=C",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    assert_eq!(v["source"]["format"], "altium_pcbdoc");
    let notes: Vec<&str> = v["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n["message"].as_str())
        .collect();
    assert!(
        notes.contains(
            &"2 text(s) refer to a project parameter or to .Designator, .Comment or .Layer_Name \
              and show its value, as Altium does"
        ),
        "{notes:?}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_project_with_one_board_needs_no_board_option() -> Result<(), Box<dyn std::error::Error>> {
    // all-features.PrjPcb links only all-features.PcbDoc; its four parameter texts (two of
    // them quoted), U1's .Comment and R7's '.Designator' get their values.
    let out = std::env::temp_dir().join(format!("de-read-prj1-{}", std::process::id()));
    let result = run(&[
        "read",
        &test_board("all-features.PrjPcb").to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    assert_eq!(v["name"], "all-features");
    let notes: Vec<&str> = v["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n["message"].as_str())
        .collect();
    assert!(
        notes.contains(
            &"6 text(s) refer to a project parameter or to .Designator, .Comment or .Layer_Name \
              and show its value, as Altium does"
        ),
        "{notes:?}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_project_with_two_boards_asks_which_one() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-prj2-{}", std::process::id()));
    let (ok, v) = run(&[
        "read",
        &test_project().to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ])?;
    assert!(!ok);
    assert_eq!(v["ok"], false);
    let error = v["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("holds 2 boards (param-board.PcbDoc, param-board-2.PcbDoc)"),
        "{error}"
    );
    assert!(!out.exists());
    Ok(())
}

/// A project in a new temporary folder `name` holding `a\b.PcbDoc` and `c\b.PcbDoc`, both
/// copies of the test project's first board, with the project's own parameters.
#[cfg(feature = "altium")]
fn same_named_boards(name: &str) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let board = std::fs::read(test_board("param-project/param-board.PcbDoc"))?;
    for sub in ["a", "c"] {
        std::fs::create_dir_all(dir.join(sub))?;
        std::fs::write(dir.join(sub).join("b.PcbDoc"), &board)?;
    }
    std::fs::write(
        dir.join("p.PrjPcb"),
        "[Design]\r\nVersion=1.0\r\n\r\n[Document1]\r\nDocumentPath=a\\b.PcbDoc\r\n\r\n\
         [Document2]\r\nDocumentPath=c\\b.PcbDoc\r\n",
    )?;
    Ok(dir)
}

#[cfg(feature = "altium")]
#[test]
fn two_boards_of_one_name_are_told_apart_by_their_folder() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = same_named_boards("de-prj-same")?;
    let project = dir.join("p.PrjPcb");
    let out = dir.join("out");
    let read = |board: &str| {
        run(&[
            "read",
            &project.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
            "--json",
            "--board",
            board,
        ])
    };
    let by_name = read("b");
    let by_link = read("C/B.PcbDoc");
    let by_backslash = read("a\\b.PcbDoc");
    std::fs::remove_dir_all(&dir).ok();
    let (ok, v) = by_name?;
    assert!(!ok);
    let error = v["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("b is ambiguous") && error.contains("(a\\b.PcbDoc, c\\b.PcbDoc)"),
        "{error}"
    );
    for (ok, v) in [by_link?, by_backslash?] {
        assert!(ok, "{v}");
    }
    Ok(())
}

/// A symbolic link inside the project's folder that leads out of it is not followed.
#[cfg(all(feature = "altium", unix))]
#[test]
fn a_project_board_behind_a_symbolic_link_out_of_the_folder_is_not_read(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-prj-symlink-{}", std::process::id()));
    let inside = dir.join("project");
    std::fs::create_dir_all(&inside)?;
    let outside = dir.join("outside.PcbDoc");
    std::fs::copy(test_board("param-project/param-board.PcbDoc"), &outside)?;
    std::os::unix::fs::symlink(&outside, inside.join("b.PcbDoc"))?;
    let project = inside.join("p.PrjPcb");
    std::fs::write(
        &project,
        "[Design]\r\nVersion=1.0\r\n\r\n[Document1]\r\nDocumentPath=b.PcbDoc\r\n",
    )?;
    let out = dir.join("out");
    let result = run(&[
        "read",
        &project.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&dir).ok();
    let (ok, v) = result?;
    assert!(!ok);
    let error = v["error"].as_str().unwrap_or_default();
    assert!(error.contains("through a symbolic link"), "{error}");
    Ok(())
}

/// Notes of a read manifest, as text.
#[cfg(any(feature = "altium", feature = "kicad"))]
fn messages(v: &serde_json::Value) -> Vec<String> {
    v["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n["message"].as_str().map(str::to_string))
        .collect()
}

#[cfg(feature = "altium")]
#[test]
fn a_board_passed_on_its_own_can_use_a_projects_parameters(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-read-own-{}", std::process::id()));
    let board = test_board("param-project/param-board-2.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
        "--project",
        &test_project().to_string_lossy(),
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let notes = messages(&v);
    assert!(
        notes
            .iter()
            .any(|m| m.starts_with("2 text(s) refer to a project parameter")),
        "{notes:?}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_project_link_out_of_its_folder_is_not_followed() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-prj-link-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let project = dir.join("p.PrjPcb");
    std::fs::write(
        &project,
        "[Design]\r\nVersion=1.0\r\n\r\n[Document1]\r\nDocumentPath=..\\outside.PcbDoc\r\n",
    )?;
    let out = dir.join("out");
    let result = run(&[
        "read",
        &project.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&dir).ok();
    let (ok, v) = result?;
    assert!(!ok);
    let error = v["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("leaves the project's folder, so it is not followed"),
        "{error}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn privacy_check_reads_a_project_file() -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(["privacy-check", &test_project().to_string_lossy()])
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    assert!(text.starts_with("clean"), "{text}");
    Ok(())
}

/// The open-hardware boards by others, as files under `../kicad-pcb/tests/open-hardware` (each
/// folder's README.txt gives the numbers KiCad itself reports).
#[cfg(feature = "kicad")]
const OPEN_BOARDS: [&str; 4] = [
    "gb-cartpp-xc/GB-CARTPP-XC.kicad_pcb",
    "franzininho-diy/Franzininho-DIY.kicad_pcb",
    "savitar-v2/SAVITAR_V2.kicad_pcb",
    "tux-keychain/tuxkeychain.kicad_pcb",
];

/// Reads an open-hardware board and returns its manifest and the files of its package.
#[cfg(feature = "kicad")]
fn read_open_board(
    tag: &str,
    file: &str,
) -> Result<(serde_json::Value, std::path::PathBuf), Box<dyn std::error::Error>> {
    let board = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/open-hardware")
        .join(file);
    let out = std::env::temp_dir().join(format!(
        "de-open-{}-{tag}-{}",
        std::process::id(),
        board.file_stem().and_then(|s| s.to_str()).unwrap_or("x")
    ));
    let (ok, v) = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ])?;
    assert!(ok, "{file}: {v}");
    Ok((v, out))
}

#[cfg(feature = "kicad")]
#[test]
fn every_open_hardware_board_gives_a_package_with_a_board_solid_and_a_board_part(
) -> Result<(), Box<dyn std::error::Error>> {
    for file in OPEN_BOARDS {
        let (v, out) = read_open_board("package", file)?;
        let step = std::fs::read_to_string(out.join("board.step"));
        let manifest = std::fs::read_to_string(out.join("manifest.json"));
        let _ = std::fs::remove_dir_all(&out);
        assert!(step?.contains("MANIFOLD_SOLID_BREP"), "{file}");
        assert!(!manifest?.is_empty());
        assert_eq!(v["schema"], "dutchman.parts/1", "{file}");
        assert_eq!(v["source"]["format"], "kicad_pcb", "{file}");
        let first = &v["parts"][0];
        assert_eq!(first["name"], "Board", "{file}");
        assert_eq!(first["model"], "board", "{file}");
    }
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn the_open_hardware_board_packages_are_named_after_their_boards_and_keep_their_notes_honest(
) -> Result<(), Box<dyn std::error::Error>> {
    let (v, out) = read_open_board("gb", "gb-cartpp-xc/GB-CARTPP-XC.kicad_pcb")?;
    let _ = std::fs::remove_dir_all(&out);
    assert_eq!(v["name"], "GB-CARTPP-XC");
    // The board's 3D models are not found, so its parts get standard bodies where their pads
    // are a known package (with either bodies policy); the board is first and the plating last.
    let names: Vec<&str> = v["parts"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["name"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(names.first(), Some(&"Board"), "{names:?}");
    assert_eq!(names.last(), Some(&"Plating"), "{names:?}");
    // The board names 3D models from KiCad's own library: said, not guessed.
    assert!(
        v["notes"].to_string().contains("3D model file"),
        "{}",
        v["notes"]
    );

    let (v, out) = read_open_board("fz", "franzininho-diy/Franzininho-DIY.kicad_pcb")?;
    let _ = std::fs::remove_dir_all(&out);
    assert_eq!(v["name"], "Franzininho-DIY");
    // The one external 3D model it names is said to be missing, not guessed.
    assert!(
        v["notes"].to_string().contains("3D model file"),
        "{}",
        v["notes"]
    );
    Ok(())
}

/// The same privacy check the Altium boards get (`privacy-check`), run over the text of each
/// open-hardware board: no path, e-mail address or computer name. (The command itself reads only
/// Altium files, so this test feeds it the KiCad file's text.)
#[cfg(all(feature = "altium", feature = "kicad"))]
#[test]
fn the_open_hardware_boards_pass_the_privacy_check() -> Result<(), Box<dyn std::error::Error>> {
    use dutchman_electronics::altium_pcbdoc::privacy::{check_stream, Options, Report};
    for file in OPEN_BOARDS {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kicad-pcb/tests/open-hardware")
            .join(file);
        let mut report = Report::default();
        check_stream(
            "board",
            &std::fs::read(&path)?,
            &Options::default(),
            &mut report,
        );
        assert!(report.is_clean(), "{file}: {:?}", report.findings);
    }
    Ok(())
}

/// Reads `board` into a fresh folder, with extra arguments; returns the result and the files
/// written.
#[cfg(feature = "altium")]
fn read_into(
    name: &str,
    board: &std::path::Path,
    extra: &[&str],
) -> Result<(bool, serde_json::Value, Vec<String>), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-{name}-{}", std::process::id()));
    let board = board.to_string_lossy();
    let out_text = out.to_string_lossy();
    let mut args = vec!["read", board.as_ref(), "--out", out_text.as_ref(), "--json"];
    args.extend_from_slice(extra);
    let result = run(&args);
    let mut files: Vec<String> = std::fs::read_dir(&out)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    Ok((ok, v, files))
}

/// A copy of the linked-model board alone in a fresh folder, without its STEP file.
#[cfg(feature = "altium")]
fn lone_linked_board(name: &str) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir)?;
    let board = dir.join("one-linked-step-resistor.PcbDoc");
    std::fs::copy(
        test_board("linked-model/one-linked-step-resistor.PcbDoc"),
        &board,
    )?;
    Ok(board)
}

#[cfg(feature = "altium")]
#[test]
fn a_linked_model_next_to_the_board_is_used() -> Result<(), Box<dyn std::error::Error>> {
    let board = test_board("linked-model/one-linked-step-resistor.PcbDoc");
    let (ok, v, files) = read_into("linked", &board, &[])?;
    assert!(ok, "{v}");
    let r1 = v["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == "R1")
        .ok_or("R1 is not in the package")?;
    let file = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["id"] == r1["model"])
        .and_then(|m| m["file"].as_str())
        .ok_or("R1's model is not listed")?;
    assert!(files.iter().any(|f| f == file), "{files:?}");
    let notes = messages(&v);
    assert!(
        notes.iter().any(|m| m
            == "1 part(s) link to the model file box-1608.step, which was found with the \
                board's checksum and is used"),
        "{notes:?}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_linked_model_is_found_in_a_models_folder_given() -> Result<(), Box<dyn std::error::Error>> {
    let board = lone_linked_board("linked-lone")?;
    let library = test_board("linked-model");
    let (ok, v, _) = read_into("linked-lone-out", &board, &[])?;
    assert!(ok, "{v}");
    // Not found: R1 gets the standard body of its 0603 pads, a body and its leads.
    let named = |v: &serde_json::Value, n: &str| {
        v["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| p["name"] == n)
    };
    assert!(named(&v, "R1") && named(&v, "R1 leads"), "{v}");
    assert!(
        messages(&v)
            .iter()
            .any(|m| m.contains("box-1608.step, which was not found; searched")),
        "{v}"
    );
    let (ok, v, _) = read_into(
        "linked-lone-models",
        &board,
        &["--models", &library.to_string_lossy()],
    )?;
    std::fs::remove_dir_all(board.parent().ok_or("no folder")?).ok();
    assert!(ok, "{v}");
    // Found: R1 uses the linked model, one part, no leads part.
    assert!(named(&v, "R1") && !named(&v, "R1 leads"), "{v}");
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_linked_model_of_the_same_name_but_another_checksum_is_not_used(
) -> Result<(), Box<dyn std::error::Error>> {
    let board = lone_linked_board("linked-other")?;
    let dir = board.parent().ok_or("no folder")?.to_path_buf();
    let mut step = std::fs::read(test_board("linked-model/box-1608.step"))?;
    // The same box, one coordinate changed: a different file of the same name.
    let text = String::from_utf8(step)?.replacen("(-0.8,-0.4,0.)", "(-0.9,-0.4,0.)", 1);
    step = text.into_bytes();
    std::fs::create_dir_all(dir.join("Models"))?;
    std::fs::write(dir.join("Models").join("box-1608.step"), step)?;
    let (ok, v, _) = read_into("linked-other-out", &board, &[])?;
    std::fs::remove_dir_all(&dir).ok();
    assert!(ok, "{v}");
    // The file is refused (said below), so R1 gets the standard body of its pads.
    let named = |n: &str| {
        v["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| p["name"] == n)
    };
    assert!(named("R1") && named("R1 leads"), "{v}");
    assert!(
        messages(&v)
            .iter()
            .any(|m| m.contains("its checksum is not the board's")),
        "{v}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn read_refuses_an_option_it_does_not_know() -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(["read", "x.PcbDoc", "--out", "o", "--model", "lib"])
        .output()?;
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(["read", "x.PcbDoc", "--json"])
        .output()?;
    assert_eq!(out.status.code(), Some(2));
    Ok(())
}

/// KiCad keeps no checksum: a KiCad board's linked file is used by its name alone. The KiCad
/// one-resistor links `box-1608.step`, the CC0 box beside the Altium linked-model board.
#[cfg(all(feature = "altium", feature = "kicad"))]
#[test]
fn a_kicad_boards_linked_model_is_used_by_its_name() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-kicad-linked-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir)?;
    let board = dir.join("one-resistor.kicad_pcb");
    std::fs::copy(kicad_board("one-resistor.kicad_pcb"), &board)?;
    std::fs::copy(
        test_board("linked-model/box-1608.step"),
        dir.join("box-1608.step"),
    )?;
    let result = read_into("kicad-linked", &board, &[]);
    std::fs::remove_dir_all(&dir).ok();
    let (ok, v, files) = result?;
    assert!(ok, "{v}");
    let r1 = v["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == "R1")
        .ok_or("R1 is not in the package")?;
    let file = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["id"] == r1["model"])
        .and_then(|m| m["file"].as_str())
        .ok_or("R1's model is not listed")?;
    assert!(files.iter().any(|f| f == file), "{files:?}");
    let notes = messages(&v);
    assert_eq!(r1["model_source"], "file");
    assert_eq!(
        notes
            .iter()
            .filter(|m| m.contains("box-1608.step") && m.contains("exact path"))
            .count(),
        1,
        "{notes:?}"
    );
    Ok(())
}

/// A new temporary folder `name` holding a copy of all-features.PcbDoc.
#[cfg(feature = "altium")]
fn folder_with_all_features(name: &str) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(
        test_board("all-features.PcbDoc"),
        dir.join("all-features.PcbDoc"),
    )?;
    Ok(dir)
}

/// A project file text linking `link` and holding the parameter PCBNumber = `value`.
#[cfg(feature = "altium")]
fn project_text(link: &str, value: &str) -> String {
    format!(
        "\u{feff}[Design]\r\nVersion=1.0\r\n\r\n[Document1]\r\nDocumentPath={link}\r\n\r\n\
         [Parameter1]\r\nName=PCBNumber\r\nValue={value}\r\n"
    )
}

/// The files of a package: (name, contents), sorted.
#[cfg(any(feature = "altium", feature = "kicad"))]
type Files = Vec<(String, Vec<u8>)>;

/// Reads `board` into a new folder under `dir`; the manifest and every file written.
#[cfg(any(feature = "altium", feature = "kicad"))]
fn read_files(
    board: &std::path::Path,
    dir: &std::path::Path,
    extra: &[&str],
) -> Result<(serde_json::Value, Files), Box<dyn std::error::Error>> {
    let out = dir.join(format!("out{}", extra.len()));
    let mut args = vec![
        "read".to_string(),
        board.to_string_lossy().into_owned(),
        "--out".into(),
        out.to_string_lossy().into_owned(),
        "--json".into(),
    ];
    args.extend(extra.iter().map(|a| (*a).to_string()));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (ok, v) = run(&args)?;
    assert!(ok, "{v}");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&out)? {
        let entry = entry?;
        // The manifest differs by the note on where the parameters came from.
        if entry.file_name() == "manifest.json" {
            continue;
        }
        files.push((
            entry.file_name().to_string_lossy().into_owned(),
            std::fs::read(entry.path())?,
        ));
    }
    files.sort();
    Ok((v, files))
}

#[cfg(feature = "altium")]
#[test]
fn a_board_alone_takes_the_parameters_of_the_project_beside_it(
) -> Result<(), Box<dyn std::error::Error>> {
    // all-features.PcbDoc's ".PCBNumber" and "Rev .BoardRevision" show DN-0001 and Rev A
    // (README.txt, step 10) without --project: the drawing is the same as with it.
    let board = test_board("all-features.PcbDoc");
    let dir = std::env::temp_dir().join(format!("de-read-beside-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let alone = read_files(&board, &dir, &[]);
    let with = read_files(
        &board,
        &dir,
        &[
            "--project",
            &test_board("all-features.PrjPcb").to_string_lossy(),
        ],
    );
    std::fs::remove_dir_all(&dir).ok();
    let ((alone_v, alone_files), (with_v, with_files)) = (alone?, with?);
    let notes = messages(&alone_v);
    assert!(
        notes.contains(&"parameters taken from all-features.PrjPcb next to the board".to_string()),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|m| m.starts_with("6 text(s) refer to a project parameter")),
        "{notes:?}"
    );
    assert!(!alone_files.is_empty());
    assert_eq!(alone_files, with_files);
    // The manifests differ only by the note naming the project.
    let mut alone_notes = notes;
    alone_notes.retain(|m| !m.starts_with("parameters taken from"));
    assert_eq!(alone_notes, messages(&with_v));
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn two_projects_linking_the_board_give_a_warning_and_no_parameters(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = folder_with_all_features("de-read-two")?;
    std::fs::write(
        dir.join("a.PrjPcb"),
        project_text("all-features.PcbDoc", "A-1"),
    )?;
    std::fs::write(
        dir.join("b.prjpcb"),
        project_text(".\\ALL-FEATURES.pcbdoc", "B-2"),
    )?;
    let result = read_files(&dir.join("all-features.PcbDoc"), &dir, &[]);
    std::fs::remove_dir_all(&dir).ok();
    let notes = messages(&result?.0);
    assert!(
        notes.iter().any(|m| m
            .starts_with("2 projects next to the board link it (a.PrjPcb, b.prjpcb)")
            && m.contains("--project")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|m| m.starts_with("parameters taken from")),
        "{notes:?}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_project_that_does_not_link_the_board_is_ignored() -> Result<(), Box<dyn std::error::Error>> {
    let dir = folder_with_all_features("de-read-other")?;
    std::fs::write(
        dir.join("other.PrjPcb"),
        project_text("other.PcbDoc", "X-9"),
    )?;
    std::fs::write(
        dir.join("sub.PrjPcb"),
        project_text("sub\\all-features.PcbDoc", "X-8"),
    )?;
    let result = read_files(&dir.join("all-features.PcbDoc"), &dir, &[]);
    std::fs::remove_dir_all(&dir).ok();
    let notes = messages(&result?.0);
    assert!(
        !notes
            .iter()
            .any(|m| m.contains("next to the board") || m.contains("PrjPcb")),
        "{notes:?}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_huge_or_broken_project_beside_the_board_is_skipped_with_a_note(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = folder_with_all_features("de-read-huge")?;
    // A sparse file one byte over the limit on what is read; a file that is not a project.
    let huge = std::fs::File::create(dir.join("huge.PrjPcb"))?;
    huge.set_len((256 << 20) + 1)?;
    std::fs::write(dir.join("broken.PrjPcb"), "not a project")?;
    std::fs::write(
        dir.join("good.PrjPcb"),
        project_text("all-features.PcbDoc", "G-1"),
    )?;
    let result = read_files(&dir.join("all-features.PcbDoc"), &dir, &[]);
    std::fs::remove_dir_all(&dir).ok();
    let notes = messages(&result?.0);
    assert!(
        notes.iter().any(|m| m.starts_with(
            "the project huge.PrjPcb next to the board was not used: it is larger than"
        )),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|m| m.starts_with("the project broken.PrjPcb next to the board was not used")),
        "{notes:?}"
    );
    assert!(
        notes.contains(&"parameters taken from good.PrjPcb next to the board".to_string()),
        "{notes:?}"
    );
    Ok(())
}

/// A new temporary folder `name` holding a copy of k10-text-vars.kicad_pcb, and its project
/// when `with_project`.
#[cfg(feature = "kicad")]
fn folder_with_text_vars(
    name: &str,
    with_project: bool,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(
        kicad_board("k10-text-vars.kicad_pcb"),
        dir.join("k10-text-vars.kicad_pcb"),
    )?;
    if with_project {
        std::fs::copy(
            kicad_board("k10-text-vars.kicad_pro"),
            dir.join("k10-text-vars.kicad_pro"),
        )?;
    }
    Ok(dir)
}

#[cfg(feature = "kicad")]
#[test]
fn a_kicad_board_takes_the_text_variables_of_its_project_beside_it(
) -> Result<(), Box<dyn std::error::Error>> {
    // k10-text-vars.README.txt: ${PCB_NUMBER} and ${BOARD_ID} come from the .kicad_pro of the
    // board's own name. Read alone, with --project naming it, and from a folder without it.
    let board = kicad_board("k10-text-vars.kicad_pcb");
    let bare = folder_with_text_vars("de-read-kicad-vars", false)?;
    let alone = read_files(&board, &bare, &[]);
    let with = read_files(
        &board,
        &bare,
        &[
            "--project",
            &kicad_board("k10-text-vars.kicad_pro").to_string_lossy(),
        ],
    );
    let without = read_files(&bare.join("k10-text-vars.kicad_pcb"), &bare, &["x"; 0]);
    let given = read_files(
        &board,
        &bare,
        &["--param", "PCB_NUMBER=X-1", "--param", "pcb_number=lower"],
    );
    std::fs::remove_dir_all(&bare).ok();
    let ((alone_v, alone_files), (with_v, with_files)) = (alone?, with?);
    let (without_v, without_files) = without?;
    let (given_v, given_files) = given?;
    let notes = messages(&alone_v);
    assert!(
        notes.contains(
            &"text variables taken from k10-text-vars.kicad_pro next to the board".to_string()
        ),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|m| m.contains("${PCB_NUMBER}")),
        "{notes:?}"
    );
    // The texts are drawn in the manifest's overlays.
    assert_eq!(alone_files, with_files);
    assert_eq!(alone_v["overlays"], with_v["overlays"]);
    let mut alone_notes = notes;
    alone_notes.retain(|m| !m.starts_with("text variables taken from"));
    assert_eq!(alone_notes, messages(&with_v));
    // Without the project, the two variables it defines stay as typed.
    let notes = messages(&without_v);
    // PCB_NUMBER is in one board text and the two BUILD fields.
    for (name, n) in [("PCB_NUMBER", 3), ("BOARD_ID", 1)] {
        assert!(
            notes.iter().any(|m| m.starts_with(&format!(
                "{n} text(s) use the text variable ${{{name}}}, which neither"
            ))),
            "{notes:?}"
        );
    }
    assert_eq!(without_files, alone_files);
    assert_ne!(without_v["overlays"], alone_v["overlays"]);
    // --param wins over the project; names are case-sensitive, so pcb_number is a new one.
    assert_eq!(given_files, alone_files);
    assert_ne!(given_v["overlays"], alone_v["overlays"]);
    assert_eq!(messages(&given_v), messages(&alone_v));
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn a_kicad_project_beside_the_board_that_is_not_json_gives_a_warning(
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = folder_with_text_vars("de-read-kicad-badpro", false)?;
    std::fs::write(dir.join("k10-text-vars.kicad_pro"), "(not json")?;
    let result = read_files(&dir.join("k10-text-vars.kicad_pcb"), &dir, &[]);
    std::fs::remove_dir_all(&dir).ok();
    let notes = messages(&result?.0);
    assert!(
        notes.iter().any(|m| m.starts_with(
            "the project k10-text-vars.kicad_pro next to the board was not used: not a KiCad project file"
        )),
        "{notes:?}"
    );
    Ok(())
}

/// body-arc-outline: R1's extruded body is a rounded slot with ends of radius 0.4, so its STEP
/// file has two exact half cylinders of that radius, not facets.
#[cfg(feature = "altium")]
#[test]
fn read_writes_an_extruded_body_with_arcs_as_exact_cylinders(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-arc-body-{}", std::process::id()));
    let board = test_board("body-arc-outline.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
        "--bodies",
        "file",
    ]);
    let step = std::fs::read_to_string(out.join("model-1.step"));
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let r1 = v["parts"]
        .as_array()
        .and_then(|p| p.iter().find(|p| p["name"] == "R1"))
        .ok_or("no R1")?;
    assert_eq!(r1["model"], "model-1");
    let step = step?;
    let radii: Vec<f64> = step
        .lines()
        .filter(|l| l.contains("CYLINDRICAL_SURFACE("))
        .filter_map(|l| l.rsplit(',').next())
        .filter_map(|r| r.trim_end_matches(");").parse().ok())
        .collect();
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!(radii.iter().all(|r| (r - 0.4).abs() < 0.001), "{radii:?}");
    Ok(())
}

/// pour-modes (tests/boards/README.txt): the Top copper of each 10 x 10 pour, y 10 to 20. Solid
/// (x 2 to 12) is the whole 100.000 mm2. The 90 degree hatch (x 14 to 24) of 0.300 tracks on a
/// 1.000 grid leaves 100 open squares of 0.700, 49.000 mm2. The None pour (x 38 to 48) is only
/// its outline: one ring of 0.300 tracks around a single opening of 9.700 x 9.700, 94.090 mm2,
/// so nothing inside it is copper. The ring's outer edge has round corners, drawn within the
/// package's 0.02 mm, so its area is checked to 0.005 mm2 (10.3 x 10.3 less (4 - pi) 0.15^2).
#[cfg(feature = "altium")]
#[test]
fn read_draws_hatched_and_outline_pours_as_altium_pours_them(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-pours-{}", std::process::id()));
    let board = test_board("pour-modes.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let ring = |r: &serde_json::Value| -> Vec<(f64, f64)> {
        r.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let area = |r: &[(f64, f64)]| {
        let n = r.len();
        (0..n)
            .map(|i| {
                let (a, b) = (r[i], r[(i + 1) % n]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum::<f64>()
            .abs()
            / 2.0
    };
    let copper = v["overlays"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["name"] == "Copper top"))
        .ok_or("no top copper")?;
    let areas = copper["areas"].as_array().ok_or("no areas")?;
    assert_eq!(areas.len(), 4, "one copper area per pour");
    // (left x, outer area, tolerance, hole count, holes' area) by pour.
    let mut found: Vec<(f64, f64, usize, f64)> = areas
        .iter()
        .map(|a| {
            let outer = ring(&a["outer"]);
            let holes: Vec<Vec<(f64, f64)>> = a["holes"]
                .as_array()
                .map(|h| h.iter().map(ring).collect())
                .unwrap_or_default();
            let left = outer.iter().map(|p| p.0).fold(f64::MAX, f64::min);
            (
                left,
                area(&outer),
                holes.len(),
                holes.iter().map(|h| area(h)).sum(),
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [solid, h90, _h45, none] = found.as_slice() else {
        return Err(format!("{found:?}").into());
    };
    assert!((solid.1 - 100.0).abs() < 0.001 && solid.2 == 0, "{solid:?}");
    assert!(h90.2 == 100 && (h90.3 - 49.0).abs() < 0.001, "{h90:?}");
    let outer = 10.3 * 10.3 - (4.0 - std::f64::consts::PI) * 0.15 * 0.15;
    assert!((none.1 - outer).abs() < 0.005, "{none:?}");
    assert!(
        none.2 == 1 && (none.3 - 9.7 * 9.7).abs() < 0.001,
        "{none:?}"
    );
    Ok(())
}

/// teardrops: the seven teardrops join their pads, vias and tracks into one area of top copper,
/// from pad "1" (round 1.600 at (10, 15)) to the track's end at (40, 22) and its round cap.
#[cfg(feature = "altium")]
#[test]
fn read_unites_teardrops_with_their_copper() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-teardrops-{}", std::process::id()));
    let board = test_board("teardrops.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let copper = v["overlays"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["name"] == "Copper top"))
        .ok_or("no top copper")?;
    let areas = copper["areas"].as_array().ok_or("no areas")?;
    assert_eq!(areas.len(), 1, "one united area");
    let outer: Vec<(f64, f64)> = areas[0]["outer"]
        .as_array()
        .ok_or("no outer ring")?
        .iter()
        .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
        .collect();
    let lo = |f: fn(&(f64, f64)) -> f64| outer.iter().map(f).fold(f64::MAX, f64::min);
    let hi = |f: fn(&(f64, f64)) -> f64| outer.iter().map(f).fold(f64::MIN, f64::max);
    let b = [lo(|p| p.0), hi(|p| p.0), lo(|p| p.1), hi(|p| p.1)];
    // x from the pad's left edge 9.2 to the track's right edge 40.127 (the via ring 40.3), y from
    // the pad's bottom 14.2 to the cap at 22.127.
    let want = [9.2, 40.3, 14.2, 22.127];
    assert!(
        b.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.001),
        "{b:?}"
    );
    Ok(())
}

/// pad-shapes-custom: the finish and the mask opening of each pad follow its real outline, not
/// the 1 mil square pads 2 and 3 store: each opening is the pad grown by the board's 0.1 mask
/// expansion on every side.
#[cfg(feature = "altium")]
#[test]
fn read_opens_the_mask_round_chamfered_and_custom_pads() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-custom-pads-{}", std::process::id()));
    let board = test_board("pad-shapes-custom.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let ring_box = |r: &serde_json::Value| -> Option<[f64; 4]> {
        let pts: Vec<(f64, f64)> = r
            .as_array()?
            .iter()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        Some([
            pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
            pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
            pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
            pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
        ])
    };
    let overlay = |name: &str| {
        v["overlays"]
            .as_array()
            .and_then(|o| o.iter().find(|o| o["name"] == name))
            .cloned()
    };
    let near = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001);
    let mut openings: Vec<[f64; 4]> = overlay("Solder mask top").ok_or("no top mask")?["areas"][0]
        ["holes"]
        .as_array()
        .ok_or("no openings")?
        .iter()
        .filter_map(ring_box)
        .collect();
    openings.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let want = [
        [8.9, 11.1, 14.4, 15.6],
        [18.9, 21.1, 14.4, 15.6],
        [29.9, 33.1, 13.9, 17.1],
    ];
    assert_eq!(openings.len(), 3, "{openings:?}");
    for (o, w) in openings.iter().zip(&want) {
        assert!(near(o, w), "{o:?}, want {w:?}");
    }
    let mut finish: Vec<[f64; 4]> = overlay("Finish top").ok_or("no top finish")?["areas"]
        .as_array()
        .ok_or("no finish")?
        .iter()
        .filter_map(|a| ring_box(&a["outer"]))
        .collect();
    finish.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(finish.len(), 3, "{finish:?}");
    assert!(near(&finish[1], &[19.0, 21.0, 14.5, 15.5]), "{finish:?}");
    assert!(near(&finish[2], &[30.0, 33.0, 14.0, 17.0]), "{finish:?}");
    Ok(())
}

/// pad-stack-tmb: the pad's top copper is its round 2.000, its bottom copper its 2.400 x 1.600
/// rectangle, both at (25, 15).
#[cfg(feature = "altium")]
#[test]
fn read_draws_a_pads_bottom_with_its_bottom_shape() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-tmb-{}", std::process::id()));
    let board = test_board("pad-stack-tmb.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let outer_box = |name: &str| -> Option<[f64; 4]> {
        let o = v["overlays"]
            .as_array()?
            .iter()
            .find(|o| o["name"] == name)?
            .clone();
        let pts: Vec<(f64, f64)> = o["areas"][0]["outer"]
            .as_array()?
            .iter()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        Some([
            pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
            pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
            pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
            pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
        ])
    };
    let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001);
    let top = outer_box("Copper top").ok_or("no top copper")?;
    let bottom = outer_box("Copper bottom").ok_or("no bottom copper")?;
    assert!(near(top, [24.0, 26.0, 14.0, 16.0]), "{top:?}");
    assert!(near(bottom, [23.8, 26.2, 14.2, 15.8]), "{bottom:?}");
    Ok(())
}

/// solder-mask-region: the hand-drawn opening (22, 12) to (28, 18) on Top Solder opens the
/// mask over one-fill's copper there, and that copper gets the finish.
#[cfg(feature = "altium")]
#[test]
fn read_opens_the_mask_where_an_opening_is_drawn() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!("de-mask-opening-{}", std::process::id()));
    let board = test_board("solder-mask-region.PcbDoc");
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    let ring_box = |r: &serde_json::Value| -> Option<[f64; 4]> {
        let pts: Vec<(f64, f64)> = r
            .as_array()?
            .iter()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        Some([
            pts.iter().map(|p| p.0).fold(f64::MAX, f64::min),
            pts.iter().map(|p| p.0).fold(f64::MIN, f64::max),
            pts.iter().map(|p| p.1).fold(f64::MAX, f64::min),
            pts.iter().map(|p| p.1).fold(f64::MIN, f64::max),
        ])
    };
    let overlay = |name: &str| {
        v["overlays"]
            .as_array()
            .and_then(|o| o.iter().find(|o| o["name"] == name))
            .cloned()
    };
    let want = [22.0, 28.0, 12.0, 18.0];
    let near = |a: [f64; 4]| a.iter().zip(want).all(|(x, y)| (x - y).abs() < 0.001);
    let finish = overlay("Finish top").ok_or("no finish")?;
    let f = ring_box(&finish["areas"][0]["outer"]).ok_or("no finish area")?;
    assert!(near(f), "{f:?}");
    let coat = overlay("Solder mask top over copper").ok_or("no mask over copper")?;
    let hole = ring_box(&coat["areas"][0]["holes"][0]).ok_or("no opening")?;
    assert!(near(hole), "{hole:?}");
    Ok(())
}

/// Each model file of a package: its id and its text.
#[cfg(feature = "altium")]
type ModelFiles = Vec<(String, String)>;

/// Reads an Altium test board into a package and returns the manifest and each model file's text.
#[cfg(feature = "altium")]
fn package_of(name: &str) -> Result<(serde_json::Value, ModelFiles), Box<dyn std::error::Error>> {
    let out = std::env::temp_dir().join(format!(
        "de-{}-{}",
        name.replace('.', "-"),
        std::process::id()
    ));
    let board = test_board(name);
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
        "--bodies",
        "file",
    ]);
    let mut files = Vec::new();
    if let Ok((_, v)) = &result {
        for m in v["models"].as_array().into_iter().flatten() {
            let (Some(id), Some(file)) = (m["id"].as_str(), m["file"].as_str()) else {
                continue;
            };
            if let Ok(text) = std::fs::read_to_string(out.join(file)) {
                files.push((id.to_string(), text));
            }
        }
    }
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = result?;
    assert!(ok, "{v}");
    Ok((v, files))
}

/// The radii of a STEP file's surfaces of one kind (`SPHERICAL_SURFACE(`, `CYLINDRICAL_SURFACE(`).
#[cfg(feature = "altium")]
fn surface_radii(step: &str, kind: &str) -> Vec<f64> {
    step.lines()
        .filter(|l| l.contains(kind))
        .filter_map(|l| l.rsplit(',').next())
        .filter_map(|r| r.trim_end_matches(");").parse().ok())
        .collect()
}

/// body-sphere, body-two-extruded and arc-region: one model per body. R1's sphere is one exact
/// sphere of radius 0.5; R1's two boxes are two parts with their own models and colors; the
/// free rounded slot is "Free body 1" in "Free bodies", with two exact half cylinders of radius
/// 2.
#[cfg(feature = "altium")]
#[test]
fn read_writes_spheres_further_bodies_and_free_bodies() -> Result<(), Box<dyn std::error::Error>> {
    let part = |v: &serde_json::Value, name: &str| -> Option<serde_json::Value> {
        v["parts"]
            .as_array()?
            .iter()
            .find(|p| p["name"] == name)
            .cloned()
    };
    let file = |files: &[(String, String)], id: &serde_json::Value| -> Option<String> {
        files
            .iter()
            .find(|(i, _)| Some(i.as_str()) == id.as_str())
            .map(|(_, t)| t.clone())
    };

    let (v, files) = package_of("body-sphere.PcbDoc")?;
    let r1 = part(&v, "R1").ok_or("no R1")?;
    let step = file(&files, &r1["model"]).ok_or("no sphere file")?;
    let radii = surface_radii(&step, "SPHERICAL_SURFACE(");
    assert!(
        radii.len() == 1 && (radii[0] - 0.5).abs() < 0.001,
        "{radii:?}"
    );

    let (v, files) = package_of("body-two-extruded.PcbDoc")?;
    let main = part(&v, "R1").ok_or("no R1")?;
    let second = part(&v, "R1 body 2").ok_or("no R1 body 2")?;
    assert_ne!(main["model"], second["model"], "one model per body");
    assert_eq!(
        (main["color"].as_str(), second["color"].as_str()),
        (Some("#808080"), Some("#00a0e0"))
    );
    assert!(file(&files, &main["model"]).is_some() && file(&files, &second["model"]).is_some());

    let (v, files) = package_of("arc-region.PcbDoc")?;
    let free = part(&v, "Free body 1").ok_or("no free body")?;
    assert_eq!(free["group"], "Free bodies");
    let step = file(&files, &free["model"]).ok_or("no free body file")?;
    let radii = surface_radii(&step, "CYLINDRICAL_SURFACE(");
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!(radii.iter().all(|r| (r - 2.0).abs() < 0.001), "{radii:?}");
    Ok(())
}

#[test]
fn info_advertises_supported_read_options() -> Result<(), Box<dyn std::error::Error>> {
    let (ok, v) = run(&["info", "--json"])?;
    assert!(ok);
    assert_eq!(
        v["read_options"],
        serde_json::json!({
            "bodies": {"values": ["standard", "file", "none"], "default": "standard"},
            "copper": {"values": ["outer", "all"], "default": "outer"},
            "mask": {"values": ["conformal", "flat"], "default": "conformal"},
            "mask_color": {"flag": "--mask-color", "values": ["green", "black", "matte black", "blue", "red", "purple", "white", "yellow"], "syntax": "#rrggbb"},
            "silk_color": {"flag": "--silk-color", "values": ["green", "black", "matte black", "blue", "red", "purple", "white", "yellow"], "syntax": "#rrggbb"},
            "model_map": {"flag": "--model-map", "format": "csv"},
            "module_map": {"flag": "--module-map", "format": "csv"},
            "heatsink_map": {"flag": "--heatsink-map", "format": "csv"},
            "fail_on_boxes": {"flag": "--fail-on-boxes"},
            "finish": {"flag": "--finish", "values": ["gold", "tin", "copper"]},
            "silk_from": {"flag": "--silk-from", "values": ["auto", "drawing", "made", "both"], "default": "auto"},
            "part_text": {"flag": "--part-text", "values": ["all", "names", "none"], "default": "names"},
            "accept_overlay": {"values": ["laminate"]},
            "accept_model": {"values": ["sldprt", "iges", "parasolid_text"]},
            "layer": {
                "flag": "--layer", "repeatable": true, "syntax": "layer=role",
                "roles": ["silkscreen-top", "silkscreen-bottom", "copper-<n or name>",
                    "mask-top", "mask-bottom", "paste-top", "paste-bottom", "plated-holes",
                    "unplated-holes", "mechanical", "none"],
            },
            "layer_map": {"flag": "--layer-map", "format": "text", "syntax": "layer = role"},
            "no_downloads": {"flag": "--no-downloads", "environment": "DUTCHMAN_NO_DOWNLOADS"},
        })
    );
    Ok(())
}

#[cfg(any(feature = "altium", feature = "kicad"))]
#[allow(clippy::unwrap_used)]
fn variant_package(path: &std::path::Path, label: &str, extra: &[&str]) -> serde_json::Value {
    let out = std::env::temp_dir().join(format!("de-variant-{label}-{}", std::process::id()));
    let path = path.to_string_lossy();
    let folder = out.to_string_lossy();
    let mut args = vec!["read", &path, "--out", &folder, "--json"];
    args.extend_from_slice(extra);
    let (ok, value) = run(&args).unwrap();
    std::fs::remove_dir_all(&out).ok();
    assert!(ok, "{value}");
    value
}

#[cfg(any(feature = "altium", feature = "kicad"))]
#[allow(clippy::unwrap_used)]
fn has_part(value: &serde_json::Value, name: &str) -> bool {
    value["parts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["name"] == name)
}

#[cfg(any(feature = "altium", feature = "kicad"))]
#[allow(clippy::unwrap_used)]
fn has_info(value: &serde_json::Value, message: &str) -> bool {
    value["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["severity"] == "Info" && n["message"] == message)
}

#[cfg(feature = "altium")]
#[test]
fn read_defaults_to_standard_bodies_and_file_keeps_extrusions(
) -> Result<(), Box<dyn std::error::Error>> {
    let board = test_board("all-features.PcbDoc");
    let (ok, standard, _) = read_into("default-standard", &board, &[])?;
    assert!(ok, "{standard}");
    let (ok, explicit, _) = read_into("explicit-standard", &board, &["--bodies", "standard"])?;
    assert!(ok, "{explicit}");
    assert_eq!(standard, explicit);
    let (ok, file, _) = read_into("explicit-file", &board, &["--bodies", "file"])?;
    assert!(ok, "{file}");
    let leads: Vec<&str> = standard["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str())
        .filter(|name| name.ends_with(" leads"))
        .collect();
    assert!(!leads.is_empty(), "{standard}");
    for name in leads {
        assert!(!file["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == name));
        let body = name.trim_end_matches(" leads");
        let part = standard["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == body)
            .unwrap();
        assert!(file["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == body));
        assert!(
            part["notes"].as_array().unwrap().iter().any(|n| {
                n["severity"] == "Info"
                    && n["message"].as_str().is_some_and(|m| {
                        m.starts_with("standard body of a ")
                            && m.contains("replacing the board's plain extruded body")
                    })
            }),
            "{part}"
        );
    }
    assert!(
        standard["notes"].as_array().unwrap().iter().any(|n| {
            n["severity"] == "Info"
                && n["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("standard"))
        }),
        "{standard}"
    );
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn altium_assembly_choices_follow_the_test_project() {
    // variants-project/README.txt: R1 10k and R2 4k7; Lite omits R2; Alt changes R1 to 22k.
    let path = test_board("variants-project/variants-project.PrjPcb");
    let base = variant_package(&path, "altium-base", &[]);
    assert!(has_part(&base, "R1") && has_part(&base, "R2"));
    assert_eq!(base["variants"], serde_json::json!(["Lite", "Alt"]));
    assert!(base.get("variant").is_none());
    assert!(has_info(
        &base,
        "Available variants: Lite, Alt; the base design was converted"
    ));
    let lite = variant_package(&path, "altium-lite", &["--variant", "Lite"]);
    assert!(has_part(&lite, "R1") && !has_part(&lite, "R2"));
    assert_eq!(lite["variant"], "Lite");
    assert!(has_info(&lite, "Not fitted in variant \"Lite\": R2"));
    let alt = variant_package(&path, "altium-alt", &["--variant", "Alt"]);
    assert!(has_part(&alt, "R1") && has_part(&alt, "R2"));
    assert_eq!(alt["variant"], "Alt");
    let r1 = alt["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "R1")
        .unwrap();
    assert_eq!(r1["comment"], "22k");
    // Passing the board alone discovers the same project's variants.
    let board = test_board("variants-project/variants-board.PcbDoc");
    let adjacent = variant_package(&board, "altium-adjacent", &["--variant", "Lite"]);
    assert!(!has_part(&adjacent, "R2"));
    let explicit = variant_package(
        &board,
        "altium-explicit",
        &["--project", &path.to_string_lossy(), "--variant", "Lite"],
    );
    assert!(!has_part(&explicit, "R2"));
}

#[cfg(feature = "altium")]
#[test]
fn unknown_variant_is_a_json_error_listing_the_choices() {
    let path = test_board("variants-project/variants-project.PrjPcb");
    let out = std::env::temp_dir().join(format!("de-unknown-variant-{}", std::process::id()));
    let (ok, value) = run(&[
        "read",
        &path.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
        "--variant",
        "lite",
    ])
    .unwrap();
    assert!(!ok);
    assert_eq!(value["ok"], false);
    assert_eq!(
        value["error"],
        "unknown variant \"lite\"; available variants: Lite, Alt"
    );
    assert!(!out.exists());
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_default_omits_dnp_and_variant_can_fit_it() {
    // k10-dnp.README.txt: only R2 is DNP; LITE omits R1 and fits R2.
    let path = kicad_board("k10-dnp.kicad_pcb");
    let base = variant_package(&path, "kicad-base", &[]);
    for name in ["R1", "R3", "R4", "R5"] {
        assert!(has_part(&base, name));
    }
    assert!(!has_part(&base, "R2"));
    assert!(has_info(&base, "Not fitted (do not populate): R2"));
    let lite = variant_package(&path, "kicad-lite", &["--variant", "LITE"]);
    for name in ["R2", "R3", "R4", "R5"] {
        assert!(has_part(&lite, name));
    }
    assert!(!has_part(&lite, "R1"));
    assert!(has_info(&lite, "Not fitted in variant \"LITE\": R1"));
}

#[cfg(feature = "altium")]
#[test]
fn read_flat_mask_keeps_one_overlay_per_side_with_either_loader(
) -> Result<(), Box<dyn std::error::Error>> {
    let board = test_board("all-features.PcbDoc");
    let out = std::env::temp_dir().join(format!("de-mask-flat-{}", std::process::id()));
    for laminate in [false, true] {
        let mut args = vec![
            "read",
            board.to_str().ok_or("board path")?,
            "--out",
            out.to_str().ok_or("output path")?,
            "--json",
            "--mask",
            "flat",
        ];
        if laminate {
            args.extend(["--accept-overlay", "laminate"]);
        }
        let (ok, v) = run(&args)?;
        assert!(ok, "{v}");
        let overlays = v["overlays"].as_array().ok_or("overlays")?;
        let coatings: Vec<_> = overlays
            .iter()
            .filter(|o| o["kind"] == "mask" || o["kind"] == "silkscreen")
            .collect();
        let names: Vec<_> = coatings
            .iter()
            .map(|o| o["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "Silkscreen top",
                "Solder mask top",
                "Silkscreen bottom",
                "Solder mask bottom"
            ]
        );
        for side in ["top", "bottom"] {
            let mask = coatings
                .iter()
                .find(|o| o["name"] == format!("Solder mask {side}"))
                .ok_or("mask")?;
            let silk = coatings
                .iter()
                .find(|o| o["name"] == format!("Silkscreen {side}"))
                .ok_or("silk")?;
            assert_eq!(mask["thickness"], 0.045);
            assert_eq!(silk["thickness"], 0.015);
            assert_eq!(mask["opacity"], if laminate { 0.75 } else { 1.0 });
            let face = if side == "top" {
                v["overlays"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|o| o["name"] == "Copper top")
                    .unwrap()["z"]
                    .as_f64()
                    .unwrap()
            } else {
                0.0
            };
            let sign = if side == "top" { 1.0 } else { -1.0 };
            assert!((mask["z"].as_f64().unwrap() - face).abs() < 0.001);
            assert!((silk["z"].as_f64().unwrap() - face - sign * 0.045).abs() < 0.001);
        }
    }
    for laminate in [false, true] {
        let mut args = vec![
            "read",
            board.to_str().ok_or("board path")?,
            "--out",
            out.to_str().ok_or("output path")?,
            "--json",
        ];
        if laminate {
            args.extend(["--accept-overlay", "laminate"]);
        }
        let default = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
            .args(&args)
            .output()?;
        args.extend(["--mask", "conformal"]);
        let explicit = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
            .args(&args)
            .output()?;
        assert!(default.status.success());
        assert!(explicit.status.success());
        assert_eq!(default.stdout, explicit.stdout);
    }
    std::fs::remove_dir_all(out)?;
    Ok(())
}

#[test]
fn read_rejects_unknown_or_missing_mask_mode() -> Result<(), Box<dyn std::error::Error>> {
    for value in [Some("smooth"), None] {
        let mut args = vec!["read", "unused.PcbDoc", "--out", "unused", "--mask"];
        if let Some(value) = value {
            args.push(value);
        }
        let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
            .args(args)
            .output()?;
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8(out.stderr)?.contains("--mask needs conformal or flat"));
    }
    Ok(())
}

/// We write this original snippet for the model visibility and opacity cases (CC0-1.0).
#[cfg(feature = "kicad")]
#[test]
fn kicad_hidden_models_and_opacity_reach_the_manifest() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::{EmbeddedModel, InputFormat, ModelSource};
    use dutchman_electronics::package::{build_outcome, Accept, Bodies};
    let text = r#"(kicad_pcb (version 20241229) (general (thickness 1.6))
      (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
      (gr_rect (start 0 0) (end 20 10) (stroke (width 0.1)) (fill no) (layer "Edge.Cuts"))
      (footprint "test:R_0603" (layer "F.Cu") (at 5 5) (property "Reference" "R1")
        (pad "1" smd rect (at -0.8 0) (size 0.8 0.8) (layers "F.Cu"))
        (pad "2" smd rect (at 0.8 0) (size 0.8 0.8) (layers "F.Cu"))
        (model "hidden.step" (hide yes)))
      (footprint "test:U" (layer "F.Cu") (at 10 5) (property "Reference" "U1")
        (model "hidden.step" hide) (model "shown.step" (opacity 0.5))))"#;
    for (setting, expected) in [
        ("(opacity 0.5)", Some(0.5)),
        ("(opacity 1.7)", Some(1.0)),
        ("", None),
    ] {
        let mut outcome =
            kicad_pcb::KiCad.read(text.replace("(opacity 0.5)", setting).as_bytes())?;
        // We supply the visible STEP model in memory, without any filesystem lookup.
        for p in &mut outcome.board.components {
            for m in &mut p.models {
                m.source = ModelSource::Embedded { id: "shown".into() };
            }
        }
        outcome.models.push(EmbeddedModel {
            id: "shown".into(),
            name: "shown.step".into(),
            step: b"ISO-10303-21;".to_vec(),
        });
        for bodies in [Bodies::File, Bodies::Standard] {
            let package = build_outcome(
                outcome.clone(),
                &kicad_pcb::KiCad,
                "test",
                Default::default(),
                bodies,
                Accept::default(),
            )?;
            let parts = package.manifest["parts"]
                .as_array()
                .ok_or("parts missing")?;
            assert!(!parts.iter().any(|p| p["name"] == "R1"));
            let shown = parts
                .iter()
                .find(|p| p["name"] == "U1")
                .ok_or("shown model missing")?;
            assert_eq!(
                shown.get("opacity").and_then(serde_json::Value::as_f64),
                expected
            );
            assert_eq!(shown.get("opacity").is_some(), expected.is_some());
            let notes = package.manifest["notes"]
                .as_array()
                .ok_or("notes missing")?;
            let hidden: Vec<_> = notes
                .iter()
                .filter(|n| {
                    n["message"]
                        .as_str()
                        .is_some_and(|m| m.contains("hidden 3D model"))
                })
                .collect();
            assert_eq!(hidden.len(), 1);
            assert_eq!(hidden[0]["severity"], "Info");
            assert_eq!(
                hidden[0]["message"],
                "2 hidden 3D model(s) were omitted, as KiCad hides them"
            );
            assert!(!notes
                .iter()
                .any(|n| n["message"].as_str().is_some_and(|m| m.contains("R1"))));
        }
    }
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn multiple_models_and_scaled_linked_files_reach_the_package(
) -> Result<(), Box<dyn std::error::Error>> {
    use dutchman_electronics::package::build;
    let dir = std::env::temp_dir().join(format!("de-scale-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let original = b"ISO-10303-21;DATA;#1=CARTESIAN_POINT('',(2.,4.,6.));#2=CIRCLE('',#1,2.);#3=CYLINDRICAL_SURFACE('',#1,4.);#4=VECTOR('',#5,8.);#5=DIRECTION('',(0.,0.,1.));ENDSEC;END-ISO-10303-21;";
    std::fs::write(dir.join("cylinder.step"), original)?;
    let head = r#"(kicad_pcb (version 20241229) (general (thickness 1.6))
      (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
      (gr_rect (start 0 0) (end 20 10) (stroke (width 0.1)) (fill no) (layer "Edge.Cuts"))"#;
    let text = format!(
        r#"{head}
      (footprint "test" (layer "F.Cu") (at 5 5) (property "Reference" "R1")
        (model "cylinder.step" (offset (xyz 1 2 3)) (scale (xyz 1.5 1.5 1.5)))
        (model "hidden.step" hide)
        (model "cylinder.step" (offset (xyz 4 5 6)) (opacity 0.4)))
      (footprint "test" (layer "F.Cu") (at 0 0) (property "Reference" "R2") (model "cylinder.step"))
      (footprint "test" (layer "F.Cu") (at 0 0) (property "Reference" "R3") (model "cylinder.step" (scale (xyz 1.5 1.5 1.5)))))"#
    );
    let package = build(
        &dir.join("board.kicad_pcb"),
        text.as_bytes(),
        &[],
        &[],
        Default::default(),
    )?;
    let parts = package.manifest["parts"].as_array().ok_or("parts")?;
    let part = |name: &str| parts.iter().find(|p| p["name"] == name).unwrap();
    assert_eq!(part("R1")["model"], part("R3")["model"]);
    assert_eq!(part("R1 body 2")["model"], part("R2")["model"]);
    assert_ne!(part("R1")["model"], part("R2")["model"]);
    assert_eq!(part("R1 body 2")["opacity"], 0.4);
    assert_eq!(part("R1")["transform"][0][3], 6.0);
    assert_eq!(part("R1 body 2")["transform"][0][3], 9.0);
    let scaled = package
        .files
        .iter()
        .find(|(name, _)| name.contains("@x1.5.step"))
        .ok_or("scaled file")?;
    let scaled = std::str::from_utf8(&scaled.1)?;
    for value in [
        "(3.,6.,9.)",
        "CIRCLE('',#1,3.)",
        "CYLINDRICAL_SURFACE('',#1,6.)",
        "VECTOR('',#5,12.)",
    ] {
        assert!(scaled.contains(value), "{scaled}");
    }
    assert_eq!(
        package
            .files
            .iter()
            .filter(|(_, bytes)| bytes == original)
            .count(),
        1
    );
    assert_eq!(std::fs::read(dir.join("cylinder.step"))?, original);
    assert!(!package.manifest["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["message"]
            .as_str()
            .is_some_and(|s| s.contains("scale") && s.contains("not applied"))));
    // Original CC0 box corner fixture: scale in the model frame before placement.
    let box_step = b"ISO-10303-21;DATA;#1=CARTESIAN_POINT('',(2.,3.,4.));ENDSEC;END-ISO-10303-21;";
    std::fs::write(dir.join("cylinder.step"), box_step)?;
    let text = format!(
        r#"{head}(footprint "test" (layer "F.Cu") (at 10 20 90) (property "Reference" "R1") (model "cylinder.step" (scale (xyz 1 2 1)))))"#
    );
    let stretched = build(
        &dir.join("board.kicad_pcb"),
        text.as_bytes(),
        &[],
        &[],
        Default::default(),
    )?;
    assert!(stretched
        .files
        .iter()
        .any(|(_, bytes)| std::str::from_utf8(bytes).is_ok_and(|s| s.contains("(2.,6.,4.)"))));
    assert!(!stretched.manifest["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["message"]
            .as_str()
            .is_some_and(|s| s.contains("non-uniform"))));
    for (scale, unknown, warning) in [
        ("1 2 1", false, "non-uniform"),
        ("1.5 1.5 1.5", true, "UNKNOWN_LENGTH_ENTITY"),
    ] {
        let bytes = if unknown {
            b"ISO-10303-21;#1=UNKNOWN_LENGTH_ENTITY('',2.);".as_slice()
        } else {
            original.as_slice()
        };
        std::fs::write(dir.join("cylinder.step"), bytes)?;
        let text = format!(
            r#"{head}(footprint "test" (layer "F.Cu") (at 0 0) (property "Reference" "R1") (model "cylinder.step" (scale (xyz {scale})))))"#
        );
        let package = build(
            &dir.join("board.kicad_pcb"),
            text.as_bytes(),
            &[],
            &[],
            Default::default(),
        )?;
        assert!(package.files.iter().any(|(_, contents)| contents == bytes));
        assert!(package.manifest["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["severity"] == "Degraded"
                && n["message"].as_str().is_some_and(|s| s.contains(warning))));
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[cfg(feature = "tscircuit")]
#[test]
fn follow_build_and_default_read_only_dist_without_running_tsci(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("de-tsx-cli-{}", std::process::id()));
    std::fs::create_dir_all(root.join("dist/components"))?;
    std::fs::write(root.join("package.json"), "{}")?;
    let entry = root.join("components.tsx");
    std::fs::write(
        &entry,
        "export default () => <board width={50} height={30} />",
    )?;
    let dist = root.join("dist/components/circuit.json");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tscircuit-json/tests/boards/outline-only.circuit.json"),
        &dist,
    )?;
    // Even an entry that cannot compile must be ignored in follow-build mode.
    std::fs::write(&entry, "import './missing'")?;
    for extra in [vec![], vec!["--tscircuit-mode", "follow-build"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            // This executable rejects tsci's `export` command, so the test fails if it runs.
            .env("DUTCHMAN_TSCI", env!("CARGO_BIN_EXE_dutchman-electronics"))
            .args([
                "read",
                entry.to_str().ok_or("entry path")?,
                "--out",
                root.join("out").to_str().ok_or("output path")?,
                "--json",
            ])
            .args(extra)
            .output()?;
        let manifest: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert!(output.status.success(), "{manifest}");
        assert_eq!(
            manifest["circuit_json_source"],
            serde_json::json!({"mode": "follow-build", "path": "dist/components/circuit.json"})
        );
        let inputs = manifest["source_inputs"].as_array().unwrap();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0]["path"], "dist/components/circuit.json");
        assert_eq!(inputs[0]["role"], "circuit-json");
    }
    std::fs::remove_file(&dist)?;
    let output = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_TSCI", env!("CARGO_BIN_EXE_dutchman-electronics"))
        .args([
            "read",
            entry.to_str().ok_or("entry")?,
            "--out",
            root.join("out").to_str().ok_or("out")?,
            "--json",
            "--tscircuit-mode",
            "follow-build",
        ])
        .output()?;
    assert!(!output.status.success());
    let error = String::from_utf8(output.stdout)?;
    assert!(error.contains("run `tsci build`"), "{error}");
    assert!(error.contains("circuit.json"), "{error}");
    assert!(!error.contains("tsci export"), "{error}");
    assert!(!dist.exists());
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_packages_keep_ink_over_pads_and_open_tented_copper_bores(
) -> Result<(), Box<dyn std::error::Error>> {
    fn ring_area(r: &serde_json::Value) -> f64 {
        let points = r.as_array().unwrap();
        points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| {
                a[0].as_f64().unwrap() * b[1].as_f64().unwrap()
                    - b[0].as_f64().unwrap() * a[1].as_f64().unwrap()
            })
            .sum::<f64>()
            .abs()
            / 2.0
    }
    for (name, kind, side, reference, bound) in [
        // KiCad export areas; ink bounds allow the separately tracked glyph differences.
        ("via-default-open", "copper", "bottom", 0.784113, 0.001),
        (
            "silk-clip-plain",
            "silkscreen",
            "top",
            0.634673,
            0.634673 * 0.005,
        ),
        (
            "silk-clip-drill",
            "silkscreen",
            "top",
            0.492290,
            0.492290 * 0.005,
        ),
        // KiCad's STEP writer turns concyclic glyph vertices into circles that bulge past
        // the strokes; text ink follows that outline (docs/kicad-step-outline.md).
        (
            "k10-one-resistor",
            "silkscreen",
            "top",
            1.002554,
            1.002554 * 0.005,
        ),
        (
            "k10-pad-shapes",
            "silkscreen",
            "top",
            0.894119,
            0.894119 * 0.005,
        ),
        ("pad-shapes-turned", "silkscreen", "bottom", 1.813883, 0.01),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kicad-pcb/tests/boards")
            .join(format!("{name}.kicad_pcb"));
        let out =
            std::env::temp_dir().join(format!("de-layer-evidence-{}-{name}", std::process::id()));
        let (ok, value) = run(&[
            "read",
            &path.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
            "--json",
        ])?;
        std::fs::remove_dir_all(out)?;
        assert!(ok, "{value}");
        let area: f64 = value["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["kind"] == kind && o["side"] == side && o["finish"] != "bare")
            .flat_map(|o| o["areas"].as_array().unwrap())
            .map(|a| {
                ring_area(&a["outer"])
                    - a["holes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(ring_area)
                        .sum::<f64>()
            })
            .sum();
        assert!(
            (area - reference).abs() < bound,
            "{name}: {area} versus {reference}"
        );
    }
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn circle_overlay_holes_have_exact_arcs() -> Result<(), Box<dyn std::error::Error>> {
    let board = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/circles/circles.kicad_pcb");
    let out = std::env::temp_dir().join(format!("de-circle-arcs-{}", std::process::id()));
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--accept-overlay",
        "laminate",
        "--json",
    ]);
    std::fs::remove_dir_all(&out).ok();
    let (ok, manifest) = result?;
    assert!(ok, "{manifest}");
    let expected = [
        (110.0, -110.0, 2.0),
        (125.0, -110.0, 2.0),
        (140.0, -120.0, 2.0),
        (110.0, -122.0, 0.2),
        // KiCad copper keeps an open plated bore: 0.374508 mm across for the 0.4 mm via
        // drill, as measured from KiCad STEP exports.
        (110.0, -122.0, 0.187254),
        // The tented bottom mask coats 0.01 mm into that bore.
        (110.0, -122.0, 0.177254),
        (110.0, -122.0, 0.4),
        // The conformal mask skirt reaches 0.01 mm past the via copper.
        (110.0, -122.0, 0.41),
    ];
    let mut checked = 0;
    let mut unexpected = Vec::new();
    for overlay in manifest["overlays"].as_array().unwrap() {
        for area in overlay["areas"].as_array().unwrap() {
            let holes = area["holes"].as_array().unwrap();
            if holes.is_empty() {
                continue;
            }
            let annotations = area["holes_arcs"].as_array().unwrap();
            assert_eq!(holes.len(), annotations.len());
            for arcs in annotations {
                let arcs = arcs.as_array().unwrap();
                assert_eq!(arcs.len(), 1, "{}: {area}", overlay["name"]);
                let arc = &arcs[0];
                assert_eq!(arc["from"], arc["to"]);
                let x = arc["center"][0].as_f64().unwrap();
                let y = arc["center"][1].as_f64().unwrap();
                let r = arc["radius"].as_f64().unwrap();
                if !expected.iter().any(|&(cx, cy, radius)| {
                    (x - cx).abs() < 0.001 && (y - cy).abs() < 0.001 && (r - radius).abs() < 0.001
                }) {
                    unexpected.push(format!("{}: {arc}", overlay["name"]));
                }
                checked += 1;
            }
        }
    }
    assert!(unexpected.is_empty(), "{unexpected:#?}");
    assert!(
        checked >= 12,
        "we check rims across several overlay kinds: {checked}"
    );
    Ok(())
}

/// Compare every coordinate and arc annotation, including drilled pad and via bores.
#[cfg(feature = "kicad")]
#[test]
fn kicad_overlays_are_byte_identical_to_main() -> Result<(), Box<dyn std::error::Error>> {
    for (name, expected) in [
        (
            "via-default-open",
            include_str!("expectations/via-default-open-overlays.json"),
        ),
        (
            "one-thru-hole-pads",
            include_str!("expectations/one-thru-hole-pads-overlays.json"),
        ),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kicad-pcb/tests/boards")
            .join(format!("{name}.kicad_pcb"));
        let package = dutchman_electronics::package::build(
            &path,
            &std::fs::read(&path)?,
            &[],
            &[],
            dutchman_electronics::overlay::Copper::Outer,
        )?;
        let manifest = package.manifest;
        let frozen = expected.trim_end().as_bytes();
        let expected: serde_json::Value = serde_json::from_str(expected)?;
        let overlays = manifest["overlays"].as_array().unwrap();
        let expected = expected.as_array().unwrap();
        assert_eq!(overlays.len(), expected.len(), "{name}: overlay count");
        for (overlay, expected) in overlays.iter().zip(expected) {
            assert_eq!(overlay["name"], expected["name"], "{name}: overlay order");
            let bytes = serde_json::to_vec(overlay)?;
            let want = serde_json::to_vec(expected)?;
            // Compare each complete overlay so the failure names the changed geometry,
            // without showing the preceding overlay's name in a byte window.
            if let Some(at) = bytes
                .iter()
                .zip(&want)
                .position(|(a, b)| a != b)
                .or((bytes.len() != want.len()).then_some(bytes.len().min(want.len())))
            {
                let window = |b: &[u8]| {
                    String::from_utf8_lossy(
                        b.get(at.saturating_sub(160)..(at + 80).min(b.len()))
                            .unwrap_or(&[]),
                    )
                    .into_owned()
                };
                panic!(
                    "{name}: {} differs at byte {at} (lengths {} and {})\nactual:   {}\nexpected: {}",
                    overlay["name"],
                    bytes.len(),
                    want.len(),
                    window(&bytes),
                    window(&want)
                );
            }
        }
        assert!(
            serde_json::to_vec(&manifest["overlays"])?.as_slice() == frozen,
            "{name}: overlay values match but frozen JSON serialization differs"
        );
    }
    Ok(())
}

/// A ZIP of `files` (name inside the ZIP, bytes), stored without compression; enough for the
/// command to read, so no binary ZIP is committed. The format is PKWARE's APPNOTE.TXT.
#[cfg(feature = "gerber")]
fn stored_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = u32::MAX;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let offset = out.len() as u32;
        let size = data.len() as u32;
        // Flags, method (stored), time and date, CRC-32, the two sizes, name and extra lengths.
        let mut common = vec![0u8; 8];
        common.extend(crc32(data).to_le_bytes());
        common.extend(size.to_le_bytes());
        common.extend(size.to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(&common);
        // Comment length, disk, internal and external attributes.
        central.extend([0u8; 10]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

/// The files of one of the gerber crate's CC0 test sets, under `folder` inside a ZIP.
#[cfg(feature = "gerber")]
fn gerber_set(name: &str, folder: &str) -> Result<Vec<(String, Vec<u8>)>, std::io::Error> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gerber/tests/boards")
        .join(name);
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            files.push((format!("{folder}{name}"), std::fs::read(entry.path())?));
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(feature = "gerber")]
#[test]
fn a_zip_of_fab_outputs_is_detected_and_read() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("de-zip-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let one = dir.join("one.zip");
    let mut both = gerber_set("kicad-all-features", "a/")?;
    both.extend(gerber_set("kicad-oval-drills", "b/")?);
    let two = dir.join("two.zip");
    let other = dir.join("other.zip");
    let written = std::fs::write(
        &one,
        stored_zip(&gerber_set("kicad-all-features", "Project Outputs/")?),
    )
    .and_then(|()| std::fs::write(&two, stored_zip(&both)))
    .and_then(|()| std::fs::write(&other, stored_zip(&[("notes.txt".into(), b"hi".to_vec())])));
    let out = dir.join("out");
    let path = |p: &std::path::Path| p.to_string_lossy().into_owned();
    let detected = [
        run(&["detect", &path(&one), "--json"]),
        run(&["detect", &path(&two), "--json"]),
        run(&["detect", &path(&other), "--json"]),
    ];
    let read_one = run(&["read", &path(&one), "--out", &path(&out), "--json"]);
    let read_two = run(&["read", &path(&two), "--out", &path(&out), "--json"]);
    let read_two_entry = run(&[
        "read",
        &path(&two),
        "--out",
        &path(&out),
        "--json",
        "--entry",
        "b/k10-oval-drills-job.gbrjob",
    ]);
    std::fs::remove_dir_all(&dir).ok();
    written?;
    let [one_detected, two_detected, other_detected] = detected;
    let (ok, v) = one_detected?;
    assert!(ok);
    assert_eq!(v["detection"], "yes");
    assert_eq!(v["format"], "gerber_x2");
    let (_, v) = two_detected?;
    assert_eq!(v["detection"], "yes");
    let message = v["message"].as_str().unwrap_or_default();
    assert!(message.contains("--entry"), "{v}");
    let (_, v) = other_detected?;
    assert_eq!(v["detection"], "no");
    let message = v["message"].as_str().unwrap_or_default();
    assert!(message.contains("is not a Gerber set"), "{v}");
    let (ok, v) = read_one?;
    assert!(ok, "{v}");
    assert_eq!(v["source"]["format"], "gerber_x2");
    let (ok, v) = read_two?;
    assert!(!ok);
    let error = v["error"].as_str().unwrap_or_default();
    assert!(error.contains("holds 2 Gerber job files"), "{v}");
    let (ok, v) = read_two_entry?;
    assert!(ok, "{v}");
    let left_out = v["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n["message"].as_str())
        .any(|m| m.ends_with("left out: a/"));
    assert!(left_out, "{v}");
    Ok(())
}

#[cfg(feature = "tscircuit")]
#[test]
fn read_chooses_a_tscircuit_panel_board() -> Result<(), Box<dyn std::error::Error>> {
    let panel = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tscircuit-json/tests/boards/feature-sweep/panel.circuit.json");
    let panel = panel.to_str().ok_or("panel path")?;
    let out = std::env::temp_dir().join(format!("de-panel-cli-{}", std::process::id()));
    let out = out.to_str().ok_or("output path")?;
    let (ok, manifest) = run(&["read", panel, "--board", "2", "--out", out, "--json"])?;
    assert!(ok, "{manifest}");
    assert!(manifest.to_string().contains("read board 2"), "{manifest}");
    let (ok, error) = run(&["read", panel, "--board", "3", "--out", out, "--json"])?;
    assert!(!ok);
    assert!(error.to_string().contains("choices: 1, 2"), "{error}");
    let _ = std::fs::remove_dir_all(out);
    Ok(())
}

#[cfg(feature = "tscircuit")]
#[test]
fn tscircuit_layer_flags_and_panel_selection() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("de-tsc-layer-cli-{}", std::process::id()));
    std::fs::create_dir_all(&root)?;
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json");
    let mapping = root.join("roles.txt");
    std::fs::write(&mapping, "silkscreen-top=left-out\n")?;
    for flag in ["--layer", "--layer-map"] {
        let out = root.join(if flag == "--layer" { "inline" } else { "file" });
        let value = if flag == "--layer" {
            "silkscreen-top=left-out"
        } else {
            mapping.to_str().ok_or("map path")?
        };
        let (ok, manifest) = run(&[
            "read",
            fixture.to_str().ok_or("fixture path")?,
            "--out",
            out.to_str().ok_or("out path")?,
            "--json",
            flag,
            value,
        ])?;
        assert!(ok, "{manifest}");
        assert!(manifest.to_string().contains("switched off (mapping)"));
        // Top silkscreen graphics and texts both leave with the layer.
        let top_silk = manifest["overlays"]
            .as_array()
            .ok_or("overlays")?
            .iter()
            .filter(|o| o["kind"] == "silkscreen" && o["side"] == "top")
            .count();
        assert_eq!(top_silk, 0, "{manifest}");
    }
    // Mapping applies to the chosen panel board, whose only listed layer is its outline,
    // and the outline keeps its role.
    let panel = fixture.with_file_name("panel.circuit.json");
    let out = root.join("panel");
    for (layer, expected) in [
        ("silkscreen-top=left-out", "available layers: outline"),
        ("outline=left-out", "outline is the board edge"),
    ] {
        let (ok, error) = run(&[
            "read",
            panel.to_str().ok_or("panel path")?,
            "--board",
            "2",
            "--layer",
            layer,
            "--out",
            out.to_str().ok_or("out path")?,
            "--json",
        ])?;
        assert!(!ok);
        assert!(error.to_string().contains(expected), "{error}");
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[cfg(feature = "tscircuit")]
#[test]
fn empty_tscircuit_mapping_preserves_package_bytes() {
    use dutchman_electronics::package::{build_selected, Selection};
    let bytes = include_bytes!(
        "../../tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json"
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json");
    let path = path.as_path();
    let empty = board_model::LayerMap::default();
    assert_eq!(
        build_selected(path, bytes, &[], &[], &Selection::default()).unwrap(),
        build_selected(
            path,
            bytes,
            &[],
            &[],
            &Selection {
                layer_map: Some(&empty),
                ..Selection::default()
            }
        )
        .unwrap()
    );
}

#[cfg(feature = "ipc2581")]
#[test]
fn ipc2581_info_and_read() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::InputFormat;
    let (ok, info) = run(&["info", "--json"])?;
    assert!(ok);
    assert!(info["formats"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["id"] == "ipc2581"));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let board = root.join("crates/ipc2581/tests/boards/k10-outline-shapes.xml");
    let out = root
        .join(".lane")
        .join(format!("ipc2581-command-{}", std::process::id()));
    let bytes = std::fs::read(&board)?;
    assert_eq!(
        ipc2581::Ipc2581.read(&bytes)?.board.outline.cutouts.len(),
        3
    );
    let result = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ]);
    let step = std::fs::read_to_string(out.join("board.step"));
    let _ = std::fs::remove_dir_all(&out);
    let (ok, reply) = result?;
    assert!(ok, "{reply}");
    assert!(!step?.is_empty());
    Ok(())
}

#[cfg(feature = "ipc2581")]
#[test]
fn ipc2581_copper_commands() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, vias) in [
        ("k10-one-track-arc-via.xml", 1),
        ("k10-via-tenting-spans.xml", 7),
    ] {
        let board = root.join("crates/ipc2581/tests/boards").join(file);
        let out = std::env::temp_dir().join(format!("de-read-ipc-{}-{vias}", std::process::id()));
        let (ok, reply) = run(&[
            "read",
            &board.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
            "--json",
        ])?;
        assert!(ok, "{reply}");
        let overlays = reply["overlays"].as_array().ok_or("no overlays")?;
        assert!(overlays.iter().any(|o| o["name"] == "Copper top"));
        assert!(reply.to_string().contains("Plating"), "{reply}");
        // Each surface-reaching drill is retained as an opening in the copper.
        let copper = overlays
            .iter()
            .find(|o| o["name"] == "Copper top")
            .ok_or("no copper")?;
        assert!(!copper["areas"]
            .as_array()
            .ok_or("no copper areas")?
            .is_empty());
        // The via count itself is asserted on the read board in crates/ipc2581/tests.
        let _ = std::fs::remove_dir_all(&out);
    }
    Ok(())
}

#[cfg(feature = "ipc2581")]
#[test]
fn ipc2581_parts_command() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::InputFormat;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let board = root.join("crates/ipc2581/tests/boards/k10-model-placements.xml");
    assert_eq!(
        ipc2581::Ipc2581
            .read(&std::fs::read(&board)?)?
            .board
            .components
            .len(),
        4
    );
    let out = std::env::temp_dir().join(format!("de-ipc-parts-{}", std::process::id()));
    let (ok, reply) = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ])?;
    assert!(ok, "{reply}");
    let _ = std::fs::remove_dir_all(out);
    Ok(())
}

#[cfg(feature = "ipc2581")]
#[test]
fn ipc2581_silk_command() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let board = root.join("crates/ipc2581/tests/boards/k10-silkscreen.xml");
    let out = std::env::temp_dir().join(format!("de-ipc-silk-{}", std::process::id()));
    let (ok, reply) = run(&[
        "read",
        &board.to_string_lossy(),
        "--out",
        &out.to_string_lossy(),
        "--json",
    ])?;
    assert!(ok, "{reply}");
    assert!(reply.to_string().to_lowercase().contains("silk"), "{reply}");
    let _ = std::fs::remove_dir_all(out);
    Ok(())
}

#[cfg(feature = "kicad")]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
fn exact_ring_case(case: &str, source: String, kind: &str, radii: &[f64], full: bool) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane/exact-rings")
        .join(case);
    std::fs::create_dir_all(&root).unwrap();
    let input = root.join("hole.kicad_pcb");
    std::fs::write(&input, source).unwrap();
    let (ok, manifest) = run(&[
        "read",
        &input.to_string_lossy(),
        "--out",
        &root.join("out").to_string_lossy(),
        "--json",
        "--copper",
        "all",
    ])
    .unwrap();
    assert!(ok, "{manifest}");
    for &radius in radii {
        let mut found = false;
        for overlay in manifest["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["kind"] == kind)
        {
            for area in overlay["areas"].as_array().unwrap() {
                let mut rims = vec![(&area["outer"], &area["outer_arcs"])];
                if let (Some(holes), Some(arcs)) =
                    (area["holes"].as_array(), area["holes_arcs"].as_array())
                {
                    rims.extend(holes.iter().zip(arcs));
                }
                for (points, arcs) in rims {
                    for arc in arcs.as_array().into_iter().flatten() {
                        if (arc["radius"].as_f64().unwrap() - radius).abs() > 1e-6 {
                            continue;
                        }
                        found = true;
                        if full {
                            assert_eq!(arc["from"], arc["to"], "{case}: {arc}");
                            for p in points.as_array().unwrap() {
                                let distance = (p[0].as_f64().unwrap() - 120.0)
                                    .hypot(p[1].as_f64().unwrap() + 115.0);
                                assert!(distance <= radius + 1e-6, "{case}: {distance} > {radius}");
                                assert!(
                                    (distance - radius).abs() <= 0.0201,
                                    "{case}: rim tolerance"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(found, "{case}: missing {kind} radius {radius}: {manifest}");
    }
}

#[cfg(feature = "kicad")]
const EXACT_RING_BOARD: &str = include_str!("boards/exact-rings/hole.kicad_pcb");

#[cfg(feature = "kicad")]
#[test]
fn exact_stroked_circle_rims() {
    exact_ring_case(
        "copper",
        EXACT_RING_BOARD.into(),
        "copper",
        &[2.5, 3.5],
        true,
    );
    exact_ring_case(
        "silk",
        EXACT_RING_BOARD.into(),
        "silkscreen",
        &[3.4, 3.6],
        true,
    );
    exact_ring_case("mask", EXACT_RING_BOARD.into(), "mask", &[2.0], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_ring_bottom() {
    let source = EXACT_RING_BOARD
        .replace("(layer \"F.Cu\")", "(layer \"B.Cu\")")
        .replace("(layer \"F.SilkS\")", "(layer \"B.SilkS\")");
    exact_ring_case("bottom-cu", source.clone(), "copper", &[2.5, 3.5], true);
    exact_ring_case("bottom-silk", source, "silkscreen", &[3.4, 3.6], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_ring_filled_circle() {
    let source = EXACT_RING_BOARD.replace(
        "(fill none) (layer \"F.Cu\")",
        "(fill yes) (layer \"F.Cu\")",
    );
    exact_ring_case("filled", source, "copper", &[2.0, 3.5], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_ring_larger_board_hole() {
    let source = EXACT_RING_BOARD.replace("122 115", "122.8 115");
    exact_ring_case("larger", source, "copper", &[2.8, 3.5], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_ring_bottom_board_hole() {
    let source = EXACT_RING_BOARD
        .replace("122 115", "122.8 115")
        .replace("(layer \"F.Cu\")", "(layer \"B.Cu\")");
    exact_ring_case("bottom-hole", source, "copper", &[2.8, 3.5], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_ring_inner_board_hole() {
    let source = EXACT_RING_BOARD
        .replace("122 115", "122.8 115")
        .replace(
            "(31 \"B.Cu\" signal)",
            "(1 \"In1.Cu\" signal) (2 \"In2.Cu\" signal) (31 \"B.Cu\" signal)",
        )
        .replace("(layer \"F.Cu\")", "(layer \"In1.Cu\")");
    exact_ring_case("inner-hole", source, "copper", &[2.8, 3.5], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_ring_split_by_overlay() {
    let mut source = EXACT_RING_BOARD
        .trim_end()
        .trim_end_matches(')')
        .to_string();
    source.push_str("(gr_line (start 120 110) (end 120 120) (stroke (width 0.4) (type default)) (layer \"F.Cu\")))");
    exact_ring_case("split", source, "copper", &[2.5, 3.5], false);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_round_pad_drill() {
    let mut source = EXACT_RING_BOARD
        .trim_end()
        .trim_end_matches(')')
        .to_string();
    source.push_str("(footprint \"test\" (layer \"F.Cu\") (at 120 115) (pad \"1\" thru_hole circle (at 0 0) (size 7 7) (drill 5) (layers \"*.Cu\" \"*.Mask\"))))");
    exact_ring_case("pad", source, "copper", &[2.475, 3.5], true);
}

#[cfg(feature = "kicad")]
#[test]
fn exact_round_via_drill() {
    let mut source = EXACT_RING_BOARD
        .trim_end()
        .trim_end_matches(')')
        .to_string();
    source.push_str("(via (at 120 115) (size 7) (drill 5) (layers \"F.Cu\" \"B.Cu\")))");
    exact_ring_case("via", source, "copper", &[2.487254, 3.5], true);
}

#[cfg(feature = "kicad")]
#[test]
fn colors_given_by_the_user_win_in_read_and_convert() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::temp_dir().join(format!("user-colors-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let board = kicad_board("k10-dnp.kicad_pcb");
    let board = board.to_str().ok_or("path")?;
    let look = [
        "--mask-color",
        "matte-black",
        "--silk-color",
        "#ffee00",
        "--finish",
        "tin",
    ];

    let package = folder.join("package");
    let mut words = vec!["read", board, "--json", "--out"];
    words.push(package.to_str().ok_or("path")?);
    words.extend(look);
    let (ok, manifest) = run(&words)?;
    assert!(ok, "{manifest}");
    let overlays = manifest["overlays"].as_array().ok_or("overlays")?;
    let mut masks = 0;
    for overlay in overlays {
        match overlay["kind"].as_str() {
            Some("mask") => {
                masks += 1;
                assert_eq!(overlay["color"], "#1d1d1f");
                assert_eq!(overlay["roughness"], 0.85);
            }
            Some("silkscreen") => assert_eq!(overlay["color"], "#ffee00"),
            _ if overlay["finish"] == "bare" => assert_eq!(overlay["color"], "#c9ccd1"),
            _ => {}
        }
    }
    assert!(masks >= 2);
    let said = |n: &serde_json::Value| {
        n["message"]
            .as_str()
            .is_some_and(|m| m.starts_with("Look given by the user"))
    };
    assert!(manifest["notes"]
        .as_array()
        .ok_or("notes")?
        .iter()
        .any(said));

    // A KiCad file keeps these colors in its layer stack, so this board has one.
    let out = folder.join("out.kicad_pcb");
    let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .arg("convert")
        .arg(kicad_board("stackup-4layer-0p8.kicad_pcb"))
        .args(["--to", "kicad", "--out"])
        .arg(&out)
        .args(["--mask-color", "black", "--silk-color", "#ffee00"])
        .output()?;
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let text = std::fs::read_to_string(&out)?;
    assert!(text.contains("(color \"Black\")"));
    assert!(text.contains("(color \"#FFEE00FF\")"));
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}
