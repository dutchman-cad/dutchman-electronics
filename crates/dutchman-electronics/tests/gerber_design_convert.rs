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
    // Words like "F.Paste" are in the layer table of every board, so look at what is on the
    // layers. R1.1, R1.2 and U1.2 have paste of their own shape; U1.1 has none, and its opening
    // and the two beside the parts are drawn.
    let pasted = text
        .lines()
        .filter(|l| l.contains("(pad ") && l.contains("\"F.Paste\""))
        .count();
    assert_eq!(pasted, 3, "pads with paste");
    let drawn = |layer: &str| {
        let end = format!("(fill yes) (layer \"{layer}\"))");
        text.lines().filter(|l| l.contains(&end)).count()
    };
    assert_eq!(drawn("F.Paste"), 3, "drawn paste openings");
    // The assembly drawing is a line of 0.1 from (4, 7) to (8, 7), as it is in the set.
    assert_eq!(drawn("F.Fab"), 0, "filled shapes on F.Fab");
    let line = "(gr_line (start 4 -7) (end 8 -7) (stroke (width 0.1)";
    let lines = text
        .lines()
        .filter(|l| l.contains(line) && l.contains("(layer \"F.Fab\")"))
        .count();
    assert_eq!(lines, 1, "the assembly drawing");
    for wanted in ["Manufacturer part number", "R-10K", "Mount type"] {
        assert!(text.contains(wanted), "{wanted}");
    }
}
