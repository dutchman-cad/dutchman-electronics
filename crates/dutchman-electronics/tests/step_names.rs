//! We audit generated STEP labels through the public command on our CC0 boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// Parse the emitted Part 21 string subset, rejecting raw Unicode and malformed escapes.
fn string(input: &str) -> (String, &str) {
    let mut rest = input.strip_prefix('\'').unwrap();
    let mut name = String::new();
    loop {
        if let Some(next) = rest.strip_prefix("''") {
            name.push('\'');
            rest = next;
        } else if let Some(next) = rest.strip_prefix('\'') {
            return (name, next);
        } else if let Some(next) = rest.strip_prefix("\\\\") {
            name.push('\\');
            rest = next;
        } else if rest.starts_with("\\X2\\") || rest.starts_with("\\X4\\") {
            let width = if rest.starts_with("\\X2\\") { 4 } else { 8 };
            let (digits, next) = rest[4..].split_once("\\X0\\").unwrap();
            assert!(!digits.is_empty() && digits.len() % width == 0);
            for chunk in digits.as_bytes().chunks_exact(width) {
                assert!(chunk
                    .iter()
                    .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(b)));
                let scalar = u32::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16).unwrap();
                name.push(char::from_u32(scalar).unwrap());
            }
            rest = next;
        } else {
            let c = rest.chars().next().unwrap();
            assert!((' '..='~').contains(&c) && c != '\\');
            name.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
}

fn labels(step: &str, expected: &str) -> (usize, usize) {
    let mut ids = BTreeSet::new();
    let (mut products, mut solids) = (0, 0);
    for line in step.lines().filter(|line| line.starts_with('#')) {
        let (id, entity) = line.split_once('=').unwrap();
        assert!(ids.insert(id), "duplicate entity identity: {id}");
        id.strip_prefix('#').unwrap().parse::<usize>().unwrap();
        if let Some(args) = entity.strip_prefix("PRODUCT(") {
            let (product_id, rest) = string(args);
            let (name, _) = string(rest.strip_prefix(',').unwrap());
            assert_eq!(product_id, expected);
            assert_eq!(name, expected);
            products += 1;
        } else if let Some(args) = entity.strip_prefix("MANIFOLD_SOLID_BREP(") {
            let (name, rest) = string(args);
            assert_eq!(name, expected);
            assert!(rest.starts_with(",#"));
            solids += 1;
        }
    }
    assert_eq!(products, 1, "one product per generated model");
    assert!(solids > 0, "no named solids");
    (products, solids)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn audit(input: &Path, out: &Path) -> Result<(usize, usize)> {
    let output = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .arg("read")
        .arg(input)
        .arg("--out")
        .arg(out)
        .arg("--json")
        .output()?;
    assert!(
        output.status.success(),
        "{}: {}\n{}",
        input.display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest: Value = serde_json::from_slice(&output.stdout)?;
    let disk: Value = serde_json::from_slice(&std::fs::read(out.join("manifest.json"))?)?;
    assert_eq!(manifest, disk);
    let board_name = manifest["name"].as_str().unwrap();
    let mut part_names = BTreeSet::new();
    for part in manifest["parts"].as_array().unwrap() {
        assert!(part_names.insert(part["name"].as_str().unwrap()));
    }
    let (mut models, mut barrels) = (0, 0);
    let mut files = BTreeSet::new();
    for entry in std::fs::read_dir(out)? {
        let path = entry?.path();
        let file = path.file_name().unwrap().to_str().unwrap();
        let expected = if file == "board.step" {
            board_name
        } else if file == "plating.step" {
            "Plating"
        } else if file.starts_with("model-") && file.ends_with(".step") {
            models += 1;
            let id = file.strip_suffix(".step").unwrap();
            assert!(id.strip_prefix("model-").unwrap().parse::<usize>()? > 0);
            let text = std::fs::read_to_string(&path)?;
            let (_, solids) = labels(&text, id);
            println!("{} {file}: {id}; {solids} solids", input.display());
            files.insert(file.to_string());
            continue;
        } else {
            continue;
        };
        let text = std::fs::read_to_string(&path)?;
        let (_, solids) = labels(&text, expected);
        if file == "plating.step" {
            barrels += solids;
        }
        println!("{} {file}: {expected}; {solids} solids", input.display());
        files.insert(file.to_string());
    }
    assert!(files.contains("board.step"));
    for n in 1..=models {
        assert!(files.contains(&format!("model-{n}.step")));
    }
    for model in manifest["models"].as_array().unwrap() {
        let file = model["file"].as_str().unwrap();
        if file.ends_with(".step") {
            assert!(files.contains(file), "unchecked STEP model: {file}");
        }
    }
    Ok((models, barrels))
}

#[test]
fn cc0_formats_follow_step_naming_rule() -> Result<()> {
    // Each README starts with the CC0 declaration. No downloaded boards or models.
    let cases = [
        (
            cfg!(feature = "altium"),
            "altium-pcbdoc",
            "one-resistor.PcbDoc",
            "README.txt",
        ),
        (
            cfg!(feature = "kicad"),
            "kicad-pcb",
            "k10-all-features.kicad_pcb",
            "k10-all-features.README.txt",
        ),
        (
            cfg!(feature = "gerber"),
            "gerber",
            "kicad-all-features/k10-all-features-job.gbrjob",
            "kicad-all-features/README.txt",
        ),
        (
            cfg!(feature = "tscircuit"),
            "tscircuit-json",
            "components.circuit.json",
            "README.txt",
        ),
        (
            cfg!(feature = "eagle"),
            "eagle-brd",
            "fusion/f04-tht/f04-tht.brd",
            "fusion/f04-tht/README.txt",
        ),
        (
            cfg!(feature = "ipc2581"),
            "ipc2581",
            "k10-model-placements.xml",
            "k10-model-placements.README.txt",
        ),
        (
            cfg!(feature = "gencad"),
            "gencad",
            "k10-one-resistor.cad",
            "README.txt",
        ),
        (
            cfg!(feature = "odbpp"),
            "odbpp",
            "k10-model-placements",
            "k10-model-placements.README.txt",
        ),
    ];
    for (enabled, format, file, readme) in cases {
        if !enabled {
            continue;
        }
        let fixtures = root().join("crates").join(format).join("tests/boards");
        let declaration = std::fs::read_to_string(fixtures.join(readme))?;
        assert!(declaration.starts_with(
            "Original test board made for Dutchman Electronics. Released under CC0 1.0"
        ));
        let out = root()
            .join(".lane")
            .join(format!("step-names-{}-{format}", std::process::id()));
        std::fs::create_dir_all(&out)?;
        let (models, barrels) = audit(&fixtures.join(file), &out)?;
        if matches!(format, "altium-pcbdoc" | "kicad-pcb" | "tscircuit-json") {
            assert!(models > 0, "{format}: part body coverage");
        }
        if format == "kicad-pcb" {
            assert!(barrels > 1, "distinct barrel entity identities");
        }
    }
    Ok(())
}

#[cfg(feature = "eagle")]
#[test]
fn cli_escaped_board_and_part_names() -> Result<()> {
    // Original inline test board, released under CC0 1.0:
    // https://creativecommons.org/publicdomain/zero/1.0/
    // A 10 x 10 mm rectangle with two equal resistor footprints.
    let dir = root()
        .join(".lane")
        .join(format!("step-names-escaped-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let input = dir.join("R'é.brd");
    std::fs::write(
        &input,
        r#"<eagle version="9"><drawing>
<layers><layer number="1" name="Top" active="yes"/>
<layer number="16" name="Bottom" active="yes"/>
<layer number="20" name="Dimension" active="yes"/></layers>
<board><plain>
<wire x1="0" y1="0" x2="10" y2="0" width="0" layer="20"/>
<wire x1="10" y1="0" x2="10" y2="10" width="0" layer="20"/>
<wire x1="10" y1="10" x2="0" y2="10" width="0" layer="20"/>
<wire x1="0" y1="10" x2="0" y2="0" width="0" layer="20"/>
</plain><libraries><library name="L"><packages><package name="R0603">
<smd name="1" x="-0.8" y="0" dx="0.8" dy="0.8" layer="1"/>
<smd name="2" x="0.8" y="0" dx="0.8" dy="0.8" layer="1"/>
</package></packages></library></libraries><elements>
<element name="R'é\1" library="L" package="R0603" x="3" y="3"/>
<element name="R'é\2" library="L" package="R0603" x="7" y="7"/>
</elements></board></drawing></eagle>"#,
    )?;
    let out = dir.join("package");
    let (models, _) = audit(&input, &out)?;
    // Each part has a generated body; sharing equal bodies is tested in package.rs.
    assert!(models > 0, "generated bodies");
    let manifest: Value = serde_json::from_slice(&std::fs::read(out.join("manifest.json"))?)?;
    assert_eq!(manifest["name"], "R'é");
    let parts = manifest["parts"].as_array().unwrap();
    for name in ["R'é\\1", "R'é\\2"] {
        let part = parts.iter().find(|part| part["name"] == name);
        assert!(part.is_some_and(|part| part["model"].is_string()), "{name}");
    }
    let board = std::fs::read_to_string(out.join("board.step"))?;
    assert!(board.contains("PRODUCT('R''\\X2\\00E9\\X0\\','R''\\X2\\00E9\\X0\\',"));
    // The label decoder must distinguish a literal escape sequence from Unicode.
    assert_eq!(string("'R''\\X2\\00E9\\X0\\\\\\1',#1").0, "R'é\\1");
    Ok(())
}
