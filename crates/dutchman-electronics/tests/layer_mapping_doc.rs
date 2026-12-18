//! Executable examples from docs/layer-mapping.md, using existing CC0 fixtures.
#![cfg(all(feature = "kicad", feature = "altium", feature = "gerber"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn read(root: &Path, source: &str, out: &str, mappings: &[&str]) -> Value {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"));
    command
        .current_dir(root)
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(["read", source, "--out", out, "--json"]);
    for mapping in mappings {
        command.args(["--layer", mapping]);
    }
    let output = command.output().unwrap();
    // With --json, a failure is reported on stdout.
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest: Value = serde_json::from_slice(&output.stdout).unwrap();
    let written: Value =
        serde_json::from_slice(&std::fs::read(root.join(out).join("manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest, written);
    manifest
}

fn top_ink(manifest: &Value) -> Vec<Value> {
    manifest["overlays"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|overlay| overlay["kind"] == "silkscreen" && overlay["side"] == "top")
        .map(|overlay| overlay["areas"].clone())
        .collect()
}

#[test]
fn documented_layer_mapping_commands_change_manifest_artwork() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let doc = include_str!("../../../docs/layer-mapping.md");
    for (name, source, mapping, message) in [
        (
            "kicad",
            "crates/kicad-pcb/tests/boards/k10-feature-sweep.kicad_pcb",
            &["F.CrtYd=silkscreen-top"][..],
            "F.CrtYd drawn as top silkscreen (mapping)",
        ),
        (
            "altium",
            "crates/altium-pcbdoc/tests/boards/mechanical-layers.PcbDoc",
            &["Mechanical 1=silkscreen-top"][..],
            "Mechanical 1 drawn as top silkscreen (mapping)",
        ),
        (
            "gerber",
            "crates/gerber/tests/boards/kicad-all-features-plain/k10-all-features-F_Cu.gtl",
            // Two files cannot share one role, so the legend file is left out first.
            &[
                "k10-all-features-F_Silkscreen.gto=none",
                "k10-all-features-F_Fab.gbr=silkscreen-top",
            ][..],
            "k10-all-features-F_Fab.gbr drawn as silkscreen-top (mapping)",
        ),
    ] {
        let out = format!(".lane/layer-mapping-{name}");
        let options: String = mapping
            .iter()
            .map(|mapping| {
                if mapping.contains(' ') {
                    format!(" --layer \"{mapping}\"")
                } else {
                    format!(" --layer {mapping}")
                }
            })
            .collect();
        assert!(
            doc.contains(&format!(
                "dutchman-electronics read {source} --out {out} --json{options}"
            )),
            "{name}: the documented command differs"
        );
        assert!(doc.contains(&format!("\"message\": \"{message}\"")));
        let baseline = read(&root, source, &format!("{out}-plain"), &[]);
        let mapped = read(&root, source, &out, mapping);
        assert!(mapped["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|note| note["message"] == message));
        assert!(!baseline["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|note| note["message"] == message));
        let ink = top_ink(&mapped);
        assert!(ink
            .iter()
            .any(|areas| !areas.as_array().unwrap().is_empty()));
        assert_ne!(ink, top_ink(&baseline), "{name}");
        for line in ["\"kind\": \"silkscreen\"", "\"side\": \"top\""] {
            assert!(doc.contains(line));
        }
    }
}
