# dutchman-electronics

The command Dutchman runs to read circuit boards into the neutral board model and turn them
into files Dutchman imports. The library gathers the format readers, each its own crate behind a
cargo feature, and holds the parts that use the model: package bodies, copper, and silkscreen
overlays, colors, and the module interface.

## Depends on

- `board-model`, `board-step`, and `board-text` (path), always.
- For `convert`: `board-neutral`, and from `board-format` the crates `dutchman-board-core`,
  `dutchman-board-model`, `dutchman-board-format-neutral`, `dutchman-board-format-kicad`, and
  `dutchman-board-format-tscircuit` (path), always.
- Readers, optional: `altium-pcbdoc`, `kicad-pcb`, `tscircuit-json`, `gerber`, and `eagle-brd`,
  each switched on by its own feature (`altium`, `kicad`, `tscircuit`, `gerber`, `eagle`). All
  five are on by default.
- `image`, `rstar`, `geo`, `ttf-parser`, `serde_json`, `sha2`, and optionally `ureq`
  (tscircuit model downloads) and `miniz_oxide` (ZIPs of Gerber outputs). Each has its reason in
  `Cargo.toml`.

## Public entry points

- `src/lib.rs`: `formats()` lists the formats this build reads, `detect` picks one for a file,
  `extension_of` and `is_zip` help it. The reader crates and `board_model` are re-exported.
- `src/module.rs`: the module interface behind the commands.
- `src/main.rs`: the `dutchman-electronics` command. Its header comment lists every option;
  the commands are `info`, `detect`, `read`, `layers`, `convert`, `formats`, `streams`, and
  `privacy-check`.
- `src/convert.rs`: the `convert` command: its options and help, the summary of what did not
  carry over, and writing the files.
- Other public modules: `colors`, `download`, `linked`, `overlay`, `package`, and `standard`.

## What is supported

See [what we read](../../docs/support/README.md) for each format's page, and the
[main README](../../README.md#module-interface) for the package options.

## Tests

`tests/*.rs` are integration tests (command line, layer mapping, colors, per-format checks, the
Gerber cross-check). Test boards and inputs are in `tests/boards`, `tests/fixtures` and
`tests/data`; the expected results are in `tests/expectations`. The `doc_links` test runs
`tools/check_doc_links.rs`, which checks the local links and anchors of every Markdown file,
these READMEs included. `examples/` holds `altium-via-drills` and `stress`.
