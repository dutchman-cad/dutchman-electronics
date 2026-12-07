#![cfg(feature = "eagle")]
//! The command reads a public Eagle board into a package (boards from fixtures/eagle/fetch.sh).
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
    let out = std::env::temp_dir().join(format!("eagle-cli-package-{}", std::process::id()));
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
    assert!(std::fs::read_dir(&out).unwrap().next().is_some());
    std::fs::remove_dir_all(&out).unwrap();
}
