//! Frozen package bytes from main 94bdaf228106681ea7db5162dfe614094dbaab32 (before the stack change),
//! with `manifest.json` regenerated for the overlay arc annotations (`outer_arcs`, `holes_arcs`) and
//! again when snapped rim points and arc centers and radii moved to a 1 nm grid so every platform
//! writes the same bytes, and again when silkscreen stopped being cut over tented vias (14 manifests,
//! silkscreen overlays only).
//! Frame ink layout re-derivation: only manifest.json changes for text-frames,
//! text-kinds and all-features, in all three modes. Every changed JSON field is
//! inside a silkscreen overlay's areas (outer/holes and their arc annotations).
//! All other fields and package files compare exactly. The field audit and
//! old/new ink boxes are recorded in docs/altium-text-frames.md.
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
    let changed: Vec<_> = actual
        .into_iter()
        .filter(|(board, files)| Some(files) != expected.get(board))
        .map(|(board, _)| board)
        .collect();
    assert!(changed.is_empty(), "package bytes changed: {changed:?}");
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
