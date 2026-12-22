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
//! Center/top frame anchoring and the stroke frame pitch (text-frames-2) again change
//! only manifest.json, in the "Silkscreen top" and "Silkscreen top over copper" overlays
//! of text-frames, text-frames-2, text-kinds and all-features, in all three modes.
//! The text-frames-3 board added its three entries; no existing hash changed.
//! Altium overlay precision changes 46 manifests across 16 fixtures: finer circle chords,
//! retained rim tangent points, grown octagon openings and retained split ink. Only overlay
//! rings, arc annotations, area lists and obsolete sliver notes change; STEP files stay identical.
//! The serial comma in the standard-body notes ("R3, R2, and R1"; two names "R2 and R1")
//! changes 15 manifests: only `/notes/<n>/message` strings differ; STEP files stay identical.
//! Reading a pad's middle size and shape changes 6 manifests, all-features and pad-stack-tmb in
//! all three modes: only the note "1 pad(s) have a middle size or shape of their own; ..." goes.
//! STEP files and overlays stay identical: the inner layers of all-features are planes, on which
//! no pad is drawn, and pad-stack-tmb has no inner layer.
//! We derive every intended frozen hash change field by field before updating the hashes.
//! Save dumps from the old revision and the changed revision into separate, empty directories:
//! ```sh
//! ALTIUM_DUMP_DIR="$PWD/output/altium-old" cargo test -p dutchman-electronics --test altium_identity print_altium_fixture_package_hashes -- --ignored --exact --nocapture
//! # Repeat on the changed revision, with ALTIUM_DUMP_DIR="$PWD/output/altium-new".
//! python3 tools/altium-diff/package_diff.py output/altium-old output/altium-new > output/altium-diff.json
//! ```
//! Each dump keeps `<fixture.PcbDoc>/<mode>/manifest.json` and the package's STEP files,
//! plus the historical flat manifest copies. The comparison reads those directories directly.
//! Its JSON groups changes by fixture/mode, file and kind (ring points, arcs, notes,
//! transforms, colors, other metadata). Manifest fields use JSON Pointer paths and old/new
//! values with explicit presence flags. STEP entities match by numeric ID; parameter indices
//! are zero-based, and nested aggregates retain their tokens. Counts separate added, removed
//! and changed entities by type. Complex entities retain a token-level diff. Header records,
//! formatting-only byte changes and other files are reported too. Entity renumbering can be
//! noisy: this is a byte derivation aid, not a geometric equivalence test.
//! Exit codes: 0 = identical, 1 = differences, 2 = invalid input. Python 3.10+ needs no packages.
//! Old manifest-only dumps are supported in pairs, but cannot establish STEP identity; create
//! full dumps on both revisions for a complete derivation. Always use fresh dump directories.
//! We explain each reported change against the intended behavior in the hash update's commit;
//! the report does not itself justify a change. We then use the ignored print test's hashes.
//! The comparison's synthetic regression runs with:
//! `python3 -m unittest discover -s tools/altium-diff -p 'test_*.py' -v`.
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
        .map(|(board, files)| {
            let old = expected.get(&board);
            let files: Vec<_> = files
                .into_iter()
                .filter(|(name, hash)| old.and_then(|o| o.get(name)) != Some(hash))
                .collect();
            (board, files)
        })
        .collect();
    assert!(
        changed.is_empty(),
        "package bytes changed (new hashes): {changed:#?}"
    );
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
