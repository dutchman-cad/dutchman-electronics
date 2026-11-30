//! Frozen Altium packages, originally from main 94bdaf228106681ea7db5162dfe614094dbaab32.
//! Manifest hashes were refreshed when the shared pad renderer raised round pad, hole, and slot
//! resolution from 32 to 96 sides. STEP hashes remain unchanged. Regenerate with
//! tests/support/altium_hashes.rs only when an Altium output change is intended.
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
