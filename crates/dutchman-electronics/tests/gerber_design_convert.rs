//! `convert` keeps a Gerber set's solder paste, assembly drawing, and part data fields. The set
//! is `crates/gerber/tests/design-set`, whose README.txt gives the numbers.
#![cfg(all(feature = "gerber", feature = "kicad"))]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::process::Command;

#[test]
fn a_converted_board_has_the_paste_the_drawings_and_the_part_fields() {
    let entry =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../gerber/tests/design-set/design-F_Cu.gbr");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gerber-design-convert.kicad_pcb");
    let run = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .arg("convert")
        .arg(&entry)
        .args(["--to", "kicad", "--force", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let text = std::fs::read_to_string(&out).unwrap();
    for wanted in [
        "F.Paste",
        "F.Fab",
        "Manufacturer part number",
        "R-10K",
        "Mount type",
    ] {
        assert!(text.contains(wanted), "{wanted}");
    }
}
