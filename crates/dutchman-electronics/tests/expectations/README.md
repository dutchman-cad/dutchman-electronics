These overlay expectations were generated from origin/main at
cc28e1aea985ce10152cbeb7eca3e612e5201e28 (#211 included), using a clean
`git archive` and a release build on gd90-1. The command was:

```sh
DUTCHMAN_ELECTRONICS_KICAD=none dutchman-electronics read \
  crates/kicad-pcb/tests/boards/<name>.kicad_pcb --out <directory> --json
```

Only the `overlays` array is retained, serialized as compact JSON with sorted
object keys and a trailing newline. The package regression test compares these
bytes with serialization of its overlays before stdout parsing, which would
introduce a second floating-point conversion. No coordinates, areas,
arc annotations or drawing properties are removed or rounded by the test.

The inputs are the repository's original CC0 `via-default-open` and
`one-thru-hole-pads` test boards; their dimensions and provenance are in the
adjacent README.txt files under `crates/kicad-pcb/tests/boards/`.

`one-thru-hole-pads-overlays.json` was regenerated when KiCad silkscreen text
began following KiCad's STEP outline simplification
(`docs/kicad-step-outline.md`): only its silkscreen text areas changed. We
serialized the package's `overlays` array the same way, from the library
rather than stdout. Regenerating `via-default-open-overlays.json` the same way
reproduced it byte for byte, so that file is unchanged.

It was regenerated again when that simplification was remeasured (a run's
later vertices within 0.001 mm of the circle through its first three, chords
within five times the first, and the drills cut after the chord pass rather
than before it): again only its silkscreen top areas changed, and
`via-default-open-overlays.json` came out byte for byte the same.

It was regenerated once more when KiCad stroke texts started following KiCad's
measured text box (`docs/kicad-text-metrics.md`, "Vertical justification"):
the board's centered texts moved by 0.00005 mm, so again only its silkscreen
top areas changed, and `via-default-open-overlays.json` came out byte for byte
the same.
