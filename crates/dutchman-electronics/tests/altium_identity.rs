//! Frozen package bytes from main 94bdaf228106681ea7db5162dfe614094dbaab32 (before the stack change),
//! with `manifest.json` regenerated once for the overlay arc annotations (`outer_arcs`, `holes_arcs`).
//! Manifest hashes also include the shared 96-sided round pads, pad holes and slots,
//! and finer copper thinning from the tscircuit branch; STEP hashes are unchanged.
//! When an Altium output change is intended, regenerate with
//! `cargo test -p dutchman-electronics --test altium_identity -- --ignored --nocapture`.
#![cfg(feature = "altium")]
#[path = "support/altium_hashes.rs"]
mod altium_hashes;

#[test]
fn every_altium_fixture_package_is_byte_identical() -> Result<(), Box<dyn std::error::Error>> {
    let expected: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>> =
        serde_json::from_str(include_str!("altium-package-sha256.json"))?;
    let actual = altium_hashes::hashes()?;
    assert_eq!(
        actual.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "fixture/mode coverage changed"
    );
    for (board, files) in actual {
        assert_eq!(
            Some(&files),
            expected.get(&board),
            "package bytes changed: {board}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "prints the frozen hashes; run explicitly with --ignored --nocapture"]
fn print_altium_fixture_package_hashes() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "{}",
        serde_json::to_string_pretty(&altium_hashes::hashes()?)?
    );
    Ok(())
}
