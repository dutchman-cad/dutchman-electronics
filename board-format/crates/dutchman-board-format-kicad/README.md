# KiCad board output

We write a deterministic KiCad 10 board outline with exact lines, circular arcs,
circles, and cutouts; the edge of a round board becomes two half circles. We also
write nominal thickness and physical stacks with any even number of copper layers from 2 to 32. We validate before encoding and report every excluded field.
We also write named nets and fixed-width line and circular copper routes.
We write known circular through, blind, buried, and microvias on supported stacks with their drills,
spans, and named nets. We also write footprint placements and their pads: offset, chamfered, custom, and per-layer
copper; round holes; slots; and known mask and paste openings. Standalone unplated holes are written too.
We write copper regions as filled graphics, zones with their known settings and
current fills, and keepouts as rule areas. We write a `.kicad_pro` project
file with the project's text variables, net classes, the nets of each class, and board minimums.
Where the board has a track, via, hole, or copper ring below KiCad's own minimum and no rule for it, the
file gets the smallest size on the board, with a note that says it was measured. The same holds for the
distances between holes, from a hole to copper, and from copper to the board edge.
Differential pairs, and rules that do not hold for the whole board, get notes.
