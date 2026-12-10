# board-step

Writes a board's substrate as an exact STEP solid (ISO 10303-21, AP214): the outline extruded
from z = 0 to z = thickness, with every cutout and drilled hole (through-hole pads and vias)
cut through. Straight edges become planar faces and arcs become cylindrical faces, so the solid
is exact, not tessellated. It knows the neutral board model and nothing about any input format,
and it returns an error or a `Note` instead of panicking.

## Depends on

- `board-model` (path), and nothing else.

## Public entry points

Read `src/lib.rs`:

- `write(&Board, name)`: the board's substrate as a `BoardStep`.
- `prism`, `tubes`, `tubes_and_unions`, `tubes_unions_and_edges`, `sphere`, and `solids`: the
  other solids the same writer can produce (extruded outlines, tubes, a sphere, polyhedra).
- `shapes` (`Polyhedron`, `Pit`, `Shape`) and `mesh` (`MeshFace`): polyhedral bodies and meshes.
- `StepError` and `Stats`.

## What is supported

The STEP outline rules for KiCad boards are in
[kicad-step-outline.md](../../docs/kicad-step-outline.md); see also [support](../../docs/support/README.md).

## Tests

Unit tests are in `src/tests.rs`. They can write their STEP text to a folder when
`DUTCHMAN_HOLE_STEP_DIR` is set. `examples/sphere.rs` writes one sphere
(`cargo run -p board-step --example sphere -- <out.step> <radius-mm>`).
