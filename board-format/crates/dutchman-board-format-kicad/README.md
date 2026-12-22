# KiCad board output

We write a deterministic KiCad 10 board outline with exact lines, circular arcs,
circles, and cutouts. We also write nominal thickness and supported two- and
four-layer physical stacks. We validate before encoding and report every excluded field.
We also write named nets and fixed-width line and circular copper routes.
We write known circular through, blind, buried, and top microvias on supported stacks with their drills,
spans, and named nets. We also write footprint placements and centered basic SMD and through-hole pads
with named nets, round drills, and axis-aligned slot drills. We write copper regions as filled graphics, zones with their known settings and
current fills, and keepouts as rule areas. We write a `.kicad_pro` project
file with the project's text variables; net classes, rules, and differential pairs get notes, because
our test files do not show how KiCad saves them.
