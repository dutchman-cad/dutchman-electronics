# Circuit JSON element definitions (vendored)

These files are copied unchanged from tscircuit's Circuit JSON repository,
https://github.com/tscircuit/circuit-json, at commit
`878683fc6c22e787b35c9257f05a0a62e7a43417`. They are ISC licensed; the license
and copyright notice are in [LICENSE](LICENSE), as the license requires.

We keep them as the published definition of the elements our tscircuit writer
emits: the board, holes, cutouts, plated holes, vias, SMT pads, traces, copper
pours, silkscreen lines, paths, rectangles, circles, and text, copper text,
solder paste, courtyard circles, outlines, polygons, and rectangles (`pcb_courtyard_*.ts`), fabrication note paths,
rectangles, and texts (`pcb_fabrication_note_*.ts`), note lines, paths, rectangles, and texts (`pcb_note_*.ts`), components, ports, the source nets, traces, and ports that carry net names, the source components
(their common fields, chips, resistors, capacitors, and inductors), the CAD components,
and the KiCad footprint metadata of a component (`src/common/kicadFootprintMetadata.ts`),
with the unit, point, anchor, layer, and ID helpers they use. Keepouts (`pcb_keepout.ts`) are here for our reader and writer. Nothing here is compiled or run. Other files they import
(design-rule, insertion-direction, pin-1, source pin
attributes, and supplier properties) describe fields outside the writer's envelope and are not copied.
So are `point3`, which in the KiCad footprint metadata types only the offset, scale, and rotation
of a 3D model, and `src/utils/expect-types-match`, a type check.
