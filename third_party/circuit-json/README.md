# Circuit JSON element definitions (vendored)

These files are copied unchanged from tscircuit's Circuit JSON repository,
https://github.com/tscircuit/circuit-json, at commit
`878683fc6c22e787b35c9257f05a0a62e7a43417`. They are ISC licensed; the license
and copyright notice are in [LICENSE](LICENSE), as the license requires.

We keep them as the published definition of the elements our tscircuit writer
emits: the board, holes, cutouts, plated holes, vias, SMT pads, traces, copper
pours, silkscreen lines, and components, with the unit, point, layer, and ID
helpers they use. Nothing here is compiled or run. Other files they import
(design-rule, footprint-metadata, insertion-direction, pin-1, and supplier
properties) describe fields outside the writer's envelope and are not copied.
