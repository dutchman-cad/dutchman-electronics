#![cfg(feature = "eagle")]
#[test]
fn eagle_package() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping Eagle CLI: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    let input = std::path::Path::new(&dir).join("WS2812_Breakout.brd");
    if !input.is_file() {
        eprintln!("Skipping missing {}", input.display());
        return;
    }
    let out =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.lane/eagle-cli-package");
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .arg("read")
        .arg(input)
        .arg("--out")
        .arg(&out)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert!(std::fs::read_dir(out).unwrap().next().is_some());
}
