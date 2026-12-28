#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(feature = "gerber")]

//! Original hand-written Gerber texts, released under CC0 1.0 (public domain).
//! Each copper file flashes a 1 mm circle at (2, 2) mm. The profile is 10 by 8 mm.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const COPPER: &str = "%TF.FileFunction,Copper,L1,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nX2000000Y2000000D03*\nM02*\n";
const PROFILE: &str = "%TF.FileFunction,Profile,NP*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nX0Y0D02*\nX10000000Y0D01*\nX10000000Y8000000D01*\nX0Y8000000D01*\nX0Y0D01*\nM02*\n";
const HINT: &str = "Choose which file keeps each shared role with --layer FILE=ROLE or --layer-map FILE, and give the other file a different role or none.";

struct Folder(PathBuf);
impl Folder {
    fn new(tag: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("layers-shared-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("top.gbr"), COPPER).unwrap();
        std::fs::write(dir.join("top-old.gbr"), COPPER).unwrap();
        Self(dir)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .args(args)
        .output()
        .unwrap()
}
fn value(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap()
}
fn success(out: &Output) {
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn layers_lists_both_files_that_state_top_copper_before_a_mapping_exists() {
    let dir = Folder::new("list");
    // Reproduce with only the two texts: no outline or assembled board is needed to list files.
    for input in [dir.path("top.gbr"), dir.path("")] {
        let out = run(&["layers", &input, "--json"]);
        success(&out);
        let listed = value(&out);
        assert_eq!(listed["hint"], HINT);
        let rows = listed["layers"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for name in ["top.gbr", "top-old.gbr"] {
            let row = rows.iter().find(|row| row["name"] == name).unwrap();
            assert_eq!(row["drawn_as"], "copper-1");
            assert_eq!(row["role_source"], "attribute");
            assert_eq!(row["counts"]["pads"], 1);
            assert_eq!(row["shared_role"], "top copper");
        }
        let out = run(&["layers", &input]);
        success(&out);
        let text = String::from_utf8(out.stdout).unwrap();
        for name in ["top.gbr", "top-old.gbr"] {
            assert!(
                text.lines()
                    .any(|l| l.contains(name) && l.contains("shares top copper")),
                "{text}"
            );
        }
        assert_eq!(text.matches(HINT).count(), 1);
    }
}

#[test]
fn read_and_convert_refuse_duplicates_and_all_commands_accept_a_resolving_mapping() {
    let dir = Folder::new("map");
    std::fs::write(dir.0.join("edge.gbr"), PROFILE).unwrap();
    let input = dir.path("");
    let package = dir.path("package");
    let design = dir.path("converted.json");
    for args in [
        vec!["read", &input, "--out", &package, "--json"],
        vec!["convert", &input, "--to", "neutral", "--out", &design],
    ] {
        let out = run(&args);
        assert!(!out.status.success(), "{out:?}");
        let error = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for wanted in ["top.gbr", "top-old.gbr", "layers", "--layer", "--layer-map"] {
            assert!(error.contains(wanted), "{wanted}: {error}");
        }
    }
    // Both spelling forms work, either omitting the old file or giving it another role.
    for role in ["none", "copper-2"] {
        let text = format!("top.gbr=copper-1\ntop-old.gbr={role}\n");
        let map_path = dir.path("roles.txt");
        std::fs::write(&map_path, text).unwrap();
        let old = format!("top-old.gbr={role}");
        for options in [
            vec!["--layer", "top.gbr=copper-1", "--layer", &old],
            vec!["--layer-map", &map_path],
        ] {
            let mut args = vec!["layers", &input, "--json"];
            args.extend(&options);
            let out = run(&args);
            success(&out);
            let listed = value(&out);
            assert!(listed.get("hint").is_none());
            let rows = listed["layers"].as_array().unwrap();
            assert!(rows.iter().all(|r| r.get("shared_role").is_none()));
            let old_row = rows.iter().find(|r| r["name"] == "top-old.gbr").unwrap();
            assert_eq!(
                old_row["drawn_as"],
                if role == "none" { "left-out" } else { role }
            );
            for mut args in [
                vec!["read", &input, "--out", &package, "--json"],
                vec![
                    "convert", &input, "--to", "neutral", "--out", &design, "--force",
                ],
            ] {
                args.extend(&options);
                success(&run(&args));
            }
        }
    }
    // Reaffirming the same role must not hide the conflict.
    let out = run(&["layers", &input, "--json", "--layer", "top.gbr=copper-1"]);
    success(&out);
    assert_eq!(value(&out)["hint"], HINT);
    // An unrelated mapping must not make the conflict disappear.
    let out = run(&["layers", &input, "--json", "--layer", "edge.gbr=none"]);
    success(&out);
    assert_eq!(value(&out)["hint"], HINT);
    let out = run(&["layers", &input, "--layer", "missing.gbr=none", "--json"]);
    assert!(!out.status.success());
}

#[test]
fn layers_marks_shared_mask_silkscreen_and_outline_but_leaves_other_formats_alone() {
    for (function, role, label) in [
        ("Soldermask,Top", "mask-top", "top solder mask"),
        ("Legend,Bot", "silkscreen-bottom", "bottom silkscreen"),
        ("Profile,NP", "outline", "outline"),
    ] {
        let dir = Folder::new(role);
        let text = COPPER.replace("Copper,L1,Top", function);
        for name in ["top.gbr", "top-old.gbr", "extra.gbr"] {
            std::fs::write(dir.0.join(name), &text).unwrap();
        }
        let out = run(&["layers", &dir.path(""), "--json"]);
        success(&out);
        let listed = value(&out);
        let rows = listed["layers"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows
            .iter()
            .all(|r| r["drawn_as"] == role && r["shared_role"] == label));
        let out = run(&["layers", &dir.path("")]);
        success(&out);
        assert_eq!(
            String::from_utf8(out.stdout)
                .unwrap()
                .matches(&format!("shares {label}"))
                .count(),
            3
        );

        // The shared-role marker belongs to Gerber sets, even when other formats have two
        // layers drawn the same way.
        let files = ["top.gbr", "top-old.gbr"].map(|name| gerber::SetFile {
            name: name.into(),
            bytes: text.as_bytes().to_vec(),
        });
        let rows = gerber::set_layers(&files).unwrap();
        let reply = dutchman_electronics::module::layers("kicad_pcb", &rows);
        assert!(reply.get("hint").is_none());
        assert!(reply["layers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r.get("shared_role").is_none()));
    }
}
