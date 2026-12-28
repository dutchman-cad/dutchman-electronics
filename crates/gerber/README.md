# gerber

Reads one board's fab outputs into the neutral board model in `board-model`: Gerber X2 layer
files, Excellon (XNC) drill files and the Gerber job file (`.gbrjob`). An X3 component layer
gives the parts. The documents and exports it is built from are listed in
[gerber-sources.md](../../docs/gerber-sources.md); LEGAL.md says why.

## Depends on

- `board-model` (path).
- `geo`, without default features, which unites and cuts areas where dark and clear objects meet
  (polarity, negative layers).
- `serde_json`, which reads the job file.

## Public entry points

Read `src/lib.rs`:

- `Gerber`, which implements `board_model::InputFormat` (extensions `gbrjob` and `gbr`).
- `read_set` and `read_set_mapped`: take the file the user named and every `SetFile` of the
  board's set, and return the `ReadOutcome`.
- `read_set_for_design`: the same, with what a design file keeps: solder paste, every drawing
  layer, and the parts' data fields. There, a draw with a round aperture on the silkscreen or a
  drawing layer is a line or an arc of that width, not a filled area.
- `set_layers` and `set_layers_mapped`: list the layers of a set.
- `is_set_file`, `set_file_kind` (`SetFileKind`) and `layer_project`: look at a file's first
  bytes to tell whether and how it belongs to a set.

The crate opens no files itself; the caller hands over the bytes.

## What is supported

See [Gerber support](../../docs/support/gerber.md).

## Tests

`tests/sets.rs` reads the sets in `tests/boards`: `altium-all-features`, `kicad-all-features`
(with plain and separate-drill variants) and `kicad-oval-drills`. Each folder has its own
`README.txt` where the set came with one. `tests/design.rs` reads the hand-written set in
`tests/design-set` for what only a design read keeps. `tests/drawings.rs` compares the lines and
arcs of `tests/fab-set` with those of its board, and `src/design_tests.rs` checks on our files that
lines, arcs, and areas cover the same ink as areas alone. Cross-checks of Gerber geometry against the other readers
are in the `dutchman-electronics` tests ([gerber-crosscheck.md](../../docs/gerber-crosscheck.md)).
