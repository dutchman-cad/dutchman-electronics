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
