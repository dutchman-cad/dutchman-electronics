//! `layers <file> [--board NAME] [--json]` as people and Dutchman run it, on CC0 test boards.

use std::process::{Command, Output};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn command(args: &[&str]) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()?)
}

fn json(args: &[&str]) -> Result<(bool, serde_json::Value)> {
    let out = command(args)?;
    Ok((out.status.success(), serde_json::from_slice(&out.stdout)?))
}

fn fixture(path: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(path)
        .to_string_lossy()
        .into_owned()
}

#[cfg(feature = "altium")]
#[test]
fn altium_layers_as_json() -> Result<()> {
    let board = fixture("altium-pcbdoc/tests/boards/mechanical-layers.PcbDoc");
    let (ok, v) = json(&["layers", &board, "--json"])?;
    assert!(ok, "{v}");
    assert_eq!(v["schema"], "dutchman.module-layers/1");
    assert_eq!(v["ok"], true);
    assert_eq!(v["format"], "altium_pcbdoc");
    let layers = v["layers"].as_array().ok_or("no layers")?;
    let mech = layers
        .iter()
        .find(|l| l["name"] == "Mechanical 1")
        .ok_or("no Mechanical 1")?;
    assert_eq!(
        *mech,
        serde_json::json!({
            "name": "Mechanical 1",
            "drawn_as": "left-out",
            "side": null,
            "kind": null,
            "pair": null,
            "user_name": null,
            "purpose": null,
            "counts": {"lines": 1, "arcs": 2, "areas": 0, "texts": 0, "pads": 0, "bodies": 0, "vias": 0},
        })
    );
    let top = layers
        .iter()
        .find(|l| l["name"] == "Top Overlay")
        .ok_or("no Top Overlay")?;
    assert_eq!(top["drawn_as"], "silkscreen-top");
    assert_eq!(top["side"], "top");
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn altium_layers_for_people_one_line_each() -> Result<()> {
    let board = fixture("altium-pcbdoc/tests/boards/mech-layer-kinds.PcbDoc");
    let out = command(&["layers", &board])?;
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout)?;
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.first().is_some_and(|l| l.starts_with("LAYER")),
        "{text}"
    );
    let (ok, v) = json(&["layers", &board, "--json"])?;
    assert!(ok);
    let listed = v["layers"].as_array().ok_or("no layers")?.len();
    assert_eq!(lines.len(), listed + 1, "{text}");
    let courtyard = lines
        .iter()
        .find(|l| l.starts_with("Top Courtyard "))
        .ok_or("no Top Courtyard line")?;
    let words: Vec<&str> = courtyard.split_whitespace().collect();
    assert_eq!(
        words,
        [
            "Top",
            "Courtyard",
            "left-out",
            "top",
            "4",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "courtyard,",
            "pair",
            "Bottom",
            "Courtyard,",
            "purpose:CourtyardTop"
        ]
    );
    // The columns line up: every line has its side column at the same place.
    let at = |line: &str| line.find("DRAWN AS").or_else(|| line.find("left-out"));
    assert_eq!(at(lines[0]), at(courtyard));
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn a_project_lists_its_board() -> Result<()> {
    let project = fixture("altium-pcbdoc/tests/boards/all-features.PrjPcb");
    let (ok, v) = json(&["layers", &project, "--json"])?;
    assert!(ok, "{v}");
    assert_eq!(v["format"], "altium_pcbdoc");
    let (ok, v) = json(&["layers", &project, "--board", "no-such-board", "--json"])?;
    assert!(!ok);
    assert_eq!(v["ok"], false);
    Ok(())
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_layers_as_json() -> Result<()> {
    let board = fixture("kicad-pcb/tests/boards/k10-one-resistor.kicad_pcb");
    let (ok, v) = json(&["layers", &board, "--json"])?;
    assert!(ok, "{v}");
    assert_eq!(v["format"], "kicad_pcb");
    let silk = v["layers"]
        .as_array()
        .ok_or("no layers")?
        .iter()
        .find(|l| l["name"] == "F.SilkS")
        .ok_or("no F.SilkS")?;
    assert_eq!(silk["user_name"], "F.Silkscreen");
    assert_eq!(silk["kind"], "user");
    assert_eq!(silk["drawn_as"], "silkscreen-top");
    Ok(())
}

#[cfg(feature = "gerber")]
#[test]
fn gerber_sets_list_each_file_and_where_its_role_came_from() -> Result<()> {
    let job = fixture("gerber/tests/boards/kicad-all-features/k10-all-features-job.gbrjob");
    let (ok, v) = json(&["layers", &job, "--json"])?;
    assert!(ok, "{v}");
    assert_eq!(v["schema"], "dutchman.module-layers/1");
    assert_eq!(v["format"], "gerber_x2");
    let layers = v["layers"].as_array().ok_or("no layers")?;
    let top = layers
        .iter()
        .find(|l| l["name"] == "k10-all-features-F_Cu.gtl")
        .ok_or("no F_Cu")?;
    assert_eq!(top["drawn_as"], "copper-1");
    assert_eq!(top["side"], "top");
    assert_eq!(top["kind"], serde_json::Value::Null);
    assert_eq!(top["role_source"], "attribute");
    let plain = fixture("gerber/tests/boards/kicad-all-features-plain/k10-all-features-F_Cu.gtl");
    let (ok, v) = json(&["layers", &plain, "--json"])?;
    assert!(ok, "{v}");
    let layers = v["layers"].as_array().ok_or("no layers")?;
    let bottom = layers
        .iter()
        .find(|l| l["name"] == "k10-all-features-B_Cu.gbl")
        .ok_or("no B_Cu")?;
    assert_eq!(bottom["drawn_as"], "copper-4");
    assert_eq!(bottom["role_source"], "file name");
    let edge = layers
        .iter()
        .find(|l| l["name"] == "k10-all-features-Edge_Cuts.gm1")
        .ok_or("no Edge_Cuts")?;
    assert_eq!(
        edge["counts"],
        serde_json::json!({
            "lines": 8, "arcs": 6, "areas": 0, "texts": 0, "pads": 0, "bodies": 0, "vias": 0
        })
    );
    assert!(layers
        .iter()
        .all(|l| !l["name"].as_str().is_some_and(|n| n.ends_with(".drl"))));
    Ok(())
}

#[cfg(feature = "tscircuit")]
#[test]
fn tscircuit_boards_list_used_layers() -> Result<()> {
    let board = fixture("tscircuit-json/tests/boards/components.circuit.json");
    let out = command(&["layers", &board, "--json"])?;
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(value["format"], "tscircuit_circuit_json");
    assert!(value["layers"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|l| l["name"] == "top")));
    Ok(())
}

#[cfg(feature = "tscircuit")]
#[test]
fn tscircuit_panel_lists_the_chosen_board() -> Result<()> {
    let panel = fixture("tscircuit-json/tests/boards/feature-sweep/panel.circuit.json");
    for board in [None, Some("2")] {
        let mut args = vec!["layers", panel.as_str(), "--json"];
        args.extend(board.map(|b| ["--board", b]).into_iter().flatten());
        let (ok, value) = json(&args)?;
        assert!(ok, "{value}");
        let outline = value["layers"]
            .as_array()
            .and_then(|rows| rows.iter().find(|l| l["name"] == "outline"))
            .ok_or("no outline row")?;
        // One 20 x 20 mm board's four edges, not both boards' eight.
        assert_eq!(outline["counts"]["lines"], 4, "{value}");
    }
    let (ok, value) = json(&["layers", &panel, "--board", "3", "--json"])?;
    assert!(!ok);
    assert!(
        value["error"]
            .as_str()
            .is_some_and(|e| e.contains("choices: 1, 2")),
        "{value}"
    );
    Ok(())
}

#[test]
fn layers_usage_mistakes_exit_with_2() -> Result<()> {
    for args in [
        &["layers"][..],
        &["layers", "a.PcbDoc", "b.PcbDoc"],
        &["layers", "a.PcbDoc", "--frob"],
        &["layers", "a.PcbDoc", "--board"],
    ] {
        let out = command(args)?;
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    let (ok, v) = json(&["layers", "/no/such/board.PcbDoc", "--json"])?;
    assert!(!ok);
    assert_eq!(v["ok"], false);
    Ok(())
}

#[cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber"
))]
#[test]
fn info_advertises_the_layers_command() -> Result<()> {
    let (ok, v) = json(&["info", "--json"])?;
    assert!(ok);
    assert_eq!(v["interface"], 1);
    let layers = &v["commands"]["layers"];
    assert_eq!(layers["schema"], "dutchman.module-layers/1");
    assert_eq!(
        layers["usage"],
        "layers <file> [--board NAME] [--layer NAME=ROLE]... [--layer-map FILE] --json"
    );
    assert_eq!(
        layers["formats"],
        serde_json::json!([
            "altium_pcbdoc",
            "kicad_pcb",
            "tscircuit_circuit_json",
            "eagle_brd",
            "ipc2581",
            "gencad",
            "gerber_x2",
            "odbpp",
            "librepcb",
            "altium_prjpcb"
        ])
    );
    Ok(())
}

#[cfg(feature = "gerber")]
#[test]
fn unknown_drills_are_listed_for_mapping() -> Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join(".lane/unknown-drills-command-test");
    std::fs::create_dir_all(&dir)?;
    let source = root.join("crates/gerber/tests/boards/kicad-all-features-plain");
    for file in std::fs::read_dir(source)? {
        let file = file?;
        if file.path().is_file() {
            let mut bytes = std::fs::read(file.path())?;
            if file.path().extension().is_some_and(|e| e == "drl") {
                bytes = String::from_utf8(bytes)?
                    .lines()
                    .filter(|l| !l.contains("; #@!"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes();
            }
            std::fs::write(dir.join(file.file_name()), bytes)?;
        }
    }
    let entry = dir.join("k10-all-features-F_Cu.gtl");
    let (ok, v) = json(&["layers", entry.to_str().ok_or("path")?, "--json"])?;
    assert!(ok, "{v}");
    let drills: Vec<_> = v["layers"]
        .as_array()
        .ok_or("layers")?
        .iter()
        .filter(|l| l["name"].as_str().is_some_and(|n| n.ends_with(".drl")))
        .collect();
    assert_eq!(drills.len(), 3);
    for drill in drills {
        assert_eq!(drill["drawn_as"], "unplated-holes");
        assert_eq!(drill["kind"], "drill");
        assert_eq!(drill["role_source"], "default");
    }
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[cfg(feature = "altium")]
#[test]
fn altium_body_layer_has_a_json_body_count() -> Result<()> {
    let file = fixture("altium-pcbdoc/tests/boards/one-resistor.PcbDoc");
    let (ok, v) = json(&["layers", &file, "--json"])?;
    assert!(ok);
    let rows = v["layers"].as_array().ok_or("no layers")?;
    let row = rows
        .iter()
        .find(|l| l["name"] == "Top 3D Body")
        .ok_or("no body layer")?;
    assert_eq!(row["counts"]["bodies"], 1);
    Ok(())
}

#[test]
fn eagle_public_boards_layers_as_json() -> Result<()> {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("DUTCHMAN_EAGLE_BOARDS unset; skipping public Eagle boards");
        return Ok(());
    };
    for name in [
        "Artemis",
        "Edge",
        "Lipo_Fuel_Gauge",
        "MicroMod_Processor_Board-ESP32",
        "OpenLog",
        "Pro_Micro",
        "Qwiic_Joystick",
        "RedBot",
        "Tiny-AVR-Programmer",
        "WS2812_Breakout",
    ] {
        let file = std::path::Path::new(&dir).join(format!("{name}.brd"));
        if !file.is_file() {
            eprintln!("missing {}; skipping", file.display());
            continue;
        }
        let (ok, value) = json(&["layers", file.to_str().ok_or("path")?, "--json"])?;
        assert!(ok, "{value}");
        assert!(!value["layers"].as_array().ok_or("layers")?.is_empty());
    }
    Ok(())
}

#[cfg(feature = "ipc2581")]
#[test]
fn ipc2581_layers_list_stack() -> Result<()> {
    let board = fixture("ipc2581/tests/boards/k10-four-layer-stackup.xml");
    let (ok, v) = json(&["layers", &board, "--json"])?;
    assert!(ok, "{v}");
    let rows = v["layers"].as_array().ok_or("layers")?;
    let copper: Vec<_> = rows
        .iter()
        .filter(|l| {
            l["drawn_as"]
                .as_str()
                .is_some_and(|s| s.starts_with("copper-"))
        })
        .collect();
    for (i, name) in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].iter().enumerate() {
        assert_eq!(copper.get(i).ok_or("copper")?["name"], *name);
    }
    Ok(())
}
