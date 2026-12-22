# KiCad board and schematic output

We write a deterministic KiCad 10 board outline with exact lines, circular arcs,
circles, and cutouts. We also write nominal thickness and supported two- and
four-layer physical stacks. We validate before encoding and report every excluded field.
We also write named nets and fixed-width line and circular copper routes.
We write known circular through, blind, buried, and top microvias on supported stacks with their drills,
spans, and named nets. We also write footprint placements and centered basic SMD and through-hole pads
with named nets, round drills, and axis-aligned slot drills. The `.kicad_pro` file remains outside this envelope.

`encode_schematic` writes one schematic sheet as a `.kicad_sch` file: symbols with pins, wires,
junctions, and labels. It refuses a drawing that KiCad would connect differently from the
document's nets. See [the schematic writer page](../../../docs/neutral-format/kicad-schematic-writer.md).
